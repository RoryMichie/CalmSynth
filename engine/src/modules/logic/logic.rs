//! The logic gate.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{Combines, Gate, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs, Voicing};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// What a logic module does with its gates a and b.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogicOperator {
    And,
    Or,
    Xor,
    /// a alone, b not used: with the output inverted, not a.
    A,
}

const LOGIC_OPERATORS: [LogicOperator; 4] = [
    LogicOperator::And,
    LogicOperator::Or,
    LogicOperator::Xor,
    LogicOperator::A,
];

/// Logic on two gates, each open from 0.5 and closed below 0.45: and, or, xor, or a alone, and a
/// switch that inverts the output, which gives nand, nor, xnor, and not. Its output is 1 or 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Logic {
    pub operator: LogicOperator,
    pub invert: bool,
}

impl Logic {
    pub const A: usize = 0;
    pub const B: usize = 1;
}

struct LogicVoice {
    operator: LogicOperator,
    invert: bool,
    gates: [Gate; 2],
}

impl ModuleSpec for Logic {
    fn name(&self) -> &'static str {
        "logic"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "operator",
                value: SettingValue::Choice {
                    chosen: LOGIC_OPERATORS
                        .iter()
                        .position(|&o| o == self.operator)
                        .unwrap_or(0),
                    options: options::LOGIC_OPERATORS,
                },
            },
            Setting {
                category: "",
                name: "invert",
                value: SettingValue::Switch(self.invert),
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "operator" => {
                changed.operator = LOGIC_OPERATORS[change.choice(options::LOGIC_OPERATORS)?]
            }
            "invert" => changed.invert = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::gate("a", 0.0, Combines::Adds),
            Input::gate("b", 0.0, Combines::Adds).used(self.operator != LogicOperator::A),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::mono("out", 0.0, 1.0).sound()]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<LogicVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || LogicVoice {
            operator: self.operator,
            invert: self.invert,
            gates: [Gate::default(); 2],
        })
    }
}

impl Voice for LogicVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (a, b) = (inputs.mono(Logic::A), inputs.mono(Logic::B));
        for ((sample, &a), &b) in outputs.mono(0).iter_mut().zip(a).zip(b) {
            self.gates[0].hear(a);
            self.gates[1].hear(b);
            let (a, b) = (self.gates[0].open, self.gates[1].open);
            let out = match self.operator {
                LogicOperator::And => a && b,
                LogicOperator::Or => a || b,
                LogicOperator::Xor => a != b,
                LogicOperator::A => a,
            } != self.invert;
            *sample = if out { 1.0 } else { 0.0 };
        }
    }
}
