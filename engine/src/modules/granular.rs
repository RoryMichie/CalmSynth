//! Granular synthesis: the granular oscillator, which plays grains of a sample
//! (docs/modules/oscillators/granular.md), and the granulator, which plays grains of the sound
//! going through it (docs/modules/effects/granulator.md).
//! Both are a cloud of grains (calmsynth_dsp::grains) read from a sound of their own.

use std::sync::{Arc, OnceLock};

use calmsynth_dsp::grains::{self, Births, Cloud, Grain, Marks, MOST_GRAINS};
use calmsynth_dsp::line::Line;
use calmsynth_dsp::pitch;
use calmsynth_dsp::sample::Prepared;

use super::Retrigger;
use super::random::{draw, seed};
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Gate, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::samples::{CarriedSample, SampleAudio, SampleReference};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// How grains are begun: at a density, or once for every period of the note.
const MODES: &[&str] = &["cloud", "pitch synchronous"];

/// The most grains a cloud may sound at once, the grain limit (Rory, 5 October 2026: 64 unless
/// set higher, as more grains cost more), as its options and as counts.
const GRAIN_LIMITS: &[&str] = &["64", "128", "256"];
const GRAIN_LIMIT_COUNTS: [usize; 3] = [MOST_GRAINS, 128, 256];

