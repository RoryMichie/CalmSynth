//! The sampler.

use std::sync::{Arc, OnceLock};

use calmsynth_dsp::pitch;
use calmsynth_dsp::sample::{Loop, Prepared, Region};

use super::Retrigger;
use super::random::{draw, seed};
use crate::document::EditError;
use crate::module::{
    Combines, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::module::Each;
use crate::samples::{CarriedSample, SampleAudio, SampleReference};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// An oscillator that plays a sample (Rory's idea, 30 September 2026): once, or looping, from
/// its start point to its end point, a loop between its loop points with a crossfade baked in.
///
/// Its pitch is in semitones, as the other oscillators' is, and its speed follows it: at a key
/// tracking of 1, the sample plays as it was recorded at its root key and a semitone faster for
/// each key above; at 0, as it was recorded whatever the key; between, the key moves it by that
/// share. The speed is (note / root)^tracking 2^(pitch / 12), times the sample's rate over the
/// host's; where the pitch's two channels differ, the left sets the speed.
///
/// It reads the sample through [`Prepared`], which keeps what would fold back out at any speed.
/// The start offset, in seconds after the start point, is taken when a note begins it. A
/// one-shot sample that runs out is silent until the next note begins it; it does not hold its
/// voice, which is the envelopes' affair (Rory, 30 September 2026). Its remaining output gives
/// the seconds left at the speed it is playing, for an envelope's release to add, and nothing
/// where it loops or is silent.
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
    /// Where it starts and ends, and where its loop does, in seconds from the sample's start;
    /// each held within the sample, the loop within the start and end.
    pub start: f64,
    pub end: f64,
    pub loop_start: f64,
    pub loop_end: f64,
    /// Seconds over which the loop's end fades into what comes before its start.
    pub crossfade: f64,
    pub retrigger: Retrigger,
    /// Whether a saved patch carries the audio itself, not only where it was found.
    pub embedded: bool,
    /// Where the start offset rests, in seconds.
    pub offset: f32,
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
    /// Seconds within which each copy starts a note later than the start offset, at random:
    /// the wavetable's random phase, for a sample. Each voice draws from a stream of its own,
    /// so the draws are the same whatever the host's blocks.
    pub random_start: f64,
    /// The sample as prepared for the points above, made when the module is first built.
    prepared: OnceLock<Option<Arc<Prepared>>>,
}

impl Sampler {
    /// The pitch.
    pub const PITCH: usize = 0;
    /// The start offset, in seconds after the start point.
    pub const OFFSET: usize = 1;
    /// How far the outermost copies are detuned, in semitones.
    pub const DETUNE: usize = 2;
    /// How much of the middle pair against the rest.
    pub const BLEND: usize = 3;
    /// How far the copies are spread between the channels.
    pub const SPREAD: usize = 4;
    /// The sound.
    pub const AUDIO: usize = 0;
    /// The seconds left.
    pub const REMAINING: usize = 1;
    /// The most seconds the remaining output gives out.
    pub const LONGEST: f32 = 600.0;

    /// A sampler with no sample, which is silent.
    pub fn empty() -> Self {
        Self {
            reference: SampleReference {
                name: "no sample".into(),
                ..SampleReference::default()
            },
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
            offset: 0.0,
            changed: false,
            unison: 1,
            detune_power: 1.5,
            detune: 0.2,
            blend: 0.8,
            spread: 1.0,
            random_start: 0.0,
            prepared: OnceLock::new(),
        }
    }

    /// A sampler playing `audio`, found at `reference`, whole, from what its file says.
    pub fn playing(audio: Arc<SampleAudio>, reference: SampleReference) -> Self {
        let mut sampler = Self::empty();
        sampler.take(Some(audio), reference, true);
        sampler
    }

    /// Takes a sample: newly chosen, its root, loop, and points from it; found again, only the
    /// audio and where it was found; not found, where it was, and silence.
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
            self.end = seconds;
            let (loop_start, loop_end) = audio.looped.map_or((0.0, seconds), |(start, end)| {
                (start as f64 / audio.rate, end as f64 / audio.rate)
            });
            self.loop_start = loop_start;
            self.loop_end = loop_end;
            self.looping = audio.looped.is_some();
        }
        self.reference = SampleReference {
            hash: Some(audio.hash),
            ..reference
        };
        self.audio = Some(audio);
    }

    /// The sample prepared for its points, made once.
    fn prepared(&self) -> Option<Arc<Prepared>> {
        self.prepared
            .get_or_init(|| {
                let audio = self.audio.as_ref()?;
                let frame = |seconds: f64| {
                    let frames = (seconds.max(0.0) * audio.rate).round();
                    (frames as usize).min(audio.frames())
                };
                let (start, end) = (frame(self.start), frame(self.end));
                let region = Region {
                    start,
                    end,
                    looped: self.looping.then(|| Loop {
                        start: frame(self.loop_start),
                        end: frame(self.loop_end),
                        crossfade: frame(self.crossfade),
                    }),
                };
                let channels: Vec<&[f32]> = audio.channels.iter().map(Vec::as_slice).collect();
                Some(Arc::new(Prepared::new(&channels, audio.rate, region)))
            })
            .clone()
    }
}

