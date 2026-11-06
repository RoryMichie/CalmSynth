//! Granular synthesis: what the granular oscillator, which plays grains of a sample
//! (engine/src/modules/oscillators/granular.rs), shares with the granulator
//! (engine/src/modules/effects/granulator.rs), which plays grains of the sound going through it.
//! Both are a cloud of grains (calmsynth_dsp::grains) read from a sound of their own.
//!
//! Both quantize the pitch spread alike ([`Quantize`]): off, each grain is moved anywhere within
//! the spread either way; quantized, to one of the pitches the choice allows within it, each
//! as likely as the others, rather than to the allowed pitch nearest a move drawn anywhere,
//! which would favour the pitches with wide gaps about them and give nothing but the grain's
//! own pitch until the spread reached half the gap to the nearest. The pitches are counted from
//! the grain's own, the note's or the sound's with the pitch input's move, which is never
//! quantized, so that it can still be vibrato or a tuning; a scale so moves with it.
//! Custom, the player ticks the semitones of each octave from four down to four up, each its own
//! setting under a category of its octave; the octaves the spread does not reach as it rests are
//! kept but not shown. Custom begins as the choice it was chosen from, the scales so being
//! starting points, and "octave 2 to all", a setting no module lists, copies an octave's ticks to
//! every other, as the controller's "Copy octave to all" does.

use calmsynth_dsp::grains::{Grain, MOST_GRAINS};

use super::random::draw;
use crate::document::EditError;
use crate::module::{Combines, Input};
use crate::settings::{Setting, SettingChange, SettingValue};
use std::sync::OnceLock;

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
        Input::parameter("density", rests.density, Combines::Multiplies).unit("Hz").range(0.5, 200.0).used(cloud),
        Input::parameter("length", rests.length, Combines::Multiplies).unit("seconds").range(0.005, 1.0).used(cloud),
        Input::parameter("regularity", rests.regularity, Combines::Adds).used(cloud),
        // Pitch synchronous grains always have Hann's window, so the taper is hidden there.
        Input::parameter("taper", rests.taper, Combines::Adds).used(cloud),
        Input::parameter("position spread", rests.position_spread, Combines::Adds)
            .unit("seconds")
            .depth(0.0, 0.1)
            .nudged_by(0.01),
        Input::parameter("pitch spread", rests.pitch_spread, Combines::Adds)
            .unit("semitones")
            .range(0.0, 48.0)
            .depth(0.0, 1.0),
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
/// The pitch is moved as `quantize` says.
pub(crate) fn drawn(
    random: &mut u64,
    spread: f32,
    pitch_spread: f32,
    pan_spread: f32,
    reverse: f32,
    quantize: &Quantize,
) -> Drawn {
    let later = uniform(random) * number(spread, 0.0).max(0.0);
    let semitones = quantize.semitones(draw(random), number(pitch_spread, 0.0));
    let pan = draw(random) * number(pan_spread, 0.0).clamp(0.0, 1.0);
    let backwards = uniform(random) < number(reverse, 0.0);
    Drawn { later, semitones, pan, backwards }
}

/// What the pitch spread is quantized to: nothing, every semitone, the octaves, the octaves and
/// fifths, the seven modes, four more scales, or the player's own.
pub(crate) const QUANTIZE: &[&str] = &[
    "off",
    "semitones",
    "octaves",
    "octaves and fifths",
    "ionian",
    "dorian",
    "phrygian",
    "lydian",
    "mixolydian",
    "aeolian",
    "locrian",
    "major pentatonic",
    "minor pentatonic",
    "harmonic minor",
    "melodic minor",
    "custom",
];

/// The choice of the player's own.
const CUSTOM: usize = 15;

/// The semitones of an octave each choice but the player's allows, as bits, the grain's own pitch
/// at bit 0; off allows them all, which is what custom begins as from it.
const SCALES: [u16; 15] = [
    0xfff,
    0xfff,
    bits(&[0]),
    bits(&[0, 7]),
    bits(&[0, 2, 4, 5, 7, 9, 11]),
    bits(&[0, 2, 3, 5, 7, 9, 10]),
    bits(&[0, 1, 3, 5, 7, 8, 10]),
    bits(&[0, 2, 4, 6, 7, 9, 11]),
    bits(&[0, 2, 4, 5, 7, 9, 10]),
    bits(&[0, 2, 3, 5, 7, 8, 10]),
    bits(&[0, 1, 3, 5, 6, 8, 10]),
    bits(&[0, 2, 4, 7, 9]),
    bits(&[0, 3, 5, 7, 10]),
    bits(&[0, 2, 3, 5, 7, 8, 11]),
    bits(&[0, 2, 3, 5, 7, 9, 11]),
];

const fn bits(semitones: &[u16]) -> u16 {
    let mut bits = 0;
    let mut k = 0;
    while k < semitones.len() {
        bits |= 1 << semitones[k];
        k += 1;
    }
    bits
}

/// The octaves a pitch may be moved through, from four down to four up, the grain's own being 0.
pub const LOWEST_OCTAVE: i32 = -4;
pub const OCTAVES: usize = 9;

/// The semitones of an octave by the interval each is above its root.
const INTERVALS: [&str; 12] = [
    "root",
    "minor second",
    "major second",
    "minor third",
    "major third",
    "fourth",
    "tritone",
    "fifth",
    "minor sixth",
    "major sixth",
    "minor seventh",
    "major seventh",
];

