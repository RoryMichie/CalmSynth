//! Modules that give one number for another: a function, a formula of its input; a map, a table
//! of entries its input is looked up in; and a constant, a number given out, which with its
//! value an input is an offset and a summing point too.

use std::sync::Arc;

use calmsynth_dsp::mseg::TABLE;
use calmsynth_dsp::program::{Keeps, Program, SPAN};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing, lasting,
};
use crate::settings::{FormulaAbout, Setting, SettingChange, SettingValue, options};

// ── The function ──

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

/// What a function remembers of what it has given (Rory, 4 October 2026).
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
    /// When a note begins on this voice.
    EachNote,
    /// When a note begins with no key held before it.
    AllReleased,
    /// When the reset input rises through a half.
    Input,
}

/// A function: a signal in, `x`, and a formula of it out. The formula is worked into a table of
/// [`FUNCTION_PLACES`] places evenly from -1 to 1 when it is typed, so that playing it is a read
/// between two places; a formula that is not a number at a place gives 0 there. The range says
/// what `x` runs over, -1 to 1 or 0 to 1, outside which the ends are held, or any, where the
/// formula is run as a program on whatever comes in (calmsynth_dsp::program). The output
/// declares its lowest and highest from the table over the range, so that a modulation made
/// from it knows its ends. A memory keeps the highest or the lowest the formula has given, or
/// gives the formula its own last value as `m`, until it is reset, by a note, by a note after
/// every key was up, or by an input. A new one is the function `x`.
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
        let table: Vec<f32> = (0..FUNCTION_PLACES)
            .map(|place| (place as f64 / TABLE as f64 - 1.0) as f32)
            .collect();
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

    fn ends(&self) -> (f32, f32) {
        match self.range {
            FunctionRange::Bipolar | FunctionRange::Any => (-1.0, 1.0),
            FunctionRange::Unipolar => (0.0, 1.0),
        }
    }

    /// Whether the formula is run as a program: where its input runs over any range, or its
    /// memory is its formula's to hear, and there is a program of it.
    fn runs(&self) -> bool {
        self.program.is_some()
            && (self.range == FunctionRange::Any || self.memory == FunctionMemory::Formula)
    }

    /// The lowest and highest the function reaches over the range, counting only the places
    /// where it is a number, which play as 0.
    fn reach(&self) -> (f32, f32) {
        let table = &self.formula.1;
        let (low, high) = self.ends();
        let from = ((low + 1.0) * TABLE as f32).round() as usize;
        let to = ((high + 1.0) * TABLE as f32).round() as usize;
        let mut lowest = f32::INFINITY;
        let mut highest = f32::NEG_INFINITY;
        for &value in &table[from.min(table.len())..(to + 1).min(table.len())] {
            let value = if value.is_finite() { value } else { 0.0 };
            lowest = lowest.min(value);
            highest = highest.max(value);
        }
        if lowest > highest {
            (0.0, 0.0)
        } else {
            (lowest, highest)
        }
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
        "function"
    }

    fn short_name(&self) -> &'static str {
        "fn"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![
            Setting {
                category: "",
                name: "formula",
                value: SettingValue::Formula {
                    text: self.formula.0.to_string(),
                    about: FormulaAbout::Function,
                },
            },
            Setting {
                category: "",
                name: "range",
                value: SettingValue::Choice {
                    chosen: match self.range {
                        FunctionRange::Bipolar => 0,
                        FunctionRange::Unipolar => 1,
                        FunctionRange::Any => 2,
                    },
                    options: options::FUNCTION_RANGES,
                },
            },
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

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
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
            "range" => {
                changed.range = match change.choice(options::FUNCTION_RANGES)? {
                    0 => FunctionRange::Bipolar,
                    1 => FunctionRange::Unipolar,
                    _ => FunctionRange::Any,
                }
            }
            "memory" => {
                changed.memory = match change.choice(options::FUNCTION_MEMORIES)? {
                    0 => FunctionMemory::Off,
                    1 => FunctionMemory::Max,
                    2 => FunctionMemory::Min,
                    _ => FunctionMemory::Formula,
                }
            }
            // Kept and settable whatever the memory, so that a patch file loads in any order.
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

    fn inputs(&self) -> Vec<Input> {
        let by_input = self.memory != FunctionMemory::Off && self.reset == FunctionReset::Input;
        vec![
            Input::straight("x", 0.0),
            Input::straight("reset", 0.0).used(by_input),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        let (lowest, highest) = self.reach();
        vec![Output::stereo("out", lowest, highest).sound()]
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
        let (low, high) = self.ends();
        let runs = self.runs();
        Each::build(numbering.count, || FunctionVoice {
            table: Arc::clone(&self.formula.1),
            low,
            high,
            program: self.program.as_ref().filter(|_| runs).map(|program| {
                (Arc::clone(program), vec![0.0; program.registers() * SPAN].into_boxed_slice())
            }),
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
    /// highest, over everything for the lowest, and 0 for a formula's `m`.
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

// ── The constant ──

/// A constant: a number given out, its value an input resting at 1, so that it can be modulated,
/// which makes it an offset and a summing point as well as a constant (Rory, 3 October 2026).
/// The output declares -1 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constant {
    pub value: f32,
}

impl Constant {
    pub const VALUE: usize = 0;
    pub const SPREAD: usize = 1;
}

impl Default for Constant {
    fn default() -> Self {
        Self { value: 1.0 }
    }
}

struct ConstantVoice;

impl ModuleSpec for Constant {
    fn name(&self) -> &'static str {
        "constant"
    }

    fn short_name(&self) -> &'static str {
        "const"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::stereo_parameter("value", self.value, Combines::Adds)
                .range(-1.0, 1.0)
                .depth(0.0, 1.0)
                .nudged_by(0.1),
            Input::parameter("spread", 0.0, Combines::Adds)
                .range(-1.0, 1.0)
                .depth(0.0, 1.0)
                .nudged_by(0.1),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::stereo("out", -1.0, 1.0).sound()]
    }

    fn pure(&self) -> bool {
        true
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ConstantVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || ConstantVoice)
    }
}