/// The grain limit setting, of `most` grains.
fn grain_limit(most: usize) -> Setting {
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
fn grain_limit_chosen(change: &SettingChange) -> Result<usize, EditError> {
    Ok(GRAIN_LIMIT_COUNTS[change.choice(GRAIN_LIMITS)?])
}

/// The memory a cloud of `most` grains takes beyond the voice that holds it.
fn cloud_memory(most: usize, voices: usize) -> usize {
    voices * most * size_of::<Grain>()
}

/// A draw from 0 up to 1.
fn uniform(state: &mut u64) -> f64 {
    (draw(state) + 1.0) / 2.0
}

/// A number, or `or` for one that is not.
fn number(x: f32, or: f64) -> f64 {
    if x.is_finite() { f64::from(x) } else { or }
}

/// The inputs both modules share, in the order both have them from `density` on.
fn grain_inputs(rests: &GrainRests, cloud: bool) -> [Input; 8] {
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
        // Pitch synchronous grains always have Hann's window, so the taper is hidden there (Rory,
        // 4 October 2026).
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
struct Drawn {
    later: f64,
    semitones: f64,
    pan: f64,
    backwards: bool,
}

/// The draws for a grain, from `random`, by the spreads as they are now. Every draw is made
/// whatever the spreads, so that a spread moved from nothing changes only what it spreads.
fn drawn(random: &mut u64, spread: f32, pitch_spread: f32, pan_spread: f32, reverse: f32) -> Drawn {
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

// ── The granular oscillator ──

/// A sample prepared for grains: for reading at any speed, and its marks for PSOLA.
#[derive(Debug)]
struct Source {
    prepared: Prepared,
    marks: Marks,
}

/// A granular oscillator (Rory, 4 October 2026): grains of a sample, overlapped.
///
/// A playhead moves through the sample from the position, at the scan, 1 being as it was
/// recorded and 0 standing still, between the start and end points, round from the end point to
/// the start point and from the start back to the end (Rory, 4 October 2026). In the cloud, grains begin at the
/// density, each its length long, read from the playhead at the pitch, the sample sounding as it
/// was recorded at its root key as a sampler's does; the cloud is kept at the sample's level
/// whatever the density and length ([`grains::cloud_gain`]). Pitch synchronous, a grain begins
/// once for every period of the note, two periods of the recording about the mark nearest the
/// playhead, read at the recording's own speed moved by the formant: PSOLA, which plays a voice at
/// any note with its formants where they were, as loud on every key ([`grains::pulse_gain`]);
/// where the recording has no pitch, grains of noise overlapping by half.
///
/// Its sample is kept as a sampler's is. It does not hold its voice, which is the envelopes'
/// affair, as a sampler does not.
#[derive(Clone, Debug)]
pub struct GranularOscillator {
    pub reference: SampleReference,
    pub audio: Option<Arc<SampleAudio>>,
    pub embedded: bool,
    pub changed: bool,
    /// The key the sample sounds at as it was recorded, and how far the pitch follows the keys.
    pub root: u8,
    pub tracking: f64,
    pub synchronous: bool,
    pub retrigger: Retrigger,
    /// The most grains that sound at once, in the cloud.
    pub most_grains: usize,
    /// Where the pitch, position, points, scan, and formant rest.
    pub pitch: f32,
    pub position: f32,
    pub start: f32,
    pub end: f32,
    pub scan: f32,
    pub formant: f32,
    /// Where the periods of the recording each pitch synchronous grain lasts rest.
    pub periods: f32,
    pub rests: GrainRests,
    source: OnceLock<Option<Arc<Source>>>,
}

impl GranularOscillator {
    pub const PITCH: usize = 0;
    pub const POSITION: usize = 1;
    pub const START: usize = 2;
    pub const END: usize = 3;
    pub const SCAN: usize = 4;
    pub const FORMANT: usize = 5;
    pub const PERIODS: usize = 6;
    pub const DENSITY: usize = 7;
    pub const LENGTH: usize = 8;
    pub const REGULARITY: usize = 9;
    pub const TAPER: usize = 10;
    pub const POSITION_SPREAD: usize = 11;
    pub const PITCH_SPREAD: usize = 12;
    pub const PAN_SPREAD: usize = 13;
    pub const REVERSE: usize = 14;
    /// The trigger, used where the retrigger is every trigger.
    pub const TRIGGER: usize = 15;

    /// One with no sample, which is silent.
    pub fn empty() -> Self {
        Self {
            reference: SampleReference {
                name: "no sample".into(),
                ..SampleReference::default()
            },
            audio: None,
            embedded: false,
            changed: false,
            root: 60,
            tracking: 1.0,
            synchronous: false,
            retrigger: Retrigger::EveryNote,
            most_grains: MOST_GRAINS,
            pitch: 0.0,
            position: 0.0,
            start: 0.0,
            end: 0.0,
            scan: 1.0,
            formant: 0.0,
            periods: 2.0,
            rests: GrainRests::default(),
            source: OnceLock::new(),
        }
    }

    /// One playing `audio`, found at `reference`.
    pub fn playing(audio: Arc<SampleAudio>, reference: SampleReference) -> Self {
        let mut granular = Self::empty();
        granular.take(Some(audio), reference, true);
        granular
    }

    /// Takes a sample as a sampler does: newly chosen, its root from it, the position and the
    /// start point at its start, and the end point at its end; found again, the audio and where it was found; not found, silence.
    fn take(&mut self, audio: Option<Arc<SampleAudio>>, reference: SampleReference, fresh: bool) {
        self.source = OnceLock::new();
        self.changed = false;
        let Some(audio) = audio else {
            self.reference = reference;
            self.audio = None;
            return;
        };
        if !fresh {
            if let Some(expected) = reference.hash.or(self.reference.hash) {
                self.changed = expected != audio.hash;
            }
        } else {
            self.root = audio.root.unwrap_or(60);
            self.position = 0.0;
            self.start = 0.0;
            self.end = audio.seconds() as f32;
        }
        self.reference = SampleReference {
            hash: Some(audio.hash),
            ..reference
        };
        self.audio = Some(audio);
    }

    /// The sample prepared and marked, made once.
    fn source(&self) -> Option<Arc<Source>> {
        self.source
            .get_or_init(|| {
                let audio = self.audio.as_ref()?;
                let channels: Vec<&[f32]> = audio.channels.iter().map(Vec::as_slice).collect();
                let prepared = Prepared::new(&channels, audio.rate);
                // The marks are found in the channels' mean.
                let frames = channels.iter().map(|c| c.len()).min().unwrap_or(0);
                let mean: Vec<f32> = (0..frames)
                    .map(|n| channels.iter().map(|c| c[n]).sum::<f32>() / channels.len() as f32)
                    .collect();
                let marks = Marks::find(&mean, audio.rate);
                Some(Arc::new(Source { prepared, marks }))
            })
            .clone()
    }
}

impl ModuleSpec for GranularOscillator {
    fn name(&self) -> &'static str {
        "granular oscillator"
    }

    fn short_name(&self) -> &'static str {
        "granular"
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
        let mut settings = vec![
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
                name: "mode",
                value: SettingValue::Choice {
                    chosen: usize::from(self.synchronous),
                    options: MODES,
                },
            },
            Setting {
                category: "",
                name: "root key",
                value: SettingValue::Key { value: self.root },
            },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Number {
                    value: self.tracking,
                    unit: "",
                },
            },
            Setting {
                category: "",
                name: "retrigger",
                value: SettingValue::Choice {
                    chosen: self.retrigger.source_choice(),
                    options: options::SOURCE_RETRIGGERS,
                },
            },
            Setting {
                category: "",
                name: "embedded",
                value: SettingValue::Switch(self.embedded),
            },
        ];
        // Pitch synchronous grains of many periods overlap as many, so the limit is both modes'.
        settings.insert(2, grain_limit(self.most_grains));
        settings
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "sample" => match change {
                SettingChange::Sample(sample) => changed.take(
                    sample.audio.clone(),
                    sample.reference.clone(),
                    sample.fresh,
                ),
                _ => return Err(EditError::WrongKindOfValue),
            },
            "mode" => changed.synchronous = change.choice(MODES)? == 1,
            "grain limit" => changed.most_grains = grain_limit_chosen(change)?,
            "root key" => changed.root = change.whole(0, 127)? as u8,
            "key tracking" => changed.tracking = change.number()?,
            "retrigger" => {
                changed.retrigger = Retrigger::for_source(change.choice(options::SOURCE_RETRIGGERS)?);
            }
            "embedded" => changed.embedded = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn forgets_rests(&self, name: &str, change: &SettingChange) -> Vec<usize> {
        match (name, change) {
            ("sample", SettingChange::Sample(sample)) if sample.fresh && sample.audio.is_some() => {
                vec![Self::POSITION, Self::START, Self::END]
            }
            _ => Vec::new(),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        let cloud = !self.synchronous;
        let mut inputs = vec![
            Input::pitch("pitch", self.pitch, self.tracking),
            Input::parameter("position", self.position, Combines::Adds)
                .unit("seconds")
                .range(0.0, 60.0)
                .depth(0.0, 0.1)
                .nudged_by(0.01),
            Input::parameter("start point", self.start, Combines::Adds)
                .unit("seconds")
                .range(0.0, 60.0)
                .depth(0.0, 0.1)
                .nudged_by(0.01),
            Input::parameter("end point", self.end, Combines::Adds)
                .unit("seconds")
                .range(0.0, 60.0)
                .depth(-0.1, 0.0)
                .nudged_by(0.01),
            Input::parameter("scan", self.scan, Combines::Adds)
                .range(-4.0, 4.0)
                .nudged_by(0.1),
            Input::parameter("formant", self.formant, Combines::Adds)
                .unit("semitones")
                .range(-24.0, 24.0)
                .depth(-1.0, 1.0)
                .used(!cloud),
            Input::parameter("periods", self.periods, Combines::Multiplies)
                .unit("periods")
                .range(grains::FEWEST_PERIODS as f32, grains::MOST_PERIODS as f32)
                .used(!cloud),
        ];
        inputs.extend(grain_inputs(&self.rests, cloud));
        inputs.push(self.retrigger.input());
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<GranularVoice>::memory(voices)
            + cloud_memory(self.most_grains, voices)
            + self.retrigger.memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let source = self.source();
        // As the sampler's: the pitch reaches the module as hertz from the note tracked, and the
        // root tracked alike is where the sample plays as it was recorded.
        let reference = pitch::tracked(pitch::frequency_of_key(self.root), self.tracking);
        let per_hertz = source
            .as_ref()
            .map_or(0.0, |s| s.prepared.rate() / config.sample_rate / reference);
        let mut voice = 0;
        let module = Each::build(numbering.count, || GranularVoice {
            random: {
                voice += 1;
                seed(numbering.number(voice - 1))
            },
            source: source.clone(),
            synchronous: self.synchronous,
            retrigger: self.retrigger,
            per_hertz,
            sample_rate: config.sample_rate,
            cloud: Cloud::new(self.most_grains),
            births: Births::default(),
            phase: 1.0,
            travelled: 0.0,
            playing: false,
            begin: false,
        });
        self.retrigger.wrap(module, GranularOscillator::TRIGGER, numbering.count)
    }
}

struct GranularVoice {
    source: Option<Arc<Source>>,
    synchronous: bool,
    retrigger: Retrigger,
    /// Frames of the sample a sample, for each hertz the pitch gives.
    per_hertz: f64,
    sample_rate: f64,
    cloud: Cloud,
    births: Births,
    /// How far through the note's period, pitch synchronous: a pulse at each 1.
    phase: f64,
    /// Frames the playhead has moved from the position since the note began it, not brought
    /// round, as the points may move.
    travelled: f64,
    playing: bool,
    random: u64,
    /// Set by a note that begins the playhead, which it does at the next sample.
    begin: bool,
}

impl Voice for GranularVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type G = GranularOscillator;
        let hertz = inputs.stereo(G::PITCH);
        let [start_point, end_point] = [G::START, G::END].map(|port| inputs.mono(port));
        let [position, scan, formant, periods, density, length, regularity, taper] = [
            G::POSITION,
            G::SCAN,
            G::FORMANT,
            G::PERIODS,
            G::DENSITY,
            G::LENGTH,
            G::REGULARITY,
            G::TAPER,
        ]
        .map(|port| inputs.mono(port));
        let [spread, pitch_spread, pan_spread, reverse] =
            [G::POSITION_SPREAD, G::PITCH_SPREAD, G::PAN_SPREAD, G::REVERSE]
                .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        let Some(source) = self.source.clone() else {
            left.fill(0.0);
            right.fill(0.0);
            return;
        };
        let (prepared, marks) = (&source.prepared, &source.marks);
        let (rate, frames) = (prepared.rate(), prepared.frames());
        let rate_ratio = rate / self.sample_rate;
        for n in 0..left.len() {
            if self.begin {
                self.begin = false;
                self.playing = true;
                self.travelled = 0.0;
                self.phase = 1.0;
                self.births.restart();
            }
            if !self.playing || frames < 1.0 {
                left[n] = 0.0;
                right[n] = 0.0;
                continue;
            }
            // The points held within the sample, the end at least a frame after the start, as a
            // sampler's are; the playhead brought round between them.
            let frame = |seconds: f32| (number(seconds, 0.0) * rate).clamp(0.0, frames);
            let end = frame(end_point[n]).max(1.0);
            let start = frame(start_point[n]).min(end - 1.0);
            let round = |at: f64| start + (at - start).rem_euclid(end - start);
            let playhead = round(number(position[n], 0.0) * rate + self.travelled);
            self.travelled += number(scan[n], 1.0) * rate_ratio;
            let taper_now = number(taper[n], 1.0).clamp(0.0, 1.0);
            if self.synchronous {
                let note = f64::from(hertz[0][n]);
                if note.is_finite() && note > 0.0 {
                    self.phase += note / self.sample_rate;
                }
                if self.phase >= 1.0 {
                    self.phase -= libm::floor(self.phase);
                    let d = drawn(&mut self.random, spread[n], 0.0, pan_spread[n], 0.0);
                    let jitter = draw(&mut self.random);
                    let hop = self.sample_rate / note.max(1.0);
                    let step = rate_ratio * pitch::exp2(number(formant[n], 0.0) / 12.0);
                    let at = round(playhead + d.later * rate);
                    let periods = number(periods[n], 2.0);
                    if let Some(mut grain) = grains::pulse(marks, at, step, hop, periods, jitter) {
                        let pan = grains::balance(d.pan);
                        grain.gains = [grain.gains[0] * pan[0], grain.gains[1] * pan[1]];
                        self.cloud.add(grain);
                    }
                }
            } else {
                let density = number(density[n], 20.0).max(0.01);
                let random = &mut self.random;
                if self.births.tick(density, number(regularity[n], 0.0), self.sample_rate, || {
                    uniform(random)
                }) {
                    let d = drawn(random, spread[n], pitch_spread[n], pan_spread[n], reverse[n]);
                    let speed = f64::from(hertz[0][n]) * self.per_hertz * pitch::exp2(d.semitones / 12.0);
                    let speed = if speed.is_finite() { speed.abs() } else { 0.0 };
                    let seconds = number(length[n], 0.1).max(0.0);
                    let samples = seconds * self.sample_rate;
                    let first = round(playhead + d.later * rate);
                    let span = samples * speed;
                    let overlap = (density * seconds).min(self.cloud.most() as f64);
                    let gain = grains::cloud_gain(overlap, taper_now) as f32;
                    let pan = grains::balance(d.pan);
                    self.cloud.add(Grain {
                        position: if d.backwards { first + span } else { first },
                        step: if d.backwards { -speed } else { speed },
                        length: samples,
                        age: 0.0,
                        taper: taper_now,
                        gains: [gain * pan[0], gain * pan[1]],
                    });
                }
            }
            // A grain reaching past a point goes round as the playhead does, so that nothing
            // outside the points is heard.
            let [l, r] = self.cloud.next(|at, step| prepared.read(round(at), step));
            left[n] = l;
            right[n] = r;
        }
    }

    /// A note begins the playhead where the retrigger says, or where it is not playing; begun
    /// by its trigger, it waits for it.
    fn note_on(&mut self, first: bool) {
        if self.retrigger != Retrigger::Trigger {
            self.begin |= self.retrigger.restarts(first) || !self.playing;
        }
    }

    fn restart(&mut self) {
        self.begin = true;
    }

    fn ended(&mut self) {
        self.cloud.clear();
        self.playing = false;
    }
}

