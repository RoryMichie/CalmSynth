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
//! The density, its one input, thins it: the share of the white samples that sound, from 0 to 1,
//! the others being nothing, so that a low density is separate clicks, a crackle, and 1 is the
//! noise whole. With u the draw, even from -1 to 1, and d the density:
//!
//! ```text
//! white = sign(u) (|u| - (1 - d)) / d     where |u| > 1 - d
//!       = 0                               otherwise
//! ```
//!
//! which is a sample d of the time, even from -1 to 1 again, by the one draw, and u itself at 1:
//! the noise of a density of 1 is the noise there was before there was a density, to the bit. The
//! thinning is before the colour, so a pink or brown click is the filter's answer to one sample,
//! a thud. Its loudness falls as the square root of the density and is not made up: at 0.001 the
//! making up would be 30 dB onto clicks already at full scale. A density of d at a rate of fs is
//! about d fs clicks a second, so the same density is more clicks at a higher rate.
//!
//! Tested in testing/tests/noise.rs: every colour within 5 percent of white's loudness and
//! white's within 0.01 of 1 / sqrt(3), the colours darkening from white to brown, and stereo
//! channels differing where mono ones do not; a density of 1 the noise of no density to the bit,
//! one of 0.01 a sample in a hundred sounding and those even to full scale, and 0 silence.
//!
//! Open: Kellet's coefficients are for 44.1 kHz, so at other rates the pink bends a little from
//! -3 dB an octave, and the brown's corner moves with the rate.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs, Voicing,
};
use crate::modules::random::{draw, seed};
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

/// Noise, for sound. Its one input is the density; its output is scaled so that every colour is as loud as
/// white noise, whose samples lie evenly from -1 to 1: a root mean square of 1 over the square
/// root of 3, 4.8 dB below full scale. Pink and brown go past 1 now and then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Noise {
    pub colour: NoiseColour,
    /// Whether each channel has noise of its own, or both the same.
    pub stereo: bool,
}

impl Noise {
    pub const DENSITY: usize = 0;
}

/// How much pink and brown noise are scaled by to be as loud as white, which the tests hold them
/// to. Pink's is measured, over ten seconds. Brown's is worked out: for b = (b + a w) / (1 + a)
/// with a = 0.02, the square of b averages (a / (1 + a))^2 / (1 - 1 / (1 + a)^2) times the white's,
/// and its square root's reciprocal is 10.05.
const PINK_SCALE: f32 = 0.332;
const BROWN_SCALE: f32 = 10.05;

/// One channel's stream and filter. The erosion and the texture draw their noise from it too.
#[derive(Clone, Copy)]
pub(crate) struct Stream {
    random: u64,
    /// Kellet's seven terms, or the integrator's one in the first.
    terms: [f32; 7],
}

impl Stream {
    pub(crate) fn new(n: usize) -> Self {
        Self { random: seed(n), terms: [0.0; 7] }
    }

    #[inline(always)]
    pub(crate) fn next(&mut self, colour: NoiseColour) -> f32 {
        let white = draw(&mut self.random) as f32;
        self.coloured(white, colour)
    }

    /// The next sample at a density, the share of white samples that sound: at 1 or over, and
    /// where it is not a number, `next`.
    #[inline(always)]
    pub(crate) fn thinned(&mut self, colour: NoiseColour, density: f32) -> f32 {
        let drawn = draw(&mut self.random);
        let white = if density < 1.0 {
            let density = f64::from(density.max(0.0));
            let over = drawn.abs() - (1.0 - density);
            if over > 0.0 { (over / density).copysign(drawn) as f32 } else { 0.0 }
        } else {
            drawn as f32
        };
        self.coloured(white, colour)
    }

    #[inline(always)]
    fn coloured(&mut self, white: f32, colour: NoiseColour) -> f32 {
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
            Setting { category: "", name: "stereo", value: SettingValue::Switch(self.stereo) },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "colour" => changed.colour = COLOURS[change.choice(options::COLOURS)?],
            "stereo" => changed.stereo = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![Input::parameter("density", 1.0, Combines::Adds).range(0.0, 1.0).depth(-0.5, 0.0).nudged_by(0.01)]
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
            let number = numbering.seed(voice) + 1;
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
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let colour = self.colour;
        let density = inputs.mono(Noise::DENSITY);
        let [left, right] = outputs.stereo(0);
        for (sample, &density) in left.iter_mut().zip(density) {
            *sample = self.streams[0].thinned(colour, density);
        }
        if self.stereo {
            for (sample, &density) in right.iter_mut().zip(density) {
                *sample = self.streams[1].thinned(colour, density);
            }
        } else {
            right.copy_from_slice(left);
        }
    }
}