impl Voice for ConstantVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let value = inputs.stereo(Constant::VALUE);
        let [left, right] = outputs.stereo(0);
        // The spread taken from the left and given to the right: at 1 with the value at 0, -1
        // and 1, the two ends of a modulation made from it, one on each side.
        match inputs.steady(Constant::SPREAD) {
            Some(spread) if spread == 0.0 => {
                left.copy_from_slice(value[0]);
                right.copy_from_slice(value[1]);
            }
            _ => {
                let spread = inputs.mono(Constant::SPREAD);
                for (i, s) in spread.iter().enumerate() {
                    left[i] = value[0][i] - s;
                    right[i] = value[1][i] + s;
                }
            }
        }
    }
}

// ── The map ──

/// How a map finds its input among its entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lookup {
    /// The entry whose `in` is nearest the input, which needs no order among the entries.
    Nearest,
    /// The entry with the greatest `in` at or below the input, held; below every entry, the
    /// lowest.
    Step,
    /// A straight line between the entries either side of the input; beyond the entries, the
    /// end's `out`.
    Linear,
}

const LOOKUPS: [Lookup; 3] = [Lookup::Nearest, Lookup::Step, Lookup::Linear];

/// A map: a signal in, looked up in a table of entries, a value out; in the spirit of the MSEG
/// with its unlimited points, but for discrete values (Rory, 3 October 2026). Each entry is an
/// `in` and an `out`, both inputs, so that a sequencer or a macro can move an entry while the
/// patch plays, and the count is a setting, adding at the end. Nearest, the lookup it starts
/// with, lets the entries be typed in any order and moved freely; step and linear look up by
/// order, found as they look. A pitch in semitones in and entries at the notes of a scale is a
/// quantizer; velocity layers, key splits, and a drum map onto a sampler's start point are
/// others. The output declares the lowest and highest of the entries' `out` rests, as they
/// rest in the patch ([`ModuleSpec::output_range`]), so that a modulation made from it has
/// its ends.
#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    /// Each entry's `in` and `out`, where they rest.
    pub entries: Vec<(f32, f32)>,
    pub lookup: Lookup,
}

