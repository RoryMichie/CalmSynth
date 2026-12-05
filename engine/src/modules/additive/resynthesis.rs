//! Resynthesis: a recording, analysed into partials (calmsynth_dsp::resynthesis), played as a
//! source of partials: every track sounding at the moment reached, each a partial of its own
//! (docs/engine/partials.md, section 10.10).
//!
//! The analysis is made once for a recording, the first time a patch with it is planned, and
//! shared by every voice and every plan after; it is kept whole in memory, as long as the
//! recording is. Changing the floor, the bands, or the cycles makes it anew. The bands: four, or
//! octaves of so many cycles each, few for a quick, blurred sound and many for an exact, smeared
//! one (calmsynth_dsp::resynthesis has why).
//!
//! Where it is in the recording: in speed mode, it starts at the position when its note does and
//! moves at the speed, 1 as recorded, 0 holding still, below 0 backwards; in position mode, the
//! position says where, 0 the start and 1 the end, for an envelope or an LFO to scan. Off either
//! end it is silent, or with loop on, comes round again. With attacks on, as unless set, moving
//! forwards slower than recorded, an attack the analysis found is played at its own speed for the
//! attack's length, and the stretch takes up again after it, a little slower until it has caught
//! up the time the attack ran ahead, a quarter of a second to the time ahead: so a slowed
//! recording keeps the snap of its attacks, only what sustains is stretched, and the whole keeps
//! the speed's time, as attacks at their own speed alone would drift ahead, 20 ms an attack at
//! half speed. A note begun within an attack plays
//! the rest of it so.
//!
//! Each band's tracks are read between the peaks about the moment reached at their own times, as
//! reassigned, each moving in a line, its frequency in pitch: so a partial begins where its attack
//! was. A track's first peak fades in over a millisecond before it, and its last fades out over the
//! shorter of its band's hop and 5 ms after. Every track keeps one slot while it
//! sounds, so the render's sine for it carries on unbroken, and a slot let go rests a frame before
//! another takes it, while the render fades it out. Where more tracks sound than the list holds,
//! the loudest are kept.
//!
//! Its pitch: with a key tracking of 1, the recording as it was at the root key and moved with
//! the note; at 0, as recorded, the pitch input moving it in semitones. A partial's number is
//! its frequency over the pitch, to the nearest whole number, so choosing by number chooses
//! about the harmonics of the note.
//!
//! What plays the analysis is a [`Player`], told each frame where in it to play: the unit here
//! keeps where a recording is, by its speed or position, and the live resynthesis (live.rs) plays
//! the same way an analysis made as its sound comes.
//!
//! Tested in testing/tests/additive.rs.

use std::collections::BinaryHeap;
use std::sync::{Arc, Mutex};

use calmsynth_dsp::pitch;
use calmsynth_dsp::resynthesis::{
    Analysis, Band, CROSSOVER, Layout, Moment, NOISE_BANDS, Settings as Analysing, noise_edges,
};

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Signal, Voicing};
use crate::partials::{Context, FRAME, List, Unit, alone};
use crate::samples::{CarriedSample, SampleAudio, SampleReference};
use crate::settings::{Setting, SettingChange, SettingValue};

/// How it moves through the recording.
pub const TIME_MODES: &[&str] = &["speed", "position"];

/// How the spectrum is cut for the analysis.
pub const BAND_LAYOUTS: &[&str] = &["four", "octaves"];

/// What the analysis keeps: the peaks that are sines, and noise; or every bin. Named by Rory,
/// 8 November 2026.
pub const MODELS: &[&str] = &["high-quality", "unnecessarily high-quality"];

/// How long, in seconds, the playing takes to catch up the time attacks at their own speed ran
/// ahead of the speed.
const CATCH_UP: f64 = 0.25;

/// The longest a track's last peak fades out; and how long its first fades in, short, as a track
/// begins at its attack.
const FADE: f64 = 0.005;
const BEGIN: f64 = 0.001;

/// The most partials for each critical band of noise.
pub const MOST_DENSITY: usize = 16;
/// How long a noise partial takes to wander from one place in its share of the band to the next,
/// at least and at most, in seconds.
const WANDER: (f32, f32) = (0.05, 0.15);

/// How bins keep their phases where the playing does not follow the recording's, moved in pitch
/// or time: for measuring one way against another (render/examples/resynthesis_shift.rs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locking {
    /// Not at all: each bin runs on at its frequency from the phase it began with, as a phase
    /// vocoder without locking does.
    Free,
    /// Each bin to its peak's (Laroche and Dolson's identity phase locking), the peaks free.
    Peaks,
    /// By the phase's gradient (after Prusa and Holighaus's phase gradient heap integration):
    /// each bin's phase carried on from its last by its own frequency, or across from a louder
    /// neighbour by the difference the recording had between them, less what moving the
    /// frequencies does to it, whichever is the louder, so that a bin's energy keeps its time.
    Gradient,
}

/// A recording played as partials.
#[derive(Clone, Debug)]
pub struct Resynthesis {
    pub reference: SampleReference,
    pub audio: Option<Arc<SampleAudio>>,
    pub embedded: bool,
    pub changed: bool,
    /// How far below the loudest at each moment a partial is kept, in dB.
    pub floor: f64,
    pub root: u8,
    pub tracking: f64,
    /// Position mode, rather than speed.
    pub by_position: bool,
    pub looped: bool,
    /// Octave bands, of so many cycles, rather than four.
    pub octaves: bool,
    pub cycles: f64,
    /// Attacks played at their own speed, for so many seconds, when slowed.
    pub attacks: bool,
    pub attack: f64,
    /// Partials for each critical band of noise; none for no noise.
    pub noise_density: usize,
    /// How far, in bins, a peak's neighbours may be reassigned from it for it to begin a track.
    pub sine_test: f64,
    /// Every bin a partial, rather than the sines and noise.
    pub bins: bool,
    /// How bins keep their phases moved in pitch or time; not a setting, for measuring.
    pub locking: Locking,
    /// The analysis, shared by its clones and made afresh for a new recording or floor.
    analysed: Arc<Mutex<Option<Arc<Analysis>>>>,
}

impl Default for Resynthesis {
    fn default() -> Self {
        Self {
            reference: SampleReference { name: "no recording".into(), ..SampleReference::default() },
            audio: None,
            embedded: false,
            changed: false,
            floor: 80.0,
            root: 60,
            tracking: 1.0,
            by_position: false,
            looped: false,
            octaves: false,
            cycles: 10.0,
            attacks: true,
            attack: 0.04,
            noise_density: 6,
            sine_test: calmsynth_dsp::resynthesis::SINE_TEST,
            bins: false,
            locking: Locking::Gradient,
            analysed: Arc::default(),
        }
    }
}

impl Resynthesis {
    pub const PITCH: usize = 0;
    pub const LEVEL: usize = 3;
    pub const SPEED: usize = 4;
    pub const POSITION: usize = 5;
    pub const NOISE: usize = 6;

    /// Resynthesis of `audio`, found at `reference`.
    pub fn with(audio: Arc<SampleAudio>, reference: SampleReference) -> Self {
        let mut resynthesis = Self::default();
        resynthesis.take(Some(audio), reference, true);
        resynthesis
    }

