//! The flip-flop: its output goes from low to high, or high to low, every time its trigger opens,
//! as a gate does (docs/engine/graph.md); each of its two channels flips on its own. Its output is
//! sound, from -1 to 1, so it halves a clock, and halves a square wave into one an octave down, as
//! the sub-oscillators of old synthesizers were made; into a gate, it opens it every other time.
//! It starts low, and a note sends it low at once, unsmoothed, as its retrigger says. Its voicing
//! follows its inputs.
//!
//! It is one sample late, which lets each of its steps be smoothed by polyBLEP, as the VA
//! oscillator's are, so that it does not alias and is clean enough at audio rate to be sound
//! (`Flip::next`). Its latency of one sample is declared.
//!
//! Tested in testing/tests/logic.rs: a square into it gives one at half the frequency
//! (`a_flip_flop_halves_a_square`), one sample late (`a_flip_flop_is_one_sample_late`).
//!
//! Open: the crossing is found by a straight line between two samples of a smoothed square, so its
//! step lands a fraction of a sample after the square's own, by an amount that moves a little with
//! where between samples the square's edge fell; how much that wander is heard on a sub-oscillator
//! has not been measured.

use std::sync::Arc;

use crate::document::EditError;
use crate::modules::Retrigger;
use crate::module::{
    Combines, Each, EngineConfig, GATE_OPENS, Gate, Input, Module, ModuleSpec, Note, Numbering, Output, Signal, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// A flip-flop, flipping each time its trigger opens, at [`GATE_OPENS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlipFlop {
    pub retrigger: Retrigger,
}

impl FlipFlop {
    /// The trigger.
    pub const TRIGGER: usize = 0;
}

/// One channel of a flip-flop.
#[derive(Clone, Copy)]
struct Flip {
    heard: Gate,
    high: bool,
    /// The trigger at the sample before.
    was: f32,
    /// The sample before, smoothed as far as is known: given out at this sample.
    before: f32,
}

impl Flip {
    const LOW: Self = Self {
        heard: Gate { open: false },
        high: false,
        was: 0.0,
        before: -1.0,
    };

    /// Hears the trigger's next sample, and gives out the sample before: where the trigger opens,
    /// the step is smoothed by polyBLEP at the moment between the two samples where it crossed
    /// [`GATE_OPENS`], found by a straight line between them.
    #[inline]
    fn next(&mut self, trigger: f32) -> f32 {
        let level = |high: bool| if high { 1.0 } else { -1.0 };
        let mut now = level(self.high);
        if self.heard.hear(trigger) {
            // Where between the two samples it crossed, from 0 at the one before to 1 at this.
            let apart = trigger - self.was;
            let at = if self.was < GATE_OPENS && apart > 0.0 {
                ((GATE_OPENS - self.was) / apart).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let old = now;
            self.high = !self.high;
            now = level(self.high);
            // polyBLEP's residual, half the step times (1 + t)^2 before the step and -(1 - t)^2
            // after, at t = -at and t = 1 - at samples from it.
            let half = (now - old) / 2.0;
            self.before += half * (1.0 - at) * (1.0 - at);
            now -= half * at * at;
        }
        self.was = trigger;
        std::mem::replace(&mut self.before, now)
    }
}

struct FlipFlopVoice {
    channels: [Flip; 2],
    retrigger: Retrigger,
}

impl ModuleSpec for FlipFlop {
    fn name(&self) -> &'static str {
        "flip-flop"
    }

    fn short_name(&self) -> &'static str {
        "flip"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "retrigger",
            value: SettingValue::Choice {
                chosen: self.retrigger.oscillator_choice(),
                options: options::OSCILLATOR_RETRIGGERS,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "retrigger" => Ok(Arc::new(Self {
                retrigger: Retrigger::for_oscillator(
                    change.choice(options::OSCILLATOR_RETRIGGERS)?,
                ),
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![Input {
            signal: Signal::Stereo,
            ..Input::gate("trigger", 0.0, Combines::Adds)
        }]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        1
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<FlipFlopVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || FlipFlopVoice {
            channels: [Flip::LOW; 2],
            retrigger: self.retrigger,
        })
    }
}

impl Voice for FlipFlopVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let trigger = inputs.stereo(FlipFlop::TRIGGER);
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            let flip = &mut self.channels[channel];
            for (sample, &heard) in made.iter_mut().zip(trigger[channel]) {
                *sample = flip.next(heard);
            }
        }
    }

    fn note_on(&mut self, first: bool) {
        if self.retrigger.restarts(first) {
            // Low from here; the gate as heard is kept, so a trigger held open does not count
            // as opening again.
            for flip in &mut self.channels {
                flip.high = false;
            }
        }
    }
}
