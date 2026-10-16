//! The constant: a number given out. Its value is an input, so it can be modulated, which makes it
//! an offset and a summing point as well as a constant: connect two modulators to its value and the
//! output is the value plus both. It sits with the modulators, as a source; its voicing follows its
//! inputs. Its value is two channels, so that a stereo modulator connected to it stays stereo.
//!
//! Its range is the function's setting (`FunctionRange`, engine/src/modules/logic/function.rs):
//! -1 to 1 or 0 to 1, outside which what it gives is held at the ends, or any, which holds nothing
//! and declares -1 to 1. Its output declares the range, so a modulation made from it maps the range
//! onto its minimum and maximum as from every other module: a constant of 0.3 over 0 to 1 gives 0.3
//! of the way. A new constant's range is any, which is how a constant saved without the setting
//! loads, so the Serum import's parted cutoffs (the value at 0, the spread at 1) reach a
//! modulation's two ends, and a constant of 4 added to the pitch still gives 4.
//!
//! Tested in testing/tests/modulators.rs: `a_constant_gives_its_value_and_what_is_added_to_it` (1
//! at rest; a rest of 0.25 with two constants of 1 connected gives 2.25),
//! `a_constants_spread_parts_its_sides`, and `a_constants_range_holds_it_and_maps_its_modulations`.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::modules::FunctionRange;
use crate::settings::{Setting, SettingChange};

/// A constant: a number given out, its value an input resting at 1, less its spread on the left and
/// plus it on the right, held to its range. The output declares the range, so a modulation made
/// from it maps the range onto its minimum and maximum; over any, -1 to 1, with the value at 0 and
/// the spread at 1 it reaches its minimum on one side and its maximum on the other, as the Serum
/// import parts a filter's cutoffs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constant {
    pub value: f32,
    pub range: FunctionRange,
}

impl Constant {
    pub const VALUE: usize = 0;
    pub const SPREAD: usize = 1;
}

impl Default for Constant {
    fn default() -> Self {
        Self { value: 1.0, range: FunctionRange::Any }
    }
}

struct ConstantVoice {
    /// The range's ends, where it holds what is given.
    held: Option<(f32, f32)>,
}

impl ModuleSpec for Constant {
    fn name(&self) -> &'static str {
        "constant"
    }

    fn short_name(&self) -> &'static str {
        "const"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![self.range.setting()]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "range" => Ok(Arc::new(Self { range: FunctionRange::chosen(change)?, ..*self })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        let (lowest, highest) = self.range.ends();
        vec![
            Input::stereo_parameter("value", self.value, Combines::Adds)
                .range(lowest, highest)
                .depth(0.0, 1.0)
                .nudged_by(0.1),
            Input::parameter("spread", 0.0, Combines::Adds)
                .range(-1.0, 1.0)
                .depth(0.0, 1.0)
                .nudged_by(0.1),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        let (lowest, highest) = self.range.ends();
        vec![Output::stereo("out", lowest, highest).sound()]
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
        let held = self.range.held();
        Each::build(numbering.count, || ConstantVoice { held })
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
        if let Some((lowest, highest)) = self.held {
            for x in left.iter_mut().chain(right.iter_mut()) {
                *x = x.clamp(lowest, highest);
            }
        }
    }
}
