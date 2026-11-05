//! The bit crusher: fewer bits. Each sample is rounded to the nearest step of a grid of 2^bits
//! steps from -1 to 1, and mixed with the sound. The bits need not be whole, so they may sweep. For
//! a lower sample rate, a sample and hold. Its voicing follows its inputs; a new one is 8 bits,
//! mix 1.
//!
//! Nothing is clipped, so a sound beyond full scale keeps being rounded to the same grid; and
//! there is no oversampling and no antialiasing, the aliases being the sound.
//!
//! Tested in testing/tests/effects.rs: one bit gives only -1, 0, and 1; mixed to nothing it is the
//! sound to the bit.

use crate::minimixer::{Reckoned, static_makeup};
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::modules::mixing::mixed;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crusher {
    pub bits: f32,
    pub mix: f32,
}

impl Crusher {
    pub const AUDIO: usize = 0;
    pub const BITS: usize = 1;
    pub const MIX: usize = 2;
    /// How many inputs of its own it has: the minimixer's input gain is the next, where it hears it.
    const OWN: usize = 3;
}

struct CrusherVoice {
    reckoned: Reckoned,
}

impl ModuleSpec for Crusher {
    fn name(&self) -> &'static str {
        "distortion/bit crusher"
    }

    fn short_name(&self) -> &'static str {
        "crush"
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("bits", self.bits, Combines::Adds).range(1.0, 16.0).depth(-2.0, 2.0).nudged_by(1.0),
            Input::parameter("mix", self.mix, Combines::Adds),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<CrusherVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || CrusherVoice { reckoned: Reckoned::new(config.sample_rate) })
    }
}

impl Voice for CrusherVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Crusher::AUDIO);
        let bits = inputs.mono(Crusher::BITS);
        let mix = inputs.mono(Crusher::MIX);
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            for (at, out) in heard.iter_mut().enumerate() {
                let x = sound[channel][at];
                *out = mixed(x, crushed(x, bits[at]), mix[at]);
            }
        }
        // Static auto gain's makeup, where the minimixer asks: the reference sine crushed.
        if let Some(gain) = Reckoned::input_gain(&inputs, &outputs, Crusher::OWN) {
            for (at, made) in outputs.mono(1).iter_mut().enumerate() {
                let (bits, mix) = (bits[at], mix[at]);
                *made = self.reckoned.next([gain[at], 1.0], [bits, mix, 0.0, 0.0, 0.0, 0.0], || {
                    static_makeup(gain[at], |y| {
                        let made = f64::from(mixed(y as f32, crushed(y as f32, bits), mix));
                        [made, made]
                    })
                });
            }
        }
    }

    fn ended(&mut self) {
        self.reckoned.reset();
    }
}

/// A sample rounded to the grid of `bits`. Half the number of steps: a step is 1 over it,
/// 2^(1 - bits), so there are 2^bits + 1 levels from -1 to 1, counting both ends; one bit is -1,
/// 0, and 1.
#[inline(always)]
fn crushed(x: f32, bits: f32) -> f32 {
    let half = libm::exp2f(bits.clamp(1.0, 24.0) - 1.0);
    (x * half).round() / half
}
