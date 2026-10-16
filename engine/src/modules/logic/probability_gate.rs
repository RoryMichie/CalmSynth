//! The probability gate.

use crate::modules::random::{draw, seed};
use crate::module::{Combines, Gate, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs, Voicing};

/// Sends each opening of its trigger to a, with the probability, or else to b: the output it
/// chose follows the trigger's gate for as long as it stays open, and the other stays shut. The
/// probability, from 0 to 1, is an input, read when the trigger opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProbabilityGate {
    pub probability: f32,
}

impl ProbabilityGate {
    pub const TRIGGER: usize = 0;
    pub const PROBABILITY: usize = 1;
}

struct ProbabilityVoice {
    trigger: Gate,
    to_a: bool,
    stream: u64,
}

impl ModuleSpec for ProbabilityGate {
    fn name(&self) -> &'static str {
        "probability gate"
    }

    fn short_name(&self) -> &'static str {
        "chance"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::gate("trigger", 0.0, Combines::Adds),
            Input::parameter("probability", self.probability, Combines::Adds),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![
            Output::mono("a", 0.0, 1.0).sound(),
            Output::mono("b", 0.0, 1.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ProbabilityVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        let mut voice = 0;
        Each::build(voices, || {
            let number = numbering.number(voice) + 1;
            voice += 1;
            ProbabilityVoice {
                trigger: Gate::default(),
                to_a: false,
                stream: seed(1000 + number),
            }
        })
    }
}

impl Voice for ProbabilityVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (trigger, probability) = (
            inputs.mono(ProbabilityGate::TRIGGER),
            inputs.mono(ProbabilityGate::PROBABILITY),
        );
        let [a, b] = outputs.mono_pair(0, 1);
        for (at, (a, b)) in a.iter_mut().zip(b.iter_mut()).enumerate() {
            if self.trigger.hear(trigger[at]) {
                let drawn = (draw(&mut self.stream) + 1.0) / 2.0;
                self.to_a = drawn < f64::from(probability[at]);
            }
            let open = self.trigger.open;
            *a = if open && self.to_a { 1.0 } else { 0.0 };
            *b = if open && !self.to_a { 1.0 } else { 0.0 };
        }
    }
}
