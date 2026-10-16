//! The MIDI controller: one controller as a signal, 0 to 1, what the player's controller of that
//! number most lately sent, on one channel or on any. It is a module for each controller in use,
//! rather than every controller of every channel on the note, as the engine writes every output
//! of every voice every span, and a tree of 2048 outputs is long to walk; the mod wheel is on the
//! note as well (engine/src/modules/core/note.rs). Global, and cannot be told otherwise. A new one
//! is the mod wheel on any channel.
//!
//! The engine keeps every controller's value in the voice board (docs/engine/voices.md, section 1;
//! `crate::module::midi_place`): seven bits as value / 127, and a controller 0 to 31 with its fine
//! part, 32 more, as (coarse + fine / 128) / 127 held to 1, so that seven bits alone reach 1 at 127
//! and fourteen move smoothly between the coarse steps. Any channel is the latest value whatever
//! channel sent it.
//!
//! Tested in testing/tests/midi.rs: `a_midi_controller_follows_its_number_and_channel` and
//! `the_mod_wheel_glides_to_its_value_and_takes_its_fine_part`.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    EngineConfig, Input, Inputs, Module, ModuleSpec, Numbering,
    Output as OutputPort, Outputs, Voices, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};
use super::host_macro::glide_to;

/// A MIDI controller: what the player's controller of that number most lately sent on the
/// channel, or on any channel, from 0 to 1, gliding to each new value as a macro does. Controllers
/// 0 to 31 take their fine parts, 32 to 63, as fourteen bits. Global, and cannot be told
/// otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MidiController {
    pub number: u8,
    /// 1 to 16, or none for any.
    pub channel: Option<u8>,
}

impl Default for MidiController {
    /// The mod wheel, on any channel.
    fn default() -> Self {
        Self {
            number: 1,
            channel: None,
        }
    }
}

/// The names MIDI gives the controllers most used, beside their numbers.
const CONTROLLER_NAMES: [(u8, &str); 19] = [
    (0, "bank select"),
    (1, "mod wheel"),
    (2, "breath"),
    (4, "foot"),
    (5, "portamento time"),
    (7, "volume"),
    (8, "balance"),
    (10, "pan"),
    (11, "expression"),
    (64, "sustain"),
    (65, "portamento"),
    (66, "sostenuto"),
    (67, "soft pedal"),
    (71, "resonance"),
    (72, "release time"),
    (73, "attack time"),
    (74, "brightness"),
    (120, "all sound off"),
    (123, "all notes off"),
];

impl MidiController {
    /// The controllers, by number with a name where MIDI gives one: "1 mod wheel", "3".
    fn controllers() -> &'static [&'static str] {
        crate::module::lasting_options((0..128u8).map(|number| {
            match CONTROLLER_NAMES.iter().find(|(n, _)| *n == number) {
                Some((_, name)) => format!("{number} {name}"),
                None => number.to_string(),
            }
        }))
    }

    /// Any channel, then 1 to 16.
    fn channels() -> &'static [&'static str] {
        crate::module::lasting_options(
            std::iter::once("any".to_string()).chain((1..=16).map(|c| c.to_string())),
        )
    }
}

struct MidiControllerState {
    place: usize,
    value: Option<crate::module::Rest>,
    glide: u32,
}

impl ModuleSpec for MidiController {
    fn name(&self) -> &'static str {
        "MIDI controller"
    }

    fn short_name(&self) -> &'static str {
        "MIDI"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "controller",
                value: SettingValue::Choice {
                    chosen: usize::from(self.number),
                    options: Self::controllers(),
                },
            },
            Setting {
                category: "",
                name: "channel",
                value: SettingValue::Choice {
                    chosen: self.channel.map_or(0, usize::from),
                    options: Self::channels(),
                },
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
            "controller" => changed.number = change.choice(Self::controllers())? as u8,
            "channel" => {
                changed.channel = match change.choice(Self::channels())? {
                    0 => None,
                    channel => Some(channel as u8),
                }
            }
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![OutputPort::mono("value", 0.0, 1.0).sound()]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, _: usize) -> usize {
        size_of::<MidiControllerState>()
    }

    fn build(&self, config: &EngineConfig, _: Numbering) -> Box<dyn Module> {
        Box::new(MidiControllerState {
            place: crate::module::midi_place(self.channel, self.number),
            value: None,
            glide: crate::module::rest_glide_samples(config.sample_rate),
        })
    }
}

impl Module for MidiControllerState {
    fn process(&mut self, voices: &Voices<'_>, _: Inputs<'_>, mut outputs: Outputs<'_>) {
        let target = voices.midi_at(self.place);
        glide_to(&mut self.value, target, self.glide, outputs.mono(0, 0));
    }
}
