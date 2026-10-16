//! Sample and hold: an oscillator whose wave is a value held until the next is taken. Slow and
//! drawing at random, it is the stepped, wandering modulation of analogue synthesizers; put into
//! a path of sound and holding its input, it brings the sound's sample rate down. Its short name
//! is "S&H".
//!
//! Its voicing is global at a key tracking of 0 and per voice above it. A new one, and one
//! inserted free, is random values at 2 Hz that notes do not disturb, global by its key tracking
//! of 0. Inserted into a path of sound (`threaded`), it holds that sound at 8 kHz, and plays per
//! voice or for all voices as whatever feeds it does (gestures::insert).
//!
//! Its phase counts as the oscillators' do (calmsynth_dsp::oscillator::Phase), and its random
//! draws come from streams of each voice's own, 2v and 2v + 1 for voice number v from 1
//! (modules/random.rs), so it gives the same whatever the host's blocks. A patch saved when its
//! output was called "random" still loads (patchfile's RENAMED_PORTS).
//!
//! Tested in testing/tests/noise.rs: a new value every 480 samples at 100 Hz and none between,
//! as often at -100 Hz, and each retrigger's draws at a note; in testing/tests/logic.rs: holding
//! its input, following the keyboard, its output sound, inserted into a path of sound and playing
//! as what feeds it, and the old output name loading.

use std::sync::Arc;

use calmsynth_dsp::oscillator::{offset_of, step_of};

use crate::modules::random::{draw, seed};
use crate::modules::{Retrigger, same};
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// Sample and hold: an oscillator whose wave is a value held until the next is taken, frequency
/// times a second. With its source random, the value is drawn from -1 to 1; with its source the
/// input, it is what the input for sound hears at that sample, which on sound is the sample rate
/// brought down. Its pitch, phase, frequency, key tracking, and retrigger are the VA
/// oscillator's, and its output is sound, from -1 to 1, as theirs is; a value is taken where the
/// phase, the offset added, passes the start of its cycle, either way. It does not flow from one
/// value to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleAndHold {
    /// Where the pitch rests, in semitones, as the VA oscillator's does.
    pub pitch: f32,
    /// How far the pitch follows the keyboard, from 0 to 1. At 0 the frequency is used.
    pub tracking: f64,
    /// Where the frequency rests, in hertz, for a key tracking of 0.
    pub frequency: f32,
    /// When a key takes a new value at once and starts the count again: a fresh draw, or what
    /// the input hears at the next sample.
    pub retrigger: Retrigger,
    /// Whether each channel draws values of its own, or both the same. The input is held channel
    /// by channel whatever it says.
    pub stereo: bool,
    pub source: HoldSource,
}

/// What a sample and hold holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoldSource {
    /// A value drawn at random, from -1 to 1.
    Random,
    /// What the input for sound hears.
    Input,
}

const SOURCES: [HoldSource; 2] = [HoldSource::Random, HoldSource::Input];

impl SampleAndHold {
    /// The pitch.
    pub const PITCH: usize = 0;
    /// The phase.
    pub const PHASE: usize = 1;
    /// The frequency, used instead of the pitch with a key tracking of 0.
    pub const FREQUENCY: usize = 2;
    /// The sound held, with the source the input.
    pub const AUDIO: usize = 3;
    /// The trigger, used where the retrigger is every trigger.
    pub const TRIGGER: usize = 4;

    /// Random values at a fixed frequency, which notes do not disturb: a modulator.
    pub fn hertz(frequency: f32) -> Self {
        Self {
            pitch: 0.0,
            tracking: 0.0,
            frequency,
            retrigger: Retrigger::Never,
            stereo: false,
            source: HoldSource::Random,
        }
    }
}

struct HoldVoice {
    stereo: bool,
    source: HoldSource,
    retrigger: Retrigger,
    period: f64,
    /// Which input gives the frequency: the pitch, or the frequency itself.
    by: usize,
    /// Where each channel is in the cycle between draws.
    phases: [u64; 2],
    /// Where each channel was last read, its offset added.
    reads: [u64; 2],
    held: [f32; 2],
    streams: [u64; 2],
    /// Set where the next read is only where counting starts from, and passes nothing: when the
    /// voice is made, and when a note starts the count again.
    baseline: bool,
    /// Set by a note that takes a value at once, for the next sample to take up.
    take: bool,
}

impl HoldVoice {
    fn draw_both(&mut self) {
        self.held[0] = draw(&mut self.streams[0]) as f32;
        self.held[1] = if self.stereo {
            draw(&mut self.streams[1]) as f32
        } else {
            self.held[0]
        };
    }

    fn alike(&self) -> bool {
        self.phases[0] == self.phases[1]
            && self.reads[0] == self.reads[1]
            && self.held[0].to_bits() == self.held[1].to_bits()
    }
}

