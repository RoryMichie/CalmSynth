//! Modules of logic: the alternator, which counts notes, and the flip-flop, which counts the
//! times a gate opens.

use std::sync::Arc;

use super::Retrigger;
use super::random::{draw, seed};
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Gate, GATE_OPENS, Input, Inputs, Module, ModuleSpec, Note,
    Output, Outputs, Signal, Voice, VoiceInputs, VoiceOutputs, Voices, Voicing,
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
                name: "steps",
                value: SettingValue::Whole {
                    value: i64::from(self.steps),
                    least: 2,
                    most: i64::from(MOST_STEPS),
                },
            },
            Setting {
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
        vec![Output::mono("step", 0.0, 1.0)]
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

    fn build(&self, _: &EngineConfig, voices: usize) -> Box<dyn Module> {
        Box::new(AlternatorModule {
            steps: self.steps,
            order: self.order,
            next: 0,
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

/// A flip-flop: its output goes from low to high, or high to low, every time its trigger opens,
/// as a gate does, at [`GATE_OPENS`]. It is sound, from -1 to 1, so it halves a clock, and
/// halves a square wave into one an octave down, as the sub-oscillators of old synthesizers were
/// made; into a gate, it opens it every other time.
///
/// It is one sample late, which lets each of its steps be smoothed as the VA oscillator's are,
/// by polyBLEP, at the moment between samples where its trigger crossed the line, found by a
/// straight line between the two samples either side; so it is clean enough at audio rate to be
/// sound. A note sends it low as its retrigger says.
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

    /// Hears the trigger's next sample, and gives out the sample before.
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

    fn build(&self, _: &EngineConfig, voices: usize) -> Box<dyn Module> {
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