    /// Takes a recording: newly chosen, which brings its root key where its file has one; found
    /// again, which says whether it is the one the patch was made with; or not found, and silence.
    fn take(&mut self, audio: Option<Arc<SampleAudio>>, reference: SampleReference, fresh: bool) {
        self.analysed = Arc::default();
        self.changed = false;
        let Some(audio) = audio else {
            self.reference = reference;
            self.audio = None;
            return;
        };
        if fresh {
            self.root = audio.root.unwrap_or(self.root);
        } else if let Some(expected) = reference.hash.or(self.reference.hash) {
            self.changed = expected != audio.hash;
        }
        self.reference = SampleReference { hash: Some(audio.hash), ..reference };
        self.audio = Some(audio);
    }

    /// The analysis, made the first time it is asked for.
    pub fn analysis(&self) -> Option<Arc<Analysis>> {
        let audio = self.audio.as_ref()?;
        let mut analysed = self.analysed.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(analysis) = &*analysed {
            return Some(Arc::clone(analysis));
        }
        let channels: Vec<&[f32]> = audio.channels.iter().map(Vec::as_slice).collect();
        let layout = if self.octaves { Layout::Octaves { cycles: self.cycles } } else { Layout::Four };
        let settings = Analysing { floor: self.floor as f32, layout, sine_test: self.sine_test, bins: self.bins };
        let analysis = Arc::new(Analysis::of(&channels, audio.rate, &settings));
        *analysed = Some(Arc::clone(&analysis));
        Some(analysis)
    }
}

impl ModuleSpec for Resynthesis {
    fn name(&self) -> &'static str {
        "resynthesis"
    }

    fn short_name(&self) -> &'static str {
        "resynthesis"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn samples(&self) -> Vec<CarriedSample> {
        vec![CarriedSample {
            setting: "sample",
            reference: self.reference.clone(),
            audio: self.audio.clone(),
            embedded: self.embedded,
        }]
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "sample",
                value: SettingValue::Sample {
                    name: self.reference.name.clone(),
                    missing: self.audio.is_none() && self.reference.hash.is_some(),
                    changed: self.changed,
                    absolute: self.reference.absolute.clone(),
                    relative: self.reference.relative.clone(),
                },
            },
            Setting {
                category: "",
                name: "time",
                value: SettingValue::Choice { chosen: usize::from(self.by_position), options: TIME_MODES },
            },
            Setting { category: "", name: "loop", value: SettingValue::Switch(self.looped) },
            Setting { category: "", name: "root key", value: SettingValue::Key { value: self.root } },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Number { value: self.tracking, unit: "" },
            },
            Setting {
                category: "",
                name: "noise density",
                value: SettingValue::Whole { value: self.noise_density as i64, least: 0, most: MOST_DENSITY as i64 },
            },
            Setting { category: "", name: "attacks", value: SettingValue::Switch(self.attacks) },
            Setting {
                category: "",
                name: "attack",
                value: SettingValue::Number { value: self.attack, unit: "seconds" },
            },
            Setting { category: "", name: "floor", value: SettingValue::Number { value: self.floor, unit: "dB" } },
            Setting {
                category: "",
                name: "bands",
                value: SettingValue::Choice { chosen: usize::from(self.octaves), options: BAND_LAYOUTS },
            },
            Setting { category: "", name: "cycles", value: SettingValue::Number { value: self.cycles, unit: "" } },
            Setting {
                category: "",
                name: "model",
                value: SettingValue::Choice { chosen: usize::from(self.bins), options: MODELS },
            },
            Setting {
                category: "",
                name: "sine test",
                value: SettingValue::Number { value: self.sine_test, unit: "bins" },
            },
            Setting { category: "", name: "embedded", value: SettingValue::Switch(self.embedded) },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "sample" => match change {
                SettingChange::Sample(sample) => {
                    changed.take(sample.audio.clone(), sample.reference.clone(), sample.fresh)
                }
                _ => return Err(EditError::WrongKindOfValue),
            },
            "time" => changed.by_position = change.choice(TIME_MODES)? == 1,
            "loop" => changed.looped = change.switch()?,
            "root key" => changed.root = change.whole(0, 127)? as u8,
            "key tracking" => changed.tracking = change.number()?.clamp(-2.0, 2.0),
            "floor" => {
                changed.floor = change.number()?.abs().clamp(10.0, 100.0);
                changed.analysed = Arc::default();
            }
            "bands" => {
                changed.octaves = change.choice(BAND_LAYOUTS)? == 1;
                changed.analysed = Arc::default();
            }
            "cycles" => {
                changed.cycles = change.number()?.clamp(2.0, 64.0);
                changed.analysed = Arc::default();
            }
            "noise density" => changed.noise_density = change.whole(0, MOST_DENSITY as i64)? as usize,
            "model" => {
                changed.bins = change.choice(MODELS)? == 1;
                changed.analysed = Arc::default();
            }
            "sine test" => {
                changed.sine_test = change.number()?.clamp(0.01, calmsynth_dsp::resynthesis::NO_SINE_TEST);
                changed.analysed = Arc::default();
            }
            "attacks" => changed.attacks = change.switch()?,
            "attack" => changed.attack = change.number()?.clamp(0.005, 0.5),
            "embedded" => changed.embedded = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input { signal: Signal::Mono, ..Input::pitch("pitch", 0.0, self.tracking) },
            crate::tuned::ratio(crate::Signal::Mono),
            crate::tuned::linear(crate::Signal::Mono, true),
            Input::parameter("level", 1.0, Combines::Multiplies).range(0.0, 2.0),
            Input::parameter("speed", 1.0, Combines::Adds).range(-4.0, 4.0).depth(-0.1, 0.1),
            Input::parameter("position", 0.0, Combines::Adds).range(0.0, 1.0),
            Input::parameter("noise", 1.0, Combines::Multiplies).range(0.0, 4.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::partials("partials")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        crate::partials::alone_memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        alone(numbering)
    }

    fn partial_unit(&self, config: &EngineConfig, capacity: usize) -> Option<Box<dyn Unit>> {
        let analysis = self.analysis().unwrap_or_default();
        let player = Player::new(&analysis, &self.made(config, capacity));
        Some(Box::new(ResynthesisUnit {
            analysis,
            player,
            looped: self.looped,
            attacking: 0.0,
            seconds: 0.0,
            ahead: 0.0,
            fresh: true,
        }))
    }

    fn partial_unit_memory(&self, config: &EngineConfig, capacity: usize) -> usize {
        let analysis = self.analysis().unwrap_or_default();
        std::mem::size_of::<ResynthesisUnit>() + Player::memory(&analysis, &self.made(config, capacity))
    }
}

impl Resynthesis {
    /// What its player is made with.
    fn made(&self, config: &EngineConfig, capacity: usize) -> Made {
        Made {
            capacity,
            noise_density: self.noise_density,
            reference: pitch::tracked(pitch::frequency_of_key(self.root), self.tracking) as f32,
            by_position: self.by_position,
            locking: self.locking,
            attack: if self.attacks { self.attack } else { 0.0 },
            rate: config.sample_rate,
        }
    }
}

/// A track as heard at a moment, between two hops.
#[derive(Clone, Copy, Debug, Default)]
struct Heard {
    track: u32,
    frequency: f32,
    amplitude: f32,
    pan: f32,
    /// A peak of it near: its time, in seconds of the recording, and its phase then.
    when: f64,
    phase: f32,
    /// Its next peak, which a bin's phase is steered to meet, where it has one.
    target: Option<(f64, f32)>,
}

