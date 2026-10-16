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

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::modules::effects::mixed;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crusher {
    pub bits: f32,
    pub mix: f32,
}

impl Crusher {
    pub const AUDIO: usize = 0;
    pub const BITS: usize = 1;
    pub const MIX: usize = 2;
}

struct CrusherVoice;

impl ModuleSpec for Crusher {
    fn name(&self) -> &'static str {
        "bit crusher"
    }

    fn short_name(&self) -> &'static str {
        "crush"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("bits", self.bits, Combines::Adds)
                .range(1.0, 16.0)
                .depth(-2.0, 2.0)
                .nudged_by(1.0),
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

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || CrusherVoice)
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
                // Half the number of steps: a step is 1 over it, 2^(1 - bits), so there are
                // 2^bits + 1 levels from -1 to 1, counting both ends; one bit is -1, 0, and 1.
                let half = libm::exp2f(bits[at].clamp(1.0, 24.0) - 1.0);
                let crushed = (x * half).round() / half;
                *out = mixed(x, crushed, mix[at]);
            }
        }
    }
}
