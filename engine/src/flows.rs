//! What a flow shows outside (docs/engine/flows.md): its controls, in its own order and
//! categories, and which way each faces.

use crate::document::{Document, End, ModuleId};
use crate::module::ModuleSpec;
use crate::modules::ControlType;
use crate::settings::SettingValue;

/// What a control is, read from its settings, or none for a module that is not a control.
pub fn control_type(spec: &dyn ModuleSpec) -> Option<ControlType> {
    if spec.name() != "control" {
        return None;
    }
    spec.settings().into_iter().find_map(|setting| match setting.value {
        SettingValue::Choice { chosen, options } if setting.name == "type" => Some(match options[chosen] {
            "choice" => ControlType::Choice,
            "sound in" => ControlType::SoundIn,
            "out" => ControlType::Out,
            "exposed" => ControlType::Exposed,
            "wavetable" => ControlType::Wavetable,
            "section" => ControlType::Section,
            _ => ControlType::Number,
        }),
        _ => None,
    })
}

/// A text setting of a module, empty where it has none of that name.
pub fn text_setting(spec: &dyn ModuleSpec, name: &str) -> String {
    spec.settings()
        .into_iter()
        .find_map(|setting| match setting.value {
            SettingValue::Text { text } if setting.name == name => Some(text),
            _ => None,
        })
        .unwrap_or_default()
}

/// Whether a control takes what it carries from outside its flow through its own input: a number,
/// a choice, or sound in.
pub fn faces_in(kind: ControlType) -> bool {
    matches!(kind, ControlType::Number | ControlType::Choice | ControlType::SoundIn)
}

/// What an exposed control shows: the module of its flow it names, and the part, empty for the
/// whole module; none where it names no module the flow holds.
pub fn exposed(document: &Document, flow: ModuleId, control: ModuleId) -> Option<(ModuleId, String)> {
    let spec = document.module(control)?;
    if !matches!(control_type(spec), Some(ControlType::Exposed | ControlType::Wavetable)) {
        return None;
    }
    let name = text_setting(spec, "exposes");
    let target = document
        .within(flow)
        .into_iter()
        .find(|&id| id != control && document.name(id) == Some(name.trim()))?;
    Some((target, text_setting(spec, "part").trim().to_string()))
}

/// One of a flow's controls as the flow shows it outside.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub control: ModuleId,
    pub kind: ControlType,
    /// What the player calls it: its label, or the module's name where it has none.
    pub label: String,
    /// Its categories, outermost first; empty where it has none.
    pub category: Vec<String>,
    /// Its description as its maker wrote it, formulas unworked.
    pub description: String,
}

impl Face {
    /// The port that faces outside: the input of a control that takes from outside, the output
    /// of one that gives.
    pub fn outside(&self) -> End {
        self.control.port(0)
    }
}

/// A category's text cut into categories within categories, at commas.
pub fn categories(text: &str) -> Vec<String> {
    text.split(',').map(str::trim).filter(|each| !each.is_empty()).map(str::to_string).collect()
}

/// The controls a flow holds itself, as it shows them outside, in the order they were added.
pub fn interface(document: &Document, flow: ModuleId) -> Vec<Face> {
    document
        .members(flow)
        .into_iter()
        .filter_map(|control| {
            let spec = document.module(control)?;
            let kind = control_type(spec)?;
            let label = text_setting(spec, "label");
            Some(Face {
                control,
                kind,
                label: if label.trim().is_empty() {
                    document.name(control).unwrap_or_default().to_string()
                } else {
                    label.trim().to_string()
                },
                category: categories(&text_setting(spec, "category")),
                description: text_setting(spec, "description"),
            })
        })
        .collect()
}

/// Whether an input is one a flow shows outside: a control's own input, where the control takes
/// from outside.
pub fn is_outside_input(document: &Document, input: End) -> bool {
    input.port == 0
        && document.flow(input.module).is_some()
        && document.module(input.module).and_then(control_type).is_some_and(faces_in)
}

/// The flow a module made to feed an input belongs in: the one outside the flow where the input
/// is one its flow shows outside, and otherwise the input's module's own.
pub fn flow_feeding(document: &Document, input: End) -> Option<ModuleId> {
    if is_outside_input(document, input) {
        document.flow(input.module).and_then(|flow| document.flow(flow))
    } else {
        document.flow(input.module)
    }
}

/// The flow a module made to be fed by an output belongs in: the one outside the flow where the
/// output is one its flow shows outside, and otherwise the output's module's own.
pub fn flow_fed_by(document: &Document, output: End) -> Option<ModuleId> {
    let gives_outside = output.port == 0
        && document.flow(output.module).is_some()
        && document.module(output.module).and_then(control_type) == Some(ControlType::Out);
    if gives_outside {
        document.flow(output.module).and_then(|flow| document.flow(flow))
    } else {
        document.flow(output.module)
    }
}
