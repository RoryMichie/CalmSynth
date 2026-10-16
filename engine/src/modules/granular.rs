//! Granular synthesis: what the granular oscillator, which plays grains of a sample
//! (engine/src/modules/oscillators/granular.rs), shares with the granulator
//! (engine/src/modules/effects/granulator.rs), which plays grains of the sound going through it.
//! Both are a cloud of grains (calmsynth_dsp::grains) read from a sound of their own.


use calmsynth_dsp::grains::{Grain, MOST_GRAINS};

use super::random::draw;
use crate::document::EditError;
use crate::module::{
    Combines, Input,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// How grains are begun: at a density, or once for every period of the note.
pub(crate) const MODES: &[&str] = &["cloud", "pitch synchronous"];

/// The most grains a cloud may sound at once, the grain limit, as its options and as counts: 64
/// unless set higher, as more grains cost more. A grain begun when the cloud is full is not
/// played; it is not made to take the oldest's place, which would cut a grain off mid-window, a
/// click at every birth.
pub(crate) const GRAIN_LIMITS: &[&str] = &["64", "128", "256"];
pub(crate) const GRAIN_LIMIT_COUNTS: [usize; 3] = [MOST_GRAINS, 128, 256];

/// The grain limit setting, of `most` grains.
pub(crate) fn grain_limit(most: usize) -> Setting {
    Setting {
        category: "",
        name: "grain limit",
        value: SettingValue::Choice {
            chosen: GRAIN_LIMIT_COUNTS.iter().position(|&n| n == most).unwrap_or(0),
            options: GRAIN_LIMITS,
        },
    }
}

/// The grains a grain limit chosen holds.
pub(crate) fn grain_limit_chosen(change: &SettingChange) -> Result<usize, EditError> {
    Ok(GRAIN_LIMIT_COUNTS[change.choice(GRAIN_LIMITS)?])
}

/// The memory a cloud of `most` grains takes beyond the voice that holds it.
pub(crate) fn cloud_memory(most: usize, voices: usize) -> usize {
    voices * most * size_of::<Grain>()
}

/// A draw from 0 up to 1.
pub(crate) fn uniform(state: &mut u64) -> f64 {
    (draw(state) + 1.0) / 2.0
}

/// A number, or `or` for one that is not.
pub(crate) fn number(x: f32, or: f64) -> f64 {
    if x.is_finite() { f64::from(x) } else { or }
}

/// The inputs both modules share, in the order both have them from `density` on.
pub(crate) fn grain_inputs(rests: &GrainRests, cloud: bool) -> [Input; 8] {
    [
        Input::parameter("density", rests.density, Combines::Multiplies)
            .unit("Hz")
            .range(0.5, 200.0)
            .used(cloud),
        Input::parameter("length", rests.length, Combines::Multiplies)
            .unit("seconds")
            .range(0.005, 1.0)
            .used(cloud),
        Input::parameter("regularity", rests.regularity, Combines::Adds).used(cloud),
        // Pitch synchronous grains always have Hann's window, so the taper is hidden there.
        Input::parameter("taper", rests.taper, Combines::Adds).used(cloud),
        Input::parameter("position spread", rests.position_spread, Combines::Adds)
            .unit("seconds")
            .depth(0.0, 0.1)
            .nudged_by(0.01),
        Input::parameter("pitch spread", rests.pitch_spread, Combines::Adds)
            .unit("semitones")
            .range(0.0, 24.0)
            .depth(0.0, 1.0)
            .used(cloud),
        Input::parameter("pan spread", rests.pan_spread, Combines::Adds),
        Input::parameter("reverse", rests.reverse, Combines::Adds).used(cloud),
    ]
}

/// Where the inputs both modules share rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrainRests {
    /// Grains begun a second, in the cloud.
    pub density: f32,
    /// Seconds each lasts, in the cloud.
    pub length: f32,
    /// From 0, grains begun at random, to 1, evenly.
    pub regularity: f32,
    /// The window's taper, from 0, a box, to 1, Hann's.
    pub taper: f32,
    /// Seconds within which each grain begins further on than the position, at random.
    pub position_spread: f32,
    /// Semitones within which each grain's pitch is moved either way, at random.
    pub pitch_spread: f32,
    /// How far each grain is panned either way, at random, from 0 to 1.
    pub pan_spread: f32,
    /// The chance, from 0 to 1, that a grain plays backwards.
    pub reverse: f32,
}

impl Default for GrainRests {
    /// Twenty grains a second of a tenth of a second each, two at once on average, at random and
    /// with Hann's window.
    fn default() -> Self {
        Self {
            density: 20.0,
            length: 0.1,
            regularity: 0.0,
            taper: 1.0,
            position_spread: 0.0,
            pitch_spread: 0.0,
            pan_spread: 0.0,
            reverse: 0.0,
        }
    }
}

/// What a grain draws when it begins, from the spreads: how much further on it begins, in
/// seconds, how many semitones it is moved, its pan, and whether it plays backwards.
pub(crate) struct Drawn {
    pub(crate) later: f64,
    pub(crate) semitones: f64,
    pub(crate) pan: f64,
    pub(crate) backwards: bool,
}

/// The draws for a grain, from `random`, by the spreads as they are now. Every draw is made
/// whatever the spreads, so that a spread moved from nothing changes only what it spreads.
pub(crate) fn drawn(random: &mut u64, spread: f32, pitch_spread: f32, pan_spread: f32, reverse: f32) -> Drawn {
    let later = uniform(random) * number(spread, 0.0).max(0.0);
    let semitones = draw(random) * number(pitch_spread, 0.0);
    let pan = draw(random) * number(pan_spread, 0.0).clamp(0.0, 1.0);
    let backwards = uniform(random) < number(reverse, 0.0);
    Drawn {
        later,
        semitones,
        pan,
        backwards,
    }
}