impl ModuleSpec for Sampler {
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

    fn settings(&self) -> Vec<Setting> {
        let seconds = |value: f64| SettingValue::Number {
            value,
            unit: "seconds",
        };
        vec![
            Setting {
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
                name: "mode",
                value: SettingValue::Choice {
                    chosen: usize::from(self.looping),
                    options: options::SAMPLE_MODES,
                },
            },
            Setting {
                name: "root key",
                value: SettingValue::Whole {
                    value: i64::from(self.root),
                    least: 0,
                    most: 127,
                },
            },
            Setting {
                name: "key tracking",
                value: SettingValue::Number {
                    value: self.tracking,
                    unit: "",
                },
            },
            Setting {
                name: "retrigger",
                value: SettingValue::Choice {
                    chosen: usize::from(self.retrigger == Retrigger::FirstNote),
                    options: options::RETRIGGERS,
                },
            },
            Setting {
                name: "start point",
                value: seconds(self.start),
            },
            Setting {
                name: "end point",
                value: seconds(self.end),
            },
            Setting {
                name: "loop start",
                value: seconds(self.loop_start),
            },
            Setting {
                name: "loop end",
                value: seconds(self.loop_end),
            },
            Setting {
                name: "crossfade",
                value: seconds(self.crossfade),
            },
            Setting {
                name: "unison",
                value: SettingValue::Whole {
                    value: self.unison as i64,
                    least: 1,
                    most: MOST_COPIES as i64,
                },
            },
            Setting {
                name: "detune curve",
                value: SettingValue::Number {
                    value: self.detune_power,
                    unit: "",
                },
            },
            Setting {
                name: "random start",
                value: seconds(self.random_start),
            },
            Setting {
                name: "embedded",
                value: SettingValue::Switch(self.embedded),
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        let seconds = |change: &SettingChange| {
            let value = change.number()?;
            if value >= 0.0 && value.is_finite() {
                Ok(value)
            } else {
                Err(EditError::OutOfRange)
            }
        };
        let mut moved = true;
        match name {
            "sample" => match change {
                SettingChange::Sample(sample) => changed.take(
                    sample.audio.clone(),
                    sample.reference.clone(),
                    sample.fresh,
                ),
                _ => return Err(EditError::WrongKindOfValue),
            },
            "mode" => changed.looping = change.choice(options::SAMPLE_MODES)? == 1,
            "start point" => changed.start = seconds(change)?,
            "end point" => changed.end = seconds(change)?,
            "loop start" => changed.loop_start = seconds(change)?,
            "loop end" => changed.loop_end = seconds(change)?,
            "crossfade" => changed.crossfade = seconds(change)?,
            _ => {
                moved = false;
                match name {
                    "root key" => changed.root = change.whole(0, 127)? as u8,
                    "key tracking" => changed.tracking = change.number()?,
                    "retrigger" => {
                        changed.retrigger = match change.choice(options::RETRIGGERS)? {
                            0 => Retrigger::EveryNote,
                            _ => Retrigger::FirstNote,
                        };
                    }
                    "embedded" => changed.embedded = change.switch()?,
                    "unison" => changed.unison = change.whole(1, MOST_COPIES as i64)? as usize,
                    "detune curve" => changed.detune_power = change.number()?,
                    "random start" => changed.random_start = seconds(change)?,
                    _ => return Err(EditError::NoSuchSetting),
                }
            }
        }
        if moved {
            changed.prepared = OnceLock::new();
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::pitch("pitch", self.pitch, self.tracking),
            Input::parameter("start offset", self.offset, Combines::Adds)
                .unit("seconds")
                .depth(0.0, 0.1)
                .nudged_by(0.01),
            Input::parameter("detune", self.detune, Combines::Adds)
                .unit("semitones")
                .used(self.unison > 1),
            Input::parameter("blend", self.blend, Combines::Adds).used(self.unison > 2),
            Input::parameter("spread", self.spread, Combines::Adds).used(self.unison > 1),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![
            Output::audio("audio"),
            Output::mono("remaining", 0.0, Self::LONGEST).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<SamplerVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let prepared = self.prepared();
        // The pitch reaches the module as hertz, from the note tracked by the key tracking; the
        // root tracked alike is where the sample plays as it was recorded.
        let reference = pitch::tracked(pitch::frequency_of_key(self.root), self.tracking);
        let per_hertz = prepared
            .as_ref()
            .map_or(0.0, |p| p.rate() / config.sample_rate / reference);
        let copies = self.unison.clamp(1, MOST_COPIES);
        let bump = if copies % 2 == 0 { 1.0 } else { 0.0 };
        let power = self.detune_power;
        // Each pair's share of the way out, bent by the curve, as the wavetable's are.
        let outward = std::array::from_fn(|pair| {
            let t = (2.0 * pair as f64 + bump) / (copies.max(2) - 1) as f64;
            if power.abs() < 0.005 {
                t
            } else {
                libm::expm1(power * t) / libm::expm1(power)
            }
        });
        // Nothing is ever the NaN with every bit set, so every cache starts stale.
        const STALE: u32 = u32::MAX;
        let mut voice = 0;
        Each::build(numbering.count, || SamplerVoice {
            random: {
                voice += 1;
                seed(numbering.number(voice - 1))
            },
            random_frames: prepared.as_ref().map_or(0.0, |p| self.random_start * p.rate()),
            prepared: prepared.clone(),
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
            blend_was: STALE,
            spreading: (1.0, 0.0),
            spread_was: STALE,
            playing: false,
            begin: false,
        })
    }
}

/// The most copies a sampler plays at once.
pub const MOST_COPIES: usize = 16;

/// One voice: a lane for each copy, pair by pair, left then right. With an odd number of copies
/// the first pair is the copy in the middle, one lane read once and heard in both channels.
struct SamplerVoice {
    prepared: Option<Arc<Prepared>>,
    /// The speed, in frames of the sample a sample, for each hertz the pitch gives.
    per_hertz: f64,
    sample_rate: f64,
    retrigger: Retrigger,
    copies: usize,
    outward: [f64; MOST_COPIES / 2],
    /// Where each lane is, in frames of the sample from its start point, and whether it plays.
    positions: [f64; MOST_COPIES],
    running: [bool; MOST_COPIES],
    /// Each lane's ratio to the voice's speed, and the detune it is for.
    ratios: [f64; MOST_COPIES],
    detune_was: u32,
    /// Each lane's gain, and the blend it is for.
    gains: [f32; MOST_COPIES],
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
        if blend.to_bits() != self.blend_was {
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
        if spread.to_bits() != self.spread_was {
            self.spread_was = spread.to_bits();
            let s = if spread.is_finite() { spread.clamp(0.0, 1.0) } else { 1.0 };
            // A full spread leaves the channels exactly as they are, where cos(pi / 2) in
            // floating point is not quite nothing.
            self.spreading = if s == 1.0 {
                (1.0, 0.0)
            } else {
                let angle = core::f64::consts::FRAC_PI_2 * f64::from(1.0 + s) / 2.0;
                (libm::sin(angle) as f32, libm::cos(angle) as f32)
            };
        }
    }
}

impl Voice for SamplerVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let hertz = inputs.stereo(Sampler::PITCH);
        let offset = inputs.mono(Sampler::OFFSET);
        let detune = inputs.mono(Sampler::DETUNE);
        let blend = inputs.mono(Sampler::BLEND);
        let spread = inputs.mono(Sampler::SPREAD);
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
        for n in 0..left.len() {
            self.keep_up(detune[n], blend[n], spread[n]);
            if self.begin {
                self.begin = false;
                let seconds = f64::from(offset[n]);
                let start = if seconds.is_finite() {
                    (seconds * prepared.rate()).max(0.0)
                } else {
                    0.0
                };
                self.playing = false;
                for lane in 0..lanes {
                    let later = if self.random_frames > 0.0 {
                        (draw(&mut self.random) + 1.0) / 2.0 * self.random_frames
                    } else {
                        0.0
                    };
                    self.positions[lane] = start + later;
                    self.running[lane] = self.positions[lane] < prepared.length();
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
                let [l, r] = prepared.read(self.positions[lane], speed);
                let gain = self.gains[lane];
                if odd && lane == 0 {
                    sides[0] += gain * l;
                    sides[1] += gain * r;
                } else {
                    sides[side] += gain * if side == 0 { l } else { r };
                }
                let ended = prepared.advance(&mut self.positions[lane], speed);
                self.running[lane] = !ended;
                if !ended {
                    any = true;
                    if let Some(seconds) = prepared.remaining(self.positions[lane], speed, self.sample_rate) {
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

    fn note_on(&mut self, first: bool) {
        self.begin |= self.retrigger.restarts(first) || !self.playing;
    }
}
