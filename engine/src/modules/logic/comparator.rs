//! The comparator.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs, Voicing};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Gives out 1 while a is at b or above, and 0 once a falls more than the hysteresis below b, so
/// that a signal hovering at b does not chatter; channel by channel. Its inputs take what is
/// connected as it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comparator {
    /// How far below b a must fall before the output goes back to 0.
    pub hysteresis: f32,
}

impl Comparator {
    pub const A: usize = 0;
    pub const B: usize = 1;
}

struct ComparatorVoice {
    hysteresis: f32,
    high: [bool; 2],
}

impl ModuleSpec for Comparator {
    fn name(&self) -> &'static str {
        "comparator"
    }

    fn short_name(&self) -> &'static str {
        "compare"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "hysteresis",
            value: SettingValue::Number {
                value: f64::from(self.hysteresis),
                unit: "",
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "hysteresis" => {
                let gap = change.number()?;
                if !(gap >= 0.0 && gap.is_finite()) {
                    return Err(EditError::OutOfRange);
                }
                Ok(Arc::new(Self {
                    hysteresis: gap as f32,
                }))
            }
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![Input::straight("a", 0.0), Input::straight("b", 0.0)]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::stereo("out", 0.0, 1.0).sound()]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ComparatorVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || ComparatorVoice {
            hysteresis: self.hysteresis,
            high: [false; 2],
        })
    }
}

impl Voice for ComparatorVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (a, b) = (inputs.stereo(Comparator::A), inputs.stereo(Comparator::B));
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            let high = &mut self.high[channel];
            for ((sample, &a), &b) in made.iter_mut().zip(a[channel]).zip(b[channel]) {
                *high = if *high {
                    a >= b - self.hysteresis
                } else {
                    a >= b
                };
                *sample = if *high { 1.0 } else { 0.0 };
            }
        }
    }
}