/// A partial of noise: where it is in its share of its band, from 0 to 1, wandering from one
/// place to the next over so many frames, and its phase.
#[derive(Clone, Copy, Debug, Default)]
struct Wanderer {
    from: f32,
    to: f32,
    along: f32,
    frames: f32,
    phase: f32,
}

/// A band's bins' phases by their gradient, as of a moment: each bin's phase there, in cycles, as
/// the render will sound it, where the moment it was found for is that one.
struct Gradient {
    /// The moment they are for, none before the first.
    moment: Option<isize>,
    /// When the playing was to reach it, in samples of the render's clock: its phases are the
    /// bins' then, and are carried along their frequencies to when it is reached, as the playing
    /// slowed may reach it a little later or sooner than it was to.
    time: f64,
    phase: Vec<f64>,
    /// Each bin's level there, and the moment it was found for.
    level: Vec<f32>,
    found: Vec<isize>,
}

impl Gradient {
    fn new(tracks: usize) -> Self {
        Self {
            moment: None,
            time: 0.0,
            phase: vec![0.0; tracks],
            level: vec![0.0; tracks],
            found: vec![isize::MIN; tracks],
        }
    }
}

/// What a step of the gradient works in, made once.
struct Scratch {
    phase: Vec<f64>,
    done: Vec<bool>,
    /// Each bin risen by more than [`RISE`] since the last moment, or new.
    risen: Vec<bool>,
    order: Vec<u32>,
    /// Bins to carry on from, the loudest first: each its level's bits, and its place, the last
    /// moment's marked by [`LAST`].
    heap: BinaryHeap<(u32, u32)>,
}

impl Scratch {
    fn new(most: usize) -> Self {
        Self {
            phase: Vec::with_capacity(most),
            done: Vec::with_capacity(most),
            risen: Vec::with_capacity(most),
            order: Vec::with_capacity(most),
            heap: BinaryHeap::with_capacity(2 * most + 1),
        }
    }
}

/// How far a bin's level may rise from one moment to the next, as a ratio, and still be carried
/// on from its last phase: beyond, 6 dB, it is a new sound there, an attack.
const RISE: f32 = 2.0;

/// A place in the heap that is the last moment's.
const LAST: u32 = 1 << 31;

/// How far steps of the gradient are taken to catch up the playing, in moments; beyond, as after
/// a jump, it begins again from the recording.
const MOST_STEPS: isize = 64;

/// Bin `at`'s phase at its moment, `when` seconds into the recording, moved to `ratio` times its
/// frequency as though turning from the recording's start: its phase there, carried back to the
/// start along its frequency and on again at ratio times it. phase + (ratio - 1) f when.
///
/// Moving a sine's frequency moves its phase at every time but one, and which one is a choice:
/// sines begun each from its own time are as a wave moved in time by a different amount each,
/// (1 - ratio) times its time over the ratio, so a harmonic sound's harmonics, begun in different
/// bands at different moments, would lose their shape. From one time for all, the recording's
/// start, every harmonic sound keeps its shape, moved at most a period.
fn from_start(moment: &Moment<'_>, at: usize, ratio: f64, when: f64) -> f64 {
    f64::from(moment.phase[at]) + (ratio - 1.0) * f64::from(moment.frequency[at]) * when
}

/// Bin `at`'s phase at its moment where its energy lies at a time of its own, as an attack's
/// does: its phase then, carried back to its moment at `ratio` times its frequency, so that it
/// sounds when it did and an attack's sines meet as they did. phase + f delay - ratio f delay.
/// Only at an attack: a steady sine's delay means nothing.
fn at_attack(moment: &Moment<'_>, at: usize, ratio: f64) -> f64 {
    let delay = moment.delay.get(at).copied().map_or(0.0, f64::from);
    f64::from(moment.phase[at]) - (ratio - 1.0) * f64::from(moment.frequency[at]) * delay
}

/// How far bin `to`'s phase is from bin `from`'s, its neighbour, at their moment as moved to
/// `ratio` times their frequencies: as far as in the recording, less what moving them does. Two
/// sines in phase when their energy lies, a time t from their moment, are (f_to - f_from) t apart
/// there, and moved, ratio times that: so the recording's difference less (ratio - 1) times the
/// difference of their frequencies times their delay. Only the difference of the frequencies:
/// the bins of one steady sine share its frequency, and their delays, which mean nothing where
/// energy lies throughout, then count for nothing.
fn across(moment: &Moment<'_>, from: usize, to: usize, ratio: f64) -> f64 {
    let delay = |at: usize| moment.delay.get(at).copied().map_or(0.0, f64::from);
    let apart = f64::from(moment.frequency[to]) - f64::from(moment.frequency[from]);
    f64::from(moment.phase[to])
        - f64::from(moment.phase[from])
        - (ratio - 1.0) * apart * 0.5 * (delay(from) + delay(to))
}

/// The band below a band of bins, as its gradient stands, which the bins it shares with it across
/// their crossover follow.
struct Below<'a> {
    moment: Moment<'a>,
    gradient: &'a Gradient,
    first: u32,
    bins: u32,
    /// Its bin's width, in hertz.
    width: f32,
}

