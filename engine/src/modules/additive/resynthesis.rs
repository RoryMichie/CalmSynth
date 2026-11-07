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
//! attack's length, and the stretch takes up again after it: so a slowed recording keeps the
//! snap of its attacks, and only what sustains is stretched. A note begun within an attack plays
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
use crate::partials::{Context, List, Unit, alone};
use crate::samples::{CarriedSample, SampleAudio, SampleReference};
use crate::settings::{Setting, SettingChange, SettingValue};

/// How it moves through the recording.
pub const TIME_MODES: &[&str] = &["speed", "position"];

/// How the spectrum is cut for the analysis.
pub const BAND_LAYOUTS: &[&str] = &["four", "octaves"];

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
        let settings = Analysing { floor: self.floor as f32, layout, sine_test: self.sine_test };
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
        let noise = (NOISE_BANDS * self.noise_density).min(capacity / 2);
        let most = analysis.most_heard();
        let reference = pitch::tracked(pitch::frequency_of_key(self.root), self.tracking) as f32;
        Some(Box::new(ResynthesisUnit {
            analysis,
            reference,
            by_position: self.by_position,
            looped: self.looped,
            attack: if self.attacks { self.attack as f32 } else { 0.0 },
            attacking: 0.0,
            seconds: 0.0,
            fresh: true,
            rate: config.sample_rate,
            noise: vec![Wanderer::default(); noise].into_boxed_slice(),
            density: if noise > 0 { self.noise_density.min(noise / NOISE_BANDS).max(1) } else { 0 },
            draws: 0,
            phases: vec![0.0; capacity].into_boxed_slice(),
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
        let noise = (NOISE_BANDS * self.noise_density).min(capacity / 2);
        std::mem::size_of::<ResynthesisUnit>()
            + most * std::mem::size_of::<Heard>()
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
    attack: f32,
    attacking: f32,
    /// The sample rate, the partials of noise and how many to a band, and draws taken this note.
    rate: f64,
    noise: Box<[Wanderer]>,
    density: usize,
    draws: u64,
    /// Each slot's phase as given when its track took it.
    phases: Box<[f32]>,
    /// Where it is in the recording, in seconds, in speed mode.
    seconds: f32,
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
    fn hear(&mut self, seconds: f32) {
        self.heard.clear();
        if seconds < 0.0 {
            return;
        }
        let s = f64::from(seconds);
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
                        }
                    }
                    (Some(b), None) => {
                        let (f, a, p) = peak(b);
                        Heard { track, frequency: f, amplitude: a * (1.0 - ((s - b.0) / fade) as f32).max(0.0), pan: p, when, phase }
                    }
                    (None, Some(a)) => {
                        let (f, amplitude, p) = peak(a);
                        let rise = (1.0 - ((a.0 - s) / BEGIN) as f32).max(0.0);
                        Heard { track, frequency: f, amplitude: amplitude * rise, pan: p, when, phase }
                    }
                    (None, None) => continue,
                };
                if heard.amplitude > 0.0 && self.heard.len() < self.heard.capacity() {
                    self.heard.push(heard);
                }
            }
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
    fn until(&self, from: f32, attacking: f32, to: f64, speed: f32) -> f64 {
        let (from, speed) = (f64::from(from), f64::from(speed));
        if self.by_position || speed.abs() < 1e-3 || to <= from {
            return to - from;
        }
        let attack = f64::from(self.attack);
        if !(attack > 0.0 && speed > 0.0 && speed < 1.0) {
            return (to - from) / speed;
        }
        let (mut t, mut out) = (from, 0.0);
        let run = (to - t).min(f64::from(attacking).max(0.0));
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
        let length = self.analysis.seconds as f32;
        if self.fresh {
            self.fresh = false;
            self.seconds = position.clamp(0.0, 1.0) * length;
            // Begun within an attack: the rest of it at its own speed.
            let onsets = &self.analysis.onsets;
            let last = onsets.partition_point(|&o| o <= f64::from(self.seconds));
            self.attacking = match last.checked_sub(1).map(|at| onsets[at] as f32) {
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
            let step = context.seconds;
            let slowed = self.attack > 0.0 && speed > 0.0 && speed < 1.0;
            if slowed && self.attacking > 0.0 {
                // Within an attack: its own speed.
                self.seconds = at + step;
                self.attacking -= step;
            } else {
                let to = at + speed * step;
                self.attacking = 0.0;
                self.seconds = to;
                // An attack reached: from it, its own speed.
                if slowed {
                    if let Some(onset) = self.onset_from(f64::from(at)).filter(|&o| o <= f64::from(to)) {
                        self.seconds = onset as f32;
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
            let meets = context.time as f64 + self.until(at, attacking_at, h.when, speed) * self.rate;
            let frequency = f64::from(h.frequency * ratio);
            self.phases[free] = (f64::from(h.phase) - frequency * meets / self.rate).rem_euclid(1.0) as f32;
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
        let mut heard = self.heard.iter().peekable();
        for &(track, slot) in &self.slots {
            while heard.next_if(|h| h.track < track).is_some() {}
            let Some(h) = heard.next_if(|h| h.track == track) else { continue };
            let slot = slot as usize;
            let frequency = h.frequency * ratio;
            out.frequency[slot] = frequency;
            out.amplitude[slot] = h.amplitude * level;
            out.pan[slot] = h.pan;
            out.phase[slot] = self.phases[slot];
            out.number[slot] = if hertz > 0.0 { (frequency / hertz).round().max(1.0) } else { 1.0 };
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
            self.analysis.noise_at(f64::from(at), &mut powers);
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

    fn note_on(&mut self, _: bool) {
        self.fresh = true;
        self.draws = 0;
    }
}