// ── The granulator ──

/// A granulator (Rory, 4 October 2026): grains of the sound going through it, read from a buffer
/// of the last seconds of it, the memory, a setting. Each grain begins the position back in the
/// buffer, and further by the position spread; it is held, as it begins, to where it can be read
/// whole: never so near now that it would read what has not come yet, nor so far back that the
/// buffer has forgotten it. Its pitch is moved in semitones. While the freeze is open nothing more
/// is taken into the buffer, so the grains play what it held. Mixed with the sound.
///
/// Global to begin with, as the reverb and echo are, so a patch does not quietly keep a buffer
/// for every voice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Granulator {
    /// Seconds of sound the buffer keeps, from 1 to [`Granulator::MOST_MEMORY`].
    pub memory: f64,
    /// The most grains that sound at once.
    pub most_grains: usize,
    pub position: f32,
    pub pitch: f32,
    pub freeze: f32,
    pub mix: f32,
    pub rests: GrainRests,
}

impl Granulator {
    pub const AUDIO: usize = 0;
    pub const POSITION: usize = 1;
    pub const PITCH: usize = 2;
    pub const FREEZE: usize = 3;
    pub const MIX: usize = 4;
    pub const DENSITY: usize = 5;
    pub const LENGTH: usize = 6;
    pub const REGULARITY: usize = 7;
    pub const TAPER: usize = 8;
    pub const POSITION_SPREAD: usize = 9;
    pub const PITCH_SPREAD: usize = 10;
    pub const PAN_SPREAD: usize = 11;
    pub const REVERSE: usize = 12;
    pub const MOST_MEMORY: f64 = 30.0;
}

