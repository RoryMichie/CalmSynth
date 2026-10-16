//! The stack (docs/modules/notes/stack.md): sources of notes joined into one.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing, lasting,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The fewest and most sources a stack joins, and the most notes it carries at once.
pub const FEWEST_SOURCES: usize = 2;
pub const MOST_SOURCES: usize = 8;
pub const MOST_STACKED: usize = 128;

/// Joins sources of notes into one: each source's notes, by the pitch, gate, velocity, and
/// pressure of what is copied for them connected to its block of inputs, given out on channels
/// of its own, a note taking the lowest channel free when it begins and keeping it until it ends;
/// each block's pitch moved by its semitones. Three blocks of the keys at 0, 4, and 7 semitones
/// play every key held as a major chord.
#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    /// Each source's semitones, one for each block.
    pub semitones: Arc<[i32]>,
    /// How many notes it carries at once: its channels.
    pub channels: usize,
}

impl Default for Stack {
    fn default() -> Self {
        Self {
            semitones: Arc::from(vec![0, 0]),
            channels: 16,
        }
    }
}

impl Stack {
    /// The block of inputs of source `k`, from 0: its pitch, gate, velocity, and pressure.
    pub const fn pitch(k: usize) -> usize {
        4 * k
    }
    pub const fn gate(k: usize) -> usize {
        4 * k + 1
    }
    pub const fn velocity(k: usize) -> usize {
        4 * k + 2
    }
    pub const fn pressure(k: usize) -> usize {
        4 * k + 3
    }
    pub const PITCH: usize = 0;
    pub const GATE: usize = 1;
    pub const VELOCITY: usize = 2;
    pub const PRESSURE: usize = 3;

    fn part(k: usize, part: &str) -> &'static str {
        lasting(&format!("source {} {part}", k + 1))
    }

    fn category(k: usize) -> &'static str {
        lasting(&format!("source {}", k + 1))
    }
}

impl ModuleSpec for Stack {
    fn name(&self) -> &'static str {
        "stack"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![
            Setting {
                category: "",
                name: "sources",
                value: SettingValue::Whole {
                    value: self.semitones.len() as i64,
                    least: FEWEST_SOURCES as i64,
                    most: MOST_SOURCES as i64,
                },
            },
            Setting {
                category: "",
                name: "notes at once",
                value: SettingValue::Whole {
                    value: self.channels as i64,
                    least: 1,
                    most: MOST_STACKED as i64,
                },
            },
        ];
        for (k, &semitones) in self.semitones.iter().enumerate() {
            settings.push(Setting {
                category: Self::category(k),
                name: Self::part(k, "semitones"),
                value: SettingValue::Whole {
                    value: i64::from(semitones),
                    least: -48,
                    most: 48,
                },
            });
        }
        settings
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        let mut semitones = self.semitones.to_vec();
        match name {
            "sources" => semitones.resize(change.whole(FEWEST_SOURCES as i64, MOST_SOURCES as i64)? as usize, 0),
            "notes at once" => changed.channels = change.whole(1, MOST_STACKED as i64)? as usize,
            _ => {
                let k = name
                    .strip_prefix("source ")
                    .and_then(|rest| rest.strip_suffix(" semitones"))
                    .and_then(|number| number.parse::<usize>().ok())
                    .and_then(|number| number.checked_sub(1))
                    .filter(|&k| k < semitones.len())
                    .ok_or(EditError::NoSuchSetting)?;
                semitones[k] = change.whole(-48, 48)? as i32;
            }
        }
        changed.semitones = Arc::from(semitones);
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        let mut inputs = Vec::with_capacity(4 * self.semitones.len());
        for k in 0..self.semitones.len() {
            let category = Self::category(k);
            let cable = |name: &str| {
                Input { straight: true, ..Input::parameter(lasting(&format!("source {} {name}", k + 1)), 0.0, Combines::Adds) }
                    .in_category(category)
            };
            inputs.push(cable("pitch").unit("semitones"));
            inputs.push(cable("gate"));
            inputs.push(cable("velocity"));
            inputs.push(cable("pressure"));
        }
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        vec![
            Output::mono("pitch", -69.0, 58.0).sound(),
            Output::mono("gate", 0.0, 1.0).sound().giving_numbers(),
            Output::mono("velocity", 0.0, 1.0).sound(),
            Output::mono("pressure", 0.0, 1.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerInputNote
    }

    fn note_channels(&self) -> Option<usize> {
        Some(self.channels)
    }

    fn stacked_sources(&self) -> usize {
        self.semitones.len()
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<StackVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || StackVoice { semitones: Arc::clone(&self.semitones) })
    }
}

struct StackVoice {
    semitones: Arc<[i32]>,
}

impl Voice for StackVoice {
    /// A channel's note says, by its lane, which source's block it carries.
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let k = usize::from(note.lane).min(self.semitones.len() - 1);
        let semitones = self.semitones[k] as f32;
        let pitch = inputs.mono(Stack::pitch(k));
        for (out, &pitch) in outputs.mono(Stack::PITCH).iter_mut().zip(pitch) {
            *out = pitch + semitones;
        }
        outputs.mono(Stack::GATE).copy_from_slice(inputs.mono(Stack::gate(k)));
        outputs.mono(Stack::VELOCITY).copy_from_slice(inputs.mono(Stack::velocity(k)));
        outputs.mono(Stack::PRESSURE).copy_from_slice(inputs.mono(Stack::pressure(k)));
    }
}
