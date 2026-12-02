//! The granular oscillator: grains of a sample, short stretches each faded in and out by a
//! window, overlapped, read from about a playhead that moves through the sample. In the cloud,
//! grains begin at a density, each its length long, read at the note's pitch as a sampler reads.
//! Pitch synchronous, a grain begins once every period of the note, periods of the recording long,
//! about the recording's own period marks: PSOLA, which plays a voice at any note with its
//! formants where they were, for vocal leads and sampling alike.
//!
//! It is per voice, and does not hold its voice. Its sample is kept, found, and embedded as the
//! sampler's is, and read through calmsynth_dsp::sample, so no grain aliases. The cloud, the
//! births, the window, the marks, and PSOLA are calmsynth_dsp::grains; what it shares with the
//! granulator, the effect that reads grains of live sound, is crate::modules::granular.
//!
//! A cloud repeats at its density whatever the key where every grain is the same stretch begun
//! a fixed time after the last (a scan of 0 and a regularity of 1): a pitch of its own. A sub at
//! a density of 640 so becomes a constant offset of about -0.56 with lines at 640 Hz, and grains
//! dropped past the limit make a pattern that pulls the pitch. A constant offset is not taken
//! out; a DC blocker after it does that.
//!
//! Tested in testing/tests/granular.rs: the cloud at the sample's pitch and level, nothing
//! outside the points heard, the grain limit, an empty one silent, pitch synchronous moving the
//! pitch and keeping the formant and loudness, the formant moving the formant alone, long grains
//! keeping the note's harmonics near the recording's, both modes the same whatever the blocks with
//! every spread and rests moved, to the bit, and an embedded sample saved and loaded whole; the
//! grains themselves in dsp/src/grains.rs.
//!
//! Open: marks are looked for from 50 to 1500 Hz, so a sub below 50 Hz is unpitched and plays as
//! noise grains. A grain output for logic to follow; the formant following the keys by a share,
//! as a voice's does a little.

use std::sync::{Arc, OnceLock};

use calmsynth_dsp::grains::{self, Births, Cloud, Grain, MOST_GRAINS, Marks};
use calmsynth_dsp::pitch;
use calmsynth_dsp::sample::Prepared;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::modules::Retrigger;
use crate::modules::random::{draw, seed};
use crate::samples::{CarriedSample, SampleAudio, SampleReference};
use crate::settings::{Setting, SettingChange, SettingValue, options};

use crate::modules::granular::*;

/// A sample prepared for grains: for reading at any speed, and its marks for PSOLA.
#[derive(Debug)]
pub(crate) struct Source {
    prepared: Prepared,
    marks: Marks,
}

/// A granular oscillator: grains of a sample, overlapped.
///
/// A playhead moves through the sample from the position, at the scan, 1 being as it was
/// recorded, 0 standing still, and below 0 backwards, between the start and end points, round
/// from the end point to the start point and from the start back to the end; each grain's
/// beginning, and every frame a grain reads, are brought round between them too, so nothing
/// outside them is heard, and a grain running past the end goes on from the start at once with no
/// crossfade but its own window.
///
/// In the cloud, grains begin at the density, each its length long, read from the playhead at
/// the pitch, the sample sounding as it was recorded at its root key as a sampler's does; the
/// cloud is kept at the sample's level whatever the density and length ([`grains::cloud_gain`]).
/// Pitch synchronous, a grain begins once for every period of the note, the periods input's
/// periods of the recording about the mark nearest the playhead, read at the recording's own
/// speed moved by the formant: at 2, PSOLA, which plays a voice at any note with its formants
/// where they were, as loud on every key ([`grains::pulse_gain`]); fewer, towards a buzzy pulse,
/// and many, a sieve keeping the note's harmonics near the recording's own ([`grains::pulse`]).
/// Where the recording has no pitch, grains of noise overlapping by half. Its window is always
/// Hann's, as its gain and its giving the recording back rest on it, so the taper is the cloud's
/// alone.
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
    /// What the pitch spread is quantized to.
    pub quantize: Quantize,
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
    pub const POSITION: usize = 3;
    pub const START: usize = 4;
    pub const END: usize = 5;
    pub const SCAN: usize = 6;
    pub const FORMANT: usize = 7;
    pub const PERIODS: usize = 8;
    pub const DENSITY: usize = 9;
    pub const LENGTH: usize = 10;
    pub const REGULARITY: usize = 11;
    pub const TAPER: usize = 12;
    pub const POSITION_SPREAD: usize = 13;
    pub const PITCH_SPREAD: usize = 14;
    pub const PAN_SPREAD: usize = 15;
    pub const REVERSE: usize = 16;
    /// The trigger, used where the retrigger is every trigger.
    pub const TRIGGER: usize = 17;

    /// One with no sample, which is silent.
    pub fn empty() -> Self {
        Self {
            reference: SampleReference { name: "no sample".into(), ..SampleReference::default() },
            audio: None,
            embedded: false,
            changed: false,
            root: 60,
            tracking: 1.0,
            synchronous: false,
            retrigger: Retrigger::EveryNote,
            most_grains: MOST_GRAINS,
            quantize: Quantize::default(),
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
        self.reference = SampleReference { hash: Some(audio.hash), ..reference };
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
                let mean: Vec<f32> =
                    (0..frames).map(|n| channels.iter().map(|c| c[n]).sum::<f32>() / channels.len() as f32).collect();
                let marks = Marks::find(&mean, audio.rate);
                Some(Arc::new(Source { prepared, marks }))
            })
            .clone()
    }
}

