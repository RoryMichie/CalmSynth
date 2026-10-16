//! The math module: arithmetic on signals, channel by channel. The lower or higher of two, their
//! difference, one without its sign, or a crossfade from one to the other. Its inputs are taken
//! straight (docs/engine/graph.md) and its output is sound, so it works as well on sound as on
//! modulators. The player's list offers each operator as a kind of its own under logic/math
//! (engine/src/kinds.rs). Its voicing follows its inputs.
//!
//! Tested in testing/tests/modulators.rs, `math_does_what_its_operator_says`: each operator on
//! fixed values, exactly.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// What a math module does with a and b.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathOperator {
    /// The lower of the two: on signals from 0 to 1, a fuzzy and.
    Min,
    /// The higher of the two: on signals from 0 to 1, a fuzzy or.
    Max,
    /// a less b.
    Difference,
    /// a without its sign; on sound, a full-wave rectifier, which puts it up an octave.
    Absolute,
    /// From a to b in a straight line as the mix goes from 0 to 1; the mix is not held there.
    Crossfade,
}

const MATH_OPERATORS: [MathOperator; 5] = [
    MathOperator::Min,
    MathOperator::Max,
    MathOperator::Difference,
    MathOperator::Absolute,
    MathOperator::Crossfade,
];

/// Arithmetic on two signals, by its operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Math {
    pub operator: MathOperator,
}

impl Math {
    pub const A: usize = 0;
    pub const B: usize = 1;
    pub const MIX: usize = 2;
}

struct MathVoice {
    operator: MathOperator,
}

impl ModuleSpec for Math {
    fn name(&self) -> &'static str {
        "math"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "operator",
            value: SettingValue::Choice {
                chosen: MATH_OPERATORS
                    .iter()
                    .position(|&o| o == self.operator)
                    .unwrap_or(0),
                options: options::MATH_OPERATORS,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "operator" => Ok(Arc::new(Self {
                operator: MATH_OPERATORS[change.choice(options::MATH_OPERATORS)?],
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::straight("a", 0.0),
            Input::straight("b", 0.0).used(self.operator != MathOperator::Absolute),
            Input::straight("mix", 0.5).used(self.operator == MathOperator::Crossfade),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        // Where it lies for a and b that swing from -1 to 1.
        let (lowest, highest) = match self.operator {
            MathOperator::Difference => (-2.0, 2.0),
            MathOperator::Absolute => (0.0, 1.0),
            _ => (-1.0, 1.0),
        };
        vec![Output::stereo("out", lowest, highest).sound()]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<MathVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || MathVoice {
            operator: self.operator,
        })
    }
}

impl Voice for MathVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (a, b, mix) = (
            inputs.stereo(Math::A),
            inputs.stereo(Math::B),
            inputs.stereo(Math::MIX),
        );
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            let (a, b, mix) = (a[channel], b[channel], mix[channel]);
            for (at, sample) in made.iter_mut().enumerate() {
                *sample = match self.operator {
                    MathOperator::Min => a[at].min(b[at]),
                    MathOperator::Max => a[at].max(b[at]),
                    MathOperator::Difference => a[at] - b[at],
                    MathOperator::Absolute => a[at].abs(),
                    MathOperator::Crossfade => a[at] + (b[at] - a[at]) * mix[at],
                };
            }
        }
    }
}
