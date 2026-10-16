//! The bit crusher.

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::modules::effects::mixed;

/// Fewer bits: each sample rounded to the nearest of 2^bits steps from -1 to 1, the bits an input
/// that need not be whole, so it may sweep; mixed with the sound. For a lower rate, sample and
/// hold.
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
                // Half the number of steps: a step is 1 over it.
                let half = libm::exp2f(bits[at].clamp(1.0, 24.0) - 1.0);
                let crushed = (x * half).round() / half;
                *out = mixed(x, crushed, mix[at]);
            }
        }
    }
}