impl ModuleSpec for GranularOscillator {
    fn name(&self) -> &'static str {
        "granular"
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
                value: SettingValue::Choice { chosen: usize::from(self.synchronous), options: MODES },
            },
            Setting { category: "", name: "root key", value: SettingValue::Key { value: self.root } },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Number { value: self.tracking, unit: "" },
            },
            Setting {
                category: "",
                name: "retrigger",
                value: SettingValue::Choice {
                    chosen: self.retrigger.source_choice(),
                    options: options::SOURCE_RETRIGGERS,
                },
            },
            Setting { category: "", name: "embedded", value: SettingValue::Switch(self.embedded) },
        ];
        // Pitch synchronous grains of many periods overlap as many, so the limit is both modes'.
        settings.insert(2, grain_limit(self.most_grains));
        settings.extend(self.quantize.settings());
        settings
    }

    fn unused_settings_resting(&self, rests: &[f32]) -> Vec<&'static str> {
        self.quantize.unreached(rests.get(Self::PITCH_SPREAD).copied().unwrap_or(self.rests.pitch_spread))
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        if let Some(quantize) = self.quantize.with_setting(name, change) {
            changed.quantize = quantize?;
            return Ok(Arc::new(changed));
        }
        match name {
            "sample" => match change {
                SettingChange::Sample(sample) => {
                    changed.take(sample.audio.clone(), sample.reference.clone(), sample.fresh)
                }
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

    fn own_inputs(&self) -> Vec<Input> {
        let cloud = !self.synchronous;
        let mut inputs = vec![
            Input::pitch("pitch", self.pitch, self.tracking),
            crate::tuned::ratio(crate::Signal::Stereo),
            crate::tuned::linear(crate::Signal::Stereo, true),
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
            Input::parameter("scan", self.scan, Combines::Adds).range(-4.0, 4.0).nudged_by(0.1),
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
        Each::<GranularVoice>::memory(voices) + cloud_memory(self.most_grains, voices) + self.retrigger.memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let source = self.source();
        // As the sampler's: the pitch reaches the module as hertz from the note tracked, and the
        // root tracked alike is where the sample plays as it was recorded.
        let reference = pitch::tracked(pitch::frequency_of_key(self.root), self.tracking);
        let per_hertz = source.as_ref().map_or(0.0, |s| s.prepared.rate() / config.sample_rate / reference);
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
            quantize: self.quantize,
            ratio: 1.0,
            phase: 1.0,
            travelled: 0.0,
            playing: false,
            begin: false,
        });
        self.retrigger.wrap(module, GranularOscillator::TRIGGER, numbering)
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
    quantize: Quantize,
    /// How far through the note's period, pitch synchronous: a pulse at each 1.
    phase: f64,
    /// The pitch the period begun last is at, pitch synchronous, as a share of the note's, as
    /// the pitch spread drew it.
    ratio: f64,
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
        let [position, scan, formant, periods, density, length, regularity, taper] =
            [G::POSITION, G::SCAN, G::FORMANT, G::PERIODS, G::DENSITY, G::LENGTH, G::REGULARITY, G::TAPER]
                .map(|port| inputs.mono(port));
        let [spread, pitch_spread, pan_spread, reverse] =
            [G::POSITION_SPREAD, G::PITCH_SPREAD, G::PAN_SPREAD, G::REVERSE].map(|port| inputs.mono(port));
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
                self.ratio = 1.0;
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
                    self.phase += note * self.ratio / self.sample_rate;
                }
                if self.phase >= 1.0 {
                    self.phase -= libm::floor(self.phase);
                    // The pitch spread moves each period on its own: the next pulse comes
                    // sooner or later, so the pitch wanders period by period, a rough or
                    // broken buzz rather than a chord, the formant where it was.
                    let d = drawn(&mut self.random, spread[n], pitch_spread[n], pan_spread[n], 0.0, &self.quantize);
                    self.ratio = pitch::exp2(d.semitones / 12.0);
                    let jitter = draw(&mut self.random);
                    let hop = self.sample_rate / (note * self.ratio).max(1.0);
                    let step = rate_ratio * pitch::exp2(number(formant[n], 0.0) / 12.0);
                    let at = round(playhead + d.later * rate);
                    // PSOLA's loudness holds a smooth spectrum's power; a narrow formant met by
                    // fewer harmonics at a higher note is quieter, as from a voice: a buzz with a
                    // formant at 880 Hz is within a dB from A1 to E3 and 4 dB down at A3 and A4.
                    // Longer grains keep only the harmonics the note shares with the recording: a
                    // 110 Hz buzz at E3 from 4 periods keeps 330, 660, and 990 Hz, an octave up,
                    // 3 dB louder at each doubling of the periods, 7.4 over PSOLA at 32; at D#3
                    // almost nothing is shared, 20 dB under PSOLA at 32. Past about 8 periods the
                    // loudness follows the interval to the recording, which a compressor after
                    // evens. At 0.5 periods the seventh harmonic is 23 dB louder against the whole.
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
                if self.births.tick(density, number(regularity[n], 0.0), self.sample_rate, || uniform(random)) {
                    let d = drawn(random, spread[n], pitch_spread[n], pan_spread[n], reverse[n], &self.quantize);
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
            // outside the points is heard. Each reads through the sampler's octave copies and
            // sinc, so none aliases.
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