impl Default for Granulator {
    fn default() -> Self {
        Self {
            memory: 8.0,
            most_grains: MOST_GRAINS,
            position: 0.1,
            pitch: 0.0,
            freeze: 0.0,
            mix: 0.5,
            rests: GrainRests::default(),
        }
    }
}

/// Samples the granulator's buffer keeps.
fn buffer_samples(memory: f64, config: &EngineConfig) -> usize {
    (memory * config.sample_rate).ceil() as usize + 8
}

impl ModuleSpec for Granulator {
    fn name(&self) -> &'static str {
        "granulator"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "memory",
                value: SettingValue::Number {
                    value: self.memory,
                    unit: "seconds",
                },
            },
            grain_limit(self.most_grains),
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "memory" => match change.number()? {
                seconds if (1.0..=Self::MOST_MEMORY).contains(&seconds) => changed.memory = seconds,
                _ => return Err(EditError::OutOfRange),
            },
            "grain limit" => changed.most_grains = grain_limit_chosen(change)?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        let mut inputs = vec![
            Input::audio("audio"),
            Input::parameter("position", self.position, Combines::Adds)
                .unit("seconds")
                .range(0.0, self.memory as f32)
                .depth(0.0, 0.1)
                .nudged_by(0.01),
            Input::parameter("pitch", self.pitch, Combines::Adds)
                .unit("semitones")
                .depth(-1.0, 1.0)
                .nudged_by(1.0),
            Input::gate("freeze", self.freeze, Combines::Adds),
            Input::parameter("mix", self.mix, Combines::Adds),
        ];
        inputs.extend(grain_inputs(&self.rests, true));
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let line = Line::storage_len(buffer_samples(self.memory, config)) * size_of::<f32>();
        Each::<GranulatorVoice>::memory(voices)
            + voices * 2 * line
            + cloud_memory(self.most_grains, voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let samples = buffer_samples(self.memory, config);
        let mut voice = 0;
        Each::build(numbering.count, || GranulatorVoice {
            random: {
                voice += 1;
                seed(numbering.number(voice - 1))
            },
            lines: [Line::new(samples), Line::new(samples)],
            sample_rate: config.sample_rate,
            cloud: Cloud::new(self.most_grains),
            births: Births::default(),
            freeze: Gate::default(),
            written: 0,
        })
    }
}

