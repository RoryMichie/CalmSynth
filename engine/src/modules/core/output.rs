//! The output.



use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering,
    Output as OutputPort, Voice, VoiceInputs, VoiceOutputs, Voicing,
};

/// Where the patch's sound leaves it. A document has exactly one, made with the document, and
/// what arrives at its input is what the engine gives the host. It is always global.
#[derive(Debug)]
pub struct Output {
    pub(crate) _made_by_the_document: (),
}

impl Output {
    /// The sound.
    pub const AUDIO: usize = 0;
}

struct OutputVoice;

impl ModuleSpec for Output {
    fn name(&self) -> &'static str {
        "output"
    }

    /// "master", so that typing m finds it, where too many kinds begin "out" (Rory, 5 October
    /// 2026); its kind is still the output, as a patch file has it.
    fn short_name(&self) -> &'static str {
        "master"
    }

    fn is_core(&self) -> bool {
        true
    }

    fn inputs(&self) -> Vec<Input> {
        vec![Input::audio("audio")]
    }

    fn outputs(&self) -> Vec<OutputPort> {
        Vec::new()
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<OutputVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || OutputVoice)
    }
}

impl Voice for OutputVoice {
    fn process(&mut self, _: &Note, _: VoiceInputs<'_>, _: VoiceOutputs<'_>) {}
}
