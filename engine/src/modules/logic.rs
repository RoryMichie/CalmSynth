//! Modules of logic: the alternator, which counts notes, and the flip-flop, which counts the
//! times a gate opens.

use std::sync::Arc;

use super::Retrigger;
use super::random::{draw, seed};
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, GATE_OPENS, Gate, Input, Inputs, Module, ModuleSpec, Note,
    Numbering, Output, Outputs, Signal, Voice, VoiceInputs, VoiceOutputs, Voices, Voicing,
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

/// Gives out 1 while a is at b or above, and 0 once a falls more than the hysteresis below b, so
/// that a signal hovering at b does not chatter; channel by channel. Its inputs take what is
/// connected as it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comparator {
    /// How far below b a must fall before the output goes back to 0.
    pub hysteresis: f32,
}

impl Comparator {
    pub const A: usize = 0;
    pub const B: usize = 1;
}

struct ComparatorVoice {
    hysteresis: f32,
    high: [bool; 2],
}

impl ModuleSpec for Comparator {
    fn name(&self) -> &'static str {
        "comparator"
    }

    fn short_name(&self) -> &'static str {
        "compare"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "hysteresis",
            value: SettingValue::Number {
                value: f64::from(self.hysteresis),
                unit: "",
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "hysteresis" => {
                let gap = change.number()?;
                if !(gap >= 0.0 && gap.is_finite()) {
                    return Err(EditError::OutOfRange);
                }
                Ok(Arc::new(Self {
                    hysteresis: gap as f32,
                }))
            }
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![Input::straight("a", 0.0), Input::straight("b", 0.0)]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::stereo("out", 0.0, 1.0).sound()]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ComparatorVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || ComparatorVoice {
            hysteresis: self.hysteresis,
            high: [false; 2],
        })
    }
}

impl Voice for ComparatorVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (a, b) = (inputs.stereo(Comparator::A), inputs.stereo(Comparator::B));
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            let high = &mut self.high[channel];
            for ((sample, &a), &b) in made.iter_mut().zip(a[channel]).zip(b[channel]) {
                *high = if *high {
                    a >= b - self.hysteresis
                } else {
                    a >= b
                };
                *sample = if *high { 1.0 } else { 0.0 };
            }
        }
    }
}

/// What a math module does with a and b.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathOperator {
    /// The lower of the two: on signals from 0 to 1, a fuzzy and.
    Min,
    /// The higher of the two: on signals from 0 to 1, a fuzzy or.
    Max,
    /// a less b.
    Difference,
    /// a without its sign; on sound, a full-wave rectifier, which puts it up an octave.
    Absolute,
    /// From a to b in a straight line as the mix goes from 0 to 1.
    Crossfade,
}

const MATH_OPERATORS: [MathOperator; 5] = [
    MathOperator::Min,
    MathOperator::Max,
    MathOperator::Difference,
    MathOperator::Absolute,
    MathOperator::Crossfade,
];

/// Arithmetic on signals, channel by channel: the lower or higher of two, their difference, one
/// without its sign, or a crossfade from one to the other. Its inputs take what is connected as
/// it is, and its output is sound, so it works as well on sound as on modulators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Math {
    pub operator: MathOperator,
}

impl Math {
    pub const A: usize = 0;
    pub const B: usize = 1;
    pub const MIX: usize = 2;
}

struct MathVoice {
    operator: MathOperator,
}

impl ModuleSpec for Math {
    fn name(&self) -> &'static str {
        "math"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "operator",
            value: SettingValue::Choice {
                chosen: MATH_OPERATORS
                    .iter()
                    .position(|&o| o == self.operator)
                    .unwrap_or(0),
                options: options::MATH_OPERATORS,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "operator" => Ok(Arc::new(Self {
                operator: MATH_OPERATORS[change.choice(options::MATH_OPERATORS)?],
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::straight("a", 0.0),
            Input::straight("b", 0.0).used(self.operator != MathOperator::Absolute),
            Input::straight("mix", 0.5).used(self.operator == MathOperator::Crossfade),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        // Where it lies for a and b that swing from -1 to 1.
        let (lowest, highest) = match self.operator {
            MathOperator::Difference => (-2.0, 2.0),
            MathOperator::Absolute => (0.0, 1.0),
            _ => (-1.0, 1.0),
        };
        vec![Output::stereo("out", lowest, highest).sound()]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<MathVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || MathVoice {
            operator: self.operator,
        })
    }
}

impl Voice for MathVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (a, b, mix) = (
            inputs.stereo(Math::A),
            inputs.stereo(Math::B),
            inputs.stereo(Math::MIX),
        );
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            let (a, b, mix) = (a[channel], b[channel], mix[channel]);
            for (at, sample) in made.iter_mut().enumerate() {
                *sample = match self.operator {
                    MathOperator::Min => a[at].min(b[at]),
                    MathOperator::Max => a[at].max(b[at]),
                    MathOperator::Difference => a[at] - b[at],
                    MathOperator::Absolute => a[at].abs(),
                    MathOperator::Crossfade => a[at] + (b[at] - a[at]) * mix[at],
                };
            }
        }
    }
}

