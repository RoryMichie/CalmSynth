//! The counter: a clock divider. It counts the times its trigger opens and lets through the first
//! after a reset, then one in every count. What it lets through is the trigger's own gate, open
//! for as long as the trigger stays open, so a gated envelope after it plays notes of the trigger's
//! length; a reset closes it at once. Its step output says where in the count the latest opening
//! fell, and keeps it until the next opening after a reset. Its inputs are gates
//! (docs/engine/graph.md); its voicing follows them.
//!
//! Tested in testing/tests/modulators.rs: with a count of 3, openings 0, 3, 6, and 9 of a 100 Hz
//! trigger pass, each for as long as it is open, and the step runs 0, 0.5, 1, 0
//! (`a_counter_lets_through_one_in_every_count_and_starts_again_at_a_reset`); every opening after
//! a reset passes, whatever the count (`a_counter_reset_makes_the_next_opening_the_first`).

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Gate, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The most a counter counts to.
pub const MOST_COUNT: u32 = 128;

/// Counts its trigger's openings and lets every count-th through. Its step output runs from 0
/// at the first of the count to 1 at the last, `at / (count - 1)`, and is 0 throughout at a count
/// of 1, where every opening passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counter {
    pub count: u32,
}

impl Counter {
    pub const TRIGGER: usize = 0;
    pub const RESET: usize = 1;
    pub const OUT: usize = 0;
    pub const STEP: usize = 1;
}

struct CounterVoice {
    count: u32,
    trigger: Gate,
    reset: Gate,
    /// Where the latest opening fell in the count; the next is at one more.
    at: u32,
    /// Whether an opening has come since the last reset.
    started: bool,
    /// Whether the latest opening is let through.
    passing: bool,
}

impl ModuleSpec for Counter {
    fn name(&self) -> &'static str {
        "counter"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "count",
            value: SettingValue::Whole {
                value: i64::from(self.count),
                least: 1,
                most: i64::from(MOST_COUNT),
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "count" => Ok(Arc::new(Self {
                count: change.whole(1, i64::from(MOST_COUNT))? as u32,
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::gate("trigger", 0.0, Combines::Adds),
            Input::gate("reset", 0.0, Combines::Adds),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![
            Output::mono("out", 0.0, 1.0).sound(),
            Output::mono("step", 0.0, 1.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<CounterVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || CounterVoice {
            count: self.count,
            trigger: Gate::default(),
            reset: Gate::default(),
            at: 0,
            started: false,
            passing: false,
        })
    }
}

impl Voice for CounterVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (trigger, reset) = (inputs.mono(Counter::TRIGGER), inputs.mono(Counter::RESET));
        let [out, step] = outputs.mono_pair(Counter::OUT, Counter::STEP);
        let last = (self.count - 1).max(1) as f32;
        for (at, (out, step)) in out.iter_mut().zip(step.iter_mut()).enumerate() {
            if self.reset.hear(reset[at]) {
                self.started = false;
                self.passing = false;
            }
            if self.trigger.hear(trigger[at]) {
                self.at = if self.started {
                    (self.at + 1) % self.count
                } else {
                    0
                };
                self.started = true;
                self.passing = self.at == 0;
            }
            *out = if self.passing && self.trigger.open {
                1.0
            } else {
                0.0
            };
            *step = self.at as f32 / last;
        }
    }
}
