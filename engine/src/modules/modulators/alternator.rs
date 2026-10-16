//! The alternator: counts the notes played on the whole instrument and gives each note a step, in
//! turn or at random, held for as long as the note sounds. With two steps in turn, alternate notes
//! are 0 and 1: alternating timbres, or notes panned left and right in turn. Per voice to begin
//! with; global, its one held step is the latest note's.
//!
//! It is one module over all its voices (a `Module`, not a `Voice`), as its count must be shared
//! by them while each keeps the step its note was given.
//!
//! Tested in testing/tests/logic.rs: steps given in turn; the count running across voices while
//! each voice keeps its step; at random only its steps, and not always the same one.

use std::sync::Arc;

use crate::modules::random::{draw, seed};
use crate::document::EditError;
use crate::module::{
    EngineConfig, Input, Inputs, Module, ModuleSpec,
    Numbering, Output, Outputs, Voices, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// How an alternator picks each note's step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlternatorOrder {
    /// The steps one after another, round and round: with two, a flip-flop of notes.
    InTurn,
    /// A step drawn at random for every note.
    AtRandom,
}

const ORDERS: [AlternatorOrder; 2] = [AlternatorOrder::InTurn, AlternatorOrder::AtRandom];

/// The most steps an alternator has.
pub const MOST_STEPS: u32 = 128;

/// Counts the notes played on the whole instrument, and gives each voice the step its note came
/// at, held for as long as the note: with two steps, 0 for one note and 1 for the next. Its
/// output runs from 0 at the first step to 1 at the last, so a modulation from it goes from its
/// minimum to its maximum in equal steps.
///
/// Per voice, it is still one count: each voice holds the step its note was given, which a
/// per-voice count could not do, as every voice begins afresh with its note. For all voices,
/// the step is the latest note's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alternator {
    /// How many steps, from 2 to [`MOST_STEPS`].
    pub steps: u32,
    pub order: AlternatorOrder,
}

struct AlternatorModule {
    steps: u32,
    order: AlternatorOrder,
    /// The step the next note is given, in turn.
    next: u32,
    stream: u64,
    /// Each voice's step, from 0 to 1.
    held: Vec<f32>,
}

impl ModuleSpec for Alternator {
    fn name(&self) -> &'static str {
        "alternator"
    }

    fn short_name(&self) -> &'static str {
        "alt"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "steps",
                value: SettingValue::Whole {
                    value: i64::from(self.steps),
                    least: 2,
                    most: i64::from(MOST_STEPS),
                },
            },
            Setting {
                category: "",
                name: "order",
                value: SettingValue::Choice {
                    chosen: ORDERS.iter().position(|&o| o == self.order).unwrap_or(0),
                    options: options::ALTERNATOR_ORDERS,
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
            "steps" => {
                changed.steps = change.whole(2, i64::from(MOST_STEPS))? as u32;
            }
            "order" => changed.order = ORDERS[change.choice(options::ALTERNATOR_ORDERS)?],
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::mono("step", 0.0, 1.0).sound()]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        size_of::<AlternatorModule>() + voices * size_of::<f32>()
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Box::new(AlternatorModule {
            steps: self.steps,
            order: self.order,
            next: 0,
            // Seeded alike at every build, so that a render is repeatable.
            stream: seed(0),
            held: vec![0.0; voices],
        })
    }
}

impl Module for AlternatorModule {
    fn process(&mut self, voices: &Voices<'_>, _: Inputs<'_>, mut outputs: Outputs<'_>) {
        for &voice in voices.sounding() {
            outputs.mono(0, voice).fill(self.held[voice]);
        }
    }

    fn note_on(&mut self, voice: usize, _: bool) {
        let step = match self.order {
            AlternatorOrder::InTurn => {
                let step = self.next % self.steps;
                self.next = (step + 1) % self.steps;
                step
            }
            AlternatorOrder::AtRandom => {
                let along = (draw(&mut self.stream) + 1.0) / 2.0;
                ((along * f64::from(self.steps)) as u32).min(self.steps - 1)
            }
        };
        self.held[voice] = step as f32 / (self.steps - 1) as f32;
    }
}