/// The phases of a band's bins at moment `m + 1`, from theirs at `m`, `seconds` of the playing
/// apart, at `ratio`: the loudest first, each bin heard at m carried on along its own frequency,
/// its phase's advance in the recording, unwrapped by its frequency, times the ratio, scaled to
/// the playing's time; and each bin found at m + 1 carrying its neighbours across by the
/// difference [`across`] has between them. A bin risen by more than [`RISE`] is not carried on,
/// as it is a new sound; one louder than its neighbours begins its region, [`at_attack`] where
/// the moment is `at_onset`, so an attack keeps its time, and [`from_start`] otherwise, as does a
/// region nothing reaches.
///
/// With `below`, the band below as it stands, and when this moment is to sound and the render's
/// rate: the bins in the crossover with it, each a sine that band hears too, take the phase of its
/// bin there nearest in frequency, within half its bin, carried along its frequency to then, so
/// the two bands' halves of a sine add as one. The band below is the steadier, its window longer.
#[allow(clippy::too_many_arguments)]
fn step(
    band: &Band,
    first: u32,
    bins: u32,
    m: isize,
    gradient: &mut Gradient,
    scratch: &mut Scratch,
    ratio: f64,
    seconds: f64,
    below: Option<(Below<'_>, f64, f64)>,
    at_onset: bool,
) {
    let (last, next) = (band.at(m), band.at(m + 1));
    let when = (m + 1) as f64 * band.hop;
    let n = next.len();
    let Scratch { phase, done, risen, order, heap } = scratch;
    phase.clear();
    phase.resize(n, 0.0);
    done.clear();
    done.resize(n, false);
    risen.clear();
    risen.extend((0..n).map(|j| {
        let local = (next.track[j] - first) as usize;
        gradient.found[local] != m || next.amplitude[j] > RISE * gradient.level[local]
    }));
    heap.clear();
    let mut left = n;
    // The crossover with the band below: as it has them.
    if let Some((below, time, rate)) = below {
        let edge = band.lowest * 2f32.powf(CROSSOVER);
        for j in 0..n {
            let f = next.frequency[j];
            if f >= edge {
                continue;
            }
            let side = (next.track[j] - first) / bins;
            let near = below.first + side * below.bins + (f / below.width).round() as u32;
            let from = below.moment.track.partition_point(|&t| t + 2 < near);
            let mut best: Option<(f32, usize)> = None;
            for i in from..below.moment.len() {
                let t = below.moment.track[i];
                if t > near + 2 {
                    break;
                }
                let d = (below.moment.frequency[i] - f).abs();
                if (t - below.first) / below.bins == side && d < 0.5 * below.width && best.is_none_or(|(e, _)| d < e) {
                    best = Some((d, i));
                }
            }
            let Some((_, i)) = best else { continue };
            let local = (below.moment.track[i] - below.first) as usize;
            if below.gradient.moment != Some(below.gradient.found[local]) {
                continue;
            }
            let carried = ratio * f64::from(below.moment.frequency[i]) * (time - below.gradient.time) / rate;
            phase[j] = below.gradient.phase[local] + carried;
            done[j] = true;
            left -= 1;
            heap.push((next.amplitude[j].to_bits(), j as u32));
        }
    }
    // Attacks begin their regions.
    for j in 0..n {
        let neighbour = |k: usize| {
            k < n
                && next.track[k].abs_diff(next.track[j]) == 1
                && (next.track[k] - first) / bins == (next.track[j] - first) / bins
        };
        let louder = |k: usize| neighbour(k) && next.amplitude[k] > next.amplitude[j];
        if !done[j] && risen[j] && !louder(j.wrapping_sub(1)) && !louder(j + 1) {
            phase[j] = if at_onset { at_attack(&next, j, ratio) } else { from_start(&next, j, ratio, when) };
            done[j] = true;
            left -= 1;
            heap.push((next.amplitude[j].to_bits(), j as u32));
        }
    }
    for i in 0..last.len() {
        if gradient.found[(last.track[i] - first) as usize] == m {
            heap.push((last.amplitude[i].to_bits(), i as u32 | LAST));
        }
    }
    order.clear();
    order.extend(0..n as u32);
    order.sort_unstable_by(|a, b| next.amplitude[*b as usize].total_cmp(&next.amplitude[*a as usize]));
    let mut loudest = 0;
    let hop = band.hop;
    while left > 0 {
        let Some((_, place)) = heap.pop() else {
            while done[order[loudest] as usize] {
                loudest += 1;
            }
            let j = order[loudest] as usize;
            phase[j] = from_start(&next, j, ratio, when);
            done[j] = true;
            left -= 1;
            heap.push((next.amplitude[j].to_bits(), j as u32));
            continue;
        };
        if place & LAST != 0 {
            let i = (place & !LAST) as usize;
            if let Ok(j) = next.track.binary_search(&last.track[i]) {
                if !done[j] && !risen[j] {
                    let turned = f64::from(next.phase[j]) - f64::from(last.phase[i]);
                    let frequency = 0.5 * (f64::from(last.frequency[i]) + f64::from(next.frequency[j]));
                    let advance = turned + (frequency * hop - turned).round();
                    let from = gradient.phase[(last.track[i] - first) as usize];
                    phase[j] = from + ratio * advance * seconds / hop;
                    done[j] = true;
                    left -= 1;
                    heap.push((next.amplitude[j].to_bits(), j as u32));
                }
            }
        } else {
            let j = place as usize;
            let side = (next.track[j] - first) / bins;
            for k in [j.wrapping_sub(1), j + 1] {
                if k < n
                    && !done[k]
                    && next.track[k].abs_diff(next.track[j]) == 1
                    && (next.track[k] - first) / bins == side
                {
                    phase[k] = phase[j] + across(&next, j, k, ratio);
                    done[k] = true;
                    left -= 1;
                    heap.push((next.amplitude[k].to_bits(), k as u32));
                }
            }
        }
    }
    for j in 0..n {
        let local = (next.track[j] - first) as usize;
        gradient.phase[local] = phase[j].rem_euclid(1.0);
        gradient.level[local] = next.amplitude[j];
        gradient.found[local] = m + 1;
    }
    gradient.moment = Some(m + 1);
}

/// A recording played: where it is in it, and what plays its analysis there.
struct ResynthesisUnit {
    analysis: Arc<Analysis>,
    player: Player,
    looped: bool,
    /// How much is left of an attack playing at its own speed.
    attacking: f64,
    /// Where it is in the recording, in seconds, in speed mode.
    seconds: f64,
    /// How far, in seconds of the recording, attacks played at their own speed have run ahead of
    /// where the speed alone would be, which the playing after them catches up.
    ahead: f64,
    /// A note has begun, and its start is taken at the next frame.
    fresh: bool,
}

/// What plays an analysis as partials, at the place in it it is told each frame: a recording's
/// ([`Resynthesis`]) or that of sound as it comes (live.rs), which differ only in where the
/// analysis is from and how the place moves.
pub(super) struct Player {
    /// Each band's bins' phases by their gradient, and what finding them works in.
    gradient: Vec<Gradient>,
    scratch: Scratch,
    /// The pitch at which the recording plays as it was.
    reference: f32,
    by_position: bool,
    locking: Locking,
    /// How long an attack plays at its own speed, 0 for not at all.
    attack: f64,
    /// The sample rate, the partials of noise and how many to a band, and draws taken this note.
    rate: f64,
    noise: Box<[Wanderer]>,
    density: usize,
    draws: u64,
    /// Each slot's phase as given when its track took it; and where its sine is in the render
    /// at this frame, in cycles, as the render turns it, by which a bin is steered.
    phases: Box<[f32]>,
    cycles: Box<[f64]>,
    /// For each track heard, its slot, and the peak among its neighbouring bins it keeps its
    /// phase to when the playing does not follow the recording.
    slot_of: Vec<u32>,
    peak_of: Vec<u32>,
    /// Each band's first track, its bins to a side, and its bin's width in hertz; and the peaks
    /// that lead, each its side, frequency, place among those heard, and its band's bin.
    layout: Vec<(u32, u32, f32)>,
    leaders: Vec<(u32, f32, u32, f32)>,
    /// Every track at the moment; those kept, in the order of their tracks.
    heard: Vec<Heard>,
    kept: Vec<Heard>,
    /// Each track sounding and its slot, in the order of their tracks, as of the last frame and
    /// as this one makes them.
    slots: Vec<(u32, u32)>,
    next: Vec<(u32, u32)>,
    /// Which slots this frame and the last give a track.
    used: Vec<bool>,
    was_used: Vec<bool>,
}

/// What a player is told each frame: where it is in the analysis, in seconds, and how much of an
/// attack at its own speed is left there; the speed it moves at; the pitch, in hertz; and the
/// levels of the partials and of the noise.
pub(super) struct Playing {
    pub at: f64,
    pub attacking: f64,
    pub speed: f32,
    pub hertz: f32,
    pub level: f32,
    pub noise: f32,
}

/// What a player is made with.
pub(super) struct Made {
    /// How many slots its chain's lists hold, and how many partials play each critical band of
    /// noise.
    pub capacity: usize,
    pub noise_density: usize,
    /// The pitch at which the analysis plays as it was.
    pub reference: f32,
    pub by_position: bool,
    pub locking: Locking,
    pub attack: f64,
    pub rate: f64,
}

/// The noise partials a player has for each band, as set where half the list has room for so many
/// in every band, and otherwise as many as it has room for, at least one.
fn noise_density(set: usize, capacity: usize) -> usize {
    if set == 0 { 0 } else { set.min(capacity / 2 / NOISE_BANDS).max(1) }
}

/// The partials of noise a player has: none for bins, which hold their noise. Never more than half
/// the list, and no band past the last.
fn noise_partials(bins: bool, density: usize, capacity: usize) -> usize {
    if bins { 0 } else { (NOISE_BANDS * noise_density(density, capacity)).min(capacity / 2) }
}

impl Player {
    /// A player of `analysis`, or of one of its bands and their sizes.
    pub(super) fn new(analysis: &Analysis, made: &Made) -> Self {
        let capacity = made.capacity;
        let noise = noise_partials(analysis.bins, made.noise_density, capacity);
        let most = analysis.most_heard();
        let gradient = if analysis.bins {
            analysis.bands.iter().map(|band| Gradient::new(band.window + 2)).collect()
        } else {
            Vec::new()
        };
        let most_peaks = analysis.bands.iter().map(|band| band.most_peaks).max().unwrap_or(0);
        // Each band's first track, bins to a side, and bin's width: the rate over the window,
        // the hop being an eighth of the window.
        let mut first = 0u32;
        let layout = analysis
            .bands
            .iter()
            .map(|band| {
                let bins = (band.window / 2 + 1) as u32;
                let made = (first, bins, (1.0 / (8.0 * band.hop)) as f32);
                first += 2 * bins;
                made
            })
            .collect();
        Self {
            gradient,
            scratch: Scratch::new(if analysis.bins { most_peaks } else { 0 }),
            reference: made.reference,
            by_position: made.by_position,
            locking: made.locking,
            attack: made.attack,
            rate: made.rate,
            noise: vec![Wanderer::default(); noise].into_boxed_slice(),
            density: if noise > 0 { noise_density(made.noise_density, capacity) } else { 0 },
            draws: 0,
            phases: vec![0.0; capacity].into_boxed_slice(),
            cycles: vec![0.0; capacity].into_boxed_slice(),
            slot_of: Vec::with_capacity(most),
            peak_of: Vec::with_capacity(most),
            layout,
            leaders: Vec::with_capacity(most),
            heard: Vec::with_capacity(most),
            kept: Vec::with_capacity(capacity),
            slots: Vec::with_capacity(capacity),
            next: Vec::with_capacity(capacity),
            used: vec![false; capacity],
            was_used: vec![false; capacity],
        }
    }

    /// Bytes [`Player::new`] allocates.
    pub(super) fn memory(analysis: &Analysis, made: &Made) -> usize {
        use std::mem::size_of;
        let capacity = made.capacity;
        let noise = noise_partials(analysis.bins, made.noise_density, capacity);
        let most = analysis.most_heard();
        // What a step of the gradient works in: its phases, which are done and risen, their order,
        // and the heap, which holds one where there are no bins.
        let most_peaks =
            if analysis.bins { analysis.bands.iter().map(|band| band.most_peaks).max().unwrap_or(0) } else { 0 };
        let scratch = most_peaks * (size_of::<f64>() + 2 * size_of::<bool>() + size_of::<u32>())
            + (2 * most_peaks + 1) * size_of::<(u32, u32)>();
        // Each band's phases, levels, and moments.
        let gradient = if analysis.bins {
            analysis.bands.len() * size_of::<Gradient>()
                + analysis
                    .bands
                    .iter()
                    .map(|band| (band.window + 2) * (size_of::<f64>() + size_of::<f32>() + size_of::<isize>()))
                    .sum::<usize>()
        } else {
            0
        };
        gradient
            + scratch
            + analysis.bands.len() * size_of::<(u32, u32, f32)>()
            + most * (size_of::<Heard>() + 2 * size_of::<u32>() + size_of::<(u32, f32, u32, f32)>())
            + noise * size_of::<Wanderer>()
            + capacity * (size_of::<f32>() + size_of::<f64>())
            + capacity * (size_of::<Heard>() + 2 * size_of::<(u32, u32)>() + 2)
    }

    /// Every track heard `seconds` in: in each band, between the peaks about it at their times.
    fn hear(&mut self, analysis: &Analysis, seconds: f64) {
        self.heard.clear();
        if seconds < 0.0 {
            return;
        }
        let s = seconds;
        for band in &analysis.bands {
            if band.hop <= 0.0 {
                continue;
            }
            let fade = band.hop.min(FADE);
            // The moments about it: a peak is within half a hop of its own, so these hold the
            // last peak of every track at or before it and the first after.
            let k = (s / band.hop).floor() as isize;
            let moments = [band.at(k - 1), band.at(k), band.at(k + 1), band.at(k + 2)];
            let mut heads = [0usize; 4];
            loop {
                let track = (0..4).filter_map(|m| moments[m].track.get(heads[m]).copied()).min();
                let Some(track) = track else { break };
                // Its peaks among them, in time: before it and after.
                let (mut before, mut after): (Option<(f64, usize, usize)>, Option<(f64, usize, usize)>) = (None, None);
                for m in 0..4 {
                    let moment = &moments[m];
                    if moment.track.get(heads[m]) == Some(&track) {
                        let at = heads[m];
                        let time = (k - 1 + m as isize) as f64 * band.hop + f64::from(moment.offset[at]);
                        if time <= s {
                            before = Some((time, m, at));
                        } else if after.is_none() {
                            after = Some((time, m, at));
                        }
                        heads[m] += 1;
                    }
                }
                let peak = |(_, m, at): (f64, usize, usize)| {
                    let moment = &moments[m];
                    (moment.frequency[at], moment.amplitude[at], moment.pan[at])
                };
                // The phase at a peak's own time: its moment's, moved by its frequency.
                let phase_at = |(time, m, at): (f64, usize, usize)| {
                    let moment = &moments[m];
                    let phase =
                        f64::from(moment.phase[at]) + f64::from(moment.frequency[at]) * f64::from(moment.offset[at]);
                    (time, phase.rem_euclid(1.0) as f32)
                };
                let (when, phase) = match (before, after) {
                    (_, Some(a)) if before.is_none() => phase_at(a),
                    (Some(b), _) => phase_at(b),
                    _ => (s, 0.0),
                };
                let target = after.map(phase_at);
                let heard = match (before, after) {
                    (Some(b), Some(a)) => {
                        let share = ((s - b.0) / (a.0 - b.0).max(1e-9)) as f32;
                        let ((fb, ab, pb), (fa, aa, pa)) = (peak(b), peak(a));
                        Heard {
                            track,
                            frequency: fb * (fa / fb).powf(share),
                            amplitude: ab + (aa - ab) * share,
                            pan: pb + (pa - pb) * share,
                            when,
                            phase,
                            target,
                        }
                    }
                    (Some(b), None) => {
                        let (f, a, p) = peak(b);
                        Heard {
                            track,
                            frequency: f,
                            amplitude: a * (1.0 - ((s - b.0) / fade) as f32).max(0.0),
                            pan: p,
                            when,
                            phase,
                            target,
                        }
                    }
                    (None, Some(a)) => {
                        let (f, amplitude, p) = peak(a);
                        let rise = (1.0 - ((a.0 - s) / BEGIN) as f32).max(0.0);
                        Heard { track, frequency: f, amplitude: amplitude * rise, pan: p, when, phase, target }
                    }
                    (None, None) => continue,
                };
                if heard.amplitude > 0.0 && self.heard.len() < self.heard.capacity() {
                    self.heard.push(heard);
                }
            }
        }
    }

    /// For each bin heard, the peak it keeps its phase to (Laroche and Dolson's identity phase
    /// locking): of each side, the bins louder than their neighbours in their band, gathered
    /// across the bands by frequency; two nearer than the coarser band's bin are one partial,
    /// heard in two bands where they cross over, and the quieter follows the louder; every bin
    /// keeps to the nearest that leads, in pitch.
    fn peaks(&mut self) {
        let heard = &self.heard;
        self.peak_of.clear();
        self.peak_of.resize(heard.len(), u32::MAX);
        self.leaders.clear();
        // Each heard bin's band and side, the bands' tracks being in order.
        let mut band = 0;
        for i in 0..heard.len() {
            let track = heard[i].track;
            while band + 1 < self.layout.len() && track >= self.layout[band + 1].0 {
                band += 1;
            }
            let (first, bins, width) = self.layout[band];
            let side = (track - first) / bins;
            let louder = |j: usize| heard[j].amplitude;
            let neighbour = |j: usize| j < heard.len() && heard[j].track.abs_diff(track) == 1;
            let peak = (i == 0 || !neighbour(i - 1) || louder(i - 1) < louder(i))
                && (!neighbour(i + 1) || louder(i + 1) <= louder(i));
            if peak {
                self.leaders.push((side, heard[i].frequency, i as u32, width));
            }
        }
        self.leaders.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        // Two within the coarser bin of each other: the quieter follows the louder.
        let mut kept = 0;
        for at in 0..self.leaders.len() {
            let next = self.leaders[at];
            if kept > 0 {
                let last = self.leaders[kept - 1];
                if last.0 == next.0 && (next.1 - last.1).abs() < last.3.max(next.3) {
                    if heard[next.2 as usize].amplitude > heard[last.2 as usize].amplitude {
                        self.peak_of[last.2 as usize] = next.2;
                        self.leaders[kept - 1] = next;
                    } else {
                        self.peak_of[next.2 as usize] = last.2;
                    }
                    continue;
                }
            }
            self.leaders[kept] = next;
            kept += 1;
        }
        self.leaders.truncate(kept);
        // Every bin to the nearest leader of its side, in pitch.
        let mut band = 0;
        for i in 0..heard.len() {
            if self.peak_of[i] != u32::MAX {
                // A follower: to its leader's leader, as that may have been replaced since.
                let mut j = self.peak_of[i] as usize;
                while self.peak_of[j] != u32::MAX && self.peak_of[j] as usize != j {
                    j = self.peak_of[j] as usize;
                }
                self.peak_of[i] = j as u32;
                continue;
            }
            let track = heard[i].track;
            while band + 1 < self.layout.len() && track >= self.layout[band + 1].0 {
                band += 1;
            }
            let (first, bins, _) = self.layout[band];
            let side = (track - first) / bins;
            let f = heard[i].frequency.max(1.0);
            let from = self.leaders.partition_point(|l| (l.0, l.1) < (side, f));
            let mut best: Option<(f32, u32)> = None;
            for at in [from.wrapping_sub(1), from] {
                if let Some(&(s, lf, index, _)) = self.leaders.get(at) {
                    if s == side {
                        let distance = (lf.max(1.0) / f).ln().abs();
                        if best.is_none_or(|(d, _)| distance < d) {
                            best = Some((distance, index));
                        }
                    }
                }
            }
            self.peak_of[i] = best.map_or(i as u32, |(_, index)| index);
        }
        for leader in &self.leaders {
            self.peak_of[leader.2 as usize] = leader.2;
        }
    }

    /// Every band's bins' phases by their gradient brought to the moment after `at`, the one the
    /// bins are steered to meet: stepped on from the last, or begun from the recording, moved,
    /// after a jump.
    fn integrate(&mut self, analysis: &Analysis, at: f64, attacking: f64, now: f64, ratio: f32, speed: f32) {
        for (b, band) in analysis.bands.iter().enumerate() {
            if band.hop <= 0.0 {
                continue;
            }
            let (first, bins, _) = self.layout[b];
            let target = (at / band.hop).floor() as isize + 1;
            let gradient = &mut self.gradient[b];
            match gradient.moment {
                Some(m) if m <= target && target - m <= MOST_STEPS => {
                    for m in m..target {
                        // When the playing is now to reach the next, from when the last was to be.
                        let time =
                            now + self.until(analysis, at, attacking, (m + 1) as f64 * band.hop, speed) * self.rate;
                        let last = self.gradient[b].time;
                        let seconds = if time > last { (time - last) / self.rate } else { band.hop / f64::from(speed) };
                        let time = last + seconds * self.rate;
                        let (lower, this) = self.gradient.split_at_mut(b);
                        let below = match (b.checked_sub(1), lower.last()) {
                            (Some(a), Some(g)) if g.moment.is_some() => {
                                let (first, bins, width) = self.layout[a];
                                let moment = analysis.bands[a].at(g.moment.unwrap_or(0));
                                Some((Below { moment, gradient: g, first, bins, width }, time, self.rate))
                            }
                            _ => None,
                        };
                        let when = (m + 1) as f64 * band.hop;
                        // An onset this moment's window hears.
                        let reach = 0.5 * band.window as f64 / self.rate;
                        let onsets = &analysis.onsets;
                        let at_onset = onsets
                            .get(onsets.partition_point(|&o| o <= when - reach))
                            .is_some_and(|&o| o < when + reach);
                        step(
                            band,
                            first,
                            bins,
                            m,
                            &mut this[0],
                            &mut self.scratch,
                            f64::from(ratio),
                            seconds,
                            below,
                            at_onset,
                        );
                        self.gradient[b].time = time;
                    }
                }
                _ => {
                    let next = band.at(target);
                    for j in 0..next.len() {
                        let local = (next.track[j] - first) as usize;
                        gradient.phase[local] = from_start(&next, j, f64::from(ratio), target as f64 * band.hop);
                        gradient.level[local] = next.amplitude[j];
                        gradient.found[local] = target;
                    }
                    gradient.moment = Some(target);
                    let time = now + self.until(analysis, at, attacking, target as f64 * band.hop, speed) * self.rate;
                    self.gradient[b].time = time;
                }
            }
        }
    }

    /// A track's phase by the gradient at the moment it is steered to, where it was found there,
    /// and when, in samples of the render's clock, it has that phase.
    fn gradient_phase(&self, track: u32) -> Option<(f64, f64)> {
        let b = self.layout.partition_point(|l| l.0 <= track).checked_sub(1)?;
        let gradient = self.gradient.get(b)?;
        let local = (track - self.layout[b].0) as usize;
        (gradient.moment? == *gradient.found.get(local)?).then(|| (gradient.phase[local], gradient.time))
    }

    /// A number from 0 to 1, the next of this note's.
    fn draw(&mut self, seed: u64) -> f32 {
        self.draws += 1;
        let mut z = (seed ^ self.draws.wrapping_mul(0xD1B5_4A32_D192_ED03)).wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Seconds of output from `from` in the recording, `attacking` left of an attack there, to
    /// `to`, as the playing will move: slowed, attacks at their own speed. Where it will not get
    /// there, as held still or by position, as at its own speed.
    fn until(&self, analysis: &Analysis, from: f64, attacking: f64, to: f64, speed: f32) -> f64 {
        let speed = f64::from(speed);
        if self.by_position || speed.abs() < 1e-3 || to <= from {
            return to - from;
        }
        let attack = self.attack;
        if !(attack > 0.0 && speed > 0.0 && speed < 1.0) {
            return (to - from) / speed;
        }
        let (mut t, mut out) = (from, 0.0);
        let run = (to - t).min(attacking.max(0.0));
        (t, out) = (t + run, out + run);
        while t < to {
            match onset_from(analysis, t).filter(|&o| o < to) {
                Some(onset) => {
                    out += (onset - t) / speed;
                    let run = (to - onset).min(attack);
                    (t, out) = (onset + run, out + run);
                }
                None => {
                    out += (to - t) / speed;
                    t = to;
                }
            }
        }
        out
    }
}

/// The first onset of `analysis` at or after `from`, by its place among them.
fn onset_from(analysis: &Analysis, from: f64) -> Option<f64> {
    let onsets = &analysis.onsets;
    onsets.get(onsets.partition_point(|&o| o < from)).copied()
}

impl Unit for ResynthesisUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        let [hertz, level, speed, position, noise] =
            [Resynthesis::PITCH, Resynthesis::LEVEL, Resynthesis::SPEED, Resynthesis::POSITION, Resynthesis::NOISE]
                .map(|at| context.values[at]);
        // Where it is, kept in double precision: a single one, a frame added at a time, drifts tens
        // of milliseconds from the output's time in a minute, which bins' phases cannot bear.
        let length = self.analysis.seconds;
        let position = f64::from(position);
        if self.fresh {
            self.fresh = false;
            self.seconds = position.clamp(0.0, 1.0) * length;
            self.ahead = 0.0;
            // Begun within an attack: the rest of it at its own speed.
            let onsets = &self.analysis.onsets;
            let last = onsets.partition_point(|&o| o <= self.seconds);
            self.attacking = match last.checked_sub(1).map(|at| onsets[at]) {
                Some(onset) if self.seconds < onset + self.player.attack => onset + self.player.attack - self.seconds,
                _ => 0.0,
            };
        }
        let (by_position, attack, rate) = (self.player.by_position, self.player.attack, self.player.rate);
        let mut at = if by_position { position.clamp(0.0, 1.0) * length } else { self.seconds };
        let attacking_at = self.attacking;
        if self.looped && length > 0.0 {
            at = at.rem_euclid(length);
        }
        if !by_position {
            let step = FRAME as f64 / rate;
            let slowed = attack > 0.0 && speed > 0.0 && speed < 1.0;
            if !slowed {
                self.ahead = 0.0;
            }
            if slowed && self.attacking > 0.0 {
                // Within an attack: its own speed, running ahead of the speed's time.
                self.seconds = at + step;
                self.attacking -= step;
                self.ahead += step * (1.0 - f64::from(speed));
            } else {
                // Ahead after attacks: a little slower until caught up, a quarter of a second to
                // the time ahead, at no less than a quarter of the speed; so attacks keep their
                // snap and the whole keeps the speed's time.
                let speed = f64::from(speed);
                let pace =
                    if self.ahead > 0.0 { (speed - self.ahead / CATCH_UP).clamp(0.25 * speed, speed) } else { speed };
                self.ahead = (self.ahead - (speed - pace) * step).max(0.0);
                let to = at + pace * step;
                self.attacking = 0.0;
                self.seconds = to;
                // An attack reached: from it, its own speed.
                if slowed {
                    if let Some(onset) = onset_from(&self.analysis, at).filter(|&o| o <= to) {
                        self.seconds = onset;
                        self.attacking = attack;
                    }
                }
            }
        }
        let playing = Playing { at, attacking: attacking_at, speed, hertz, level, noise };
        self.player.play(&self.analysis, context, out, &playing);
    }

    fn note_on(&mut self, first: bool) {
        self.fresh = true;
        self.player.note_on(first);
    }

    fn ended(&mut self) {
        self.player.forget();
    }
}