impl ModuleSpec for SampleAndHold {
    fn name(&self) -> &'static str {
        "sample and hold"
    }

    fn short_name(&self) -> &'static str {
        "S&H"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn freed(&self) -> Option<Arc<dyn ModuleSpec>> {
        Some(Arc::new(Self {
            tracking: 0.0,
            frequency: 2.0,
            retrigger: Retrigger::Never,
            ..*self
        }))
    }

    fn threaded(&self) -> Option<Arc<dyn ModuleSpec>> {
        // Held 8000 times a second, the sound is brought down to a rate of 8 kHz, which is heard
        // at once for what it is.
        Some(Arc::new(Self {
            source: HoldSource::Input,
            tracking: 0.0,
            frequency: 8000.0,
            ..*self
        }))
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        if self.source == HoldSource::Input { vec!["stereo"] } else { Vec::new() }
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "source",
                value: SettingValue::Choice {
                    chosen: SOURCES.iter().position(|&s| s == self.source).unwrap_or(0),
                    options: options::HOLD_SOURCES,
                },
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
                    chosen: self.retrigger.oscillator_choice(),
                    options: options::OSCILLATOR_RETRIGGERS,
                },
            },
            Setting {
                category: "",
                name: "stereo",
                value: SettingValue::Switch(self.stereo),
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "source" => changed.source = SOURCES[change.choice(options::HOLD_SOURCES)?],
            "key tracking" => changed.tracking = change.number()?,
            "retrigger" => {
                changed.retrigger =
                    Retrigger::for_oscillator(change.choice(options::OSCILLATOR_RETRIGGERS)?)
            }
            "stereo" => changed.stereo = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::pitch("pitch", self.pitch, self.tracking).used(self.tracking != 0.0),
            Input::stereo_parameter("phase", 0.0, Combines::Adds).unit("cycles"),
            // A negative frequency counts backwards, and takes values as often.
            Input::frequency("frequency", self.frequency).used(self.tracking == 0.0).range(0.0, 100.0),
            Input::audio("audio").used(self.source == HoldSource::Input),
            self.retrigger.input(),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        if self.tracking == 0.0 {
            Voicing::Global
        } else {
            Voicing::PerVoice
        }
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<HoldVoice>::memory(voices) + self.retrigger.memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        let mut voice = 0;
        let module = Each::build(voices, || {
            let number = numbering.number(voice) + 1;
            voice += 1;
            let mut made = HoldVoice {
                stereo: self.stereo,
                source: self.source,
                retrigger: self.retrigger,
                period: 1.0 / config.sample_rate,
                by: if self.tracking == 0.0 {
                    SampleAndHold::FREQUENCY
                } else {
                    SampleAndHold::PITCH
                },
                phases: [0; 2],
                reads: [0; 2],
                held: [0.0; 2],
                streams: [seed(2 * number), seed(2 * number + 1)],
                baseline: true,
                take: false,
            };
            made.draw_both();
            made
        });
        self.retrigger.wrap(module, SampleAndHold::TRIGGER, numbering)
    }
}

impl Voice for HoldVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let hertz = inputs.stereo(self.by);
        let offsets = inputs.stereo(SampleAndHold::PHASE);
        let heard = inputs.stereo(SampleAndHold::AUDIO);
        let from_input = self.source == HoldSource::Input;
        // Where the two sides are alike in every bit, inputs and state, the right is the left,
        // and is copied.
        let alike = !(self.stereo && !from_input)
            && same(hertz[0], hertz[1])
            && same(offsets[0], offsets[1])
            && (!from_input || same(heard[0], heard[1]))
            && self.alike();
        let channels = if alike { 1 } else { 2 };
        let [left, right] = outputs.stereo(0);
        let made = [left, right];
        // Sample by sample, both channels, so that where the two share one stream of draws, what
        // each draws does not depend on how the stream is cut into spans; and where both pass
        // the start of the cycle at one sample, they take the one value, as when alike.
        for at in 0..made[0].len() {
            let baseline = std::mem::take(&mut self.baseline);
            let take = std::mem::take(&mut self.take);
            let mut drawn = None;
            for channel in 0..channels {
                let step = step_of(f64::from(hertz[channel][at]) * self.period);
                let phase = self.phases[channel].wrapping_add(step);
                let read = phase.wrapping_add(offset_of(offsets[channel][at]));
                // Passing the start of the cycle either way, the phase offset included, so that
                // moving the phase takes a value early or late.
                let moved = read.wrapping_sub(self.reads[channel]) as i64;
                let passed = !baseline
                    && ((moved > 0 && read < self.reads[channel])
                        || (moved < 0 && read > self.reads[channel]));
                self.phases[channel] = phase;
                self.reads[channel] = read;
                if from_input {
                    if passed || take {
                        self.held[channel] = heard[channel][at];
                    }
                } else if passed {
                    self.held[channel] = if self.stereo {
                        draw(&mut self.streams[channel]) as f32
                    } else {
                        *drawn.get_or_insert_with(|| draw(&mut self.streams[0]) as f32)
                    };
                }
                made[channel][at] = self.held[channel];
            }
        }
        if alike {
            let [left, right] = made;
            right.copy_from_slice(left);
            self.phases[1] = self.phases[0];
            self.reads[1] = self.reads[0];
            self.held[1] = self.held[0];
        }
    }

    fn note_on(&mut self, first: bool) {
        if self.retrigger.restarts(first) {
            self.restart();
        }
    }

    /// Back to the start of its cycle, with a new value drawn, or the input taken, at once.
    fn restart(&mut self) {
        self.phases = [0; 2];
        if self.source == HoldSource::Random {
            self.draw_both();
        }
        self.baseline = true;
        self.take = true;
    }
}
