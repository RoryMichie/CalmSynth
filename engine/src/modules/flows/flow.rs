//! The flow: a patch within the patch, played as one module. The modules it holds are inside it, and
//! outside it shows only its controls (engine/src/modules/flows/control.rs). It has no ports and
//! does nothing itself: its modules play as any module of the patch does, and it builds a module of
//! no state. Its voicing is global, and fixed. Its settings take no host slot. How the patch holds a
//! flow's modules, and the gestures and files of flows, are docs/engine/flows.md.
//!
//! Tested in testing/tests/flows.rs, with the gestures and files of flows.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{EngineConfig, Input, Inputs, Module, ModuleSpec, Numbering, Output, Outputs, Voices, Voicing};
use crate::modules::Oversampling;
use crate::settings::{Setting, SettingChange, SettingValue};

/// A flow: modules held as one, which the patch shows as one module whose ports are its
/// controls. It has no ports and does nothing itself; its members play as any module of the
/// patch does, and say which flow holds them (`Document::flow`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flow {
    /// What the flow is, for a player who asks.
    pub description: String,
    /// The file it was saved to or inserted from, which "Update flow" reads again.
    pub file: String,
    /// Its version, counted up by its author each time it is saved as a new one; Update flow says
    /// the version it came from and the one it goes to.
    pub version: i64,
    /// Whether everything within it plays for all voices, global whatever its own voicing says,
    /// as an effect does; otherwise each module plays as its own voicing says.
    pub for_all_voices: bool,
    /// Whether it has voices of its own (docs/engine/voices.md, section 2.1): a group, its notes
    /// becoming voices as the note module within it says, made when this is chosen
    /// (`editing::change_setting`), what is per voice within it per voice of its own voices, what
    /// comes in reaching every one of them, and what goes out summed.
    pub own_voices: bool,
    /// How many times the host's rate everything within it is built and run at, unless a flow
    /// within says otherwise (docs/engine/flows.md, section 9): none for as the flow around it,
    /// which at the top of the patch is the host's rate.
    pub oversampling: Option<Oversampling>,
}

/// A flow's voicing, as its "voicing" setting offers it.
const FLOW_VOICINGS: &[&str] = &["as its modules", "all voices", "its own voices"];

/// A flow's oversampling, as its "oversampling" setting offers it.
const FLOW_OVERSAMPLINGS: &[&str] = &["as the flow around it", "off", "2x", "4x", "8x"];

/// The oversampling each option of [`FLOW_OVERSAMPLINGS`] is, in order.
const OVERSAMPLINGS: [Option<Oversampling>; 5] =
    [None, Some(Oversampling::One), Some(Oversampling::Two), Some(Oversampling::Four), Some(Oversampling::Eight)];

/// The most a flow's version may be.
pub const MOST_VERSION: i64 = 1_000_000;

struct FlowState;

impl Module for FlowState {
    fn process(&mut self, _: &Voices<'_>, _: Inputs<'_>, _: Outputs<'_>) {}
}

impl ModuleSpec for Flow {
    fn name(&self) -> &'static str {
        "flows/flow"
    }

    fn short_name(&self) -> &'static str {
        "flow"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting { category: "", name: "description", value: SettingValue::Text { text: self.description.clone() } },
            Setting {
                category: "",
                name: "version",
                value: SettingValue::Whole { value: self.version, least: 0, most: MOST_VERSION },
            },
            Setting { category: "", name: "file", value: SettingValue::Text { text: self.file.clone() } },
            Setting {
                category: "",
                name: "voicing",
                value: SettingValue::Choice {
                    chosen: if self.own_voices { 2 } else { usize::from(self.for_all_voices) },
                    options: FLOW_VOICINGS,
                },
            },
            Setting {
                category: "",
                name: "oversampling",
                value: SettingValue::Choice {
                    chosen: OVERSAMPLINGS.iter().position(|&option| option == self.oversampling).unwrap_or(0),
                    options: FLOW_OVERSAMPLINGS,
                },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "description" => changed.description = change.text()?.to_string(),
            "file" => changed.file = change.text()?.to_string(),
            "version" => changed.version = change.whole(0, MOST_VERSION)?,
            "voicing" => {
                let chosen = change.choice(FLOW_VOICINGS)?;
                changed.for_all_voices = chosen == 1;
                changed.own_voices = chosen == 2;
            }
            "oversampling" => changed.oversampling = OVERSAMPLINGS[change.choice(FLOW_OVERSAMPLINGS)?],
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn outputs(&self) -> Vec<Output> {
        Vec::new()
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn plays_within_for_all_voices(&self) -> bool {
        self.for_all_voices
    }

    fn oversamples_within(&self) -> Option<Oversampling> {
        self.oversampling
    }

    fn owns_voices(&self) -> bool {
        self.own_voices
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, _: usize) -> usize {
        0
    }

    fn build(&self, _: &EngineConfig, _: Numbering) -> Box<dyn Module> {
        Box::new(FlowState)
    }
}
