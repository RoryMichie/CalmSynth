//! The sampler: an oscillator that plays a sample, once from its start point to its end point,
//! or looping between its loop points with a crossfade. It reads at any pitch with nothing folding
//! back, through calmsynth_dsp::sample, which holds the reading, the loop, and its crossfade;
//! Catmull-Rom alone, as a wavetable is read, aliases once a sample is read faster than it was
//! recorded. It has a unison of up to 16 copies, the wavetable oscillator's (super::unison), and
//! gives out how long it has left, so that a patch can add that into an envelope's release.
//!
//! It is per voice. A one-shot that runs out is silent until a note begins it again; it does not
//! hold its voice, which is the envelopes' affair. With no sample, or its sample missing, it is
//! silent. How a sample is found, embedded, and supplied by the controller is in
//! docs/files/patchfile.md and docs/plugin/protocol.md.
//!
//! Tested in testing/tests/sampler.rs: the root key, an octave up, key tracking off, a one-shot
//! running out and a loop playing on, points and loops moved as it plays, samples chosen anew or
//! found again, points saved as settings, the remaining output, the start point, the unison in
//! both spread modes and the random start, all in any blocks, silence with no sample, and samples
//! embedded, found, missing, changed, and supplied by the controller; the reading, loops, and
//! crossfade themselves in dsp/src/sample.rs, whose ignored `reading_costs` prints what a read
//! costs at several speeds.
//!
//! Open: with an odd number of copies its flat and sharp sides alternate from the first detuned
//! pair the other way from the wavetable oscillator's, whose order is Vital's: its pair 1 has the
//! left flat, the wavetable's the left sharp; even numbers agree. Loop points found by ear and
//! arithmetic (a command moving the loop's end to where the audio best matches its start, by
//! normalised cross-correlation near where the player put it); a root found by the sample's
//! pitch, offered and not imposed; a sustain loop kept while the key is held and played through
//! on release, as `smpl` and SoundFont have; ping-pong and reverse; multisampling, perhaps as a
//! module of its own; the sample made a wavetable a cycle at a time. Embedded audio is kept as
//! 32-bit floats through zlib, which saves little, as their low bytes are noise: at the file's
//! depth, each sample less the one before, bytes split into planes before zlib, would be lossless
//! and smaller, and FLAC's prediction smaller still. REAPER keeps a plugin's state in its undo
//! history, so a large embedded sample may make undo heavy; not yet measured.

use std::sync::{Arc, OnceLock};

use calmsynth_dsp::pitch;
use calmsynth_dsp::sample::{Likeness, Loop, Prepared};