struct GranulatorVoice {
    lines: [Line; 2],
    sample_rate: f64,
    cloud: Cloud,
    births: Births,
    freeze: Gate,
    /// Samples taken into the buffer, the newest being the one before this.
    written: u64,
    random: u64,
}

/// Samples a grain keeps from the buffer's ends: the cubic's reach and one more.
const MARGIN: f64 = 3.0;

impl Voice for GranulatorVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type G = Granulator;
        let sound = inputs.stereo(G::AUDIO);
        let [position, pitch_in, freeze, mix, density, length, regularity, taper] = [
            G::POSITION,
            G::PITCH,
            G::FREEZE,
            G::MIX,
            G::DENSITY,
            G::LENGTH,
            G::REGULARITY,
            G::TAPER,
        ]
        .map(|port| inputs.mono(port));
        let [spread, pitch_spread, pan_spread, reverse] =
            [G::POSITION_SPREAD, G::PITCH_SPREAD, G::PAN_SPREAD, G::REVERSE]
                .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        let kept = f64::from(self.lines[0].longest());
        for n in 0..left.len() {
            let (x, y) = (sound[0][n], sound[1][n]);
            self.freeze.hear(freeze[n]);
            let frozen = self.freeze.open;
            if !frozen {
                self.lines[0].push(if x.is_finite() { x } else { 0.0 });
                self.lines[1].push(if y.is_finite() { y } else { 0.0 });
                self.written += 1;
            }
            // Where the newest sample is, counting from the first ever taken.
            let newest = self.written as f64 - 1.0;
            let density = number(density[n], 20.0).max(0.01);
            let random = &mut self.random;
            if self.written > 0
                && self.births.tick(density, number(regularity[n], 0.0), self.sample_rate, || {
                    uniform(random)
                })
            {
                let d = drawn(random, spread[n], pitch_spread[n], pan_spread[n], reverse[n]);
                let speed = pitch::exp2((number(pitch_in[n], 0.0) + d.semitones) / 12.0);
                let seconds = number(length[n], 0.1).max(0.0);
                let samples = (seconds * self.sample_rate).min(kept / 2.0);
                let span = speed * samples;
                // How far back it may begin. It reads from `back` behind the newest as it begins,
                // forward `span` over `samples` while the buffer moves on one a sample, or the
                // same stretch backwards from its far end; it must neither reach what has not come
                // yet nor what the buffer has let go.
                let (nearest, furthest) = if d.backwards || frozen {
                    let furthest = if frozen { kept } else { kept - samples };
                    (span, furthest)
                } else {
                    ((span - samples).max(0.0), kept - (samples - span).max(0.0))
                };
                let (nearest, furthest) = (nearest + MARGIN, furthest - MARGIN);
                // Not before the first sample ever taken, either.
                let furthest = furthest.min(newest - span);
                let back = (number(position[n], 0.1) + d.later) * self.sample_rate;
                let back = back.min(furthest).max(nearest);
                let start = newest - back;
                let overlap = (density * seconds).min(self.cloud.most() as f64);
                let taper = number(taper[n], 1.0).clamp(0.0, 1.0);
                let gain = grains::cloud_gain(overlap, taper) as f32;
                let pan = grains::balance(d.pan);
                self.cloud.add(Grain {
                    position: if d.backwards { start + span } else { start },
                    step: if d.backwards { -speed } else { speed },
                    length: samples,
                    age: 0.0,
                    taper,
                    gains: [gain * pan[0], gain * pan[1]],
                });
            }
            let lines = &self.lines;
            let [l, r] = self.cloud.next(|at, _| {
                let delay = newest - at;
                [lines[0].read_far(delay), lines[1].read_far(delay)]
            });
            let wet = number(mix[n], 0.5).clamp(0.0, 1.0) as f32;
            left[n] = x + wet * (l - x);
            right[n] = y + wet * (r - y);
        }
    }

    fn ended(&mut self) {
        for line in &mut self.lines {
            line.clear();
        }
        self.cloud.clear();
        self.written = 0;
        self.births.restart();
    }
}