impl Player {
    /// A frame: the partials of `analysis` where `playing` says, into `out`.
    pub(super) fn play(&mut self, analysis: &Analysis, context: &Context<'_>, out: &mut List, playing: &Playing) {
        let Playing { at, attacking: attacking_at, speed, hertz, level, noise } = *playing;
        let length = analysis.seconds;
        if at <= length {
            self.hear(analysis, at);
        } else {
            self.heard.clear();
        }

        let ratio = hertz / self.reference;
        // Bins follow the recording's phases where the playing does, at its own speed and pitch;
        // elsewhere each keeps its phase by the locking.
        let follows =
            !self.by_position && (ratio - 1.0).abs() < 1e-4 && ((speed - 1.0).abs() < 1e-4 || attacking_at > 0.0);
        let gradient =
            analysis.bins && !follows && self.locking == Locking::Gradient && !self.by_position && speed > 1e-3;
        if gradient {
            self.integrate(analysis, at, attacking_at, context.time as f64, ratio, speed);
        }

        // The loudest the list holds, below the partials of noise, then in the order of their
        // tracks again.
        let capacity = out.capacity() - self.noise.len();
        self.kept.clear();
        self.kept.extend_from_slice(&self.heard);
        if self.kept.len() > capacity {
            self.kept.select_nth_unstable_by(capacity - 1, |a, b| b.amplitude.total_cmp(&a.amplitude));
            self.kept.truncate(capacity);
            self.kept.sort_unstable_by_key(|h| h.track);
        }

        // Tracks sounding keep their slots; the rest take slots no track had last frame.
        std::mem::swap(&mut self.used, &mut self.was_used);
        self.used.fill(false);
        self.next.clear();
        // Those new to the list are gathered at its front, to be given slots after.
        let (mut new, mut before) = (0, 0);
        for place in 0..self.kept.len() {
            let track = self.kept[place].track;
            while before < self.slots.len() && self.slots[before].0 < track {
                before += 1;
            }
            if before < self.slots.len() && self.slots[before].0 == track {
                let slot = self.slots[before].1;
                self.used[slot as usize] = true;
                self.next.push((track, slot));
                before += 1;
            } else {
                self.kept.swap(new, place);
                new += 1;
            }
        }
        let mut free = 0;
        for place in 0..new {
            while free < capacity && (self.used[free] || self.was_used[free]) {
                free += 1;
            }
            if free == capacity {
                break;
            }
            self.used[free] = true;
            let h = self.kept[place];
            self.next.push((h.track, free as u32));
            // Its phase, so that at its peak's time it is where the recording's sine was: the
            // render starts a sine at its frequency times its clock, plus this.
            // The render turns a sine before it sounds each sample, so sample m sounds at its
            // frequency times m + 1, plus its phase.
            // By the gradient, where it has one, its phase at the moment it is steered to.
            let frequency = f64::from(h.frequency * ratio);
            let (meets, phase) = match self.gradient_phase(h.track).filter(|_| gradient) {
                Some((phase, time)) => (time + 1.0, phase),
                None => (
                    context.time as f64 + self.until(analysis, at, attacking_at, h.when, speed) * self.rate + 1.0,
                    f64::from(h.phase),
                ),
            };
            self.phases[free] = (phase - frequency * meets / self.rate).rem_euclid(1.0) as f32;
            // Where the render will start it: its frequency times its clock, plus that.
            self.cycles[free] = frequency * context.time as f64 / self.rate + f64::from(self.phases[free]);
        }
        self.next.sort_unstable();
        std::mem::swap(&mut self.slots, &mut self.next);

        // The list: every slot to the highest a track has, the rest empty.
        let top = self.used.iter().rposition(|&u| u).map_or(0, |at| at + 1);
        out.amplitude[..top].fill(0.0);
        out.number[..top].fill(0.0);
        out.frequency[..top].fill(0.0);
        out.pan[..top].fill(0.0);
        out.phase[..top].fill(0.0);
        // Each track heard, its slot.
        self.slot_of.clear();
        self.slot_of.resize(self.heard.len(), u32::MAX);
        let mut place = 0;
        for &(track, slot) in &self.slots {
            while place < self.heard.len() && self.heard[place].track < track {
                place += 1;
            }
            if place < self.heard.len() && self.heard[place].track == track {
                self.slot_of[place] = slot;
                place += 1;
            }
        }
        if analysis.bins {
            self.peaks();
        }
        let frame_seconds = f64::from(context.seconds);
        for place in 0..self.heard.len() {
            let slot = self.slot_of[place];
            if slot == u32::MAX {
                continue;
            }
            let (slot, h) = (slot as usize, self.heard[place]);
            let mut frequency = f64::from(h.frequency * ratio);
            // Not on the frame it is born, when the render begins its sine from what it is told.
            if analysis.bins && self.was_used[slot] {
                if let Some((when, phase)) = h.target {
                    // A peak within this frame is carried on along its frequency to the frame's
                    // end, as the frequency told holds for the whole frame.
                    let until = self.until(analysis, at, attacking_at, when, speed);
                    let ahead = until.max(frame_seconds);
                    let carried = frequency * (ahead - until);
                    let goal = if follows {
                        Some(f64::from(phase) + carried)
                    } else if self.locking == Locking::Free {
                        None
                    } else if gradient {
                        // Its phase when it was to be there, carried along its frequency to when it
                        // will be.
                        self.gradient_phase(h.track).map(|(p, time)| {
                            p + frequency * (context.time as f64 + until * self.rate - time) / self.rate + carried
                        })
                    } else {
                        let peak = self.peak_of[place] as usize;
                        let peak_slot = self.slot_of[peak];
                        match (peak != place, peak_slot != u32::MAX, self.heard[peak].target) {
                            (true, true, Some((_, peak_phase))) => {
                                let peak_frequency = f64::from(self.heard[peak].frequency * ratio);
                                Some(
                                    self.cycles[peak_slot as usize]
                                        + peak_frequency * ahead
                                        + f64::from(phase - peak_phase),
                                )
                            }
                            _ => None,
                        }
                    };
                    if let Some(goal) = goal {
                        // Where it will sound then: turned once more than the time, as the render turns
                        // before each sample.
                        let sounds = self.cycles[slot] + frequency * (ahead + 1.0 / self.rate);
                        let off = (goal - sounds + 0.5).rem_euclid(1.0) - 0.5;
                        frequency += off / ahead;
                    }
                }
            }
            let frequency = frequency as f32;
            out.frequency[slot] = frequency;
            out.amplitude[slot] = h.amplitude * level;
            out.pan[slot] = h.pan;
            out.phase[slot] = self.phases[slot];
            out.number[slot] = if hertz > 0.0 { (frequency / hertz).round().max(1.0) } else { 1.0 };
        }
        // Every sine on by the frame, after all are steered from where they stood at its start,
        // at the frequency the render is told.
        for &slot in &self.slot_of {
            if slot != u32::MAX {
                let slot = slot as usize;
                self.cycles[slot] =
                    (self.cycles[slot] + f64::from(out.frequency[slot]) * frame_seconds).rem_euclid(1.0);
            }
        }
        out.len = top;

        // The noise: each critical band's partials, wandering through their shares of it, each
        // at the power the band holds split among them, a^2 / 2 = P / n.
        if self.noise.is_empty() {
            return;
        }
        let seed = u64::from(context.note.random.to_bits()) << 32 | u64::from(context.note.random_2.to_bits());
        if self.draws == 0 {
            for at in 0..self.noise.len() {
                let (from, to, phase) = (self.draw(seed), self.draw(seed), self.draw(seed));
                let frames = self.draw(seed);
                self.noise[at] = Wanderer { from, to, along: 0.0, frames: 1.0 + frames * 30.0, phase };
            }
        }
        let mut powers = [[0.0f32; 2]; NOISE_BANDS];
        if (0.0..=length).contains(&at) {
            analysis.noise_at(at, &mut powers);
        }
        let gain = noise * level;
        let base = capacity;
        let n = self.density;
        let frame_seconds = context.seconds;
        for at in 0..self.noise.len() {
            let (band, share) = (at / n, at % n);
            let mut w = self.noise[at];
            w.along += 1.0 / w.frames;
            if w.along >= 1.0 {
                w.from = w.to;
                w.to = self.draw(seed);
                let span = WANDER.0 + (WANDER.1 - WANDER.0) * self.draw(seed);
                w.frames = (span / frame_seconds).max(1.0);
                w.along = 0.0;
            }
            self.noise[at] = w;
            let eased = w.along * w.along * (3.0 - 2.0 * w.along);
            let place = (share as f32 + w.from + (w.to - w.from) * eased) / n as f32;
            let (low, high) = noise_edges(band);
            let frequency = low * (high / low).powf(place) * ratio;
            let [left, right] = powers[band].map(|p| (2.0 * p.max(0.0) / n as f32).sqrt() * gain);
            let amplitude = left.max(right);
            let pan = if amplitude <= 0.0 {
                0.0
            } else if left >= right {
                right / left - 1.0
            } else {
                1.0 - left / right
            };
            let slot = base + at;
            out.frequency[slot] = frequency;
            out.amplitude[slot] = amplitude;
            out.pan[slot] = pan;
            out.phase[slot] = w.phase;
            out.number[slot] = if hertz > 0.0 { (frequency / hertz).round().max(1.0) } else { 1.0 };
        }
        // Slots between the tracks and the noise are empty.
        for slot in top..base {
            out.set(slot, crate::partials::Partial::default());
        }
        out.len = base + self.noise.len();
    }

    /// A key is pressed for its voice, `first` where none was held.
    pub(super) fn note_on(&mut self, first: bool) {
        self.draws = 0;
        if first {
            self.forget();
        } else {
            // A voice carried on, its key played again while it rang: the render's sines run on,
            // but the playing starts over. Every track takes a new slot, its phase set for where
            // it now is, the slots it had fading out over the frame as the new fade in; kept,
            // each would sound on with the phase it had, which where the bins are not steered to
            // the recording's, by position or at another speed, they would keep the note through.
            self.slots.clear();
            self.next.clear();
        }
    }

    /// The render begins its sines afresh, on a voice's first note and at its end: so every track
    /// takes a slot anew, its phase set by the clock begun again. Kept, a track still sounding
    /// when the last note let go would sound on in its slot with the phase it had then, and the
    /// render, begun again, would play it out of step with the recording.
    pub(super) fn forget(&mut self) {
        self.slots.clear();
        self.next.clear();
        self.used.fill(false);
        self.was_used.fill(false);
    }
}