/// The most entries a map takes: a guard against a slip of the keyboard, as the splitter's is.
pub const MOST_ENTRIES: usize = 1024;

impl Map {
    pub const IN: usize = 0;

    /// The input of entry `entry`'s `in`, from 0.
    pub const fn entry_in(entry: usize) -> usize {
        1 + 2 * entry
    }

    /// The input of entry `entry`'s `out`, from 0.
    pub const fn entry_out(entry: usize) -> usize {
        2 + 2 * entry
    }

    /// Two entries, 0 to 0 and 1 to 1, looked up by nearest.
    pub fn new() -> Self {
        Self {
            entries: vec![(0.0, 0.0), (1.0, 1.0)],
            lookup: Lookup::Nearest,
        }
    }

    /// The same, with these entries and this lookup.
    pub fn of(entries: Vec<(f32, f32)>, lookup: Lookup) -> Self {
        let mut map = Self { entries, lookup };
        if map.entries.is_empty() {
            map.entries.push((0.0, 0.0));
        }
        map.entries.truncate(MOST_ENTRIES);
        map
    }

    fn category(entry: usize) -> &'static str {
        lasting(&format!("entry {}", entry + 1))
    }

    /// The lowest and highest of some outs; 0 to 0 of none.
    fn reach(outs: impl Iterator<Item = f32>) -> (f32, f32) {
        let mut lowest = f32::INFINITY;
        let mut highest = f32::NEG_INFINITY;
        for out in outs {
            lowest = lowest.min(out);
            highest = highest.max(out);
        }
        if lowest > highest { (0.0, 0.0) } else { (lowest, highest) }
    }

    fn part_name(entry: usize, part: &str) -> &'static str {
        lasting(&format!("entry {} {part}", entry + 1))
    }
}

impl Default for Map {
    fn default() -> Self {
        Self::new()
    }
}

struct MapVoice {
    lookup: Lookup,
    /// The entries as they are heard, gathered for the lookup: one in and out for each.
    now: Box<[(f32, f32)]>,
}

impl ModuleSpec for Map {
    fn name(&self) -> &'static str {
        "map"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "entries",
                value: SettingValue::Whole {
                    value: self.entries.len() as i64,
                    least: 1,
                    most: MOST_ENTRIES as i64,
                },
            },
            Setting {
                category: "",
                name: "lookup",
                value: SettingValue::Choice {
                    chosen: LOOKUPS.iter().position(|&l| l == self.lookup).unwrap_or(0),
                    options: options::LOOKUPS,
                },
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "entries" => {
                let count = change.whole(1, MOST_ENTRIES as i64)? as usize;
                // An entry that is new is one past the last, in and out; one that goes is
                // forgotten.
                changed.entries.truncate(count);
                while changed.entries.len() < count {
                    let (last_in, last_out) = changed.entries.last().copied().unwrap_or((-1.0, -1.0));
                    changed.entries.push((last_in + 1.0, last_out + 1.0));
                }
            }
            "lookup" => changed.lookup = LOOKUPS[change.choice(options::LOOKUPS)?],
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        let mut inputs = vec![Input::straight("in", 0.0)];
        for (k, &(entry_in, entry_out)) in self.entries.iter().enumerate() {
            let category = Self::category(k);
            let part = |part: &str, rest: f32| {
                Input::parameter(Self::part_name(k, part), rest, Combines::Adds)
                    .range(-1.0, 1.0)
                    .depth(0.0, 1.0)
                    .nudged_by(0.1)
                    .in_category(category)
            };
            inputs.push(part("in", entry_in));
            inputs.push(part("out", entry_out));
        }
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        let (lowest, highest) = Self::reach(self.entries.iter().map(|&(_, out)| out));
        vec![Output::stereo("out", lowest, highest).sound()]
    }

    /// The lowest and highest of the entries' outs as they rest in the patch, which is what a
    /// modulation made from the map takes as its ends.
    fn output_range(&self, _: usize, rests: &[f32]) -> (f32, f32) {
        let outs = (0..self.entries.len()).filter_map(|k| rests.get(Self::entry_out(k)).copied());
        if rests.len() < Self::entry_out(self.entries.len() - 1) + 1 {
            return Self::reach(self.entries.iter().map(|&(_, out)| out));
        }
        Self::reach(outs)
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<MapVoice>::memory(voices) + voices * self.entries.len() * size_of::<(f32, f32)>()
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || MapVoice {
            lookup: self.lookup,
            now: vec![(0.0, 0.0); self.entries.len()].into_boxed_slice(),
        })
    }
}

