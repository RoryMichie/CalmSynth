//! The phase inverter: the sound times -1, on both sides, the left, or the right. Added to the sound
//! it came from it cancels; on one side alone it makes a stereo sound whose middle is gone. Strictly
//! it turns the polarity, which is not a phase shift, but "phase invert" is what players and DAWs
//! call it. A new one turns both sides over. Its voicing follows its inputs.
//!
//! The sides are a setting and not an input: turning over is a switch, and an input would want a
//! crossfade through silence.
//!
//! Tested in testing/tests/effects.rs: a saw with both, the left, and the right turned over is,
//! side by side, exactly the saw or its negative.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Which sides a phase inverter turns over, in the order its setting lists them.
const INVERTED_SIDES: &[&str] = &["both", "left", "right"];

/// A phase inverter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhaseInverter {
    /// Whether each side, the left and the right, is turned over.
    pub inverted: [bool; 2],
}

impl PhaseInverter {
    pub const AUDIO: usize = 0;
}

struct PhaseInverterVoice {
    signs: [f32; 2],
}

impl ModuleSpec for PhaseInverter {
    fn name(&self) -> &'static str {
        "phase inverter"
    }

    fn settings(&self) -> Vec<Setting> {
        let chosen = match self.inverted {
            [true, false] => 1,
            [false, true] => 2,
            _ => 0,
        };
        vec![Setting {
            category: "",
            name: "sides",
            value: SettingValue::Choice {
                chosen,
                options: INVERTED_SIDES,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "sides" => Ok(Arc::new(PhaseInverter {
                inverted: match change.choice(INVERTED_SIDES)? {
                    1 => [true, false],
                    2 => [false, true],
                    _ => [true, true],
                },
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![Input::audio("audio")]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<PhaseInverterVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let signs = self.inverted.map(|turned| if turned { -1.0 } else { 1.0 });
        Each::build(numbering.count, || PhaseInverterVoice { signs })
    }
}

impl Voice for PhaseInverterVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [l, r] = inputs.stereo(PhaseInverter::AUDIO);
        let [left, right] = outputs.stereo(0);
        for at in 0..l.len() {
            left[at] = self.signs[0] * l[at];
            right[at] = self.signs[1] * r[at];
        }
    }
}
