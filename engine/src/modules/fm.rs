//! The classic FM kit: so many operators, each a wave read at a phase, run from the highest
//! numbered down to the first in one loop, each feeding the one it is set to feed, or the
//! output; feedback a one-sample delay inside the loop. docs/modules/kits/classic-fm.md has the design.

use std::sync::Arc;

use calmsynth_dsp::oscillator::{Phase, offset_of, sin_of_phase, step_of};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing, lasting, lasting_options,
};
use crate::modules::Retrigger;
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// The most operators the setting takes: a guard against a slip of the keyboard, not a bound of
/// the kit's own, as the splitter's bands have.
pub const MOST_OPERATORS: usize = 1024;

/// The waves an operator may read, the TX81Z's eight: the sine; the sine squared, keeping its
/// sign; the sine's first half alone; that squared; the sine at twice the rate over the first
/// half alone, and nothing over the second; that squared, keeping its sign; the same doubled
/// sine with its second quarter turned up, so two bumps; and those bumps squared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wave {
    Sine,
    SineSquared,
    HalfSine,
    HalfSineSquared,
    DoubleSine,
    DoubleSineSquared,
    DoubleBumps,
    DoubleBumpsSquared,
}

/// The waves, in the order the wave setting lists them.
const WAVES: [Wave; 8] = [
    Wave::Sine,
    Wave::SineSquared,
    Wave::HalfSine,
    Wave::HalfSineSquared,
    Wave::DoubleSine,
    Wave::DoubleSineSquared,
    Wave::DoubleBumps,
    Wave::DoubleBumpsSquared,
];

impl Wave {
    /// The wave at a phase, from -1 to 1.
    #[inline(always)]
    fn at(self, phase: Phase) -> f32 {
        // The first half of the cycle is where the phase, taken as signed, is not negative.
        let first_half = (phase as i64) >= 0;
        match self {
            Wave::Sine => sin_of_phase(phase),
            Wave::SineSquared => {
                let s = sin_of_phase(phase);
                s * s.abs()
            }
            Wave::HalfSine => {
                if first_half { sin_of_phase(phase) } else { 0.0 }
            }
            Wave::HalfSineSquared => {
                if first_half {
                    let s = sin_of_phase(phase);
                    s * s
                } else {
                    0.0
                }
            }
            Wave::DoubleSine => {
                if first_half { sin_of_phase(phase << 1) } else { 0.0 }
            }
            Wave::DoubleSineSquared => {
                if first_half {
                    let s = sin_of_phase(phase << 1);
                    s * s.abs()
                } else {
                    0.0
                }
            }
            Wave::DoubleBumps => {
                if first_half { sin_of_phase(phase << 1).abs() } else { 0.0 }
            }
            Wave::DoubleBumpsSquared => {
                if first_half {
                    let s = sin_of_phase(phase << 1);
                    s * s
                } else {
                    0.0
                }
            }
        }
    }
}

/// What an operator's output goes into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destination {
    /// The kit's output, as a carrier.
    Output,
    /// The phase of an operator below it, from 0, as a modulator.
    Operator(usize),
}

/// One operator, as its spec has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Operator {
    /// Where the ratio rests, in times the kit's pitch; used unless the operator is fixed.
    pub ratio: f32,
    /// Where the frequency rests, in hertz; used when the operator is fixed.
    pub frequency: f32,
    /// Where the index rests: the amplitude of the operator's output, the peak phase deviation
    /// in radians where it feeds another operator, and the gain where it feeds the output.
    pub index: f32,
    /// Where the feedback rests, in radians, of what the feedback source gave.
    pub feedback: f32,
    /// Whether the operator plays its frequency rather than its ratio of the pitch.
    pub fixed: bool,
    pub destination: Destination,
    /// The operator whose last two outputs, averaged, are fed back into this one's phase, from
    /// 0; itself where it is its own number.
    pub feedback_from: usize,
    pub wave: Wave,
}

impl Operator {
    /// A carrier at the pitch, at full index, fed back from itself and not at all.
    pub fn carrier() -> Self {
        Self {
            ratio: 1.0,
            frequency: 440.0,
            index: 1.0,
            feedback: 0.0,
            fixed: false,
            destination: Destination::Output,
            feedback_from: 0,
            wave: Wave::Sine,
        }
    }
}

/// The classic FM kit. The operators are numbered from 1 as the player sees them, and from 0
/// here; operator N runs first and feeds down, so a path from an operator to one above it can
/// only be feedback, a sample late.
#[derive(Clone, Debug, PartialEq)]
pub struct FmKit {
    /// Where the pitch rests, in semitones from the note.
    pub pitch: f32,
    pub retrigger: Retrigger,
    pub operators: Vec<Operator>,
}

