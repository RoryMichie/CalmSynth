//! The function: a signal in, `x`, and a typed formula of it out. A modulation from the keyboard
//! or a velocity is a straight line, and many of an instrument's numbers bend: a piano's
//! inharmonicity is about 0.0001 in the bass and 0.01 at the top, a hundredfold, and its decays and
//! hammers bend likewise. The function is how to bend them. To bring the note's key, -69 to 58, to
//! 0 to 1, modulate x with a minimum of 0 and a maximum of 1. Its inputs are taken straight
//! (docs/engine/graph.md); its voicing follows them.
//!
//! The formula is in the language of docs/files/wavetables.md, with `x` and `m`, the memory, of
//! its own. It is played from a table worked out when it is typed (`calmsynth_wavetables::function`,
//! in wavetables/src/curve.rs: double precision, a `rand` drawn once a place from a fixed seed, so
//! the same formula gives the same table), or, where the range is any or the memory is the
//! formula's, run as typed by a program (`calmsynth_dsp::program`, which holds how, and what it
//! costs), which the patch file and the edits hand the module beside its table
//! (`SettingChange::Program`, by `calmsynth_patchfile::formula_change`). A formula with `rand` has
//! no program, as it would be drawn afresh every sample: it plays from its table, its range of any
//! is -1 to 1, and a memory of formula hears nothing. The controller offers snippets beside the
//! formula's box (controller/CalmSynth/snippets.json, the `function` list).
//!
//! Its output declares the formula's lowest and highest over its range, so that a modulation made
//! from it knows its ends. A formula or a range changed moves the ends of the modulations made
//! from it, so that a curve always spans their minimum to their maximum (docs/engine/modulation.md,
//! section 3). Inserted into a path of sound or before a modulation, it takes the signal up by x,
//! over -1 to 1 where that goes below 0 (`ModuleSpec::shapes`, `ModuleSpec::hearing`).
//!
//! Tested in testing/tests/modulators.rs: the formula of x held to its range, its declared ends, any
//! range, the memories and their resets as the reference in any blocks, a steady x settling to the
//! same bits as a sample at a time, saved and loaded, and modulations' ends as the formula and range
//! change. The table in wavetables/src/curve.rs, the program in dsp/src/program.rs and
//! wavetables/src/formula.rs, and every function snippet in testing/tests/snippets.rs.

use std::sync::Arc;

use calmsynth_dsp::mseg::TABLE;
use calmsynth_dsp::program::{Keeps, Program, SPAN};

use crate::document::EditError;
use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{FormulaAbout, Setting, SettingChange, SettingValue, options};

/// What a function's input runs over: what the module declares as its lowest and highest is the
/// function over this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FunctionRange {
    /// From -1 to 1, the ends held outside it.
    Bipolar,
    /// From 0 to 1: a key or a velocity brought there by a modulation.
    Unipolar,
    /// Anything: the formula is worked out as it is typed, of whatever comes in, and declares
    /// what it reaches from -1 to 1.
    Any,
}

/// The range is a setting of the function's and the constant's alike, named "range", its options
/// [`options::FUNCTION_RANGES`].
impl FunctionRange {
    /// The lowest and highest of what runs over the range; any declares -1 to 1, there being no
    /// other.
    pub(crate) fn ends(self) -> (f32, f32) {
        match self {
            Self::Bipolar | Self::Any => (-1.0, 1.0),
            Self::Unipolar => (0.0, 1.0),
        }
    }

    /// Where the range holds what runs over it: at its ends, or nowhere for any.
    pub(crate) fn held(self) -> Option<(f32, f32)> {
        (self != Self::Any).then(|| self.ends())
    }

    /// The setting.
    pub(crate) fn setting(self) -> Setting {
        Setting {
            category: "",
            name: "range",
            value: SettingValue::Choice {
                chosen: match self {
                    Self::Bipolar => 0,
                    Self::Unipolar => 1,
                    Self::Any => 2,
                },
                options: options::FUNCTION_RANGES,
            },
        }
    }

    /// The range a change to the setting chooses.
    pub(crate) fn chosen(change: &SettingChange) -> Result<Self, EditError> {
        Ok(match change.choice(options::FUNCTION_RANGES)? {
            0 => Self::Bipolar,
            1 => Self::Unipolar,
            _ => Self::Any,
        })
    }
}

/// What a function remembers of what it has given: the memory is after the formula, so what is
/// remembered is the formula's result. Max and min are kept beside the formula `max(x, m)` because
/// they need no `m` to write and run by the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FunctionMemory {
    Off,
    /// The highest the formula has given since it was last reset is what is given.
    Max,
    /// The lowest.
    Min,
    /// The formula hears what it gave at the sample before, as `m`.
    Formula,
}

