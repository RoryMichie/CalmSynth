//! Noise in three colours, white, pink, and brown, all as loud as white: for breath in a pad,
//! the snap of a snare, wind and surf, or something to strike a string or resonator with. The
//! list's "white noise", "pink noise", and "brown noise" each make it in that colour. It is per
//! voice.
//!
//! Voice number v, from 1, draws its left channel from random stream 2v and its right from
//! 2v + 1 (modules/random.rs), so the noise is the same whatever the host's blocks; with stereo
//! off only the left is drawn, and copied. It costs 1.6 ns a sample a voice with both channels
//! the same and 2.6 with each its own (render/benches/instrument.rs, 32 voices, blocks of 64 at
//! 48 kHz).
//!
//! Tested in testing/tests/noise.rs: every colour within 5 percent of white's loudness and
//! white's within 0.01 of 1 / sqrt(3), the colours darkening from white to brown, and stereo
//! channels differing where mono ones do not.
//!
//! Open: Kellet's coefficients are for 44.1 kHz, so at other rates the pink bends a little from
//! -3 dB an octave, and the brown's corner moves with the rate.

use std::sync::Arc;

use crate::modules::random::{draw, seed};
use crate::document::EditError;
use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// The colour of a noise: how its power falls with frequency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoiseColour {
    /// The same power at every frequency.
    White,
    /// 3 dB less each octave up, by Paul Kellet's refined filter of white noise, the seven-term
    /// version from the music-dsp archive.
    Pink,
    /// 6 dB less each octave up, from white noise by a leaky integrator, flat below
    /// fs ln(1.02) / (2 pi): about 140 Hz at 44.1 kHz, 151 Hz at 48 kHz.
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