use super::unison::{SPREAD_MODES_IN_ORDER, SpreadMode, places};
use crate::document::EditError;
use crate::module::Each;
use crate::module::{
    Combines, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::modules::Retrigger;
use crate::modules::random::{draw, seed};
use crate::samples::{CarriedSample, SampleAudio, SampleChange, SampleReference};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// An oscillator that plays a sample: once, or looping, from its start point to its end point, a
/// loop between its loop points with a crossfade.
///
/// Its pitch is in semitones, as the other oscillators' is, and its speed follows it: at a key
/// tracking of 1, the sample plays as it was recorded at its root key and a semitone faster for
/// each key above; at 0, as it was recorded whatever the key; between, the key moves it by that
/// share. The speed is (note / root)^tracking 2^(pitch / 12), times the sample's rate over the
/// host's. Where the pitch's two channels differ, each unison copy on a side takes that side's
/// speed, and the middle copy of an odd unison, read once for both sides, the left's. There is no
/// reverse: the speed's sign is ignored.
///
/// It reads the sample through [`Prepared`], which keeps what would fold back out at any speed.
/// Its points are inputs, in seconds from the sample's start: the
/// start point is taken when a note begins it, and the end point, the loop's, and the crossfade
/// as it plays, so that they may move; the crossfade is worked out as it plays for that. The
/// points are fractions of a frame, not rounded, so that a slow sweep moves smoothly; as 32-bit
/// inputs they are within a fifth of a frame at 48 kHz for a minute of sample, and within three
/// frames at ten minutes. A one-shot sample that runs out is silent until the next note begins
/// it; it does not hold its voice. Its remaining output gives the seconds left at the speed it is
/// playing, the longest of any copy, and nothing where it loops or is silent: added into a
/// release, it ends the voice exactly with the sample whatever the note.
///
/// Its sample is kept by reference, where it was found, and in a saved patch by its paths and
/// hash, unless it is embedded. Without its audio, it is silent.
#[derive(Clone, Debug)]
pub struct Sampler {
    pub reference: SampleReference,
    pub audio: Option<Arc<SampleAudio>>,
    /// The key the sample sounds at as it was recorded, as MIDI numbers keys.
    pub root: u8,
    /// How far the speed follows the keyboard, from 0 to 1.
    pub tracking: f64,
    /// Where the pitch rests, in semitones.
    pub pitch: f32,
    pub looping: bool,
    /// Where it starts and ends, and where its loop does, in seconds from the sample's start, as
    /// the inputs rest, each held within the sample as it plays.
    pub start: f32,
    pub end: f32,
    pub loop_start: f32,
    pub loop_end: f32,
    /// Seconds over which the loop's end fades into what comes before its start.
    pub crossfade: f32,
    pub retrigger: Retrigger,
    /// Whether a saved patch carries the audio itself, not only where it was found.
    pub embedded: bool,
    /// Whether the sample found again is not the one the patch was made with, by its hash.
    pub changed: bool,
    /// How many copies play, from 1 to [`MOST_COPIES`], detuned and spread as the wavetable
    /// oscillator's are.
    pub unison: usize,
    /// How the copies between are spaced out towards the outermost; Vital's is 1.5.
    pub detune_power: f64,
    /// Where the detune, blend, and spread rest.
    pub detune: f32,
    pub blend: f32,
    pub spread: f32,
    /// How the copies are placed between the channels, as the wavetable oscillator's are.
    pub spread_mode: SpreadMode,
    /// Seconds within which each copy starts a note later than the start point, at random:
    /// the wavetable's random phase, for a sample, but later only, as a sample has nothing before
    /// its start to go to. Each voice draws from a stream of its own, so the draws are the same
    /// whatever the host's blocks.
    pub random_start: f64,
    /// How it reads between frames: 0 through a sinc, 1 in a line, 2 through a cubic.
    pub reading: usize,
    /// The sample as prepared, made when the module is first built.
    prepared: OnceLock<Option<Arc<Prepared>>>,
}

impl Sampler {
    /// The pitch.
    pub const PITCH: usize = 0;
    /// Where a note starts.
    pub const START: usize = 3;
    /// Where a one-shot ends.
    pub const END: usize = 4;
    /// Where the loop goes back to.
    pub const LOOP_START: usize = 5;
    /// Where the loop goes back from.
    pub const LOOP_END: usize = 6;
    /// Seconds over which the loop's end fades into what comes before its start.
    pub const CROSSFADE: usize = 7;
    /// How far the outermost copies are detuned, in semitones.
    pub const DETUNE: usize = 8;
    /// How much of the middle pair against the rest.
    pub const BLEND: usize = 9;
    /// How far the copies are spread between the channels.
    pub const SPREAD: usize = 10;
    /// The trigger, used where the retrigger is every trigger.
    pub const TRIGGER: usize = 11;
    /// How far each copy reads ahead of or behind where it is, in cycles of its pitch.
    pub const PHASE: usize = 12;
    /// The points' inputs, whose rests a newly chosen sample sets.
    pub const POINTS: [usize; 5] = [Self::START, Self::END, Self::LOOP_START, Self::LOOP_END, Self::CROSSFADE];
    /// The sound.
    pub const AUDIO: usize = 0;
    /// The seconds left.
    pub const REMAINING: usize = 1;
    /// The most seconds the remaining output gives out.
    pub const LONGEST: f32 = 600.0;

    /// A sampler with no sample, which is silent.
    pub fn empty() -> Self {
        Self {
            reference: SampleReference { name: "no sample".into(), ..SampleReference::default() },
            audio: None,
            root: 60,
            tracking: 1.0,
            pitch: 0.0,
            looping: false,
            start: 0.0,
            end: 0.0,
            loop_start: 0.0,
            loop_end: 0.0,
            crossfade: 0.0,
            retrigger: Retrigger::EveryNote,
            embedded: false,
            changed: false,
            unison: 1,
            detune_power: 1.5,
            detune: 0.2,
            blend: 0.8,
            spread: 1.0,
            spread_mode: SpreadMode::Sides,
            random_start: 0.0,
            reading: 0,
            prepared: OnceLock::new(),
        }
    }

    /// A sampler playing `audio`, found at `reference`, whole, from what its file says.
    pub fn playing(audio: Arc<SampleAudio>, reference: SampleReference) -> Self {
        let mut sampler = Self::empty();
        sampler.take(Some(audio), reference, true);
        sampler
    }

    /// Takes a sample: newly chosen, its root, loop, and points from it (a WAV's `smpl` chunk
    /// gives the root and first loop; failing it, C4 and the loop the whole sample); found again,
    /// only the audio and where it was found; not found, where it was, and silence.
    fn take(&mut self, audio: Option<Arc<SampleAudio>>, reference: SampleReference, fresh: bool) {
        self.prepared = OnceLock::new();
        self.changed = false;
        let Some(audio) = audio else {
            self.reference = reference;
            self.audio = None;
            return;
        };
        if fresh {
            self.changed = false;
        } else if let Some(expected) = reference.hash.or(self.reference.hash) {
            // Found again, but not the audio the patch was made with: its file has been
            // changed since, which the player is told once.
            self.changed = expected != audio.hash;
        }
        if fresh {
            let seconds = audio.seconds();
            self.root = audio.root.unwrap_or(60);
            self.start = 0.0;
            self.end = seconds as f32;
            let (loop_start, loop_end) = audio
                .looped
                .map_or((0.0, seconds), |(start, end)| (start as f64 / audio.rate, end as f64 / audio.rate));
            self.loop_start = loop_start as f32;
            self.loop_end = loop_end as f32;
            self.crossfade = 0.0;
            self.looping = audio.looped.is_some();
        }
        self.reference = SampleReference { hash: Some(audio.hash), ..reference };
        self.audio = Some(audio);
    }

    /// The sample prepared, made once.
    fn prepared(&self) -> Option<Arc<Prepared>> {
        self.prepared
            .get_or_init(|| {
                let audio = self.audio.as_ref()?;
                let channels: Vec<&[f32]> = audio.channels.iter().map(Vec::as_slice).collect();
                Some(Arc::new(Prepared::new(&channels, audio.rate)))
            })
            .clone()
    }
}

impl ModuleSpec for Sampler {
    fn with_sample_playing(&self, change: &SampleChange) -> Option<(Arc<dyn ModuleSpec>, Arc<Prepared>)> {
        if change.fresh || self.audio.is_none() || change.audio.is_none() {
            return None;
        }
        let mut sampler = self.clone();
        sampler.take(change.audio.clone(), change.reference.clone(), false);
        // What was made of the audio is how the patch now has it, and not a file found changed.
        sampler.changed = false;
        let prepared = sampler.prepared()?;
        Some((Arc::new(sampler), prepared))
    }

    fn name(&self) -> &'static str {
        "sampler"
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

    fn unused_settings(&self) -> Vec<&'static str> {
        // The curve spaces the copies between the outermost two, and one copy has no sides.
        match self.unison {
            1 => vec!["detune curve", "spread mode"],
            2 => vec!["detune curve"],
            _ => Vec::new(),
        }
    }

    fn settings(&self) -> Vec<Setting> {
        let seconds = |value: f64| SettingValue::Number { value, unit: "seconds" };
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
                name: "mode",
                value: SettingValue::Choice { chosen: usize::from(self.looping), options: options::SAMPLE_MODES },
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
            Setting {
                category: "",
                name: "unison",
                value: SettingValue::Whole { value: self.unison as i64, least: 1, most: MOST_COPIES as i64 },
            },
            Setting {
                category: "",
                name: "detune curve",
                value: SettingValue::Number { value: self.detune_power, unit: "" },
            },
            Setting {
                category: "",
                name: "spread mode",
                value: SettingValue::Choice {
                    chosen: SPREAD_MODES_IN_ORDER.iter().position(|&mode| mode == self.spread_mode).unwrap_or(0),
                    options: options::SPREAD_MODES,
                },
            },
            Setting { category: "", name: "random start", value: seconds(self.random_start) },
            Setting { category: "", name: "embedded", value: SettingValue::Switch(self.embedded) },
            Setting {
                category: "",
                name: "reading",
                value: SettingValue::Choice { chosen: self.reading, options: options::SAMPLE_READINGS },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        let seconds = |change: &SettingChange| {
            let value = change.number()?;
            if value >= 0.0 && value.is_finite() { Ok(value) } else { Err(EditError::OutOfRange) }
        };
        match name {
            "sample" => match change {
                SettingChange::Sample(sample) => {
                    changed.take(sample.audio.clone(), sample.reference.clone(), sample.fresh)
                }
                _ => return Err(EditError::WrongKindOfValue),
            },
            "mode" => changed.looping = change.choice(options::SAMPLE_MODES)? == 1,
            "root key" => changed.root = change.whole(0, 127)? as u8,
            "key tracking" => changed.tracking = change.number()?,
            "retrigger" => {
                changed.retrigger = Retrigger::for_source(change.choice(options::SOURCE_RETRIGGERS)?);
            }
            "embedded" => changed.embedded = change.switch()?,
            "unison" => changed.unison = change.whole(1, MOST_COPIES as i64)? as usize,
            "detune curve" => changed.detune_power = change.number()?,
            "spread mode" => {
                changed.spread_mode = SPREAD_MODES_IN_ORDER[change.choice(options::SPREAD_MODES)?];
            }
            "random start" => changed.random_start = seconds(change)?,
            "reading" => changed.reading = change.choice(options::SAMPLE_READINGS)?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn forgets_rests(&self, name: &str, change: &SettingChange) -> Vec<usize> {
        match (name, change) {
            ("sample", SettingChange::Sample(sample)) if sample.fresh && sample.audio.is_some() => {
                Self::POINTS.to_vec()
            }
            _ => Vec::new(),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::pitch("pitch", self.pitch, self.tracking),
            crate::tuned::ratio(crate::Signal::Stereo),
            crate::tuned::linear(crate::Signal::Stereo, true),
            Input::parameter("start point", self.start, Combines::Adds)
                .unit("seconds")
                .range(0.0, 60.0)
                .depth(0.0, 0.1)
                .nudged_by(0.01),
            Input::parameter("end point", self.end, Combines::Adds)
                .unit("seconds")
                .range(0.0, 60.0)
                .depth(-0.1, 0.0)
                .nudged_by(0.01)
                .used(!self.looping),
            Input::parameter("loop start", self.loop_start, Combines::Adds)
                .unit("seconds")
                .range(0.0, 60.0)
                .depth(0.0, 0.1)
                .nudged_by(0.001)
                .used(self.looping),
            Input::parameter("loop end", self.loop_end, Combines::Adds)
                .unit("seconds")
                .range(0.0, 60.0)
                .depth(-0.1, 0.0)
                .nudged_by(0.001)
                .used(self.looping),
            Input::parameter("crossfade", self.crossfade, Combines::Adds)
                .unit("seconds")
                .depth(0.0, 0.05)
                .nudged_by(0.001)
                .used(self.looping),
            Input::parameter("detune", self.detune, Combines::Adds)
                .range(0.0, 12.0)
                .unit("semitones")
                .used(self.unison > 1),
            Input::parameter("blend", self.blend, Combines::Adds).used(self.unison > 2),
            Input::parameter("spread", self.spread, Combines::Adds).used(self.unison > 1),
            self.retrigger.input(),
            Input::audio("phase"),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio"), Output::mono("remaining", 0.0, Self::LONGEST).sound()]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<SamplerVoice>::memory(voices) + self.retrigger.memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let prepared = self.prepared();
        // The pitch reaches the module as hertz, from the note tracked by the key tracking; the
        // root tracked alike is where the sample plays as it was recorded.
        let reference = pitch::tracked(pitch::frequency_of_key(self.root), self.tracking);
        let per_hertz = prepared.as_ref().map_or(0.0, |p| p.rate() / config.sample_rate / reference);
        let copies = self.unison.clamp(1, MOST_COPIES);
        let bump = if copies % 2 == 0 { 1.0 } else { 0.0 };
        let power = self.detune_power;
        // Each pair's share of the way out, bent by the curve, as the wavetable's are.
        let outward = std::array::from_fn(|pair| {
            let t = (2.0 * pair as f64 + bump) / (copies.max(2) - 1) as f64;
            if power.abs() < 0.005 { t } else { libm::expm1(power * t) / libm::expm1(power) }
        });
        // Nothing is ever the NaN with every bit set, so every cache starts stale.
        const STALE: u32 = u32::MAX;
        let mut voice = 0;
        let module = Each::build(numbering.count, || SamplerVoice {
            random: {
                voice += 1;
                seed(numbering.seed(voice - 1))
            },
            random_frames: prepared.as_ref().map_or(0.0, |p| self.random_start * p.rate()),
            random_start: self.random_start,
            per_rate: 1.0 / config.sample_rate / reference,
            prepared: prepared.clone(),
            looping: self.looping,
            reading: self.reading,
            likeness: Likeness::default(),
            per_hertz,
            sample_rate: config.sample_rate,
            retrigger: self.retrigger,
            copies,
            outward,
            positions: [0.0; MOST_COPIES],
            running: [false; MOST_COPIES],
            ratios: [1.0; MOST_COPIES],
            detune_was: STALE,
            gains: [1.0; MOST_COPIES],
            spaced: self.spread_mode.spaces(copies),
            places: places(copies),
            staying: [1.0; MOST_COPIES],
            crossing: [0.0; MOST_COPIES],
            blend_was: STALE,
            spreading: (1.0, 0.0),
            spread_was: STALE,
            playing: false,
            begin: false,
        });
        self.retrigger.wrap(module, Sampler::TRIGGER, numbering)
    }
}

/// The most copies a sampler plays at once.
pub const MOST_COPIES: usize = 16;

/// One voice: a lane for each copy, pair by pair, left then right. With an odd number of copies
/// the first pair is the copy in the middle, one lane read once and heard in both channels.
struct SamplerVoice {
    prepared: Option<Arc<Prepared>>,
    /// What the speed and the random start are worked out from for a sample of any rate, kept
    /// for a sample taken while playing: the seconds a note may start late by, and the speed
    /// for each hertz and each frame a second of the sample.
    random_start: f64,
    per_rate: f64,
    looping: bool,
    /// How it reads between frames, as the module's `reading`.
    reading: usize,
    /// How alike the two stretches of the loop's crossfade are, for the loop as it is now.
    likeness: Likeness,
    /// The speed, in frames of the sample a sample, for each hertz the pitch gives.
    per_hertz: f64,
    sample_rate: f64,
    retrigger: Retrigger,
    copies: usize,
    outward: [f64; MOST_COPIES / 2],
    /// Where each lane is, in frames from the sample's start, and whether it plays.
    positions: [f64; MOST_COPIES],
    running: [bool; MOST_COPIES],
    /// Each lane's ratio to the voice's speed, and the detune it is for.
    ratios: [f64; MOST_COPIES],
    detune_was: u32,
    /// Each lane's gain, and the blend it is for.
    gains: [f32; MOST_COPIES],
    /// Whether the copies are spaced, each pair's place as a share of the spread, and, spaced,
    /// how much of each lane stays on its own side and how much crosses, gain and all.
    spaced: bool,
    places: [f32; MOST_COPIES / 2],
    staying: [f32; MOST_COPIES],
    crossing: [f32; MOST_COPIES],
    blend_was: u32,
    /// How much of each channel stays and how much of the other joins it, and the spread.
    spreading: (f32, f32),
    spread_was: u32,
    /// Whether any lane plays.
    playing: bool,
    /// Drawn from for each lane's start, and the frames within which it is drawn.
    random: u64,
    random_frames: f64,
    /// Set by a note that begins the sample, which it does at the next sample it makes.
    begin: bool,
}

impl SamplerVoice {
    fn lanes(&self) -> usize {
        2 * self.copies.div_ceil(2)
    }

    /// Works the ratios, gains, and spread out again where what they come from has changed:
    /// Vital's formulas, as the wavetable oscillator has them.
    fn keep_up(&mut self, detune: f32, blend: f32, spread: f32) {
        let odd = self.copies % 2 == 1;
        let pairs = self.copies.div_ceil(2);
        if detune.to_bits() != self.detune_was {
            self.detune_was = detune.to_bits();
            let detune = if detune.is_finite() { f64::from(detune) } else { 0.0 };
            for pair in 0..pairs {
                let ratio = pitch::semitones_from(1.0, self.outward[pair] * detune);
                // Outward pairs alternate which side is flat.
                let (left, right) = if odd && pair == 0 {
                    (1.0, 1.0)
                } else if (pair - usize::from(odd)) % 2 == 1 {
                    (ratio, 1.0 / ratio)
                } else {
                    (1.0 / ratio, ratio)
                };
                self.ratios[2 * pair] = left;
                self.ratios[2 * pair + 1] = right;
            }
        }
        let blend_changed = blend.to_bits() != self.blend_was;
        if blend_changed {
            self.blend_was = blend.to_bits();
            let lanes = self.lanes();
            if self.copies > 2 {
                let b = if blend.is_finite() { blend.clamp(0.0, 1.0) } else { 0.0 };
                let middle = 1.0 - 0.6 * b;
                let rest = 0.6 * (1.0 - (1.0 - b) * (1.0 - b));
                let g = 1.0 / (middle * middle + rest * rest * (pairs - 1) as f32).sqrt();
                for lane in 0..lanes {
                    self.gains[lane] = g * if lane < 2 { middle } else { rest };
                }
            } else {
                self.gains[..lanes].fill(1.0);
            }
        }
        let spread_changed = spread.to_bits() != self.spread_was;
        // A full spread leaves the channels exactly as they are, where cos(pi / 2) in floating
        // point is not quite nothing.
        let spreading = |s: f32| {
            if s >= 1.0 {
                (1.0, 0.0)
            } else {
                let angle = core::f64::consts::FRAC_PI_2 * f64::from(1.0 + s) / 2.0;
                (libm::sin(angle) as f32, libm::cos(angle) as f32)
            }
        };
        let s = if spread.is_finite() { spread.clamp(0.0, 1.0) } else { 1.0 };
        if spread_changed {
            self.spread_was = spread.to_bits();
            // Spaced, each pair is spread by its own place below, and the sides are left be.
            if !self.spaced {
                self.spreading = spreading(s);
            }
        }
        // Spaced, a pair at place w is spread as the sides are by the spread times w.
        if self.spaced && (blend_changed || spread_changed) {
            for pair in 0..pairs {
                let (stay, cross) = spreading(s * self.places[pair]);
                for lane in [2 * pair, 2 * pair + 1] {
                    self.staying[lane] = self.gains[lane] * stay;
                    self.crossing[lane] = self.gains[lane] * cross;
                }
            }
        }
    }
}

impl Voice for SamplerVoice {
    /// The sample in place of the one being played: each copy reads on from the frame it was
    /// at, held within the new sample as its points are, as it plays; the speed and the random
    /// start are worked out again, the new sample's rate being its own. What is known of the
    /// loop's crossfade was the old sample's, and is found again.
    fn take_sample(&mut self, sample: &Arc<Prepared>, was: &mut dyn FnMut(Arc<Prepared>)) {
        self.per_hertz = sample.rate() * self.per_rate;
        self.random_frames = self.random_start * sample.rate();
        self.likeness = Likeness::default();
        // Where each copy is, is a time: in a sample of another rate, another frame.
        if let Some(before) = self.prepared.as_ref().filter(|before| before.rate() != sample.rate()) {
            let ratio = sample.rate() / before.rate();
            self.positions.iter_mut().for_each(|position| *position *= ratio);
        }
        if let Some(before) = self.prepared.replace(sample.clone()) {
            was(before);
        }
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let hertz = inputs.stereo(Sampler::PITCH);
        let start = inputs.mono(Sampler::START);
        let end = inputs.mono(Sampler::END);
        let loop_start = inputs.mono(Sampler::LOOP_START);
        let loop_end = inputs.mono(Sampler::LOOP_END);
        let crossfade = inputs.mono(Sampler::CROSSFADE);
        let detune = inputs.mono(Sampler::DETUNE);
        let blend = inputs.mono(Sampler::BLEND);
        let spread = inputs.mono(Sampler::SPREAD);
        let phase = inputs.stereo(Sampler::PHASE);
        // A cycle of the pitch, in frames of the sample, is the same at any pitch.
        let per_cycle = self.per_hertz * self.sample_rate;
        let [left, right] = outputs.stereo(Sampler::AUDIO);
        let Some(prepared) = self.prepared.clone() else {
            left.fill(0.0);
            right.fill(0.0);
            outputs.mono(Sampler::REMAINING).fill(0.0);
            return;
        };
        let lanes = self.lanes();
        let odd = self.copies % 2 == 1;
        let mut remaining = [0.0f32; crate::module::CHUNK];
        let (rate, frames) = (prepared.rate(), prepared.frames());
        // Seconds as frames of the sample, held within it; nothing not a number is its start.
        let frame = |seconds: f32| {
            let at = f64::from(seconds) * rate;
            if at.is_nan() { 0.0 } else { at.clamp(0.0, frames) }
        };
        for n in 0..left.len() {
            self.keep_up(detune[n], blend[n], spread[n]);
            let end = frame(end[n]);
            let looped = self.looping.then(|| {
                let crossfade = f64::from(crossfade[n]) * rate;
                Loop::held(frame(loop_start[n]), frame(loop_end[n]), crossfade, frames)
            });
            if self.begin {
                self.begin = false;
                let start = frame(start[n]);
                self.playing = false;
                for lane in 0..lanes {
                    let later = if self.random_frames > 0.0 {
                        (draw(&mut self.random) + 1.0) / 2.0 * self.random_frames
                    } else {
                        0.0
                    };
                    self.positions[lane] = start + later;
                    self.running[lane] = looped.is_some() || self.positions[lane] < end;
                    self.playing |= self.running[lane];
                }
                // The copy in the middle is one copy, read by its left lane.
                if odd {
                    self.positions[1] = self.positions[0];
                }
            }
            if !self.playing {
                left[n] = 0.0;
                right[n] = 0.0;
                remaining[n] = 0.0;
                continue;
            }
            let likeness = looped.as_ref().map_or(1.0, |l| self.likeness.of(&prepared, l));
            let mut sides = [0.0f32; 2];
            let mut longest = 0.0f64;
            let mut any = false;
            for lane in 0..lanes {
                // The copy in the middle is read once, by its left lane, for both channels.
                if odd && lane == 1 {
                    continue;
                }
                if !self.running[lane] {
                    continue;
                }
                let side = lane % 2;
                let speed = f64::from(hertz[side][n]) * self.per_hertz * self.ratios[lane];
                let speed = if speed.is_finite() { speed } else { 0.0 };
                // Read where the phase moves it to, round the loop where it moves past either end.
                let shift = f64::from(phase[side][n]) * per_cycle;
                let mut at = self.positions[lane] + if shift.is_finite() { shift } else { 0.0 };
                if let Some(looped) = &looped
                    && shift != 0.0
                {
                    if at >= looped.end {
                        at = looped.start + (at - looped.start) % looped.length();
                    } else if at < looped.start && self.positions[lane] >= looped.start {
                        at = looped.end - (looped.start - at) % looped.length();
                    }
                }
                let at = at.clamp(0.0, frames);
                let [l, r] = match &looped {
                    _ if self.reading == 1 => prepared.read_line(at, looped.as_ref()),
                    _ if self.reading == 2 => prepared.read_cubic(at, looped.as_ref()),
                    Some(looped) => prepared.read_looped(at, speed, looped, likeness),
                    None => prepared.read(at, speed),
                };
                if self.spaced {
                    // Each channel of the middle copy, and each other lane's, partly crosses.
                    let (stay, cross) = (self.staying[lane], self.crossing[lane]);
                    if odd && lane == 0 {
                        sides[0] += stay * l + cross * r;
                        sides[1] += stay * r + cross * l;
                    } else {
                        let sample = if side == 0 { l } else { r };
                        sides[side] += stay * sample;
                        sides[1 - side] += cross * sample;
                    }
                } else {
                    let gain = self.gains[lane];
                    if odd && lane == 0 {
                        sides[0] += gain * l;
                        sides[1] += gain * r;
                    } else {
                        sides[side] += gain * if side == 0 { l } else { r };
                    }
                }
                let ended = prepared.advance(&mut self.positions[lane], speed, end, looped.as_ref());
                self.running[lane] = !ended;
                if !ended {
                    any = true;
                    if looped.is_none() {
                        let seconds = prepared.remaining(self.positions[lane], speed, end, self.sample_rate);
                        longest = longest.max(seconds);
                    }
                }
            }
            self.playing = any;
            let (stay, cross) = self.spreading;
            left[n] = sides[0] * stay + sides[1] * cross;
            right[n] = sides[1] * stay + sides[0] * cross;
            remaining[n] = (longest as f32).min(Sampler::LONGEST);
        }
        let span = left.len();
        outputs.mono(Sampler::REMAINING).copy_from_slice(&remaining[..span]);
    }

    /// A note begins the sample where the retrigger says, or where it is not playing; a sampler
    /// begun by its trigger waits for it.
    fn note_on(&mut self, first: bool) {
        if self.retrigger != Retrigger::Trigger {
            self.begin |= self.retrigger.restarts(first) || !self.playing;
        }
    }

    fn restart(&mut self) {
        self.begin = true;
    }

    /// Begun by its trigger, a one-shot sample holds its voice while it plays, so that one
    /// begun as the voice's envelope ends, such as a key's release, is heard to its end.
    fn holds(&self) -> bool {
        self.retrigger == Retrigger::Trigger && !self.looping && (self.playing || self.begin)
    }

    /// Begun by its trigger, a voice let go is silent until its trigger opens again, as no note
    /// begins it.
    fn ended(&mut self) {
        if self.retrigger == Retrigger::Trigger {
            self.playing = false;
            self.begin = false;
        }
    }
}