/// When a function's memory is forgotten.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FunctionReset {
    /// When a note begins on this voice: a voice let go gives nothing to hear a reset by, so
    /// "after the voice is released" is taken at the next note's beginning.
    EachNote,
    /// When a note begins with no key held before it, so a phrase played joined up shares one
    /// memory.
    AllReleased,
    /// When the reset input's left side rises through a half: from at or below it to above, with
    /// no hysteresis, as it is not a gate.
    Input,
}

/// A function: a formula of `x`, worked into a table of [`FUNCTION_PLACES`] places evenly from -1
/// to 1 when it is typed, whatever the range, so that playing it is a read between two places; a
/// place where the formula is not a number, as `sqrt(x)` below 0, is kept so and plays as 0. The
/// range says what `x` runs over, -1 to 1 or 0 to 1, outside which the ends are held, or any,
/// where the formula is run as a program on whatever comes in. A memory keeps the highest or the
/// lowest the formula has given, or gives the formula its own last value as `m`, until it is
/// reset. A new one is the function `x` over 0 to 1, the range a key or a velocity is first
/// brought to.
#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    /// The formula as it was typed and the table made of it.
    pub formula: (Arc<str>, Arc<[f32]>),
    /// The formula as a program, where whoever made the table made one: without it the range
    /// any is -1 to 1 and the memory of a formula is the formula alone.
    pub program: Option<Arc<Program>>,
    pub range: FunctionRange,
    pub memory: FunctionMemory,
    pub reset: FunctionReset,
}

/// How many places a function's table has: the formula at every place from -1 to 1, as many
/// in each unit as a curve has.
pub const FUNCTION_PLACES: usize = 2 * TABLE + 1;

impl Function {
    pub const X: usize = 0;
    pub const RESET: usize = 1;

    /// The function `x` over 0 to 1: its table made here, place by place, as the formula `x`
    /// would make it, to the bit, so that a patch saved and loaded plays the same.
    pub fn identity() -> Self {
        let table: Vec<f32> = (0..FUNCTION_PLACES).map(|place| (place as f64 / TABLE as f64 - 1.0) as f32).collect();
        Self::of("x", table, FunctionRange::Unipolar)
    }

    /// The same, of a formula worked out already.
    pub fn of(text: &str, table: Vec<f32>, range: FunctionRange) -> Self {
        Self {
            formula: (Arc::from(text), Arc::from(table)),
            program: None,
            range,
            memory: FunctionMemory::Off,
            reset: FunctionReset::EachNote,
        }
    }

    /// Whether the formula is run as a program: where its input runs over any range, or its
    /// memory is its formula's to hear, and there is a program of it.
    fn runs(&self) -> bool {
        self.program.is_some() && (self.range == FunctionRange::Any || self.memory == FunctionMemory::Formula)
    }

    /// The lowest and highest the function reaches over the range, places that are not a number
    /// counted as the 0 they play as. Over any, the table's over -1 to 1, there being no other.
    fn reach(&self) -> (f32, f32) {
        let table = &self.formula.1;
        let (low, high) = self.range.ends();
        let from = ((low + 1.0) * TABLE as f32).round() as usize;
        let to = ((high + 1.0) * TABLE as f32).round() as usize;
        let mut lowest = f32::INFINITY;
        let mut highest = f32::NEG_INFINITY;
        for &value in &table[from.min(table.len())..(to + 1).min(table.len())] {
            let value = if value.is_finite() { value } else { 0.0 };
            lowest = lowest.min(value);
            highest = highest.max(value);
        }
        if lowest > highest { (0.0, 0.0) } else { (lowest, highest) }
    }
}

struct FunctionVoice {
    table: Arc<[f32]>,
    low: f32,
    high: f32,
    /// The program and its registers, where the formula is run as one.
    program: Option<(Arc<Program>, Box<[f32]>)>,
    memory: FunctionMemory,
    reset: FunctionReset,
    /// What is remembered, for each side; whether it is to be forgotten at the next sample;
    /// and whether the reset input was over a half at the last.
    kept: [f32; 2],
    forget: bool,
    reset_was_high: bool,
}

