//! The summed voices.



use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Numbering,
    Output as OutputPort, Voicing,
};
use crate::modules::mixing::{Gain, GainVoice};

/// Where the voices are summed: a gain for every voice, whose output is all the sounding voices
/// added together. It is the end of the voice, and what comes after it is global.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SummedVoices {
    /// What the amplitude of each voice rests at.
    pub amplitude: f32,
}

impl SummedVoices {
    /// The sound.
    pub const AUDIO: usize = Gain::AUDIO;
    /// The amplitude.
    pub const AMPLITUDE: usize = Gain::AMPLITUDE;
    /// The dB.
    pub const DB: usize = Gain::DB;
}

impl ModuleSpec for SummedVoices {
    fn name(&self) -> &'static str {
        "summed voices"
    }

    fn short_name(&self) -> &'static str {
        "voice sum"
    }

    fn is_core(&self) -> bool {
        true
    }

    fn inputs(&self) -> Vec<Input> {
        Gain { amplitude: self.amplitude }.ports()
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![OutputPort::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn sums_voices(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<GainVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || GainVoice)
    }
}