/// What a logic module does with its gates a and b.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogicOperator {
    And,
    Or,
    Xor,
    /// a alone, b not used: with the output inverted, not a.
    A,
}

const LOGIC_OPERATORS: [LogicOperator; 4] = [
    LogicOperator::And,
    LogicOperator::Or,
    LogicOperator::Xor,
    LogicOperator::A,
];

/// Logic on two gates, each open from 0.5 and closed below 0.45: and, or, xor, or a alone, and a
/// switch that inverts the output, which gives nand, nor, xnor, and not. Its output is 1 or 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Logic {
    pub operator: LogicOperator,
    pub invert: bool,
}

impl Logic {
    pub const A: usize = 0;
    pub const B: usize = 1;
}

struct LogicVoice {
    operator: LogicOperator,
    invert: bool,
    gates: [Gate; 2],
}

impl ModuleSpec for Logic {
    fn name(&self) -> &'static str {
        "logic"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "operator",
                value: SettingValue::Choice {
                    chosen: LOGIC_OPERATORS
                        .iter()
                        .position(|&o| o == self.operator)
                        .unwrap_or(0),
                    options: options::LOGIC_OPERATORS,
                },
            },
            Setting {
                category: "",
                name: "invert",
                value: SettingValue::Switch(self.invert),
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
            "operator" => {
                changed.operator = LOGIC_OPERATORS[change.choice(options::LOGIC_OPERATORS)?]
            }
            "invert" => changed.invert = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::gate("a", 0.0, Combines::Adds),
            Input::gate("b", 0.0, Combines::Adds).used(self.operator != LogicOperator::A),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::mono("out", 0.0, 1.0).sound()]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<LogicVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || LogicVoice {
            operator: self.operator,
            invert: self.invert,
            gates: [Gate::default(); 2],
        })
    }
}

impl Voice for LogicVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (a, b) = (inputs.mono(Logic::A), inputs.mono(Logic::B));
        for ((sample, &a), &b) in outputs.mono(0).iter_mut().zip(a).zip(b) {
            self.gates[0].hear(a);
            self.gates[1].hear(b);
            let (a, b) = (self.gates[0].open, self.gates[1].open);
            let out = match self.operator {
                LogicOperator::And => a && b,
                LogicOperator::Or => a || b,
                LogicOperator::Xor => a != b,
                LogicOperator::A => a,
            } != self.invert;
            *sample = if out { 1.0 } else { 0.0 };
        }
    }
}

/// The most a counter counts to.
pub const MOST_COUNT: u32 = 128;

/// Counts the times its trigger opens, and lets every count-th through: the first after a reset,
/// then one in every count. What it lets through is the trigger's own gate, open for as long as
/// the trigger stays open, so a gated envelope after it plays notes of the trigger's length. Its
/// step output gives where in the count the latest opening fell, from 0 at the first to 1 at the
/// last. A reset opening starts the count again.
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

/// Sends each opening of its trigger to a, with the probability, or else to b: the output it
/// chose follows the trigger's gate for as long as it stays open, and the other stays shut. The
/// probability, from 0 to 1, is an input, read when the trigger opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProbabilityGate {
    pub probability: f32,
}

impl ProbabilityGate {
    pub const TRIGGER: usize = 0;
    pub const PROBABILITY: usize = 1;
}

struct ProbabilityVoice {
    trigger: Gate,
    to_a: bool,
    stream: u64,
}

impl ModuleSpec for ProbabilityGate {
    fn name(&self) -> &'static str {
        "probability gate"
    }

    fn short_name(&self) -> &'static str {
        "chance"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::gate("trigger", 0.0, Combines::Adds),
            Input::parameter("probability", self.probability, Combines::Adds),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![
            Output::mono("a", 0.0, 1.0).sound(),
            Output::mono("b", 0.0, 1.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ProbabilityVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        let mut voice = 0;
        Each::build(voices, || {
            let number = numbering.number(voice) + 1;
            voice += 1;
            ProbabilityVoice {
                trigger: Gate::default(),
                to_a: false,
                stream: seed(1000 + number),
            }
        })
    }
}

impl Voice for ProbabilityVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (trigger, probability) = (
            inputs.mono(ProbabilityGate::TRIGGER),
            inputs.mono(ProbabilityGate::PROBABILITY),
        );
        let [a, b] = outputs.mono_pair(0, 1);
        for (at, (a, b)) in a.iter_mut().zip(b.iter_mut()).enumerate() {
            if self.trigger.hear(trigger[at]) {
                let drawn = (draw(&mut self.stream) + 1.0) / 2.0;
                self.to_a = drawn < f64::from(probability[at]);
            }
            let open = self.trigger.open;
            *a = if open && self.to_a { 1.0 } else { 0.0 };
            *b = if open && !self.to_a { 1.0 } else { 0.0 };
        }
    }
}