impl ModuleSpec for Function {
    fn name(&self) -> &'static str {
        "formula"
    }

    fn short_name(&self) -> &'static str {
        "fn"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![
            Setting {
                category: "",
                name: "formula",
                value: SettingValue::Formula { text: self.formula.0.to_string(), about: FormulaAbout::Function },
            },
            self.range.setting(),
            Setting {
                category: "",
                name: "memory",
                value: SettingValue::Choice {
                    chosen: match self.memory {
                        FunctionMemory::Off => 0,
                        FunctionMemory::Max => 1,
                        FunctionMemory::Min => 2,
                        FunctionMemory::Formula => 3,
                    },
                    options: options::FUNCTION_MEMORIES,
                },
            },
        ];
        // How the memory is reset, offered where there is one.
        if self.memory != FunctionMemory::Off {
            settings.push(Setting {
                category: "",
                name: "reset",
                value: SettingValue::Choice {
                    chosen: match self.reset {
                        FunctionReset::EachNote => 0,
                        FunctionReset::AllReleased => 1,
                        FunctionReset::Input => 2,
                    },
                    options: options::FUNCTION_RESETS,
                },
            });
        }
        settings
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "formula" => match change {
                SettingChange::Formula(table, text) if table.len() == FUNCTION_PLACES => {
                    changed.formula = (Arc::from(text.as_str()), Arc::clone(table));
                    changed.program = None;
                }
                SettingChange::Program(program, table, text) if table.len() == FUNCTION_PLACES => {
                    changed.formula = (Arc::from(text.as_str()), Arc::clone(table));
                    changed.program = Some(Arc::clone(program));
                }
                SettingChange::Formula(..) | SettingChange::Program(..) => return Err(EditError::OutOfRange),
                _ => return Err(EditError::WrongKindOfValue),
            },
            "range" => changed.range = FunctionRange::chosen(change)?,
            "memory" => {
                changed.memory = match change.choice(options::FUNCTION_MEMORIES)? {
                    0 => FunctionMemory::Off,
                    1 => FunctionMemory::Max,
                    2 => FunctionMemory::Min,
                    _ => FunctionMemory::Formula,
                }
            }
            // Offered only with a memory, but kept and settable whatever the memory, so that a
            // patch file loads in any order.
            "reset" => {
                changed.reset = match change.choice(options::FUNCTION_RESETS)? {
                    0 => FunctionReset::EachNote,
                    1 => FunctionReset::AllReleased,
                    _ => FunctionReset::Input,
                }
            }
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let by_input = self.memory != FunctionMemory::Off && self.reset == FunctionReset::Input;
        vec![Input::straight("x", 0.0), Input::straight("reset", 0.0).used(by_input)]
    }

    fn outputs(&self) -> Vec<Output> {
        let (lowest, highest) = self.reach();
        vec![Output::stereo("out", lowest, highest).sound()]
    }

    /// Put into a path of sound or before a modulation, x is what takes the signal up.
    fn shapes(&self) -> Option<usize> {
        Some(Self::X)
    }

    /// Over 0 to 1, the lower half of anything that goes below 0 is held at 0.
    fn hearing(&self, lowest: f32, _: f32) -> Option<Arc<dyn ModuleSpec>> {
        (lowest < 0.0 && self.range == FunctionRange::Unipolar)
            .then(|| Arc::new(Self { range: FunctionRange::Bipolar, ..self.clone() }) as Arc<dyn ModuleSpec>)
    }

    /// Without memory, and with a formula that does not hear it, each sample is the formula of
    /// its x alone.
    fn pure(&self) -> bool {
        self.memory == FunctionMemory::Off && self.program.as_ref().is_none_or(|program| !program.hears_memory())
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        let registers = match (&self.program, self.runs()) {
            (Some(program), true) => program.registers() * SPAN * size_of::<f32>(),
            _ => 0,
        };
        Each::<FunctionVoice>::memory(voices) + voices * registers
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (low, high) = self.range.ends();
        let runs = self.runs();
        Each::build(numbering.count, || FunctionVoice {
            table: Arc::clone(&self.formula.1),
            low,
            high,
            program: self
                .program
                .as_ref()
                .filter(|_| runs)
                .map(|program| (Arc::clone(program), vec![0.0; program.registers() * SPAN].into_boxed_slice())),
            memory: self.memory,
            reset: self.reset,
            kept: [FunctionVoice::nothing_kept(self.memory); 2],
            forget: false,
            reset_was_high: false,
        })
    }
}

impl FunctionVoice {
    /// What a memory holds before it has been given anything: under everything for the
    /// highest and over everything for the lowest, so the first value is kept, and 0 for a
    /// formula's `m`. A result that is not finite is kept, and given as 0, by the table and the
    /// program alike.
    fn nothing_kept(memory: FunctionMemory) -> f32 {
        match memory {
            FunctionMemory::Max => f32::NEG_INFINITY,
            FunctionMemory::Min => f32::INFINITY,
            FunctionMemory::Off | FunctionMemory::Formula => 0.0,
        }
    }

    /// The formula at `x`, read from the table between its places.
    #[inline]
    fn at(&self, x: f32) -> f32 {
        // Held to the range; a value that is not a number goes to the low end.
        let x = x.max(self.low).min(self.high);
        let place = (x + 1.0) * TABLE as f32;
        let whole = (place as usize).min(FUNCTION_PLACES - 2);
        let t = place - whole as f32;
        let finite = |value: f32| if value.is_finite() { value } else { 0.0 };
        let (a, b) = (finite(self.table[whole]), finite(self.table[whole + 1]));
        a + (b - a) * t
    }