impl FmKit {
    /// The pitch input.
    pub const PITCH: usize = 0;
    /// The kit's output: every carrier added.
    pub const AUDIO: usize = 0;
    /// How many inputs each operator has.
    pub const PORTS: usize = 5;

    /// The inputs of operator `k`, from 0.
    pub const fn ratio(k: usize) -> usize {
        1 + Self::PORTS * k
    }
    pub const fn frequency(k: usize) -> usize {
        2 + Self::PORTS * k
    }
    pub const fn index(k: usize) -> usize {
        3 + Self::PORTS * k
    }
    pub const fn feedback(k: usize) -> usize {
        4 + Self::PORTS * k
    }
    pub const fn phase(k: usize) -> usize {
        5 + Self::PORTS * k
    }
    /// The output of operator `k`, from 0.
    pub const fn out(k: usize) -> usize {
        1 + k
    }

    /// So many operators as a stack: each feeds the one below it at an index of 1, and the first
    /// is the carrier.
    pub fn stack(operators: usize) -> Self {
        let operators = operators.clamp(1, MOST_OPERATORS);
        Self {
            pitch: 0.0,
            retrigger: Retrigger::EveryNote,
            operators: (0..operators)
                .map(|k| Operator {
                    destination: if k == 0 {
                        Destination::Output
                    } else {
                        Destination::Operator(k - 1)
                    },
                    feedback_from: k,
                    ..Operator::carrier()
                })
                .collect(),
        }
    }

    /// The same kit with operator `k` changed.
    pub fn with_operator(mut self, k: usize, operator: Operator) -> Self {
        self.operators[k] = operator;
        self
    }

    fn operator_name(k: usize) -> &'static str {
        lasting(&format!("operator {}", k + 1))
    }

    fn part_name(k: usize, part: &str) -> &'static str {
        lasting(&format!("operator {} {part}", k + 1))
    }

    /// The choices of operator `k`'s destination: the output, then each operator below it.
    fn destination_options(k: usize) -> &'static [&'static str] {
        lasting_options(
            std::iter::once("output".to_string())
                .chain((0..k).map(|j| format!("operator {}", j + 1))),
        )
    }

    /// The choices of where operator `k`'s feedback comes from: itself, then every other.
    fn feedback_options(&self, k: usize) -> &'static [&'static str] {
        lasting_options(
            std::iter::once("itself".to_string()).chain(
                (0..self.operators.len())
                    .filter(|&j| j != k)
                    .map(|j| format!("operator {}", j + 1)),
            ),
        )
    }

    /// The operator a choice of `feedback_options` names, for operator `k`.
    fn feedback_chosen(&self, k: usize, choice: usize) -> usize {
        if choice == 0 {
            k
        } else {
            (0..self.operators.len()).filter(|&j| j != k).nth(choice - 1).unwrap_or(k)
        }
    }

    /// The setting named, as operator `k` and the part, where it is an operator's.
    fn operator_setting(name: &str) -> Option<(usize, &str)> {
        let rest = name.strip_prefix("operator ")?;
        let (number, part) = rest.split_once(' ')?;
        let k = number.parse::<usize>().ok()?.checked_sub(1)?;
        Some((k, part))
    }
}

struct Kit {
    retrigger: Retrigger,
    period: f64,
    operators: Vec<Operator>,
    /// For each channel, each operator's phase; then for each channel, each operator's last
    /// output and the one before, for feedback.
    phases: Box<[Phase]>,
    history: Box<[f32]>,
    /// What this sample's operators above have fed each operator, in radians, and each
    /// operator's output this sample.
    scratch: Box<[f32]>,
}

impl Kit {
    fn storage(operators: usize) -> (usize, usize, usize) {
        (2 * operators, 2 * 2 * operators, 2 * operators)
    }
}

