//! The stack: sources of notes joined into one. Each source's notes, by what is copied for its
//! channels connected to the stack's block of inputs for it, are given out on the stack's own
//! channels, each moved by its block's semitones. Three blocks of the keys at 0, 4, and 7 semitones
//! play every key held as a major chord; a sequencer's block beside the keys' plays both. Its block
//! inputs are taken straight, never by way of a modulation.
//!
//! The module itself only adds semitones: the engine and the planner do the joining.
//!
//! * Which source a block carries: the source whose copies feed the block's gate input, without a
//!   delay, itself not a stack (`VoiceGroup::blocks` in engine/src/plan.rs, found as the planner
//!   finds a cabled group's source). A block fed by nothing, or by anything else, carries nothing.
//! * Its channels: each carries one note of one block's source at a time, the lowest free taken
//!   (`StackBoard` in engine/src/engine.rs): a sequencer's every channel, block by block, for good,
//!   from when the plan is made; a key, as it goes down, a channel in each block of the keys, let go
//!   as the key comes up. A key pressed again while held keeps its channels, the new number on its
//!   gate being the new note. A note beginning with every channel taken is not carried. The
//!   reference scheduler gives channels out alike.
//! * What a channel hears: a connection from a block's source into that block, at once, is heard
//!   channel by channel (`Across::Block`; docs/engine/planning.md, section 5.1), each channel
//!   carrying a note of the block hearing the source's channel it carries, and every other channel
//!   nothing. A channel's note is its source's, its lane the block it carries, by which the stack
//!   plays its block's inputs alone; a sequencer's channel's note is the keys' latest, as its own
//!   is.
//!
//! Tested in testing/tests/sequencers.rs: the keys at 0, 4, and 7 into a group's note play each key
//! held as the three keys pressed together would, to the bit, channels let go and taken again; a
//! step sequencer and the keys, more keys than it has channels, the same in any blocks, as the
//! reference, and split.
//!
//! Open: a connection into a block with a delay or latency on it is heard as from beyond the stack,
//! summed; a block fed by a stack carries nothing; the controller does not yet say which source a
//! block carries.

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
