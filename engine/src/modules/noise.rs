//! Noise, and sample and hold: modules that draw at random, each voice
//! from streams of its own, so that what they give is the same whatever the host's blocks.

use std::sync::Arc;

use calmsynth_dsp::oscillator::{offset_of, step_of};

use super::random::{draw, seed};
use super::{Retrigger, same};
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// The colour of a noise: how its power falls with frequency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoiseColour {
    /// The same power at every frequency.
    White,
    /// 3 dB less each octave up, by Paul Kellet's refined filter of white noise.
    Pink,
    /// 6 dB less each octave up, from white noise by a leaky integrator, flat below about 140 Hz.
    Brown,
}

const COLOURS: [NoiseColour; 3] = [NoiseColour::White, NoiseColour::Pink, NoiseColour::Brown];

/// Noise, for sound. It has no inputs; its output is scaled so that every colour is as loud as
/// white noise, whose samples lie evenly from -1 to 1: a root mean square of 1 over the square
/// root of 3, 4.8 dB below full scale. Pink and brown go past 1 now and then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Noise {
    pub colour: NoiseColour,
    /// Whether each channel has noise of its own, or both the same.
    pub stereo: bool,
}

/// How much pink and brown noise are scaled by to be as loud as white, which the tests hold them
/// to. Pink's is measured, over ten seconds. Brown's is worked out: for b = (b + a w) / (1 + a)
/// with a = 0.02, the square of b averages (a / (1 + a))^2 / (1 - 1 / (1 + a)^2) times the white's,
/// and its square root's reciprocal is 10.05.
const PINK_SCALE: f32 = 0.332;
const BROWN_SCALE: f32 = 10.05;

/// One channel's stream and filter.
#[derive(Clone, Copy)]
struct Stream {
    random: u64,
    /// Kellet's seven terms, or the integrator's one in the first.
    terms: [f32; 7],
}

impl Stream {
    fn new(n: usize) -> Self {
        Self {
            random: seed(n),
            terms: [0.0; 7],
        }
    }

    #[inline(always)]
    fn next(&mut self, colour: NoiseColour) -> f32 {
        let white = draw(&mut self.random) as f32;
        let b = &mut self.terms;
        match colour {
            NoiseColour::White => white,
            NoiseColour::Pink => {
                b[0] = 0.99886 * b[0] + white * 0.055_517_9;
                b[1] = 0.99332 * b[1] + white * 0.075_075_9;
                b[2] = 0.96900 * b[2] + white * 0.153_852;
                b[3] = 0.86650 * b[3] + white * 0.310_485_6;
                b[4] = 0.55000 * b[4] + white * 0.532_952_2;
                b[5] = -0.7616 * b[5] - white * 0.016_898;
                let pink = b[0] + b[1] + b[2] + b[3] + b[4] + b[5] + b[6] + white * 0.5362;
                b[6] = white * 0.115_926;
                pink * PINK_SCALE
            }
            NoiseColour::Brown => {
                b[0] = (b[0] + 0.02 * white) / 1.02;
                b[0] * BROWN_SCALE
            }
        }
    }
}

struct NoiseVoice {
    colour: NoiseColour,
    stereo: bool,
    streams: [Stream; 2],
}

impl ModuleSpec for Noise {
    fn name(&self) -> &'static str {
        "noise"
    }

    fn short_name(&self) -> &'static str {
        "noise"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "colour",
                value: SettingValue::Choice {
                    chosen: COLOURS.iter().position(|&c| c == self.colour).unwrap_or(0),
                    options: options::COLOURS,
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
            "colour" => changed.colour = COLOURS[change.choice(options::COLOURS)?],
            "stereo" => changed.stereo = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        Vec::new()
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
        Each::<NoiseVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        let mut voice = 0;
        Each::build(voices, || {
            let number = numbering.number(voice) + 1;
            voice += 1;
            NoiseVoice {
                colour: self.colour,
                stereo: self.stereo,
                streams: [Stream::new(2 * number), Stream::new(2 * number + 1)],
            }
        })
    }
}

impl Voice for NoiseVoice {
    fn process(&mut self, _: &Note, _: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let colour = self.colour;
        let [left, right] = outputs.stereo(0);
        for sample in left.iter_mut() {
            *sample = self.streams[0].next(colour);
        }
        if self.stereo {
            for sample in right.iter_mut() {
                *sample = self.streams[1].next(colour);
            }
        } else {
            right.copy_from_slice(left);
        }
    }
}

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
    /// When a key takes a new value at once and starts the count again.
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
