//! The sampler.

use std::sync::{Arc, OnceLock};

use calmsynth_dsp::pitch;
use calmsynth_dsp::sample::{Loop, Prepared, Region};

use super::Retrigger;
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
    /// The sample as prepared for the points above, made when the module is first built.
    prepared: OnceLock<Option<Arc<Prepared>>>,
}

impl Sampler {
    /// The pitch.
    pub const PITCH: usize = 0;
    /// The start offset, in seconds after the start point.
    pub const OFFSET: usize = 1;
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
        Each::build(numbering.count, || SamplerVoice {
            prepared: prepared.clone(),
            per_hertz,
            sample_rate: config.sample_rate,
            retrigger: self.retrigger,
            position: 0.0,
            playing: false,
            begin: false,
        })
    }
}

struct SamplerVoice {
    prepared: Option<Arc<Prepared>>,
    /// The speed, in frames of the sample a sample, for each hertz the pitch gives.
    per_hertz: f64,
    sample_rate: f64,
    retrigger: Retrigger,
    /// Where it is, in frames of the sample from its start point.
    position: f64,
    playing: bool,
    /// Set by a note that begins the sample, which it does at the next sample it makes.
    begin: bool,
}

impl Voice for SamplerVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [hertz, _] = inputs.stereo(Sampler::PITCH);
        let offset = inputs.mono(Sampler::OFFSET);
        let [left, right] = outputs.stereo(Sampler::AUDIO);
        let Some(prepared) = self.prepared.as_deref() else {
            left.fill(0.0);
            right.fill(0.0);
            outputs.mono(Sampler::REMAINING).fill(0.0);
            return;
        };
        let mut remaining = [0.0f32; crate::module::CHUNK];
        for n in 0..left.len() {
            if self.begin {
                self.begin = false;
                let seconds = f64::from(offset[n]);
                self.position = if seconds.is_finite() {
                    (seconds * prepared.rate()).max(0.0)
                } else {
                    0.0
                };
                self.playing = self.position < prepared.length();
            }
            if self.playing {
                let speed = f64::from(hertz[n]) * self.per_hertz;
                let speed = if speed.is_finite() { speed } else { 0.0 };
                [left[n], right[n]] = prepared.read(self.position, speed);
                self.playing = !prepared.advance(&mut self.position, speed);
                remaining[n] = match prepared.remaining(self.position, speed, self.sample_rate) {
                    Some(seconds) if self.playing => (seconds as f32).min(Sampler::LONGEST),
                    _ => 0.0,
                };
            } else {
                left[n] = 0.0;
                right[n] = 0.0;
                remaining[n] = 0.0;
            }
        }
        let span = left.len();
        outputs.mono(Sampler::REMAINING).copy_from_slice(&remaining[..span]);
    }

    fn note_on(&mut self, first: bool) {
        self.begin |= self.retrigger.restarts(first) || !self.playing;
    }
}