/// The categories of the octaves, "octave -4" to "octave 4".
const OCTAVE_NAMES: [&str; OCTAVES] =
    ["octave -4", "octave -3", "octave -2", "octave -1", "octave 0", "octave 1", "octave 2", "octave 3", "octave 4"];

/// The names of the custom semitones, "octave 1 fifth", by octave and then semitone: made once.
fn semitone_names() -> &'static [&'static str] {
    static NAMES: OnceLock<Vec<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| {
        OCTAVE_NAMES
            .iter()
            .flat_map(|octave| INTERVALS.iter().map(move |interval| &*format!("{octave} {interval}").leak()))
            .collect()
    })
}

/// What the pitch spread is quantized to: its choice, and the player's own semitones, by octave
/// from [`LOWEST_OCTAVE`], each as bits as [`SCALES`] has them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quantize {
    pub chosen: usize,
    pub octaves: [u16; OCTAVES],
}

impl Default for Quantize {
    fn default() -> Self {
        Self { chosen: 0, octaves: [0xfff; OCTAVES] }
    }
}

impl Quantize {
    /// The semitones of the octave at `index` from the lowest that the choice allows.
    fn allowed(&self, index: usize) -> u16 {
        if self.chosen == CUSTOM { self.octaves[index] } else { SCALES[self.chosen] }
    }

    /// The semitones a grain is moved, from a draw from -1 to 1 and the spread: off, the draw
    /// times the spread; quantized, one of the pitches allowed within the spread either way, by
    /// where the draw falls among them, evenly; none allowed, none.
    pub fn semitones(&self, draw: f64, spread: f64) -> f64 {
        if self.chosen == 0 {
            return draw * spread;
        }
        let reach = spread.abs();
        let within = |index: usize, k: u32| {
            let at = f64::from((LOWEST_OCTAVE + index as i32) * 12 + k as i32);
            (self.allowed(index) >> k & 1 == 1 && at.abs() <= reach).then_some(at)
        };
        let every = || (0..OCTAVES).flat_map(move |index| (0..12).filter_map(move |k| within(index, k)));
        let count = every().count();
        if count == 0 {
            return 0.0;
        }
        let place = (((draw + 1.0) / 2.0 * count as f64) as usize).min(count - 1);
        every().nth(place).unwrap_or(0.0)
    }

    /// Its settings: the choice, and, custom, every semitone under its octave.
    pub(crate) fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![Setting {
            category: "",
            name: "pitch quantize",
            value: SettingValue::Choice { chosen: self.chosen, options: QUANTIZE },
        }];
        if self.chosen == CUSTOM {
            for (n, &name) in semitone_names().iter().enumerate() {
                let (index, k) = (n / 12, n % 12);
                settings.push(Setting {
                    category: OCTAVE_NAMES[index],
                    name,
                    value: SettingValue::Switch(self.octaves[index] >> k & 1 == 1),
                });
            }
        }
        settings
    }

    /// The custom semitones of the octaves a spread resting at `spread` does not reach, which are
    /// kept but not shown; none where it is not custom, which lists none.
    pub(crate) fn unreached(&self, spread: f32) -> Vec<&'static str> {
        if self.chosen != CUSTOM {
            return Vec::new();
        }
        let reach = number(spread, 0.0).abs();
        let names = semitone_names();
        (0..OCTAVES)
            .filter(|&index| {
                let octave = LOWEST_OCTAVE + index as i32;
                // Its nearest semitone to the grain's own pitch.
                let nearest = if octave >= 0 { 12 * octave } else { 12 * octave + 11 };
                f64::from(nearest.abs()) > reach
            })
            .flat_map(|index| names[index * 12..index * 12 + 12].iter().copied())
            .collect()
    }

    /// The same with one of its settings changed; nothing for a setting that is not its own.
    /// Custom chosen from another choice begins as that choice allows.
    pub(crate) fn with_setting(&self, name: &str, change: &SettingChange) -> Option<Result<Self, EditError>> {
        let mut changed = *self;
        if name == "pitch quantize" {
            return Some(change.choice(QUANTIZE).map(|chosen| {
                if chosen == CUSTOM && self.chosen != CUSTOM {
                    changed.octaves = [SCALES[self.chosen]; OCTAVES];
                }
                changed.chosen = chosen;
                changed
            }));
        }
        let rest = name.strip_prefix("octave ")?;
        let (octave, what) = rest.split_once(' ')?;
        let index = octave.parse::<i32>().ok()?.checked_sub(LOWEST_OCTAVE).filter(|&i| (i as usize) < OCTAVES)?;
        let index = index as usize;
        let result = (|| {
            if self.chosen != CUSTOM {
                return Err(EditError::NoSuchSetting);
            }
            if what == "to all" {
                change.switch()?;
                changed.octaves = [self.octaves[index]; OCTAVES];
                return Ok(changed);
            }
            let k = INTERVALS.iter().position(|&interval| interval == what).ok_or(EditError::NoSuchSetting)?;
            if change.switch()? {
                changed.octaves[index] |= 1 << k;
            } else {
                changed.octaves[index] &= !(1 << k);
            }
            Ok(changed)
        })();
        Some(result)
    }
}
