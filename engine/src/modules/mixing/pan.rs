//! The pan.

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output as OutputPort,
    Voice, VoiceInputs, VoiceOutputs, Voicing,
};

/// Moves sound to the left or the right by turning the other side down. Its parameter has two
/// channels: the left of the sound is turned down by the left of the pan, and the right by the
/// right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pan {
    /// What the parameter rests at: -1 is the left alone, 0 both as they are, 1 the right alone.
    pub pan: f32,
}

impl Pan {
    /// The sound.
    pub const AUDIO: usize = 0;
    /// The parameter.
    pub const PAN: usize = 1;
}

struct PanVoice;

impl ModuleSpec for Pan {
    fn name(&self) -> &'static str {
        "pan"
    }

    fn short_name(&self) -> &'static str {
        "pan"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("pan", self.pan, Combines::Adds).range(-1.0, 1.0),
        ]
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![OutputPort::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<PanVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || PanVoice)
    }
}

impl Voice for PanVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [pan_left, pan_right] = inputs.stereo(Pan::PAN);
        let [heard_left, heard_right] = inputs.stereo(Pan::AUDIO);
        let [left, right] = outputs.stereo(0);
        for (sample, (&heard, &pan)) in left.iter_mut().zip(heard_left.iter().zip(pan_left)) {
            *sample = heard * (1.0 - pan.clamp(0.0, 1.0));
        }
        for (sample, (&heard, &pan)) in right.iter_mut().zip(heard_right.iter().zip(pan_right)) {
            *sample = heard * (1.0 + pan.clamp(-1.0, 0.0));
        }
    }
}
