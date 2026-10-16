//! The constant: a number given out. Its value is an input, so it can be modulated, which makes it
//! an offset and a summing point as well as a constant: connect two modulators to its value and the
//! output is the value plus both. It sits with the modulators, as a source; its voicing follows its
//! inputs. Its value is two channels, so that a stereo modulator connected to it stays stereo.
//! Nothing is clamped: it gives any number it is given, so it needs no "any" range as the function
//! does.
//!
//! Tested in testing/tests/modulators.rs: `a_constant_gives_its_value_and_what_is_added_to_it` (1
//! at rest; a rest of 0.25 with two constants of 1 connected gives 2.25) and
//! `a_constants_spread_parts_its_sides`.
//!
//! Open: its output is declared -1 to 1 whatever its value (docs/bugs/constant-output-range.md).

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};

/// A constant: a number given out, its value an input resting at 1, less its spread on the left and
/// plus it on the right. The output declares -1 to 1, so a modulation made from it maps -1 to 1
/// onto its minimum and maximum; with the value at 0 and the spread at 1 it reaches its minimum on
/// one side and its maximum on the other, as the Serum import parts a filter's cutoffs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constant {
    pub value: f32,
}

impl Constant {
    pub const VALUE: usize = 0;
    pub const SPREAD: usize = 1;
}

impl Default for Constant {
    fn default() -> Self {
        Self { value: 1.0 }
    }
}

struct ConstantVoice;

impl ModuleSpec for Constant {
    fn name(&self) -> &'static str {
        "constant"
    }

    fn short_name(&self) -> &'static str {
        "const"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::stereo_parameter("value", self.value, Combines::Adds)
                .range(-1.0, 1.0)
                .depth(0.0, 1.0)
                .nudged_by(0.1),
            Input::parameter("spread", 0.0, Combines::Adds)
                .range(-1.0, 1.0)
                .depth(0.0, 1.0)
                .nudged_by(0.1),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::stereo("out", -1.0, 1.0).sound()]
    }

    fn pure(&self) -> bool {
        true
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ConstantVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || ConstantVoice)
    }
}

impl Voice for ConstantVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let value = inputs.stereo(Constant::VALUE);
        let [left, right] = outputs.stereo(0);
        // The spread taken from the left and given to the right: at 1 with the value at 0, -1
        // and 1, the two ends of a modulation made from it, one on each side.
        match inputs.steady(Constant::SPREAD) {
            Some(spread) if spread == 0.0 => {
                left.copy_from_slice(value[0]);
                right.copy_from_slice(value[1]);
            }
            _ => {
                let spread = inputs.mono(Constant::SPREAD);
                for (i, s) in spread.iter().enumerate() {
                    left[i] = value[0][i] - s;
                    right[i] = value[1][i] + s;
                }
            }
        }
    }
}
