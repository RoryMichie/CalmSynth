//! Noise, for sound, and sample and hold, for modulating: modules that draw at random, each voice
//! from streams of its own, so that what they give is the same whatever the host's blocks.

use std::sync::Arc;

use calmsynth_dsp::oscillator::step_of;

use super::random::{draw, seed};
use super::{Retrigger, same};
use crate::document::EditError;
use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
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
                name: "colour",
                value: SettingValue::Choice {
                    chosen: COLOURS.iter().position(|&c| c == self.colour).unwrap_or(0),
                    options: options::COLOURS,
                },
            },
            Setting {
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

    fn build(&self, _: &EngineConfig, voices: usize) -> Box<dyn Module> {
        let mut voice = 0;
        Each::build(voices, || {
            voice += 1;
            NoiseVoice {
                colour: self.colour,
                stereo: self.stereo,
                streams: [Stream::new(2 * voice), Stream::new(2 * voice + 1)],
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

/// Sample and hold, for modulating: a value drawn at random, from -1 to 1, held until the next is
/// drawn, frequency times a second. It has no pitch, only its frequency, in hertz, and does not
/// flow from one value to the next. With a negative frequency it draws as often, counting down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleAndHold {
    /// Where the frequency rests, in hertz.
    pub frequency: f32,
    /// When a key draws a new value at once and starts the count again.
    pub retrigger: Retrigger,
    /// Whether each channel draws values of its own, or both the same.
    pub stereo: bool,
}

impl SampleAndHold {
    /// The frequency.
    pub const FREQUENCY: usize = 0;
}

struct HoldVoice {
    stereo: bool,
    retrigger: Retrigger,
    period: f64,
    /// Where each channel is in the cycle between draws.
    phases: [u64; 2],
    held: [f32; 2],
    streams: [u64; 2],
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

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                name: "retrigger",
                value: SettingValue::Choice {
                    chosen: self.retrigger.oscillator_choice(),
                    options: options::OSCILLATOR_RETRIGGERS,
                },
            },
            Setting {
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
        vec![Input::frequency("frequency", self.frequency)]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::stereo("random", -1.0, 1.0)]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<HoldVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, voices: usize) -> Box<dyn Module> {
        let mut voice = 0;
        Each::build(voices, || {
            voice += 1;
            let mut made = HoldVoice {
                stereo: self.stereo,
                retrigger: self.retrigger,
                period: 1.0 / config.sample_rate,
                phases: [0; 2],
                held: [0.0; 2],
                streams: [seed(2 * voice), seed(2 * voice + 1)],
            };
            made.draw_both();
            made
        })
    }
}

impl Voice for HoldVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let frequency = inputs.stereo(SampleAndHold::FREQUENCY);
        // Both channels count by the left's frequency unless they differ, or draw their own.
        let channels = if self.stereo || !same(frequency[0], frequency[1]) { 2 } else { 1 };
        let [left, right] = outputs.stereo(0);
        let made = [left, right];
        for (channel, made) in made.into_iter().enumerate().take(channels) {
            for (sample, &hertz) in made.iter_mut().zip(frequency[channel]) {
                let step = step_of(f64::from(hertz) * self.period) as i64;
                let (phase, drawn) = if step >= 0 {
                    self.phases[channel].overflowing_add(step as u64)
                } else {
                    self.phases[channel].overflowing_sub(step.unsigned_abs())
                };
                self.phases[channel] = phase;
                if drawn {
                    let stream = if self.stereo { channel } else { 0 };
                    self.held[channel] = draw(&mut self.streams[stream]) as f32;
                }
                *sample = self.held[channel];
            }
        }
        if channels == 1 {
            let [left, right] = outputs.stereo(0);
            right.copy_from_slice(left);
            self.phases[1] = self.phases[0];
            self.held[1] = self.held[0];
        }
    }

    fn note_on(&mut self, first: bool) {
        if self.retrigger.restarts(first) {
            self.phases = [0; 2];
            self.draw_both();
        }
    }
}