impl ModuleSpec for FmKit {
    fn name(&self) -> &'static str {
        "classic FM kit"
    }

    fn short_name(&self) -> &'static str {
        "FM"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    /// Free of anything, a kit runs fixed at 2 Hz, its operators keeping their ratios to that,
    /// and never restarts.
    fn freed(&self) -> Option<Arc<dyn ModuleSpec>> {
        Some(Arc::new(Self {
            retrigger: Retrigger::Never,
            operators: self
                .operators
                .iter()
                .map(|operator| Operator {
                    fixed: true,
                    frequency: 2.0 * operator.ratio,
                    ..*operator
                })
                .collect(),
            ..self.clone()
        }))
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![
            Setting {
                category: "",
                name: "operators",
                value: SettingValue::Whole {
                    value: self.operators.len() as i64,
                    least: 1,
                    most: MOST_OPERATORS as i64,
                },
            },
            Setting {
                category: "",
                name: "retrigger",
                value: SettingValue::Choice {
                    chosen: self.retrigger.oscillator_choice(),
                    options: options::OSCILLATOR_RETRIGGERS,
                },
            },
        ];
        for (k, operator) in self.operators.iter().enumerate() {
            let category = Self::operator_name(k);
            let feedback_options = self.feedback_options(k);
            settings.extend([
                Setting {
                    category,
                    name: Self::part_name(k, "fixed"),
                    value: SettingValue::Switch(operator.fixed),
                },
                Setting {
                    category,
                    name: Self::part_name(k, "destination"),
                    value: SettingValue::Choice {
                        chosen: match operator.destination {
                            Destination::Output => 0,
                            Destination::Operator(j) => 1 + j,
                        },
                        options: Self::destination_options(k),
                    },
                },
                Setting {
                    category,
                    name: Self::part_name(k, "feedback from"),
                    value: SettingValue::Choice {
                        chosen: if operator.feedback_from == k {
                            0
                        } else {
                            1 + (0..self.operators.len())
                                .filter(|&j| j != k)
                                .position(|j| j == operator.feedback_from)
                                .unwrap_or(0)
                        },
                        options: feedback_options,
                    },
                },
                Setting {
                    category,
                    name: Self::part_name(k, "wave"),
                    value: SettingValue::Choice {
                        chosen: WAVES.iter().position(|&w| w == operator.wave).unwrap_or(0),
                        options: options::FM_WAVES,
                    },
                },
            ]);
        }
        settings
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "operators" => {
                let count = change.whole(1, MOST_OPERATORS as i64)? as usize;
                // An operator that goes takes any feedback from it with it; one that is new
                // feeds the one below it, as a stack does.
                changed.operators.truncate(count);
                for operator in &mut changed.operators {
                    if operator.feedback_from >= count {
                        operator.feedback_from = usize::MAX;
                    }
                }
                for (k, operator) in changed.operators.iter_mut().enumerate() {
                    if operator.feedback_from == usize::MAX {
                        operator.feedback_from = k;
                    }
                }
                while changed.operators.len() < count {
                    let k = changed.operators.len();
                    changed.operators.push(Operator {
                        destination: Destination::Operator(k - 1),
                        feedback_from: k,
                        ..Operator::carrier()
                    });
                }
            }
            "retrigger" => {
                changed.retrigger =
                    Retrigger::for_oscillator(change.choice(options::OSCILLATOR_RETRIGGERS)?)
            }
            _ => {
                let (k, part) = Self::operator_setting(name).ok_or(EditError::NoSuchSetting)?;
                if k >= self.operators.len() {
                    return Err(EditError::NoSuchSetting);
                }
                match part {
                    "fixed" => changed.operators[k].fixed = change.switch()?,
                    "destination" => {
                        let chosen = change.choice(Self::destination_options(k))?;
                        changed.operators[k].destination = if chosen == 0 {
                            Destination::Output
                        } else {
                            Destination::Operator(chosen - 1)
                        };
                    }
                    "feedback from" => {
                        let chosen = change.choice(self.feedback_options(k))?;
                        changed.operators[k].feedback_from = self.feedback_chosen(k, chosen);
                    }
                    "wave" => {
                        changed.operators[k].wave = WAVES[change.choice(options::FM_WAVES)?]
                    }
                    _ => return Err(EditError::NoSuchSetting),
                }
            }
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        let mut inputs = vec![Input::pitch("pitch", self.pitch, 1.0)];
        for (k, operator) in self.operators.iter().enumerate() {
            let category = Self::operator_name(k);
            inputs.extend([
                Input::parameter(Self::part_name(k, "ratio"), operator.ratio, Combines::Adds)
                    .unit("times")
                    .depth(0.0, 1.0)
                    .range(0.0, 16.0)
                    .used(!operator.fixed)
                    .in_category(category),
                Input::parameter(Self::part_name(k, "frequency"), operator.frequency, Combines::Adds)
                    .unit("Hz")
                    .depth(-1.0, 1.0)
                    .used(operator.fixed)
                    .in_category(category),
                // Randomize draws an index to 4, as one into the output is its gain, and
                // feedback to 1.5, past which it is mostly noise.
                Input::parameter(Self::part_name(k, "index"), operator.index, Combines::Adds)
                    .depth(0.0, 1.0)
                    .range(0.0, 20.0)
                    .random(0.0, 4.0)
                    .in_category(category),
                Input::parameter(Self::part_name(k, "feedback"), operator.feedback, Combines::Adds)
                    .depth(0.0, 1.0)
                    .range(0.0, 10.0)
                    .random(0.0, 1.5)
                    .in_category(category),
                Input::stereo_parameter(Self::part_name(k, "phase"), 0.0, Combines::Adds)
                    .unit("cycles")
                    .in_category(category),
            ]);
        }
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        let mut outputs = vec![Output::audio("audio")];
        outputs.extend(
            (0..self.operators.len())
                .map(|k| Output::audio(Self::operator_name(k)).in_category(Self::operator_name(k))),
        );
        outputs
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        let (phases, history, scratch) = Kit::storage(self.operators.len());
        let each = phases * size_of::<Phase>()
            + (history + scratch) * size_of::<f32>()
            + self.operators.len() * size_of::<Operator>();
        Each::<Kit>::memory(voices) + voices * each
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (phases, history, scratch) = Kit::storage(self.operators.len());
        Each::build(numbering.count, || Kit {
            retrigger: self.retrigger,
            period: 1.0 / config.sample_rate,
            operators: self.operators.clone(),
            phases: vec![0; phases].into_boxed_slice(),
            history: vec![0.0; history].into_boxed_slice(),
            scratch: vec![0.0; scratch].into_boxed_slice(),
        })
    }
}