    /// One side over a run of samples in which nothing is reset: the formula of each, by the
    /// program or the table, and what the memory makes of it.
    fn run(&mut self, x: &[f32], made: &mut [f32], side: usize) {
        let mut kept = self.kept[side];
        match &mut self.program {
            Some((program, registers)) => {
                let keeps = match self.memory {
                    FunctionMemory::Max => Keeps::Highest,
                    FunctionMemory::Min => Keeps::Lowest,
                    FunctionMemory::Off | FunctionMemory::Formula => Keeps::Last,
                };
                let forgets = self.memory == FunctionMemory::Off && program.hears_memory();
                // An x that stands for the run, as a control's does, settles: a sample that
                // leaves what is kept as it found it is followed by itself, the same inputs to
                // the bit, so the rest is filled. With no memory the first settles; a memory is
                // given two samples, and one still moving runs as ever.
                let mut from = 0;
                if crate::module::steady(x).is_some() {
                    while from < x.len().min(2) {
                        if forgets {
                            kept = 0.0;
                        }
                        let before = kept;
                        program.run(&x[from..from + 1], &mut made[from..from + 1], &mut kept, keeps, registers);
                        from += 1;
                        if self.memory == FunctionMemory::Off || kept.to_bits() == before.to_bits() {
                            let settled = made[from - 1];
                            made[from..].fill(settled);
                            from = x.len();
                        }
                    }
                }
                let (x, made) = (&x[from..], &mut made[from..]);
                if forgets {
                    // With no memory, m is 0 at every sample.
                    for (sample, x) in made.iter_mut().zip(x) {
                        kept = 0.0;
                        program.run(std::slice::from_ref(x), std::slice::from_mut(sample), &mut kept, keeps, registers);
                    }
                } else {
                    for (x, made) in x.chunks(SPAN).zip(made.chunks_mut(SPAN)) {
                        program.run(x, made, &mut kept, keeps, registers);
                    }
                }
            }
            None => match self.memory {
                FunctionMemory::Off | FunctionMemory::Formula => match crate::module::steady(x) {
                    // An x that stands for the run, as a key does, is read once.
                    Some(x) => made.fill(self.at(x)),
                    None => {
                        for (sample, &x) in made.iter_mut().zip(x) {
                            *sample = self.at(x);
                        }
                    }
                },
                FunctionMemory::Max => {
                    for (sample, &x) in made.iter_mut().zip(x) {
                        kept = kept.max(self.at(x));
                        *sample = kept;
                    }
                }
                FunctionMemory::Min => {
                    for (sample, &x) in made.iter_mut().zip(x) {
                        kept = kept.min(self.at(x));
                        *sample = kept;
                    }
                }
            },
        }
        self.kept[side] = kept;
    }
}

impl Voice for FunctionVoice {
    fn note_on(&mut self, first: bool) {
        self.forget |= match self.reset {
            FunctionReset::EachNote => true,
            FunctionReset::AllReleased => first,
            FunctionReset::Input => false,
        };
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let x = inputs.stereo(Function::X);
        let span = x[0].len();
        if self.forget {
            self.forget = false;
            self.kept = [Self::nothing_kept(self.memory); 2];
        }
        // Where the reset input rises through a half, the memory is forgotten at that sample:
        // the span is run in the pieces between.
        let mut cuts = [0usize; crate::module::CHUNK + 1];
        let mut count = 0;
        if self.memory != FunctionMemory::Off && self.reset == FunctionReset::Input {
            let reset = inputs.stereo(Function::RESET)[0];
            for (at, &value) in reset.iter().enumerate().take(span.min(crate::module::CHUNK)) {
                let high = value > 0.5;
                if high && !self.reset_was_high {
                    cuts[count] = at;
                    count += 1;
                }
                self.reset_was_high = high;
            }
        }
        // A right that is the left is copied, where nothing is remembered apart for it.
        let alike = crate::modules::same(x[0], x[1]) && self.kept[0].to_bits() == self.kept[1].to_bits();
        let [left, right] = outputs.stereo(0);
        for (side, made) in [left, right].into_iter().enumerate().take(if alike { 1 } else { 2 }) {
            let x = x[side];
            let mut from = 0;
            for &cut in &cuts[..count] {
                self.run(&x[from..cut], &mut made[from..cut], side);
                self.kept[side] = Self::nothing_kept(self.memory);
                from = cut;
            }
            self.run(&x[from..span], &mut made[from..span], side);
        }
        if alike {
            self.kept[1] = self.kept[0];
            let [left, right] = outputs.stereo(0);
            right.copy_from_slice(left);
        }
    }
}
