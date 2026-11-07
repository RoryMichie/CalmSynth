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
//! Tested in testing/tests/additive.rs.

use std::sync::{Arc, Mutex};

use calmsynth_dsp::pitch;
use calmsynth_dsp::resynthesis::{Analysis, Layout, NOISE_BANDS, Settings as Analysing, noise_edges};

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
            analysed: Arc::default(),
        }
    }
}

impl Resynthesis {
    pub const PITCH: usize = 0;
    pub const LEVEL: usize = 1;
    pub const SPEED: usize = 2;
    pub const POSITION: usize = 3;
    pub const NOISE: usize = 4;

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
        "additive/resynthesis"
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
            Setting { category: "", name: "key tracking", value: SettingValue::Number { value: self.tracking, unit: "" } },
            Setting {
                category: "",
                name: "noise density",
                value: SettingValue::Whole { value: self.noise_density as i64, least: 0, most: MOST_DENSITY as i64 },
            },
            Setting { category: "", name: "attacks", value: SettingValue::Switch(self.attacks) },
            Setting { category: "", name: "attack", value: SettingValue::Number { value: self.attack, unit: "seconds" } },
            Setting { category: "", name: "floor", value: SettingValue::Number { value: self.floor, unit: "dB" } },
            Setting {
                category: "",
                name: "bands",
                value: SettingValue::Choice { chosen: usize::from(self.octaves), options: BAND_LAYOUTS },
            },
            Setting { category: "", name: "cycles", value: SettingValue::Number { value: self.cycles, unit: "" } },
            Setting { category: "", name: "model", value: SettingValue::Choice { chosen: usize::from(self.bins), options: MODELS } },
            Setting { category: "", name: "sine test", value: SettingValue::Number { value: self.sine_test, unit: "bins" } },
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
        let noise = if self.bins { 0 } else { (NOISE_BANDS * self.noise_density).min(capacity / 2) };
        let most = analysis.most_heard();
        let reference = pitch::tracked(pitch::frequency_of_key(self.root), self.tracking) as f32;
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
        Some(Box::new(ResynthesisUnit {
            analysis,
            reference,
            by_position: self.by_position,
            looped: self.looped,
            attack: if self.attacks { self.attack } else { 0.0 },
            attacking: 0.0,
            seconds: 0.0,
            ahead: 0.0,
            fresh: true,
            rate: config.sample_rate,
            noise: vec![Wanderer::default(); noise].into_boxed_slice(),
            density: if noise > 0 { self.noise_density.min(noise / NOISE_BANDS).max(1) } else { 0 },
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
        }))
    }

    fn partial_unit_memory(&self, _: &EngineConfig, capacity: usize) -> usize {
        let most = self.analysis().map_or(1, |a| a.most_heard());
        let noise = if self.bins { 0 } else { (NOISE_BANDS * self.noise_density).min(capacity / 2) };
        std::mem::size_of::<ResynthesisUnit>()
            + most * (std::mem::size_of::<Heard>() + 2 * std::mem::size_of::<u32>())
            + capacity * std::mem::size_of::<f64>()
            + noise * std::mem::size_of::<Wanderer>()
            + capacity * std::mem::size_of::<f32>()
            + capacity * (std::mem::size_of::<Heard>() + 2 * std::mem::size_of::<(u32, u32)>() + 2)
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

struct ResynthesisUnit {
    analysis: Arc<Analysis>,
    /// The pitch at which the recording plays as it was.
    reference: f32,
    by_position: bool,
    looped: bool,
    /// How long an attack plays at its own speed, 0 for not at all; and how much of one is left.
    attack: f64,
    attacking: f64,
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
    /// Where it is in the recording, in seconds, in speed mode.
    seconds: f64,
    /// How far, in seconds of the recording, attacks played at their own speed have run ahead of
    /// where the speed alone would be, which the playing after them catches up.
    ahead: f64,
    /// A note has begun, and its start is taken at the next frame.
    fresh: bool,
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

impl ResynthesisUnit {
    /// Every track heard `seconds` in: in each band, between the peaks about it at their times.
    fn hear(&mut self, seconds: f64) {
        self.heard.clear();
        if seconds < 0.0 {
            return;
        }
        let s = seconds;
        for band in &self.analysis.bands {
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
                    let phase = f64::from(moment.phase[at]) + f64::from(moment.frequency[at]) * f64::from(moment.offset[at]);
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
                        Heard { track, frequency: f, amplitude: a * (1.0 - ((s - b.0) / fade) as f32).max(0.0), pan: p, when, phase, target }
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
    fn until(&self, from: f64, attacking: f64, to: f64, speed: f32) -> f64 {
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
            match self.onset_from(t).filter(|&o| o < to) {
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

    /// The first onset at or after `from`, by its place among them.
    fn onset_from(&self, from: f64) -> Option<f64> {
        let onsets = &self.analysis.onsets;
        onsets.get(onsets.partition_point(|&o| o < from)).copied()
    }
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
                Some(onset) if self.seconds < onset + self.attack => onset + self.attack - self.seconds,
                _ => 0.0,
            };
        }
        let mut at = if self.by_position { position.clamp(0.0, 1.0) * length } else { self.seconds };
        let attacking_at = self.attacking;
        if self.looped && length > 0.0 {
            at = at.rem_euclid(length);
        }
        if !self.by_position {
            let step = FRAME as f64 / self.rate;
            let slowed = self.attack > 0.0 && speed > 0.0 && speed < 1.0;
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
                let pace = if self.ahead > 0.0 { (speed - self.ahead / CATCH_UP).clamp(0.25 * speed, speed) } else { speed };
                self.ahead = (self.ahead - (speed - pace) * step).max(0.0);
                let to = at + pace * step;
                self.attacking = 0.0;
                self.seconds = to;
                // An attack reached: from it, its own speed.
                if slowed {
                    if let Some(onset) = self.onset_from(at).filter(|&o| o <= to) {
                        self.seconds = onset;
                        self.attacking = self.attack;
                    }
                }
            }
        }
        if at <= length {
            self.hear(at);
        } else {
            self.heard.clear();
        }

        let ratio = hertz / self.reference;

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
            let meets = context.time as f64 + self.until(at, attacking_at, h.when, speed) * self.rate + 1.0;
            let frequency = f64::from(h.frequency * ratio);
            self.phases[free] = (f64::from(h.phase) - frequency * meets / self.rate).rem_euclid(1.0) as f32;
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
        if self.analysis.bins {
            self.peaks();
        }
        // Bins follow the recording's phases where the playing does, at its own speed and pitch;
        // elsewhere each keeps its phase to its peak's, the peaks running free.
        let follows = !self.by_position && (ratio - 1.0).abs() < 1e-4 && ((speed - 1.0).abs() < 1e-4 || attacking_at > 0.0);
        let frame_seconds = f64::from(context.seconds);
        for place in 0..self.heard.len() {
            let slot = self.slot_of[place];
            if slot == u32::MAX {
                continue;
            }
            let (slot, h) = (slot as usize, self.heard[place]);
            let mut frequency = f64::from(h.frequency * ratio);
            // Not on the frame it is born, when the render begins its sine from what it is told.
            if self.analysis.bins && self.was_used[slot] {
                if let Some((when, phase)) = h.target {
                    // A peak within this frame is carried on along its frequency to the frame's
                    // end, as the frequency told holds for the whole frame.
                    let until = self.until(at, attacking_at, when, speed);
                    let ahead = until.max(frame_seconds);
                    let carried = frequency * (ahead - until);
                    let goal = if follows {
                        Some(f64::from(phase) + carried)
                    } else {
                        let peak = self.peak_of[place] as usize;
                        let peak_slot = self.slot_of[peak];
                        match (peak != place, peak_slot != u32::MAX, self.heard[peak].target) {
                            (true, true, Some((_, peak_phase))) => {
                                let peak_frequency = f64::from(self.heard[peak].frequency * ratio);
                                Some(self.cycles[peak_slot as usize] + peak_frequency * ahead + f64::from(phase - peak_phase))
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
                self.cycles[slot] = (self.cycles[slot] + f64::from(out.frequency[slot]) * frame_seconds).rem_euclid(1.0);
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
            self.analysis.noise_at(at, &mut powers);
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
            let pan = if amplitude <= 0.0 { 0.0 } else if left >= right { right / left - 1.0 } else { 1.0 - left / right };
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

    fn note_on(&mut self, first: bool) {
        self.fresh = true;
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

    fn ended(&mut self) {
        self.forget();
    }
}

impl ResynthesisUnit {
    /// The render begins its sines afresh, on a voice's first note and at its end: so every track
    /// takes a slot anew, its phase set by the clock begun again. Kept, a track still sounding
    /// when the last note let go would sound on in its slot with the phase it had then, and the
    /// render, begun again, would play it out of step with the recording.
    fn forget(&mut self) {
        self.slots.clear();
        self.next.clear();
        self.used.fill(false);
        self.was_used.fill(false);
    }
}
