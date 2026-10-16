//! The probability gate: a Bernoulli gate. Each time its trigger opens, it sends the opening to
//! output a with its probability, or else to b; the output it chose follows the trigger's gate for
//! as long as it stays open, and the other stays shut, so the two are never open at once. For
//! rhythms with hits skipped or moved at random, or a random choice between two sounds. The
//! probability is an input, read only when the trigger opens. Its voicing follows its inputs.
//!
//! Each voice draws from a stream of its own, seeded by its number (engine/src/modules/random.rs),
//! so the same patch and notes give the same choices every time, whatever the host's blocks.
//!
//! Tested in testing/tests/modulators.rs,
//! `a_probability_gate_sends_each_opening_one_way_by_its_probability`: of 100 openings, all go to
//! b at 0 and all to a at 1, and at 0.5 between 30 and 70 to a; never both, and neither while the
//! trigger is shut.

use crate::modules::random::{draw, seed};
use crate::module::{
    Combines, Each, EngineConfig, Gate, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};

/// Sends each opening of its trigger to a, with the probability, from 0 to 1, or else to b.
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
                // Uniform over 0 to 1.
                let drawn = (draw(&mut self.stream) + 1.0) / 2.0;
                self.to_a = drawn < f64::from(probability[at]);
            }
            let open = self.trigger.open;
            *a = if open && self.to_a { 1.0 } else { 0.0 };
            *b = if open && !self.to_a { 1.0 } else { 0.0 };
        }
    }
}