impl MapVoice {
    /// The entry for `x` among `entries`, by the lookup: a scan of the entries, which needs no
    /// order among them. Ties go to the first entry.
    #[inline]
    fn look_up(lookup: Lookup, entries: &[(f32, f32)], x: f32) -> f32 {
        let entry_in = |k: usize| entries[k].0;
        let entry_out = |k: usize| entries[k].1;
        match lookup {
            Lookup::Nearest => {
                let mut best = 0;
                let mut nearest = f32::INFINITY;
                for k in 0..entries.len() {
                    let distance = (entry_in(k) - x).abs();
                    if distance < nearest {
                        nearest = distance;
                        best = k;
                    }
                }
                entry_out(best)
            }
            Lookup::Step | Lookup::Linear => {
                // The greatest in at or below x, and the least above it; with none below, the
                // least of all, and with none above, the greatest of all.
                let (mut below, mut above) = (None, None);
                let (mut lowest, mut highest) = (0, 0);
                for k in 0..entries.len() {
                    let here = entry_in(k);
                    if here < entry_in(lowest) {
                        lowest = k;
                    }
                    if here > entry_in(highest) {
                        highest = k;
                    }
                    if here <= x && below.is_none_or(|b| here > entry_in(b)) {
                        below = Some(k);
                    }
                    if here > x && above.is_none_or(|a| here < entry_in(a)) {
                        above = Some(k);
                    }
                }
                match (lookup, below, above) {
                    (_, None, _) => entry_out(lowest),
                    (Lookup::Step, Some(b), _) | (_, Some(b), None) => entry_out(b),
                    (_, Some(b), Some(a)) => {
                        let (from, to) = (entry_in(b), entry_in(a));
                        let share = if to > from { (x - from) / (to - from) } else { 0.0 };
                        entry_out(b) + (entry_out(a) - entry_out(b)) * share
                    }
                }
            }
        }
    }
}

impl Voice for MapVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let x = inputs.stereo(Map::IN);
        let [left, right] = outputs.stereo(0);
        let lookup = self.lookup;
        // The entries gathered once a span where none moves within it, which is nearly always,
        // and once a sample where one does: reading each of them through the layout for every
        // sample, several times over in the scan, was most of what the map cost (docs/engine/performance.md, section 8). An
        // in that stands for the span, as a key does, is looked up once.
        let standing = (0..self.now.len()).all(|k| {
            match (inputs.steady(Map::entry_in(k)), inputs.steady(Map::entry_out(k))) {
                (Some(entry_in), Some(entry_out)) => {
                    self.now[k] = (entry_in, entry_out);
                    true
                }
                _ => false,
            }
        });
        let alike = crate::modules::same(x[0], x[1]);
        for (channel, made) in [left, right].into_iter().enumerate().take(if alike { 1 } else { 2 }) {
            let x = x[channel];
            if standing {
                match crate::module::steady(x) {
                    Some(x) => made.fill(Self::look_up(lookup, &self.now, x)),
                    None => {
                        for (sample, &x) in made.iter_mut().zip(x) {
                            *sample = Self::look_up(lookup, &self.now, x);
                        }
                    }
                }
            } else {
                for (at, sample) in made.iter_mut().enumerate() {
                    for (k, now) in self.now.iter_mut().enumerate() {
                        *now = (inputs.mono(Map::entry_in(k))[at], inputs.mono(Map::entry_out(k))[at]);
                    }
                    *sample = Self::look_up(lookup, &self.now, x[at]);
                }
            }
        }
        if alike {
            let [left, right] = outputs.stereo(0);
            right.copy_from_slice(left);
        }
    }
}