impl Kit {
    /// One sample of one channel: every operator from the last down to the first, each fed by
    /// those above it this sample and by its feedback source's last two outputs averaged, as the
    /// DX7 did; what feeds the output is added up and returned.
    #[inline(always)]
    fn sample(&mut self, channel: usize, hertz: f32, at: usize, inputs: &VoiceInputs<'_>) -> f32 {
        let n = self.operators.len();
        let (phases, _) = self.phases.split_at_mut(2 * n);
        let phases = &mut phases[channel * n..(channel + 1) * n];
        let (last, before) = self.history.split_at_mut(2 * n);
        let last = &mut last[channel * n..(channel + 1) * n];
        let before = &mut before[channel * n..(channel + 1) * n];
        let (fed, out) = self.scratch.split_at_mut(n);
        fed.fill(0.0);
        let mut sum = 0.0f32;
        for k in (0..n).rev() {
            let operator = &self.operators[k];
            let frequency = if operator.fixed {
                inputs.mono(FmKit::frequency(k))[at]
            } else {
                hertz * inputs.mono(FmKit::ratio(k))[at]
            };
            let source = operator.feedback_from;
            let feedback = inputs.mono(FmKit::feedback(k))[at] * 0.5 * (last[source] + before[source]);
            let radians = fed[k] + feedback;
            let cycles = radians * (1.0 / std::f32::consts::TAU)
                + inputs.channel(FmKit::phase(k), channel)[at];
            // Read where the phase is, then step on, as the oscillator does, so that one
            // operator alone is the sine oscillator to the bit.
            let read = phases[k].wrapping_add(offset_of(cycles));
            phases[k] = phases[k].wrapping_add(step_of(f64::from(frequency) * self.period));
            let y = operator.wave.at(read) * inputs.mono(FmKit::index(k))[at];
            out[k] = y;
            match operator.destination {
                Destination::Operator(j) if j < k => fed[j] += y,
                _ => sum += y,
            }
        }
        before.copy_from_slice(last);
        last.copy_from_slice(out);
        sum
    }

    fn alike(&self, inputs: &VoiceInputs<'_>) -> bool {
        let n = self.operators.len();
        let pitch = inputs.stereo(FmKit::PITCH);
        pitch[0] == pitch[1]
            && (0..n).all(|k| {
                let phase = inputs.stereo(FmKit::phase(k));
                phase[0] == phase[1]
            })
            && self.phases[..n] == self.phases[n..]
            && self.history[..n] == self.history[n..2 * n]
            && self.history[2 * n..3 * n] == self.history[3 * n..]
    }
}

impl Voice for Kit {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let n = self.operators.len();
        let span = inputs.span();
        // Where the two sides are alike in every bit, inputs and state, the right is the left,
        // computed once and copied, as the oscillator does.
        let alike = self.alike(&inputs);
        let channels = if alike { 1 } else { 2 };
        for channel in 0..channels {
            let pitch = inputs.channel(FmKit::PITCH, channel);
            for at in 0..span {
                let sum = self.sample(channel, pitch[at], at, &inputs);
                outputs.stereo(FmKit::AUDIO)[channel][at] = sum;
                for k in 0..n {
                    outputs.stereo(FmKit::out(k))[channel][at] = self.scratch[n + k];
                }
            }
        }
        if alike {
            for port in 0..=n {
                let [left, right] = outputs.stereo(port);
                right.copy_from_slice(left);
            }
            let (left, right) = self.phases.split_at_mut(n);
            right.copy_from_slice(left);
            let (last, before) = self.history.split_at_mut(2 * n);
            let (last_left, last_right) = last.split_at_mut(n);
            last_right.copy_from_slice(last_left);
            let (before_left, before_right) = before.split_at_mut(n);
            before_right.copy_from_slice(before_left);
        }
    }

    fn note_on(&mut self, first: bool) {
        if self.retrigger.restarts(first) {
            self.phases.fill(0);
            self.history.fill(0.0);
        }
    }
}
