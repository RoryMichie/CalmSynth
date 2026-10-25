//! FOR TESTS ONLY. A module of two halves, as plain as can be, for holding the engine's halves
//! to the reference: its voice half gives each voice's sound times its amplitude, on its own
//! output and down the link; its whole half gives the link, which is the voices summed, plus an
//! offset. So the whole output is what a gain into the summed voices gives, plus the offset.

use calmsynth_engine::{
    Combines, Each, EngineConfig, Input, Inputs, Module, ModuleSpec, Note, Numbering, Output, Outputs, Voice,
    VoiceInputs, VoiceOutputs, Voices, Voicing,
};

#[derive(Clone, Copy, Debug, Default)]
pub struct TestOnlyHalves;

impl TestOnlyHalves {
    /// The voice half's inputs, by the module's numbering and the voice body's alike.
    pub const AUDIO: usize = 0;
    pub const AMPLITUDE: usize = 1;
    /// The whole half's input, the module's third and the whole body's first.
    pub const OFFSET: usize = 2;
    /// The voice half's output, the module's first; the whole half's, the module's second and
    /// the whole body's first.
    pub const OWN: usize = 0;
    pub const AUDIO_OUT: usize = 1;
}

struct HalvesVoice;

struct HalvesWhole;

impl ModuleSpec for TestOnlyHalves {
    fn name(&self) -> &'static str {
        "test-only halves"
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("amplitude", 1.0, Combines::Multiplies),
            Input::parameter("offset", 0.0, Combines::Adds).whole(),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("own"), Output::audio("audio").whole()]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn link_channels(&self) -> usize {
        2
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<HalvesVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || HalvesVoice)
    }

    fn whole_memory(&self, _: &EngineConfig) -> usize {
        size_of::<HalvesWhole>()
    }

    fn build_whole(&self, _: &EngineConfig) -> Box<dyn Module> {
        Box::new(HalvesWhole)
    }
}

impl Voice for HalvesVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(TestOnlyHalves::AUDIO);
        let amplitude = inputs.mono(TestOnlyHalves::AMPLITUDE);
        // The voice body's outputs: its own, and then the link.
        let [own, link] = outputs.stereo_pair(0, 1);
        for (channel, (own, link)) in own.into_iter().zip(link).enumerate() {
            for (at, (own, link)) in own.iter_mut().zip(link).enumerate() {
                *own = audio[channel][at] * amplitude[at];
                *link = *own;
            }
        }
    }
}

impl Module for HalvesWhole {
    fn process(&mut self, _: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        // The whole body's inputs: the offset, and then the link.
        let offset = inputs.mono(0, 0);
        let link = inputs.stereo(1, 0);
        let made = outputs.stereo(0, 0);
        for (channel, made) in made.into_iter().enumerate() {
            for (at, made) in made.iter_mut().enumerate() {
                *made = link[channel][at] + offset[at];
            }
        }
    }
}
