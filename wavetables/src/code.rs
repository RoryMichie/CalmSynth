//! Code: the code module's language, statements of the formula language (formula.rs) run in
//! order once a sample, compiled to code the audio thread runs (`calmsynth_dsp::code`).
//!
//! What a piece of code names is declared beside it ([`Declared`]): its inputs, read only; its
//! states, kept from sample to sample; and its outputs, states that are given out. Each keeps a
//! history of so many samples. A name assigned and not declared is the code's own, worked out
//! afresh each sample.
//!
//! * A statement is a name, `=`, and a value, as `y = y + 0.5 * (x - y)`; or `+=`, `-=`, `*=`, or
//!   `/=`, as `y += x / 4`. Statements are one to a line, or several separated by `;`, and
//!   anything from a `#` to the end of its line is a comment.
//! * A state or output read before anything assigns it at a sample is what it was at the end of
//!   the sample before, so `phase = frac(phase + 440 / sr)` turns. One of the code's own must be
//!   assigned before it is read.
//! * `v[n-k]` is v so many samples back, within its history, for an input, a state, or an
//!   output; `v[n]` is v now. k may be any constant whole number: `y[n-2]`, `x[n-k-1]` in a
//!   loop.
//! * A delay line may also be read at a place that moves, `d[n - t]`, t samples back however
//!   it is worked out, between whole samples by the line's interpolation.
//! * A phase is kept within 0 to 1, wrapped as it is assigned; a smoothed value glides to what
//!   is assigned to it, by a one-pole filter of its time, as does a smoothed input to what comes
//!   in. The glide reaches 63 percent of the way in the time.
//! * Some types act on what is assigned, or on what comes in, as `phase` and `smoothed` do. A
//!   clamped value is held within its low and high, a wrapped one wraps round from one to the
//!   other, and a folded one folds back from them, so that `y = 3 * x` folds by itself; a
//!   saturated value bends towards its limit by a curve, tanh, a cubic, a sine, or held hard;
//!   a whole one is rounded, to the nearest, down, up, or towards 0, and wrapped from 0 to its
//!   modulo where it has one. A smoothed value may fall over a time of its own, its release,
//!   as an envelope follower does: `env = abs(x)`.
//! * Others, of a state or an output, move by themselves. A slewed value moves towards what is
//!   assigned at most so much a second up and down; a decaying one falls away towards 0, 63
//!   percent in its time, from whatever is assigned, so `env = max(env, gate)` is struck by a
//!   gate; a timer counts up, in seconds, or samples where that is its unit, and assigning it 0
//!   begins it again. An integrated value is assigned a rate, and read as all of it so far,
//!   leaking away over its time where that is not 0: assigned hz, it is read in cycles. A
//!   differentiated value is assigned a value, and read as how fast it changes a second. Each
//!   is read, before anything assigns it at a sample, as it has moved by itself; and the last
//!   two are checked in their unit a second, or times seconds, where they have one.
//! * A trigger is an input read as 1 at the sample it crosses its threshold, going up, down,
//!   or either, and 0 otherwise, so that `held = if(t, x, held)` samples and holds, and
//!   `count += t` counts. Noise is a state or an output drawn afresh each sample, read only:
//!   uniform, as `rand` is; Gaussian; pink, by Paul Kellet's filter; brown; each about as loud
//!   as `rand`; or a walk within a low and a high, at most so fast a second.
//! * A measured value, a state or an output, is assigned once a sample, and read as the mean,
//!   RMS, least, or greatest of what it was assigned over its last so many samples, kept in 64
//!   bits so that it never drifts, the least and greatest at a step or so a sample however
//!   many; or as a peak, the greatest size held and falling away over its time, as a meter's.
//! * An array is read at a place, `a[k]`, and written, `a[k] = value`: the place's whole part,
//!   from 0, wrapping round its length, so that `a[k + 1]` at its end is its first. Read at a
//!   place between two, it is read between them by its interpolation, a line or a cubic,
//!   wrapping round, or at the whole place before where it has none. An array of rows and
//!   columns is read and written `m[i, j]`, each wrapping within its own, between its places a
//!   line each way, and `m[k]` is its place k counted along its rows one after another. Its
//!   places begin as its values say, row by row, and 0 past them; and each is given a value as
//!   its element gives one: as a number, or as a phase, clamped, wrapped, folded, saturated,
//!   whole, smoothed, or slewed, each as a variable of that type is.
//! * A complex state is two, its real part `z.re` and its imaginary part `z.im`, and is read
//!   and given as one, `z`; one of the code's own given a complex value is complex. They add,
//!   take away, multiply, divide, and are raised to whole powers as complex numbers do;
//!   `cis(theta)` is cos theta + i sin theta, `polar(r, theta)` r times that, `complex(a, b)`
//!   a + bi, `conj(z)` its conjugate, and `exp(z)` e to it; `re(z)`, `im(z)`, `abs(z)`, and
//!   `arg(z)` are real numbers again. So `z = z * polar(0.999, tau * f / sr) + x` rings. Each is
//!   made a pair of real statements before anything is checked, each step given a name of its
//!   own, so each part is checked in its units as a real value is.
//! * With the channels together, an input or an output is read and given as two, `x.left` and
//!   `x.right`, and the code runs once for both; a state is one, shared.
//! * `for k in 0..8`, its statements, and `end` repeat the statements once for each whole
//!   number from the first up to but not including the second, with k as that number. The
//!   loop is unrolled as it is compiled, so the code has no jumps.
//! * `fn name(a, b)`, its statements, and `end` define a function, by itself, outside any loop
//!   or other function; its last line may be `return` and a value, which a call of it, `name(x,
//!   y)`, is read as. A call alone on its line, `name(x, y)`, is for what it does. Every call is
//!   put in place as it is compiled, as a loop is unrolled, so a function cannot call itself,
//!   and each call is of the units its values are. A function reads its values, what it assigns,
//!   which is its own and begins afresh at each call, and the module's variables, which it may
//!   also assign; nothing of the code that calls it. A variable of the module given to it by its
//!   name alone is that variable, so `lowpass(s, x, 0.5)` may keep its memory in a state `s`.
//!   The code outside every function is what runs each sample.
//! * `#! use name` on a line of its own, or several names separated by commas, lends the code
//!   the functions of a file in the module's library ([`compile_using`]), a .ccm file by its
//!   name without the extension, through folders as `filters/ladder`, alike whatever its case;
//!   and of the files that file uses in turn. A file used holds functions alone, which read
//!   their values and their own names and nothing of the module's; what is wrong in one is said
//!   by its name and its line there. Any other line beginning `#!` is a comment here, for the
//!   .ccm file's say of the module (calmsynth_patchfile::ccm).
//! * `sr` is the sample rate, in hertz, and `pi`, `tau`, and `e` the numbers, as in formulas;
//!   the functions are a formula's, without those that read a table. `rand` is a number drawn
//!   afresh from -1 to 1 each time it is worked out, the next of a sequence the module's seed
//!   begins, and begins again when its memory is forgotten.
//!
//! Names are of letters, digits, and `_`, beginning with a letter, and of either case.
//!
//! Every declared name has a unit, none by default, and every value's unit is checked as the
//! code is compiled (units.rs): hz cannot be added to seconds, nor cycles to radians, nor dB
//! multiplied by dB; a phase turns in cycles, so `sin(ph)` is refused for `sin(tau * ph)`; and
//! where a level in dB meets a gain it is taken as one, each such conversion listed by its line
//! ([`compile_listing`]). An input may come in one unit and be read as another: milliseconds
//! as seconds, octaves, semitones, or cents as a ratio, cents as semitones, degrees as
//! cycles or radians and each of those as the other, centimetres and millimetres as metres,
//! converted here; semitones as hz and dB as a gain are converted by the module's inputs
//! before the code hears them, and come as hz and as a gain.

use std::collections::{HashMap, HashSet};
use std::fmt;

use calmsynth_dsp::code::{Code, Interpolation, Op as CodeOp, State, Statistic, Window};
use calmsynth_dsp::program::{One, Op, Two};

use crate::formula::{Emitter, FormulaError, Node, Sign, code_expression, constant, emit};
use crate::units::Checks;
pub use crate::units::Unit;

/// What a declared name is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Read only: what comes into the module.
    Input,
    /// Kept from sample to sample.
    State,
    /// A state given out by the module.
    Output,
    /// An input given out again: read as what comes in until it is given a value, and given
    /// out as it then stands, a spectrum's bin's `mag` and `phase`. Its history is what came in.
    Through,
}

/// What a declared name keeps, and how it is read and written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Type {
    /// Itself: an input now, and a state or an output as it was at the sample before.
    Number,
    /// Its last so many samples, read as `v[n-k]`.
    History(u32),
    /// Its last so many samples, read as a history is or at a place that moves.
    Delay {
        length: u32,
        interpolation: Interpolation,
    },
    /// A state of so many rows of so many columns, read and written at any place, beginning
    /// as the declaration's values say, row by row: one column for an array of one row, read
    /// `a[k]`, and more for one of rows and columns, read `m[i, j]`. Read between its places
    /// by its interpolation, and each place given a value as `element` gives one.
    Array {
        length: u32,
        columns: u32,
        interpolation: Interpolation,
        element: Element,
    },
    /// A state or an output kept within 0 to 1.
    Phase,
    /// What is assigned to it, or what comes in, glided to over a time, in seconds: rising
    /// over `seconds` and falling over `release`.
    Smoothed {
        seconds: f32,
        release: f32,
    },
    /// Kept within `low` to `high` as it is assigned, or as it comes in: held at the ends,
    /// wrapping round from one to the other, or folded back from them.
    Clamped {
        low: f32,
        high: f32,
    },
    Wrapped {
        low: f32,
        high: f32,
    },
    Folded {
        low: f32,
        high: f32,
    },
    /// Bent smoothly towards `limit` and its negative, by a curve.
    Saturated {
        curve: Curve,
        limit: f32,
    },
    /// A whole number, rounded as it is assigned, and wrapped from 0 to `modulo` where that is
    /// not 0.
    Whole {
        rounding: Rounding,
        modulo: u32,
    },
    /// Moving towards what is assigned to it at most `rise` up and `fall` down a second, in
    /// its own unit.
    Slewed {
        rise: f32,
        fall: f32,
    },
    /// Falling away towards 0 by itself, 63 percent of the way in `seconds`, from whatever is
    /// assigned to it.
    Decaying {
        seconds: f32,
    },
    /// Counting up by itself, in seconds, or in samples where that is its unit; assigning it 0
    /// begins it again.
    Timer,
    /// Assigned a rate, and read as all of it so far: what is assigned, so much a second,
    /// added up a sample at a time, leaking away 63 percent in `leak` seconds where that is
    /// not 0.
    Integrated {
        leak: f32,
    },
    /// Assigned a value, and read as how fast it changes, a second, from one sample to the
    /// next.
    Differentiated,
    /// An input read as 1 at the sample it crosses its threshold, going up, down, or either,
    /// and 0 otherwise.
    Trigger {
        edge: Edge,
        threshold: f32,
    },
    /// A state or an output of noise, drawn afresh each sample, read only; a walk wanders
    /// within its low and high at most `speed` a second.
    Noise {
        distribution: Distribution,
        low: f32,
        high: f32,
        speed: f32,
    },
    /// A state of two parts, read and given as a complex number: `z`, and its parts `z.re` and
    /// `z.im`, each a state of its own.
    Complex,
    /// A state or an output assigned once a sample, and read as what it measures of what it
    /// has been assigned: of the last `length` samples, or a peak falling away 63 percent in
    /// `seconds`.
    Measured {
        measuring: Measuring,
        length: u32,
        seconds: f32,
    },
}

/// What a measured value measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measuring {
    Mean,
    Rms,
    Minimum,
    Maximum,
    /// The greatest size, |x|, held and falling away: a meter's.
    Peak,
}

/// Which way a trigger fires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Rising,
    Falling,
    Either,
}

/// What noise is drawn from. Each but the walk is about as loud as `rand`, its RMS 1 / sqrt(3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distribution {
    /// Every value from -1 to 1 alike: `rand`.
    Uniform,
    /// The bell curve, Box and Muller's, beyond 1 now and then.
    Gaussian,
    /// Falling 3 dB an octave, by Paul Kellet's filter of seven poles.
    Pink,
    /// Falling 6 dB an octave: white noise added up, leaking, so that it is flat again below
    /// some 150 Hz at 48 kHz.
    Brown,
    /// A walk of steps drawn from -1 to 1, folded back at its ends.
    Walk,
}

/// The curve a saturated value bends by, from a gain of 1 at 0 to its limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    /// tanh: the gentlest, never quite at the limit.
    Tanh,
    /// 1.5 x - 0.5 x^3, reaching the limit at the limit and flat beyond.
    Cubic,
    /// sin(pi / 2 * x): the same, rounder.
    Sine,
    /// Held at the limit: a hard clip.
    Hard,
}

/// How a whole number is rounded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    Nearest,
    Down,
    Up,
    TowardsZero,
}

/// What each place of an array is, as it is given a value: a number, or one of the types that
/// act as they are assigned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Element {
    Number,
    Phase,
    Clamped { low: f32, high: f32 },
    Wrapped { low: f32, high: f32 },
    Folded { low: f32, high: f32 },
    Saturated { curve: Curve, limit: f32 },
    Whole { rounding: Rounding, modulo: u32 },
    Smoothed { seconds: f32, release: f32 },
    Slewed { rise: f32, fall: f32 },
}

impl Element {
    /// The type a value given to one of its places acts as.
    fn as_type(self) -> Type {
        match self {
            Self::Number => Type::Number,
            Self::Phase => Type::Phase,
            Self::Clamped { low, high } => Type::Clamped { low, high },
            Self::Wrapped { low, high } => Type::Wrapped { low, high },
            Self::Folded { low, high } => Type::Folded { low, high },
            Self::Saturated { curve, limit } => Type::Saturated { curve, limit },
            Self::Whole { rounding, modulo } => Type::Whole { rounding, modulo },
            Self::Smoothed { seconds, release } => Type::Smoothed { seconds, release },
            Self::Slewed { rise, fall } => Type::Slewed { rise, fall },
        }
    }
}

impl Type {
    /// An array of so many places, of numbers, read at whole places.
    pub fn array(length: u32) -> Self {
        Self::Array { length, columns: 1, interpolation: Interpolation::None, element: Element::Number }
    }

    /// An array's places, all its rows'.
    fn places(self) -> u64 {
        match self {
            Self::Array { length, columns, .. } => u64::from(length) * u64::from(columns.max(1)),
            _ => 0,
        }
    }

    /// Whether it is a shape a value is given as it is assigned or comes in, and nothing more.
    fn shapes(self) -> bool {
        matches!(
            self,
            Self::Clamped { .. }
                | Self::Wrapped { .. }
                | Self::Folded { .. }
                | Self::Saturated { .. }
                | Self::Whole { .. }
        )
    }
}

/// How the code converts an input from the unit it comes in.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Conversion {
    Factor(f32),
    /// 2 ^ (value / per octave).
    Octave(f32),
}

/// The units an input read in `unit` may come in: its own first.
pub fn given_options(unit: Unit) -> &'static [Unit] {
    match unit {
        Unit::Hz => &[Unit::Hz, Unit::Semitones],
        Unit::Gain => &[Unit::Gain, Unit::Db, Unit::Octaves, Unit::Semitones, Unit::Cents],
        Unit::Seconds => &[Unit::Seconds, Unit::Milliseconds],
        Unit::None => &[Unit::None, Unit::Octaves, Unit::Semitones, Unit::Cents],
        Unit::Samples => &[Unit::Samples],
        Unit::Db => &[Unit::Db],
        Unit::Semitones => &[Unit::Semitones, Unit::Cents],
        Unit::Cycles => &[Unit::Cycles, Unit::Radians, Unit::Degrees],
        Unit::Radians => &[Unit::Radians, Unit::Cycles, Unit::Degrees],
        Unit::Metres => &[Unit::Metres, Unit::Centimetres, Unit::Millimetres],
        Unit::MetresPerSecond => &[Unit::MetresPerSecond],
        Unit::Milliseconds | Unit::Octaves | Unit::Cents | Unit::Degrees | Unit::Centimetres | Unit::Millimetres => &[],
    }
}

/// What pink and brown noise are scaled by, to be as loud as `rand`: measured over ten million
/// samples, by the survey `survey_noise_loudness`.
const PINK_SCALE: f32 = 0.328727;
const BROWN_SCALE: f32 = 10.090222;

/// The longest history or delay line, in samples: some 44 seconds at 48 kHz.
pub const MOST_HISTORY: u32 = 1 << 21;

/// A name the code may use: what it is, its type, the unit the code reads it in, and, for an
/// input, the unit it comes in.
#[derive(Clone, Debug, PartialEq)]
pub struct Declared {
    pub name: String,
    pub kind: Kind,
    pub ty: Type,
    pub unit: Unit,
    pub given: Unit,
    /// Whether an inspector watches it: its value at every sample is kept where it can be read,
    /// as the code reads it, before a value that is not a number is made 0.
    pub watched: bool,
    /// An array's places as it begins, from the first; the rest are 0.
    pub values: Vec<f32>,
}

impl Declared {
    /// A number, or a history of so many samples: 0 for none, and 1 for a state or an output,
    /// which is always what it was at the sample before.
    pub fn new(name: &str, kind: Kind, history: u32) -> Self {
        let ty = if history == 0 || (history == 1 && !matches!(kind, Kind::Input | Kind::Through)) {
            Type::Number
        } else {
            Type::History(history)
        };
        Self::typed(name, kind, ty)
    }

    pub fn typed(name: &str, kind: Kind, ty: Type) -> Self {
        Self { name: name.into(), kind, ty, unit: Unit::None, given: Unit::None, watched: false, values: Vec::new() }
    }

    /// The same, read in `unit`, and come in it.
    pub fn in_unit(self, unit: Unit) -> Self {
        Self { unit, given: unit, ..self }
    }

    /// The same, an array beginning with `values`.
    pub fn beginning(self, values: Vec<f32>) -> Self {
        Self { values, ..self }
    }

    /// The same, watched by an inspector.
    pub fn watched(self) -> Self {
        Self { watched: true, ..self }
    }

    /// The same, an input come in `given`.
    pub fn given(self, given: Unit) -> Self {
        Self { given, ..self }
    }

    /// Whether the code converts it from what it comes in, and how: by a factor, or as a
    /// ratio of so many units to the octave.
    fn converted(&self) -> Option<Conversion> {
        use std::f32::consts::TAU;
        match (self.given, self.unit) {
            (Unit::Milliseconds, Unit::Seconds) | (Unit::Millimetres, Unit::Metres) => Some(Conversion::Factor(0.001)),
            (Unit::Centimetres, Unit::Metres) | (Unit::Cents, Unit::Semitones) => Some(Conversion::Factor(0.01)),
            (Unit::Octaves, Unit::None | Unit::Gain) => Some(Conversion::Octave(1.0)),
            (Unit::Semitones, Unit::None | Unit::Gain) => Some(Conversion::Octave(12.0)),
            (Unit::Cents, Unit::None | Unit::Gain) => Some(Conversion::Octave(1200.0)),
            (Unit::Degrees, Unit::Cycles) => Some(Conversion::Factor(1.0 / 360.0)),
            (Unit::Degrees, Unit::Radians) => Some(Conversion::Factor(TAU / 360.0)),
            (Unit::Radians, Unit::Cycles) => Some(Conversion::Factor(1.0 / TAU)),
            (Unit::Cycles, Unit::Radians) => Some(Conversion::Factor(TAU)),
            _ => None,
        }
    }

    /// How many samples back it may be read.
    fn history(&self) -> u32 {
        let least = u32::from(!matches!(self.kind, Kind::Input | Kind::Through));
        match self.ty {
            Type::History(samples) | Type::Delay { length: samples, .. } => samples.max(least),
            // A trigger hears the sample before.
            Type::Trigger { .. } => 1,
            _ => least,
        }
    }
}

/// Why code could not be compiled, in words to be spoken, and the line it is about, from 1,
/// where it is about one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeError {
    pub line: Option<usize>,
    pub words: String,
}

impl fmt::Display for CodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "line {line}: {}", self.words),
            None => f.write_str(&self.words),
        }
    }
}

impl std::error::Error for CodeError {}

/// Names that cannot be declared or assigned, being the language's own.
const RESERVED: &[&str] =
    &["pi", "tau", "e", "sr", "n", "rand", "for", "in", "end", "and", "or", "not", "fn", "return"];

/// The functions of complex numbers, which code may not define: what makes one, and what is
/// had of one.
const COMPLEX_FUNCTIONS: &[&str] = &["cis", "polar", "complex", "conj", "re", "im", "arg"];

/// The deepest functions may call functions, each call within the one before.
const MOST_DEPTH: usize = 64;

/// The most times all of a piece of code's loops may repeat, together.
const MOST_REPEATS: usize = 65_536;

enum Statement {
    /// A name given a value, or an array's place where `index` is.
    Assign {
        line: usize,
        name: String,
        index: Option<Node>,
        how: Option<Sign>,
        value: Node,
    },
    For {
        line: usize,
        name: String,
        from: Node,
        to: Node,
        body: Vec<Statement>,
    },
    /// A function the code defines called for what it does, its value, if any, let go.
    Call {
        line: usize,
        name: String,
        values: Vec<Node>,
    },
    /// The names a call of a function had as its own, forgotten as it ends, so that the next
    /// call begins afresh and may be of other units.
    Forget(Vec<String>),
}

/// A function the code defines: `fn name(a, b)`, its statements, and `return` and the value it
/// gives, where it gives one, its last line.
struct Defined {
    line: usize,
    values: Vec<String>,
    body: Vec<Statement>,
    gives: Option<(usize, Node)>,
}

/// What `read` has open: the code itself, a loop, or a function being defined.
enum Open {
    Code,
    Loop(usize, String, Node, Node),
    Function(usize, String, Vec<String>, Option<(usize, Node)>),
}

/// Compiles `text` with the names `declared`, or says in words why it cannot be.
pub fn compile(text: &str, declared: &[Declared]) -> Result<Code, CodeError> {
    compile_listing(text, declared).map(|(code, _)| code)
}

/// As [`compile`], with every conversion of units it made, by line: "line 2: level, in db,
/// taken as its gain".
pub fn compile_listing(text: &str, declared: &[Declared]) -> Result<(Code, Vec<String>), CodeError> {
    compile_using(text, declared, &[])
}

/// The lines a library file's are numbered from, the first file's from this, the second's from
/// twice it, so that a line's number says which file it is of.
const FILE_LINES: usize = 1_000_000;

/// The files a text's `#! use` lines name, each with the line it is named on, from 1, in the
/// order they are named: `#! use polyblep, filters` names two. A name is the file's within a
/// library, without its .ccm, and may go through folders, `filters/ladder`; names are alike
/// whatever their case.
pub fn uses(text: &str) -> Vec<(usize, String)> {
    let mut named = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let Some(pragma) = line.trim().strip_prefix("#!") else { continue };
        let Some(rest) = word_after(pragma.trim(), "use") else { continue };
        for name in rest.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            named.push((number + 1, name.replace('\\', "/").to_lowercase()));
        }
    }
    named
}

/// The files `text` uses, and those they use in turn, each once, in the order they are first
/// named; and, for a name `library` does not hold, the line of `text` it is named on and the
/// name, or where a file names it, that file's name.
pub fn used_files(
    text: &str,
    library: &[(String, String)],
) -> Result<Vec<String>, (Option<usize>, String, Option<String>)> {
    let mut found: Vec<String> = Vec::new();
    let mut waiting: Vec<(Option<usize>, String, Option<String>)> =
        uses(text).into_iter().map(|(line, name)| (Some(line), name, None)).collect();
    waiting.reverse();
    while let Some((line, name, by)) = waiting.pop() {
        if found.contains(&name) {
            continue;
        }
        let Some((_, held)) = library.iter().find(|(n, _)| n.to_lowercase() == name) else {
            return Err((line, name, by));
        };
        found.push(name.clone());
        let mut more: Vec<_> = uses(held).into_iter().map(|(_, n)| (None, n, Some(name.clone()))).collect();
        more.reverse();
        waiting.extend(more);
    }
    Ok(found)
}

/// As [`compile_listing`], with the files of functions it may use by `#! use`, each by its
/// name, and those they use in turn. A file used holds functions alone, which read their values
/// and their own names and nothing of the module's; an error in one says the file's name and
/// its line there.
pub fn compile_using(
    text: &str,
    declared: &[Declared],
    library: &[(String, String)],
) -> Result<(Code, Vec<String>), CodeError> {
    compile_inner(text, declared, library).map_err(|error| match error.line {
        Some(line) if line > FILE_LINES => {
            let used = used_files(text, library).unwrap_or_default();
            let file = used.get(line / FILE_LINES - 1).cloned().unwrap_or_default();
            CodeError { line: None, words: format!("{file}, line {}: {}", line % FILE_LINES, error.words) }
        }
        _ => error,
    })
}

fn compile_inner(
    text: &str,
    declared: &[Declared],
    library: &[(String, String)],
) -> Result<(Code, Vec<String>), CodeError> {
    let declared = check_declared(declared)?;
    // A complex state is two, its parts.
    let complex: HashSet<String> = declared.iter().filter(|d| d.ty == Type::Complex).map(|d| d.name.clone()).collect();
    let declared: Vec<Declared> = declared
        .into_iter()
        .flat_map(|d| {
            if d.ty == Type::Complex {
                ["re", "im"]
                    .map(|part| Declared { name: format!("{}.{part}", d.name), ty: Type::Number, ..d.clone() })
                    .to_vec()
            } else {
                vec![d]
            }
        })
        .collect();
    let (statements, mut functions) = read(&text.to_lowercase(), 0)?;
    let mut names: HashSet<String> = declared.iter().map(|d| d.name.clone()).collect();
    names.extend(complex.iter().cloned());
    check_functions(&functions, &names)?;
    // Each file used: its functions alone, which read nothing of the module's.
    let used = used_files(text, library).map_err(|(line, name, by)| CodeError {
        line,
        words: match by {
            None => format!("{name} is used, and the module's library has no file of that name"),
            Some(by) => format!("{by} uses {name}, and the module's library has no file of that name"),
        },
    })?;
    for (k, name) in used.iter().enumerate() {
        let (_, held) = library.iter().find(|(n, _)| n.to_lowercase() == *name).expect("found above");
        let first = (k + 1) * FILE_LINES;
        let (statements, theirs) = read(&held.to_lowercase(), first)?;
        if let Some(statement) = statements.first() {
            let line = match statement {
                Statement::Assign { line, .. } | Statement::For { line, .. } | Statement::Call { line, .. } => *line,
                Statement::Forget(_) => first,
            };
            return Err(CodeError {
                line: Some(line),
                words: "a file used holds functions alone, and this is outside any function".into(),
            });
        }
        check_functions(&theirs, &HashSet::new())?;
        for (function, defined) in theirs {
            if functions.contains_key(&function) || names.contains(&function) {
                return Err(CodeError {
                    line: Some(defined.line),
                    words: format!(
                        "{function} is defined here and in the code that uses {name}, or another file it uses"
                    ),
                });
            }
            functions.insert(function, defined);
        }
    }
    let statements = Inliner { functions: &functions, declared: &names, calls: 0, within: Vec::new() }
        .expand(&statements, &HashMap::new())?;
    let statements = Complexify::new(complex, &names).statements(&statements)?;
    let mut assigned = HashSet::new();
    gather_assigned(&statements, &mut assigned);
    let mut lowering = Lowering {
        ops: Vec::new(),
        declared: &declared,
        inputs: HashMap::new(),
        states: HashMap::new(),
        now: HashMap::new(),
        counts: Vec::new(),
        assigned,
        line: 0,
        leaves: HashMap::new(),
        repeats: 0,
        smoothed: HashMap::new(),
        hidden: HashMap::new(),
        hidden_now: HashMap::new(),
        windows: HashMap::new(),
        arrays: HashMap::new(),
        through: HashMap::new(),
        checks: Checks {
            // A phase turns in cycles.
            names: declared
                .iter()
                .map(|d| (d.name.clone(), if d.ty == Type::Phase { Unit::Cycles.measure() } else { d.unit.measure() }))
                .collect(),
            arrays: declared.iter().filter(|d| matches!(d.ty, Type::Array { .. })).map(|d| d.name.clone()).collect(),
            conversions: Default::default(),
            line: 0,
        },
    };
    let (mut input_histories, mut states, mut outputs) = (Vec::new(), Vec::new(), Vec::new());
    let mut arrays: Vec<Vec<f32>> = Vec::new();
    let mut windows: Vec<Window> = Vec::new();
    for d in &declared {
        if let Type::Measured { measuring, length, .. } = d.ty {
            let statistic = match measuring {
                Measuring::Mean => Statistic::Mean,
                Measuring::Rms => Statistic::Rms,
                Measuring::Minimum => Statistic::Minimum,
                Measuring::Maximum => Statistic::Maximum,
                Measuring::Peak => continue,
            };
            lowering.windows.insert(d.name.clone(), windows.len() as u16);
            windows.push(Window { length, statistic });
        }
    }
    for d in &declared {
        match d.kind {
            Kind::Input => {
                lowering.inputs.insert(d.name.clone(), input_histories.len() as u16);
                input_histories.push(d.history());
            }
            Kind::Through => {
                lowering.inputs.insert(d.name.clone(), input_histories.len() as u16);
                input_histories.push(d.history());
                lowering.through.insert(d.name.clone(), states.len() as u16);
                outputs.push(states.len() as u16);
                states.push(State { history: 1, from: 0 });
            }
            Kind::State if matches!(d.ty, Type::Array { .. }) => {
                lowering.arrays.insert(d.name.clone(), arrays.len() as u16);
                let mut values = d.values.clone();
                values.resize(d.ty.places() as usize, 0.0);
                arrays.push(values);
            }
            Kind::State | Kind::Output => {
                if d.kind == Kind::Output {
                    outputs.push(states.len() as u16);
                }
                lowering.states.insert(d.name.clone(), states.len() as u16);
                states.push(State { history: d.history(), from: 0 });
            }
        }
    }
    // A smoothed input keeps what it has glided to as a state of its own, after the declared.
    for d in declared.iter().filter(|d| d.kind == Kind::Input && matches!(d.ty, Type::Smoothed { .. })) {
        lowering.smoothed.insert(d.name.clone(), states.len() as u16);
        states.push(State { history: 1, from: 0 });
    }
    // A differentiated value keeps what it was last assigned, and noise its filters.
    for d in &declared {
        let count = match d.ty {
            Type::Differentiated => 1,
            Type::Noise { distribution: Distribution::Pink, .. } => 7,
            Type::Noise { distribution: Distribution::Brown, .. } => 1,
            _ => 0,
        };
        let kept: Vec<u16> = (0..count).map(|k| (states.len() + k) as u16).collect();
        states.extend((0..count).map(|_| State { history: 1, from: 0 }));
        if count > 0 {
            lowering.hidden.insert(d.name.clone(), kept);
        }
    }
    lowering.statements(&statements)?;
    // Each state is written from what it was last assigned, or from itself where it was not;
    // a smoothed input's from what it has glided to.
    lowering.line = 0;
    for d in declared
        .iter()
        .filter(|d| !matches!(d.kind, Kind::Input | Kind::Through) && !matches!(d.ty, Type::Array { .. }))
    {
        let register = lowering.read_now(&d.name).map_err(|e| lowering.at_line(e))?;
        states[usize::from(lowering.states[&d.name])].from = register;
    }
    for (name, &state) in &lowering.through.clone() {
        let register = lowering.read_now(name).map_err(|e| lowering.at_line(e))?;
        states[usize::from(state)].from = register;
    }
    for (name, &state) in &lowering.smoothed.clone() {
        let register = lowering.read_now(name).map_err(|e| lowering.at_line(e))?;
        states[usize::from(state)].from = register;
    }
    for (name, kept) in &lowering.hidden.clone() {
        for (k, &state) in kept.iter().enumerate() {
            let register = match lowering.hidden_now.get(name) {
                Some(now) => now[k],
                None => lowering.leaf_op(Leaf::Past(state, 1)).map_err(|e| lowering.at_line(e))?,
            };
            states[usize::from(state)].from = register;
        }
    }
    // Each watched value's register: a state's as it is written, an input's as it is read.
    let mut watches = Vec::new();
    for d in declared.iter().filter(|d| d.watched) {
        let register = lowering.read_now(&d.name).map_err(|e| lowering.at_line(e))?;
        watches.push(register);
    }
    let conversions: Vec<String> =
        lowering.checks.conversions.iter().map(|(line, words)| format!("line {line}: {words}")).collect();
    let (ops, moved) = in_order(lowering.ops);
    let watches: Vec<u16> = watches.into_iter().map(|w| moved[usize::from(w)]).collect();
    for state in &mut states {
        state.from = moved[usize::from(state.from)];
    }
    let code = Code::with_windows(ops, input_histories, states, outputs, arrays, windows)
        .and_then(|code| code.watching(watches))
        .ok_or_else(|| CodeError {
            line: None,
            words: "the code is too long to play once its loops are unrolled".into(),
        })?;
    Ok((code, conversions))
}

/// The declarations, their names in lower case, or why they cannot be.
fn check_declared(declared: &[Declared]) -> Result<Vec<Declared>, CodeError> {
    let refuse = |words: String| Err(CodeError { line: None, words });
    let mut seen = HashSet::new();
    let mut checked = Vec::with_capacity(declared.len());
    for d in declared {
        let name = d.name.trim().to_lowercase();
        // A channel of an input or an output played together, x.left or x.right.
        let base = name.strip_suffix(".left").or_else(|| name.strip_suffix(".right")).unwrap_or(&name);
        let mut letters = base.chars();
        if !letters.next().is_some_and(char::is_alphabetic) || !letters.all(|c| c.is_alphanumeric() || c == '_') {
            return refuse(format!(
                "\"{}\" cannot be a name: a name is letters, digits, and _, beginning with a letter",
                d.name
            ));
        }
        if RESERVED.contains(&name.as_str()) || crate::formula::is_code_function(&name) {
            return refuse(format!("{name} cannot be a name: it is the language's own"));
        }
        if !seen.insert(name.clone()) {
            return refuse(format!("{name} is declared twice"));
        }
        if d.kind == Kind::Input && d.ty == Type::Phase {
            return refuse(format!("{name} is an input, and only a state or an output can be a phase"));
        }
        if d.ty == Type::Complex {
            if d.kind != Kind::State {
                return refuse(format!(
                    "{name} is complex, which only a state can be; give its parts to outputs, as y = {name}.re"
                ));
            }
            if d.watched {
                return refuse(format!("{name} is complex, which the inspector does not watch yet"));
            }
        }
        if matches!(d.ty, Type::Trigger { .. }) && d.kind != Kind::Input {
            return refuse(format!("{name} is a trigger, which only an input can be"));
        }
        if let Type::Noise { distribution, low, high, speed } = d.ty {
            if matches!(d.kind, Kind::Input | Kind::Through) {
                return refuse(format!("{name} is an input, and only a state or an output can be noise"));
            }
            if distribution == Distribution::Walk && !(low < high && speed >= 0.0) {
                return refuse(format!(
                    "{name} walks from {low} to {high} at {speed} a second, and its low is to be under its high"
                ));
            }
        }
        if let Type::Measured { measuring, length, .. } = d.ty {
            if matches!(d.kind, Kind::Input | Kind::Through) {
                return refuse(format!("{name} is an input, and only a state or an output can be measured"));
            }
            if measuring != Measuring::Peak && !(1..=MOST_HISTORY).contains(&length) {
                return refuse(format!("{name} measures from 1 to {MOST_HISTORY} samples"));
            }
        }
        let only_kept = match d.ty {
            Type::Slewed { .. } => Some("slewed"),
            Type::Decaying { .. } => Some("decaying"),
            Type::Timer => Some("a timer"),
            Type::Integrated { .. } => Some("integrated"),
            Type::Differentiated => Some("differentiated"),
            _ => None,
        };
        if let Some(what) = only_kept
            && matches!(d.kind, Kind::Input | Kind::Through)
        {
            return refuse(format!("{name} is an input, and only a state or an output can be {what}"));
        }
        if let Type::Clamped { low, high } | Type::Wrapped { low, high } | Type::Folded { low, high } = d.ty
            && !(low < high)
        {
            return refuse(format!("{name} is kept from {low} to {high}, and its low is to be under its high"));
        }
        if let Type::Saturated { limit, .. } = d.ty
            && !(limit > 0.0)
        {
            return refuse(format!("{name} is saturated towards {limit}, and its limit is to be over 0"));
        }
        if let Type::Slewed { rise, fall } = d.ty
            && !(rise >= 0.0 && fall >= 0.0)
        {
            return refuse(format!("{name} is slewed, and its rise and fall are to be 0 or more"));
        }
        if d.ty == Type::Timer && !matches!(d.unit, Unit::None | Unit::Seconds | Unit::Samples) {
            return refuse(format!(
                "{name} is a timer, which counts seconds or samples, and cannot be in {}",
                d.unit.words()
            ));
        }
        if matches!(d.ty, Type::Integrated { .. } | Type::Differentiated)
            && matches!(d.unit, Unit::Db | Unit::Semitones)
        {
            return refuse(format!(
                "{name} is {}, which only a linear value can be, and cannot be in {}",
                if d.ty == Type::Differentiated { "differentiated" } else { "integrated" },
                d.unit.words()
            ));
        }
        if let Type::Array { length, columns, element, .. } = d.ty {
            let places = d.ty.places();
            if d.kind != Kind::State {
                return refuse(format!("{name} is an array, which only a state can be"));
            }
            if length == 0 || columns == 0 || places > u64::from(MOST_HISTORY) {
                return refuse(format!("{name} has from 1 to {MOST_HISTORY} places, all its rows'"));
            }
            if d.values.len() as u64 > places {
                return refuse(format!("{name} has {places} places, and {} values are given it", d.values.len()));
            }
            if let Element::Clamped { low, high } | Element::Wrapped { low, high } | Element::Folded { low, high } =
                element
                && !(low < high)
            {
                return refuse(format!(
                    "{name}'s places are kept from {low} to {high}, and its low is to be under its high"
                ));
            }
            if d.watched {
                return refuse(format!("{name} is an array, which the inspector does not watch yet"));
            }
        }
        if d.history() > MOST_HISTORY {
            return refuse(format!("{name} keeps more than {MOST_HISTORY} samples"));
        }
        if d.unit.given_only() {
            return refuse(format!(
                "{name} cannot be read in {}: an input may come in it, and be read in another unit",
                d.unit.words()
            ));
        }
        if d.ty == Type::Phase && !matches!(d.unit, Unit::None | Unit::Cycles) {
            return refuse(format!("{name} is a phase, which turns in cycles, and cannot be in {}", d.unit.words()));
        }
        if d.kind == Kind::Input && !given_options(d.unit).contains(&d.given) {
            return refuse(format!("{name} is read in {}, and cannot come in {}", d.unit.words(), d.given.words()));
        }
        checked.push(Declared { name, ..d.clone() });
    }
    Ok(checked)
}

/// Reads the text into statements, loops holding theirs, and the functions it defines.
/// Lines are numbered from `first` + 1, a library file's past [`FILE_LINES`].
fn read(text: &str, first: usize) -> Result<(Vec<Statement>, HashMap<String, Defined>), CodeError> {
    // The statements being gathered: the code's, and each open loop's or function's.
    let mut open: Vec<(Vec<Statement>, Open)> = vec![(Vec::new(), Open::Code)];
    let mut functions: HashMap<String, Defined> = HashMap::new();
    for (number, line) in text.lines().enumerate() {
        let number = first + number + 1;
        let err = |words: String| CodeError { line: Some(number), words };
        let formula = |e: FormulaError| err(e.0);
        let line = line.split('#').next().unwrap_or("");
        for statement in line.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            if let (_, Open::Function(_, name, _, Some(_))) = open.last().unwrap()
                && statement != "end"
            {
                return Err(err(format!("nothing follows return in {name}: it is the function's last line")));
            }
            if statement == "end" {
                let (body, begun) = open.pop().unwrap();
                match begun {
                    Open::Code => return Err(err("end has no loop or function to close".into())),
                    Open::Loop(line, name, from, to) => {
                        open.last_mut().unwrap().0.push(Statement::For { line, name, from, to, body })
                    }
                    Open::Function(line, name, values, gives) => {
                        if functions.contains_key(&name) {
                            return Err(CodeError { line: Some(line), words: format!("{name} is defined twice") });
                        }
                        functions.insert(name, Defined { line, values, body, gives });
                    }
                }
                continue;
            }
            if let Some(rest) = word_after(statement, "fn") {
                if open.len() > 1 {
                    return Err(err("a function is defined by itself, not within a loop or another function".into()));
                }
                let how = "a function is begun fn name(a, b), its values' names in brackets";
                let (name, rest) = name_at(rest).ok_or_else(|| err(how.into()))?;
                let inside = rest
                    .trim()
                    .strip_prefix('(')
                    .and_then(|rest| rest.strip_suffix(')'))
                    .ok_or_else(|| err(how.into()))?;
                let mut values = Vec::new();
                for value in inside.split(',').map(str::trim).filter(|v| !v.is_empty()) {
                    match name_at(value) {
                        Some((value, after)) if after.is_empty() && !value.contains('.') => {
                            if values.iter().any(|v| v == value) {
                                return Err(err(format!("{name} has two values called {value}")));
                            }
                            values.push(value.to_string());
                        }
                        _ => return Err(err(format!("\"{value}\" cannot be the name of one of {name}'s values"))),
                    }
                }
                if name.contains('.')
                    || RESERVED.contains(&name)
                    || COMPLEX_FUNCTIONS.contains(&name)
                    || crate::formula::is_code_function(name)
                {
                    return Err(err(format!("{name} cannot be a function's name: it is the language's own")));
                }
                open.push((Vec::new(), Open::Function(number, name.into(), values, None)));
                continue;
            }
            if let Some(rest) = word_after(statement, "return") {
                let gives = code_expression(rest).map_err(formula)?;
                let in_function = open.iter().any(|(_, o)| matches!(o, Open::Function(..)));
                match open.last_mut().unwrap() {
                    (_, Open::Function(_, _, _, slot)) => *slot = Some((number, gives)),
                    (_, Open::Loop(..)) if in_function => {
                        return Err(err("return is a function's last line, not within a loop".into()));
                    }
                    _ => return Err(err("return is only in a function, as its last line".into())),
                }
                continue;
            }
            if let Some(rest) = word_after(statement, "for") {
                let how = "a loop is written for k in 0..8";
                let (name, rest) = name_at(rest).ok_or_else(|| err(how.into()))?;
                let range = word_after(rest.trim_start(), "in").ok_or_else(|| err(how.into()))?;
                let (from, to) = range.split_once("..").ok_or_else(|| err(how.into()))?;
                let from = code_expression(from).map_err(formula)?;
                let to = code_expression(to).map_err(formula)?;
                open.push((Vec::new(), Open::Loop(number, name.into(), from, to)));
                continue;
            }
            let (name, rest) = name_at(statement)
                .ok_or_else(|| err(format!("a statement is a name, =, and a value, and \"{statement}\" is not")))?;
            let rest = rest.trim_start();
            // A function called for what it does: f(a, b) alone.
            if rest.starts_with('(') {
                match code_expression(statement).map_err(formula)? {
                    Node::Calls(name, values) => {
                        open.last_mut().unwrap().0.push(Statement::Call { line: number, name, values });
                        continue;
                    }
                    _ => {
                        return Err(err(format!(
                            "{name} is the language's own function, and a statement is a name, =, and a value"
                        )));
                    }
                }
            }
            // An array's place: what is in the brackets.
            let (index, rest) = match rest.strip_prefix('[') {
                Some(inside) => {
                    let mut depth = 1;
                    let end = inside
                        .char_indices()
                        .find(|&(_, c)| {
                            depth += match c {
                                '[' => 1,
                                ']' => -1,
                                _ => 0,
                            };
                            depth == 0
                        })
                        .map(|(at, _)| at)
                        .ok_or_else(|| err(format!("the square bracket after {name} is not closed")))?;
                    let inside_text = &inside[..end];
                    // A row and a column, m[i, j] = ..., split at the comma outside any bracket.
                    let mut depth = 0;
                    let comma = inside_text.char_indices().find(|&(_, c)| {
                        depth += match c {
                            '(' | '[' => 1,
                            ')' | ']' => -1,
                            _ => 0,
                        };
                        c == ',' && depth == 0
                    });
                    let index = match comma {
                        Some((at, _)) => Node::Places(
                            Box::new(code_expression(&inside_text[..at]).map_err(formula)?),
                            Box::new(code_expression(&inside_text[at + 1..]).map_err(formula)?),
                        ),
                        None => code_expression(inside_text).map_err(formula)?,
                    };
                    (Some(index), inside[end + 1..].trim_start())
                }
                None => (None, rest),
            };
            let (how, value) = [
                ("+=", Some(Sign::Add)),
                ("-=", Some(Sign::Subtract)),
                ("*=", Some(Sign::Multiply)),
                ("/=", Some(Sign::Divide)),
            ]
            .into_iter()
            .find_map(|(sign, how)| rest.strip_prefix(sign).map(|value| (how, value)))
            .or_else(|| rest.strip_prefix('=').filter(|value| !value.starts_with('=')).map(|value| (None, value)))
            .ok_or_else(|| err(format!("a statement is a name, =, and a value, and \"{statement}\" is not")))?;
            let value = code_expression(value).map_err(formula)?;
            open.last_mut().unwrap().0.push(Statement::Assign { line: number, name: name.into(), index, how, value });
        }
    }
    if open.len() > 1 {
        let (_, begun) = open.pop().unwrap();
        let words = match begun {
            Open::Loop(line, name, ..) => (line, format!("the loop of {name} is not closed by end")),
            Open::Function(line, name, ..) => (line, format!("the function {name} is not closed by end")),
            Open::Code => unreachable!("the code is never closed"),
        };
        return Err(CodeError { line: Some(words.0), words: words.1 });
    }
    Ok((open.pop().unwrap().0, functions))
}

/// Every name a node reads, into `into`.
fn names_read(node: &Node, into: &mut HashSet<String>) {
    match node {
        Node::Named(name, back) => {
            into.insert(name.clone());
            if let Some(back) = back {
                names_read(back, into);
            }
        }
        Node::Number(_) | Node::Variable(_) => {}
        Node::Negated(inner) | Node::Not(inner) => names_read(inner, into),
        Node::Joined(_, left, right) => {
            names_read(left, into);
            names_read(right, into);
        }
        Node::Call(_, values) | Node::Calls(_, values) => values.iter().for_each(|v| names_read(v, into)),
        Node::Places(row, column) => {
            names_read(row, into);
            names_read(column, into);
        }
    }
}

/// Every name statements read, assign, or count a loop by.
fn names_in(statements: &[Statement], read: &mut HashSet<String>, assigned: &mut HashSet<String>) {
    for statement in statements {
        match statement {
            Statement::Assign { name, index, value, .. } => {
                assigned.insert(name.clone());
                if let Some(index) = index {
                    names_read(index, read);
                }
                names_read(value, read);
            }
            Statement::For { name, from, to, body, .. } => {
                assigned.insert(name.clone());
                names_read(from, read);
                names_read(to, read);
                names_in(body, read, assigned);
            }
            Statement::Call { values, .. } => values.iter().for_each(|v| names_read(v, read)),
            Statement::Forget(_) => {}
        }
    }
}

/// Each function's name and what it reads checked: a function reads its values, its own, and
/// the module's variables, and nothing of the code that calls it.
fn check_functions(functions: &HashMap<String, Defined>, declared: &HashSet<String>) -> Result<(), CodeError> {
    let mut sorted: Vec<(&String, &Defined)> = functions.iter().collect();
    sorted.sort_by_key(|(_, f)| f.line);
    for (name, f) in sorted {
        let err = |words: String| Err(CodeError { line: Some(f.line), words });
        if declared.contains(name) {
            return err(format!("{name} is a variable, and cannot also be a function"));
        }
        let (mut read, mut assigned) = (HashSet::new(), HashSet::new());
        names_in(&f.body, &mut read, &mut assigned);
        if let Some((_, gives)) = &f.gives {
            names_read(gives, &mut read);
        }
        let mut strange: Vec<&String> = read
            .iter()
            .filter(|n| {
                let base = n.strip_suffix(".re").or_else(|| n.strip_suffix(".im")).unwrap_or(n);
                let known = |n: &str| f.values.iter().any(|v| v == n) || assigned.contains(n) || declared.contains(n);
                !(known(n) || known(base))
            })
            .filter(|n| !matches!(n.as_str(), "sr" | "n"))
            .collect();
        strange.sort();
        if let Some(stranger) = strange.first() {
            return err(format!(
                "{name} reads {stranger}, which is neither one of its values, its own, nor a variable of the module; give it to {name} as a value"
            ));
        }
    }
    Ok(())
}

/// A node with names given others, as a function's are within one call of it.
fn renamed(node: &Node, names: &HashMap<String, String>) -> Node {
    let again = |node: &Node| Box::new(renamed(node, names));
    match node {
        Node::Named(name, back) => Node::Named(renamed_name(name, names), back.as_deref().map(again)),
        Node::Number(_) | Node::Variable(_) => node.clone(),
        Node::Negated(inner) => Node::Negated(again(inner)),
        Node::Not(inner) => Node::Not(again(inner)),
        Node::Joined(sign, left, right) => Node::Joined(*sign, again(left), again(right)),
        Node::Call(function, values) => Node::Call(*function, values.iter().map(|v| renamed(v, names)).collect()),
        Node::Calls(function, values) => {
            Node::Calls(function.clone(), values.iter().map(|v| renamed(v, names)).collect())
        }
        Node::Places(row, column) => Node::Places(again(row), again(column)),
    }
}

/// A name given another, as a function's are within one call of it: a complex one's parts,
/// `z.re` and `z.im`, with it.
fn renamed_name(name: &str, names: &HashMap<String, String>) -> String {
    if let Some(to) = names.get(name) {
        return to.clone();
    }
    for part in [".re", ".im"] {
        if let Some(base) = name.strip_suffix(part)
            && let Some(to) = names.get(base)
        {
            return format!("{to}{part}");
        }
    }
    name.to_string()
}

/// Puts every call of a function the code defines in place: its values given to names of its
/// own, its statements, its value given to a name the call is then read as, and its own
/// names forgotten. A variable of the module given by its name alone is the variable itself,
/// so that a function may read its history and give it a value.
struct Inliner<'a> {
    functions: &'a HashMap<String, Defined>,
    declared: &'a HashSet<String>,
    calls: usize,
    /// The functions being put in place, the outermost first.
    within: Vec<String>,
}

impl Inliner<'_> {
    fn expand(
        &mut self,
        statements: &[Statement],
        names: &HashMap<String, String>,
    ) -> Result<Vec<Statement>, CodeError> {
        let mut out = Vec::new();
        let name_of = |name: &String| renamed_name(name, names);
        for statement in statements {
            match statement {
                Statement::Assign { line, name, index, how, value } => {
                    let index = match index {
                        Some(index) => Some(self.node(&renamed(index, names), &mut out, *line)?),
                        None => None,
                    };
                    let value = self.node(&renamed(value, names), &mut out, *line)?;
                    out.push(Statement::Assign { line: *line, name: name_of(name), index, how: *how, value });
                }
                Statement::For { line, name, from, to, body } => {
                    let body = self.expand(body, names)?;
                    out.push(Statement::For {
                        line: *line,
                        name: name_of(name),
                        from: renamed(from, names),
                        to: renamed(to, names),
                        body,
                    });
                }
                Statement::Call { line, name, values } => {
                    let mut given = Vec::with_capacity(values.len());
                    for value in values {
                        given.push(self.node(&renamed(value, names), &mut out, *line)?);
                    }
                    self.inline(name, given, &mut out, *line, false)?;
                }
                Statement::Forget(names) => out.push(Statement::Forget(names.clone())),
            }
        }
        Ok(out)
    }

    /// A node with every call in it put in place before it, in `out`.
    fn node(&mut self, node: &Node, out: &mut Vec<Statement>, line: usize) -> Result<Node, CodeError> {
        let mut again = |node: &Node, out: &mut Vec<Statement>| self.node(node, out, line).map(Box::new);
        Ok(match node {
            Node::Calls(name, values) => {
                let mut given = Vec::with_capacity(values.len());
                for value in values {
                    given.push(self.node(value, out, line)?);
                }
                if COMPLEX_FUNCTIONS.contains(&name.as_str()) {
                    return Ok(Node::Calls(name.clone(), given));
                }
                Node::Named(self.inline(name, given, out, line, true)?, None)
            }
            Node::Number(_) | Node::Variable(_) => node.clone(),
            Node::Named(name, back) => Node::Named(
                name.clone(),
                match back {
                    Some(back) => Some(again(back, out)?),
                    None => None,
                },
            ),
            Node::Negated(inner) => Node::Negated(again(inner, out)?),
            Node::Not(inner) => Node::Not(again(inner, out)?),
            Node::Joined(sign, left, right) => {
                let left = again(left, out)?;
                Node::Joined(*sign, left, again(right, out)?)
            }
            Node::Call(function, values) => {
                let mut given = Vec::with_capacity(values.len());
                for value in values {
                    given.push(self.node(value, out, line)?);
                }
                Node::Call(*function, given)
            }
            Node::Places(row, column) => {
                let row = again(row, out)?;
                Node::Places(row, again(column, out)?)
            }
        })
    }

    /// A call of `name` with `values` put in place in `out`, and the name its value is given to.
    fn inline(
        &mut self,
        name: &str,
        values: Vec<Node>,
        out: &mut Vec<Statement>,
        line: usize,
        wanted: bool,
    ) -> Result<String, CodeError> {
        let err = |words: String| CodeError { line: Some(line), words };
        let functions = self.functions;
        let Some(f) = functions.get(name) else {
            return Err(err(format!("there is no function called {name}")));
        };
        if let Some(first) = self.within.iter().position(|w| w == name) {
            let path = self.within[first..].join(", which calls ");
            return Err(err(format!(
                "{path}, which calls {name}: a function cannot call itself, as its calls are unrolled as it is compiled"
            )));
        }
        if self.within.len() >= MOST_DEPTH {
            return Err(err(format!("functions call functions more than {MOST_DEPTH} deep")));
        }
        if values.len() != f.values.len() {
            let wanted = f.values.len();
            return Err(err(format!(
                "{name} takes {wanted} value{}, and {} {} given",
                if wanted == 1 { "" } else { "s" },
                values.len(),
                if values.len() == 1 { "was" } else { "were" }
            )));
        }
        if wanted && f.gives.is_none() {
            return Err(err(format!("{name} gives no value: it has no return")));
        }
        self.calls += 1;
        let own = |n: &str| format!("{name}'s {n}");
        let mut names = HashMap::new();
        let mut forget = Vec::new();
        for (value_name, value) in f.values.iter().zip(values) {
            match value {
                // A variable of the module given by its name alone is the variable itself.
                Node::Named(given, None) if self.declared.contains(&given) => {
                    names.insert(value_name.clone(), given);
                }
                value => {
                    names.insert(value_name.clone(), own(value_name));
                    forget.push(own(value_name));
                    out.push(Statement::Assign { line, name: own(value_name), index: None, how: None, value });
                }
            }
        }
        let (mut read, mut assigned) = (HashSet::new(), HashSet::new());
        names_in(&f.body, &mut read, &mut assigned);
        for n in assigned {
            if !names.contains_key(&n) && !self.declared.contains(&n) {
                names.insert(n.clone(), own(&n));
                forget.push(own(&n));
            }
        }
        self.within.push(name.to_string());
        let body = self.expand(&f.body, &names)?;
        out.extend(body);
        let given = format!("what {name} gave, call {}", self.calls);
        if let Some((gives_line, gives)) = &f.gives {
            let value = self.node(&renamed(gives, &names), out, *gives_line)?;
            out.push(Statement::Assign { line: *gives_line, name: given.clone(), index: None, how: None, value });
        }
        self.within.pop();
        out.push(Statement::Forget(forget));
        Ok(given)
    }
}

/// What follows `word` at the start of `text`, where it is a whole word there.
fn word_after<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(word)?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then_some(rest)
}

/// The name at the start of `text`, and what follows it.
fn name_at(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start();
    if !text.starts_with(char::is_alphabetic) {
        return None;
    }
    let mut end = text.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(text.len());
    // A channel, x.left or x.right.
    for side in [".left", ".right", ".re", ".im"] {
        if let Some(rest) = text[end..].strip_prefix(side)
            && !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')
        {
            end += side.len();
        }
    }
    Some((&text[..end], &text[end..]))
}

fn gather_assigned(statements: &[Statement], into: &mut HashSet<String>) {
    for statement in statements {
        match statement {
            Statement::Assign { name, .. } => {
                into.insert(name.clone());
            }
            Statement::For { body, .. } => gather_assigned(body, into),
            Statement::Call { .. } | Statement::Forget(_) => {}
        }
    }
}

/// Complex numbers made pairs of real ones, before anything is checked or compiled: each
/// complex value its real part, `.re`, and its imaginary part, `.im`, and each step of working
/// one out given to names of its own, so that no part is worked out twice.
struct Complexify<'a> {
    /// The names that are complex: the states declared so, and the code's own given a complex
    /// value.
    complex: HashSet<String>,
    declared: &'a HashSet<String>,
    /// How many steps have been given names, for the next's.
    steps: usize,
}

/// A node that is a name or a number, worked out once whatever reads it.
fn simple(node: &Node) -> bool {
    matches!(node, Node::Number(_) | Node::Named(..))
}

fn zero(node: &Node) -> bool {
    matches!(node, Node::Number(n) if *n == 0.0)
}

fn joined(sign: Sign, a: Node, b: Node) -> Node {
    match sign {
        Sign::Add if zero(&a) => b,
        Sign::Add | Sign::Subtract if zero(&b) => a,
        Sign::Subtract if zero(&a) => Node::Negated(Box::new(b)),
        Sign::Multiply if zero(&a) || zero(&b) => Node::Number(0.0),
        _ => Node::Joined(sign, Box::new(a), Box::new(b)),
    }
}

fn call(function: crate::formula::Function, values: Vec<Node>) -> Node {
    Node::Call(function, values)
}

impl<'a> Complexify<'a> {
    fn new(complex: HashSet<String>, declared: &'a HashSet<String>) -> Self {
        Self { complex, declared, steps: 0 }
    }

    /// Whether a node is a complex value.
    fn is_complex(&self, node: &Node) -> bool {
        use crate::formula::Function;
        match node {
            Node::Named(name, _) => self.complex.contains(name),
            Node::Number(_) | Node::Variable(_) | Node::Not(_) | Node::Places(..) => false,
            Node::Negated(inner) => self.is_complex(inner),
            Node::Joined(sign, left, right) => {
                matches!(sign, Sign::Add | Sign::Subtract | Sign::Multiply | Sign::Divide | Sign::Power)
                    && (self.is_complex(left) || self.is_complex(right))
            }
            Node::Call(Function::Exp, values) => self.is_complex(&values[0]),
            Node::Call(Function::If, values) => self.is_complex(&values[1]) || self.is_complex(&values[2]),
            Node::Call(..) => false,
            Node::Calls(name, _) => matches!(name.as_str(), "cis" | "polar" | "complex" | "conj"),
        }
    }

    /// Whether anything complex is anywhere in a node.
    fn holds_complex(&self, node: &Node) -> bool {
        match node {
            Node::Named(name, back) => {
                self.complex.contains(name) || back.as_deref().is_some_and(|b| self.holds_complex(b))
            }
            Node::Number(_) | Node::Variable(_) => false,
            Node::Negated(inner) | Node::Not(inner) => self.holds_complex(inner),
            Node::Joined(_, left, right) | Node::Places(left, right) => {
                self.holds_complex(left) || self.holds_complex(right)
            }
            Node::Call(_, values) => values.iter().any(|v| self.holds_complex(v)),
            Node::Calls(name, values) => {
                COMPLEX_FUNCTIONS.contains(&name.as_str()) || values.iter().any(|v| self.holds_complex(v))
            }
        }
    }

    /// The code's own names given a complex value, found until no more are.
    fn find(&mut self, statements: &[Statement]) {
        loop {
            let before = self.complex.len();
            self.find_in(statements);
            if self.complex.len() == before {
                return;
            }
        }
    }

    fn find_in(&mut self, statements: &[Statement]) {
        for statement in statements {
            match statement {
                Statement::Assign { name, index: None, how, value, .. } => {
                    let read_complex = how.is_some() && self.complex.contains(name);
                    if !self.declared.contains(name) && (read_complex || self.is_complex(value)) {
                        self.complex.insert(name.clone());
                    }
                }
                Statement::For { body, .. } => self.find_in(body),
                _ => {}
            }
        }
    }

    fn statements(mut self, statements: &[Statement]) -> Result<Vec<Statement>, CodeError> {
        self.find(statements);
        if self.complex.is_empty() && !statements.iter().any(|s| self.statement_holds(s)) {
            return Ok(statements.iter().map(Statement::copied).collect());
        }
        self.each(statements)
    }

    fn statement_holds(&self, statement: &Statement) -> bool {
        match statement {
            Statement::Assign { index, value, .. } => {
                self.holds_complex(value) || index.as_ref().is_some_and(|i| self.holds_complex(i))
            }
            Statement::For { body, .. } => body.iter().any(|s| self.statement_holds(s)),
            _ => false,
        }
    }

    fn each(&mut self, statements: &[Statement]) -> Result<Vec<Statement>, CodeError> {
        let mut out = Vec::new();
        for statement in statements {
            match statement {
                Statement::Assign { line, name, index, how, value } => {
                    let line = *line;
                    let err = |words: String| CodeError { line: Some(line), words };
                    if index.is_none() && self.complex.contains(name) {
                        let value = match how {
                            Some(sign) => {
                                Node::Joined(*sign, Box::new(Node::Named(name.clone(), None)), Box::new(value.clone()))
                            }
                            None => value.clone(),
                        };
                        let (re, im) = self.pair(&value, &mut out, line)?;
                        // Both parts worked out, to names of their own, before either is given,
                        // as each may read the other: z = complex(z.im, z.re).
                        let re = self.fresh(re, &mut out, line);
                        let im = self.fresh(im, &mut out, line);
                        out.push(Statement::Assign {
                            line,
                            name: format!("{name}.re"),
                            index: None,
                            how: None,
                            value: re,
                        });
                        out.push(Statement::Assign {
                            line,
                            name: format!("{name}.im"),
                            index: None,
                            how: None,
                            value: im,
                        });
                        continue;
                    }
                    if self.is_complex(value) {
                        return Err(err(format!(
                            "{name} is a real number, and {} is complex; give {name} its re, im, abs, or arg",
                            crate::units::said(value)
                        )));
                    }
                    let index = match index {
                        Some(index) => Some(self.real(index, &mut out, line)?),
                        None => None,
                    };
                    let value = self.real(value, &mut out, line)?;
                    out.push(Statement::Assign { line, name: name.clone(), index, how: *how, value });
                }
                Statement::For { line, name, from, to, body } => {
                    let body = self.each(body)?;
                    out.push(Statement::For {
                        line: *line,
                        name: name.clone(),
                        from: from.clone(),
                        to: to.clone(),
                        body,
                    });
                }
                Statement::Forget(names) => {
                    let mut all = names.clone();
                    for name in names.iter().filter(|n| self.complex.contains(*n)) {
                        all.push(format!("{name}.re"));
                        all.push(format!("{name}.im"));
                    }
                    out.push(Statement::Forget(all));
                }
                Statement::Call { .. } => unreachable!("calls are put in place first"),
            }
        }
        Ok(out)
    }

    /// A node given to a name of its own, but for a number.
    fn fresh(&mut self, node: Node, out: &mut Vec<Statement>, line: usize) -> Node {
        if matches!(node, Node::Number(_)) {
            return node;
        }
        self.steps += 1;
        let name = format!("complex step {}", self.steps);
        out.push(Statement::Assign { line, name: name.clone(), index: None, how: None, value: node });
        Node::Named(name, None)
    }

    /// A node as a name of its own, given its value before, where it is not simple already.
    fn step(&mut self, node: Node, out: &mut Vec<Statement>, line: usize) -> Node {
        if simple(&node) {
            return node;
        }
        self.steps += 1;
        let name = format!("complex step {}", self.steps);
        out.push(Statement::Assign { line, name: name.clone(), index: None, how: None, value: node });
        Node::Named(name, None)
    }

    /// A real node with every complex value in it made real by what is had of it.
    fn real(&mut self, node: &Node, out: &mut Vec<Statement>, line: usize) -> Result<Node, CodeError> {
        use crate::formula::Function;
        if !self.holds_complex(node) {
            return Ok(node.clone());
        }
        let err = |words: String| CodeError { line: Some(line), words };
        Ok(match node {
            Node::Named(name, back) if self.complex.contains(name) => {
                let _ = back;
                return Err(err(format!("{name} is complex: read {name}.re, {name}.im, abs({name}), or arg({name})")));
            }
            Node::Named(name, Some(back)) => Node::Named(name.clone(), Some(Box::new(self.real(back, out, line)?))),
            Node::Calls(name, values) if matches!(name.as_str(), "re" | "im" | "arg") => {
                if values.len() != 1 {
                    return Err(err(format!("{name} takes 1 value, and {} were given", values.len())));
                }
                let (re, im) = self.pair(&values[0], out, line)?;
                match name.as_str() {
                    "re" => re,
                    "im" => im,
                    _ => call(Function::Atan2, vec![im, re]),
                }
            }
            Node::Call(Function::Abs, values) if self.is_complex(&values[0]) => {
                let (re, im) = self.pair(&values[0], out, line)?;
                let squares =
                    joined(Sign::Add, joined(Sign::Multiply, re.clone(), re), joined(Sign::Multiply, im.clone(), im));
                call(Function::Sqrt, vec![squares])
            }
            node if self.is_complex(node) => {
                return Err(err(format!(
                    "{} is complex where a real number is wanted; take its re, im, abs, or arg",
                    crate::units::said(node)
                )));
            }
            Node::Negated(inner) => Node::Negated(Box::new(self.real(inner, out, line)?)),
            Node::Not(inner) => Node::Not(Box::new(self.real(inner, out, line)?)),
            Node::Joined(sign, left, right) => {
                let left = self.real(left, out, line)?;
                Node::Joined(*sign, Box::new(left), Box::new(self.real(right, out, line)?))
            }
            Node::Places(row, column) => {
                let row = self.real(row, out, line)?;
                Node::Places(Box::new(row), Box::new(self.real(column, out, line)?))
            }
            Node::Call(function, values) => {
                let mut given = Vec::with_capacity(values.len());
                for value in values {
                    given.push(self.real(value, out, line)?);
                }
                Node::Call(*function, given)
            }
            Node::Calls(name, _) => {
                return Err(err(format!("{name} gives a complex number, where a real one is wanted")));
            }
            other => other.clone(),
        })
    }

    /// A complex node's real and imaginary parts, each a name or a number.
    fn pair(&mut self, node: &Node, out: &mut Vec<Statement>, line: usize) -> Result<(Node, Node), CodeError> {
        use crate::formula::Function;
        let err = |words: String| CodeError { line: Some(line), words };
        if !self.is_complex(node) {
            let real = self.real(node, out, line)?;
            return Ok((self.step(real, out, line), Node::Number(0.0)));
        }
        let (re, im) = match node {
            Node::Named(name, back) => {
                let back = match back {
                    Some(back) => Some(Box::new(self.real(back, out, line)?)),
                    None => None,
                };
                (Node::Named(format!("{name}.re"), back.clone()), Node::Named(format!("{name}.im"), back))
            }
            Node::Negated(inner) => {
                let (re, im) = self.pair(inner, out, line)?;
                (Node::Negated(Box::new(re)), Node::Negated(Box::new(im)))
            }
            Node::Joined(sign @ (Sign::Add | Sign::Subtract), left, right) => {
                let (a, b) = self.pair(left, out, line)?;
                let (c, d) = self.pair(right, out, line)?;
                (joined(*sign, a, c), joined(*sign, b, d))
            }
            Node::Joined(Sign::Multiply, left, right) => {
                let (a, b) = self.pair(left, out, line)?;
                let (c, d) = self.pair(right, out, line)?;
                self.times((a, b), (c, d))
            }
            Node::Joined(Sign::Divide, left, right) => {
                // (a + bi) / (c + di) = ((ac + bd) + (bc - ad) i) / (c^2 + d^2)
                let (a, b) = self.pair(left, out, line)?;
                let (c, d) = self.pair(right, out, line)?;
                let size = joined(
                    Sign::Add,
                    joined(Sign::Multiply, c.clone(), c.clone()),
                    joined(Sign::Multiply, d.clone(), d.clone()),
                );
                let size = self.step(size, out, line);
                let re = joined(
                    Sign::Add,
                    joined(Sign::Multiply, a.clone(), c.clone()),
                    joined(Sign::Multiply, b.clone(), d.clone()),
                );
                let im = joined(Sign::Subtract, joined(Sign::Multiply, b, c), joined(Sign::Multiply, a, d));
                (joined(Sign::Divide, re, size.clone()), joined(Sign::Divide, im, size))
            }
            Node::Joined(Sign::Power, base, exponent) => {
                let times =
                    constant(exponent).filter(|e| e.fract() == 0.0 && (1.0..=16.0).contains(e)).ok_or_else(|| {
                        err("a complex number is raised only to a whole power from 1 to 16 written in the code".into())
                    })?;
                let base = self.pair(base, out, line)?;
                let mut power = base.clone();
                for _ in 1..times as usize {
                    let (re, im) = self.times(power, base.clone());
                    power = (self.step(re, out, line), self.step(im, out, line));
                }
                power
            }
            Node::Call(Function::Exp, values) => {
                // e^(a + bi) = e^a (cos b + i sin b)
                let (a, b) = self.pair(&values[0], out, line)?;
                let size = self.step(call(Function::Exp, vec![a]), out, line);
                (
                    joined(Sign::Multiply, size.clone(), call(Function::Cos, vec![b.clone()])),
                    joined(Sign::Multiply, size, call(Function::Sin, vec![b])),
                )
            }
            Node::Call(Function::If, values) => {
                let condition = self.real(&values[0], out, line)?;
                let condition = self.step(condition, out, line);
                let (a, b) = self.pair(&values[1], out, line)?;
                let (c, d) = self.pair(&values[2], out, line)?;
                (call(Function::If, vec![condition.clone(), a, c]), call(Function::If, vec![condition, b, d]))
            }
            Node::Calls(name, values) => {
                let wanted = match name.as_str() {
                    "cis" | "conj" => 1,
                    _ => 2,
                };
                if values.len() != wanted {
                    return Err(err(format!(
                        "{name} takes {wanted} value{}, and {} {} given",
                        if wanted == 1 { "" } else { "s" },
                        values.len(),
                        if values.len() == 1 { "was" } else { "were" }
                    )));
                }
                match name.as_str() {
                    "conj" => {
                        let (re, im) = self.pair(&values[0], out, line)?;
                        (re, Node::Negated(Box::new(im)))
                    }
                    "complex" => (self.real(&values[0], out, line)?, self.real(&values[1], out, line)?),
                    "cis" | "polar" => {
                        let angle = self.real(values.last().unwrap(), out, line)?;
                        let angle = self.step(angle, out, line);
                        let (cos, sin) = (call(Function::Cos, vec![angle.clone()]), call(Function::Sin, vec![angle]));
                        if name == "cis" {
                            (cos, sin)
                        } else {
                            let size = self.real(&values[0], out, line)?;
                            let size = self.step(size, out, line);
                            (joined(Sign::Multiply, size.clone(), cos), joined(Sign::Multiply, size, sin))
                        }
                    }
                    _ => unreachable!("a function of complex numbers that makes one"),
                }
            }
            other => {
                return Err(err(format!("{} cannot be worked out of complex numbers", crate::units::said(other))));
            }
        };
        Ok((self.step(re, out, line), self.step(im, out, line)))
    }

    /// (a + bi)(c + di) = (ac - bd) + (ad + bc) i, of parts that are names or numbers.
    fn times(&self, (a, b): (Node, Node), (c, d): (Node, Node)) -> (Node, Node) {
        let re = joined(
            Sign::Subtract,
            joined(Sign::Multiply, a.clone(), c.clone()),
            joined(Sign::Multiply, b.clone(), d.clone()),
        );
        let im = joined(Sign::Add, joined(Sign::Multiply, a, d), joined(Sign::Multiply, b, c));
        (re, im)
    }
}

impl Statement {
    /// The same statement, made anew.
    fn copied(&self) -> Self {
        match self {
            Self::Assign { line, name, index, how, value } => {
                Self::Assign { line: *line, name: name.clone(), index: index.clone(), how: *how, value: value.clone() }
            }
            Self::For { line, name, from, to, body } => Self::For {
                line: *line,
                name: name.clone(),
                from: from.clone(),
                to: to.clone(),
                body: body.iter().map(Self::copied).collect(),
            },
            Self::Call { line, name, values } => Self::Call { line: *line, name: name.clone(), values: values.clone() },
            Self::Forget(names) => Self::Forget(names.clone()),
        }
    }
}

/// A node with every loop's count put in as its number.
fn with_counts(node: &Node, counts: &[(String, f64)]) -> Node {
    let again = |node: &Node| Box::new(with_counts(node, counts));
    match node {
        Node::Named(name, None) => match counts.iter().rev().find(|(count, _)| count == name) {
            Some(&(_, value)) => Node::Number(value),
            None => node.clone(),
        },
        Node::Named(name, Some(back)) => Node::Named(name.clone(), Some(again(back))),
        Node::Number(_) | Node::Variable(_) => node.clone(),
        Node::Negated(inner) => Node::Negated(again(inner)),
        Node::Not(inner) => Node::Not(again(inner)),
        Node::Joined(sign, left, right) => Node::Joined(*sign, again(left), again(right)),
        Node::Call(function, values) => Node::Call(*function, values.iter().map(|v| with_counts(v, counts)).collect()),
        Node::Calls(function, values) => {
            Node::Calls(function.clone(), values.iter().map(|v| with_counts(v, counts)).collect())
        }
        Node::Places(row, column) => Node::Places(again(row), again(column)),
    }
}

/// A leaf's operation, by which it is made once only.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Leaf {
    Rate,
    Input(u16),
    InputPast(u16, u32),
    Past(u16, u32),
}

/// Whether `node` names `n` anywhere.
fn names_n(node: &Node) -> bool {
    match node {
        Node::Named(name, back) => name == "n" || back.as_deref().is_some_and(names_n),
        Node::Number(_) | Node::Variable(_) => false,
        Node::Negated(inner) | Node::Not(inner) => names_n(inner),
        Node::Joined(_, left, right) => names_n(left) || names_n(right),
        Node::Call(_, values) | Node::Calls(_, values) => values.iter().any(names_n),
        Node::Places(row, column) => names_n(row) || names_n(column),
    }
}

struct Lowering<'a> {
    ops: Vec<CodeOp>,
    declared: &'a [Declared],
    inputs: HashMap<String, u16>,
    states: HashMap<String, u16>,
    /// The register of each name's value now, where it has been assigned at this sample.
    now: HashMap<String, u16>,
    /// The loops' counts, innermost last.
    counts: Vec<(String, f64)>,
    /// Every name assigned anywhere in the code.
    assigned: HashSet<String>,
    /// The line being compiled, or 0 for none.
    line: usize,
    leaves: HashMap<Leaf, u16>,
    repeats: usize,
    /// Each smoothed input's state of what it has glided to.
    smoothed: HashMap<String, u16>,
    /// The states a value keeps besides itself, as a differentiated value keeps what it was
    /// last assigned and pink noise its filters'; and the registers they are written from at
    /// this sample, where they have been worked out.
    hidden: HashMap<String, Vec<u16>>,
    hidden_now: HashMap<String, Vec<u16>>,
    /// Each array, by its number.
    arrays: HashMap<String, u16>,
    /// Each measured value's window, by its number.
    windows: HashMap<String, u16>,
    /// Each name read as an input and given out, by the state it is given out from.
    through: HashMap<String, u16>,
    checks: Checks,
}

impl Lowering<'_> {
    fn err(&self, words: String) -> FormulaError {
        FormulaError(words)
    }

    fn at_line(&self, e: FormulaError) -> CodeError {
        CodeError { line: (self.line > 0).then_some(self.line), words: e.0 }
    }

    /// An input's value in the unit the code reads it in, from the one it comes in.
    fn from_given(&mut self, name: &str, register: u16) -> Result<u16, FormulaError> {
        match self.declared(name).converted() {
            None => Ok(register),
            Some(Conversion::Factor(factor)) => {
                let factor = self.put(Op::Number(factor))?;
                self.put(Op::Two(Two::Multiply, register, factor))
            }
            Some(Conversion::Octave(per)) => {
                let per = self.put(Op::Number(per))?;
                let octaves = self.put(Op::Two(Two::Divide, register, per))?;
                let two = self.put(Op::Number(2.0))?;
                self.put(Op::Two(Two::Power, two, octaves))
            }
        }
    }

    fn declared(&self, name: &str) -> &Declared {
        self.declared.iter().find(|d| d.name == name).expect("a declared name")
    }

    /// The register of what falls away 63 percent of the way in `seconds` keeps of itself each
    /// sample: exp(-1 / (seconds * sr)), or nothing where `seconds` is 0.
    fn kept(&mut self, seconds: f32) -> Result<u16, FormulaError> {
        if seconds <= 0.0 {
            return self.put(Op::Number(0.0));
        }
        let rate = self.leaf_op(Leaf::Rate)?;
        let over = self.put(Op::Number(-1.0 / seconds))?;
        let power = self.put(Op::Two(Two::Divide, over, rate))?;
        self.put(Op::One(One::Exp, power))
    }

    /// The register of `prev` glided towards `target` for a sample, over `seconds` rising and
    /// `release` falling.
    fn smooth(&mut self, prev: u16, target: u16, seconds: f32, release: f32) -> Result<u16, FormulaError> {
        if seconds <= 0.0 && release <= 0.0 {
            return Ok(target);
        }
        // prev + (1 - kept) * (target - prev), kept chosen by the way it goes.
        let kept = if seconds == release {
            self.kept(seconds)?
        } else {
            let rising = self.kept(seconds)?;
            let falling = self.kept(release)?;
            let up = self.put(Op::Two(Two::Greater, target, prev))?;
            self.put(Op::Choose(up, rising, falling))?
        };
        let one = self.put(Op::Number(1.0))?;
        let c = self.put(Op::Two(Two::Subtract, one, kept))?;
        let apart = self.put(Op::Two(Two::Subtract, target, prev))?;
        let moved = self.put(Op::Two(Two::Multiply, c, apart))?;
        self.put(Op::Two(Two::Add, prev, moved))
    }

    /// The register of `value` given a shape its type gives as it is assigned or comes in, or
    /// itself where its type gives none.
    fn shaped(&mut self, ty: Type, value: u16) -> Result<u16, FormulaError> {
        let number = |l: &mut Self, n: f32| l.put(Op::Number(n));
        Ok(match ty {
            Type::Phase => self.put(Op::One(One::Frac, value))?,
            Type::Clamped { low, high } => {
                let (low, high) = (number(self, low)?, number(self, high)?);
                let above = self.put(Op::Two(Two::Max, value, low))?;
                self.put(Op::Two(Two::Min, above, high))?
            }
            Type::Wrapped { low, high } => {
                // low + mod(value - low, high - low)
                let (from, span) = (number(self, low)?, number(self, high - low)?);
                let past = self.put(Op::Two(Two::Subtract, value, from))?;
                let within = self.put(Op::Two(Two::Modulo, past, span))?;
                self.put(Op::Two(Two::Add, from, within))?
            }
            Type::Folded { low, high } => {
                // low + span - |mod(value - low, 2 span) - span|
                let span = high - low;
                let from = number(self, low)?;
                let twice = number(self, 2.0 * span)?;
                let past = self.put(Op::Two(Two::Subtract, value, from))?;
                let within = self.put(Op::Two(Two::Modulo, past, twice))?;
                let span = number(self, span)?;
                let off = self.put(Op::Two(Two::Subtract, within, span))?;
                let off = self.put(Op::One(One::Abs, off))?;
                let top = number(self, high)?;
                self.put(Op::Two(Two::Subtract, top, off))?
            }
            Type::Saturated { curve, limit } => {
                let limit = number(self, limit)?;
                let x = self.put(Op::Two(Two::Divide, value, limit))?;
                let bent = match curve {
                    Curve::Tanh => self.put(Op::One(One::Tanh, x))?,
                    Curve::Hard | Curve::Cubic | Curve::Sine => {
                        let (lowest, highest) = (number(self, -1.0)?, number(self, 1.0)?);
                        let x = self.put(Op::Two(Two::Max, x, lowest))?;
                        let x = self.put(Op::Two(Two::Min, x, highest))?;
                        match curve {
                            Curve::Hard => x,
                            Curve::Cubic => {
                                // x * (1.5 - 0.5 x^2)
                                let square = self.put(Op::Two(Two::Multiply, x, x))?;
                                let half = number(self, -0.5)?;
                                let part = self.put(Op::Two(Two::Multiply, square, half))?;
                                let more = number(self, 1.5)?;
                                let part = self.put(Op::Two(Two::Add, part, more))?;
                                self.put(Op::Two(Two::Multiply, x, part))?
                            }
                            _ => {
                                let quarter = number(self, std::f32::consts::FRAC_PI_2)?;
                                let angle = self.put(Op::Two(Two::Multiply, x, quarter))?;
                                self.put(Op::One(One::Sin, angle))?
                            }
                        }
                    }
                };
                self.put(Op::Two(Two::Multiply, bent, limit))?
            }
            Type::Whole { rounding, modulo } => {
                let whole = match rounding {
                    Rounding::Nearest => self.put(Op::One(One::Round, value))?,
                    Rounding::Down => self.put(Op::One(One::Floor, value))?,
                    Rounding::Up => self.put(Op::One(One::Ceil, value))?,
                    Rounding::TowardsZero => {
                        // floor of its size, its sign given back
                        let size = self.put(Op::One(One::Abs, value))?;
                        let size = self.put(Op::One(One::Floor, size))?;
                        let sign = self.put(Op::One(One::Sign, value))?;
                        self.put(Op::Two(Two::Multiply, size, sign))?
                    }
                };
                if modulo > 0 {
                    let modulo = number(self, modulo as f32)?;
                    self.put(Op::Two(Two::Modulo, whole, modulo))?
                } else {
                    whole
                }
            }
            _ => value,
        })
    }

    fn statements(&mut self, statements: &[Statement]) -> Result<(), CodeError> {
        for statement in statements {
            match statement {
                Statement::Assign { line, name, index, how, value } => {
                    self.line = *line;
                    self.checks.line = *line;
                    match index {
                        Some(index) => self.assign_at(name, index, *how, value),
                        None => self.assign(name, *how, value),
                    }
                    .map_err(|e| self.at_line(e))?;
                }
                Statement::For { line, name, from, to, body } => {
                    self.line = *line;
                    let (from, to) = self.range(name, from, to).map_err(|e| self.at_line(e))?;
                    for count in from..to {
                        self.repeats += 1;
                        if self.repeats > MOST_REPEATS {
                            return Err(CodeError {
                                line: Some(*line),
                                words: format!("the loops repeat more than {MOST_REPEATS} times in all"),
                            });
                        }
                        self.counts.push((name.clone(), count as f64));
                        self.statements(body)?;
                        self.counts.pop();
                    }
                }
                Statement::Forget(names) => {
                    for name in names {
                        self.now.remove(name);
                        self.checks.names.remove(name);
                    }
                }
                Statement::Call { .. } => unreachable!("calls are put in place before the code is compiled"),
            }
        }
        Ok(())
    }

    fn range(&self, name: &str, from: &Node, to: &Node) -> Result<(i64, i64), FormulaError> {
        if self.inputs.contains_key(name) || self.states.contains_key(name) || self.assigned.contains(name) {
            return Err(self.err(format!("{name} is already a name in this code, and cannot also be a loop's count")));
        }
        if RESERVED.contains(&name) || self.counts.iter().any(|(count, _)| count == name) {
            return Err(self.err(format!("{name} cannot be a loop's count here")));
        }
        let whole = |node: &Node, which: &str| {
            constant(&with_counts(node, &self.counts))
                .filter(|v| v.fract() == 0.0 && v.abs() < 1e9)
                .map(|v| v as i64)
                .ok_or_else(|| self.err(format!("the loop's {which} is not a constant whole number")))
        };
        Ok((whole(from, "first number")?, whole(to, "last number")?))
    }

    /// An array's place given a value, `a[k] = v`, or `a[k] += v`.
    fn assign_at(&mut self, name: &str, index: &Node, how: Option<Sign>, value: &Node) -> Result<(), FormulaError> {
        let Some(&array) = self.arrays.get(name) else {
            return Err(self.err(format!(
                "{name} is not an array, and only an array's place is given a value in square brackets"
            )));
        };
        let index = with_counts(index, &self.counts);
        let value = with_counts(value, &self.counts);
        let read = Node::Named(name.into(), Some(Box::new(index.clone())));
        let value = match how {
            Some(sign) => Node::Joined(sign, Box::new(read.clone()), Box::new(value)),
            None => value,
        };
        // The place checked as a read of it is, and the value as a state of the array's unit.
        let (read, _) = self.checks.check(&read)?;
        let Node::Named(_, Some(index)) = read else { unreachable!("a place read") };
        let (value, measure) = self.checks.check(&value)?;
        let unit = self.declared(name).unit;
        let value = self.checks.assigned(name, Some(unit), value, measure)?;
        let place = self.array_place(name, &index)?;
        let mut value = emit(&value, self)?;
        let Type::Array { element, .. } = self.declared(name).ty else { unreachable!("an array") };
        match element {
            Element::Number => {}
            Element::Smoothed { seconds, release } => {
                let before = self.push(CodeOp::ArrayRead(array, place))?;
                value = self.smooth(before, value, seconds, release)?;
            }
            Element::Slewed { rise, fall } => {
                let before = self.push(CodeOp::ArrayRead(array, place))?;
                value = self.slew(before, value, rise, fall)?;
            }
            element => value = self.shaped(element.as_type(), value)?,
        }
        self.push(CodeOp::ArrayWrite(array, place, value))?;
        Ok(())
    }

    /// The register of `index`'s whole place in the array `name`: of one row, its place as it
    /// is, wrapped by the write; of rows and columns, its row's wrapped among the rows and its
    /// column's among the columns.
    fn array_place(&mut self, name: &str, index: &Node) -> Result<u16, FormulaError> {
        let Type::Array { length, columns, .. } = self.declared(name).ty else { unreachable!("an array") };
        match index {
            Node::Places(row, column) => {
                if columns <= 1 {
                    return Err(self.err(format!("{name} is an array of one row: its place is one number, {name}[k]")));
                }
                let row = emit(row, self)?;
                let column = emit(column, self)?;
                self.flat_place(row, column, length, columns, 0, 0)
            }
            index => emit(index, self),
        }
    }

    /// The register of row `row` + `down` and column `column` + `along` as one place, each
    /// whole and wrapped within its own: row * columns + column.
    fn flat_place(
        &mut self,
        row: u16,
        column: u16,
        rows: u32,
        columns: u32,
        down: u32,
        along: u32,
    ) -> Result<u16, FormulaError> {
        let whole = |l: &mut Self, at: u16, by: u32, count: u32| -> Result<u16, FormulaError> {
            let at = l.put(Op::One(One::Floor, at))?;
            let at = if by > 0 {
                let by = l.put(Op::Number(by as f32))?;
                l.put(Op::Two(Two::Add, at, by))?
            } else {
                at
            };
            let count = l.put(Op::Number(count as f32))?;
            l.put(Op::Two(Two::Modulo, at, count))
        };
        let row = whole(self, row, down, rows)?;
        let column = whole(self, column, along, columns)?;
        let width = self.put(Op::Number(columns as f32))?;
        let start = self.put(Op::Two(Two::Multiply, row, width))?;
        self.put(Op::Two(Two::Add, start, column))
    }

    /// The register of the array `name` read at `index`, between its places by its
    /// interpolation: along its one row, or, of rows and columns, along both, a line each way.
    fn array_read(&mut self, name: &str, index: &Node) -> Result<u16, FormulaError> {
        let array = self.arrays[name];
        let Type::Array { length, columns, interpolation, .. } = self.declared(name).ty else {
            unreachable!("an array")
        };
        match index {
            Node::Places(row, column) => {
                if columns <= 1 {
                    return Err(self.err(format!("{name} is an array of one row: its place is one number, {name}[k]")));
                }
                let whole = |node: &Node| constant(node).is_some_and(|v| v.fract() == 0.0);
                let (row_node, column_node) = (row.as_ref(), column.as_ref());
                let row = emit(row_node, self)?;
                let column = emit(column_node, self)?;
                if interpolation == Interpolation::None || (whole(row_node) && whole(column_node)) {
                    let place = self.flat_place(row, column, length, columns, 0, 0)?;
                    return self.push(CodeOp::ArrayRead(array, place));
                }
                // Bilinear: the four places about it, weighed by how far it is between them.
                let row_t = self.put(Op::One(One::Frac, row))?;
                let column_t = self.put(Op::One(One::Frac, column))?;
                let mut lines = Vec::with_capacity(2);
                for down in 0..2 {
                    let mut ends = Vec::with_capacity(2);
                    for along in 0..2 {
                        let place = self.flat_place(row, column, length, columns, down, along)?;
                        ends.push(self.push(CodeOp::ArrayRead(array, place))?);
                    }
                    let apart = self.put(Op::Two(Two::Subtract, ends[1], ends[0]))?;
                    let moved = self.put(Op::Two(Two::Multiply, apart, column_t))?;
                    lines.push(self.put(Op::Two(Two::Add, ends[0], moved))?);
                }
                let apart = self.put(Op::Two(Two::Subtract, lines[1], lines[0]))?;
                let moved = self.put(Op::Two(Two::Multiply, apart, row_t))?;
                self.put(Op::Two(Two::Add, lines[0], moved))
            }
            index => {
                let whole = constant(index).is_some_and(|v| v.fract() == 0.0);
                let place = emit(index, self)?;
                if interpolation == Interpolation::None || whole {
                    self.push(CodeOp::ArrayRead(array, place))
                } else {
                    self.push(CodeOp::ArrayReadAt(array, place, interpolation))
                }
            }
        }
    }

    /// The register of `prev` moved towards `target` at most `rise` up and `fall` down a
    /// second.
    fn slew(&mut self, prev: u16, target: u16, rise: f32, fall: f32) -> Result<u16, FormulaError> {
        // prev + clamp(target - prev, -fall / sr, rise / sr)
        let rate = self.leaf_op(Leaf::Rate)?;
        let apart = self.put(Op::Two(Two::Subtract, target, prev))?;
        let rise = self.put(Op::Number(rise))?;
        let up = self.put(Op::Two(Two::Divide, rise, rate))?;
        let fall = self.put(Op::Number(-fall))?;
        let down = self.put(Op::Two(Two::Divide, fall, rate))?;
        let step = self.put(Op::Two(Two::Min, apart, up))?;
        let step = self.put(Op::Two(Two::Max, step, down))?;
        self.put(Op::Two(Two::Add, prev, step))
    }

    fn assign(&mut self, name: &str, how: Option<Sign>, value: &Node) -> Result<(), FormulaError> {
        if self.states.contains_key(&format!("{name}.left")) {
            return Err(
                self.err(format!("{name} has two channels, played together: give {name}.left and {name}.right"))
            );
        }
        if self.arrays.contains_key(name) {
            return Err(self.err(format!("{name} is an array: give one of its places a value, {name}[k] = ...")));
        }
        if self.inputs.contains_key(name) && !self.through.contains_key(name) {
            return Err(self.err(format!("{name} is an input, and is read only")));
        }
        if self.counts.iter().any(|(count, _)| count == name) {
            return Err(self.err(format!("{name} is a loop's count, and cannot be assigned")));
        }
        if RESERVED.contains(&name) || crate::formula::is_code_function(name) {
            return Err(self.err(format!("{name} is the language's own, and cannot be assigned")));
        }
        let value = with_counts(value, &self.counts);
        // y += v is y + v, checked and worked out as one.
        let value = match how {
            Some(sign) => Node::Joined(sign, Box::new(Node::Named(name.into(), None)), Box::new(value)),
            None => value,
        };
        let ty = self.declared.iter().find(|d| d.name == name).map(|d| d.ty);
        if matches!(ty, Some(Type::Measured { .. })) && self.now.contains_key(name) {
            return Err(self.err(format!("{name} is measured, and is given one value a sample")));
        }
        if matches!(ty, Some(Type::Noise { .. })) {
            return Err(self.err(format!("{name} is noise, drawn afresh each sample, and is read only")));
        }
        if how.is_some() && matches!(ty, Some(Type::Integrated { .. } | Type::Differentiated)) {
            return Err(self.err(format!(
                "{name} is {}: it is given a value with = alone, as {}",
                if ty == Some(Type::Differentiated) { "differentiated" } else { "integrated" },
                if ty == Some(Type::Differentiated) {
                    "what it is read as the rate of"
                } else {
                    "the rate it is read as the sum of"
                }
            )));
        }
        let (value, measure) = self.checks.check(&value)?;
        let unit = self.declared.iter().find(|d| d.name == name).map(|d| d.unit);
        // An integrated value is assigned its unit a second; a differentiated one its unit
        // times seconds.
        let per_second = match ty {
            Some(Type::Integrated { .. }) => -1,
            Some(Type::Differentiated) => 1,
            _ => 0,
        };
        let value = self.checks.assigned_per(name, unit, value, measure, per_second)?;
        let mut register = emit(&value, self)?;
        if let Some(&state) = self.states.get(name) {
            let ty = self.declared(name).ty;
            match ty {
                Type::Smoothed { seconds, release } => {
                    let prev = self.leaf_op(Leaf::Past(state, 1))?;
                    register = self.smooth(prev, register, seconds, release)?;
                }
                Type::Slewed { rise, fall } => {
                    let prev = self.leaf_op(Leaf::Past(state, 1))?;
                    register = self.slew(prev, register, rise, fall)?;
                }
                Type::Integrated { leak } => {
                    // prev kept as it leaks, and the rate's share of a sample added
                    let prev = self.leaked(name, state, leak)?;
                    let rate = self.leaf_op(Leaf::Rate)?;
                    let share = self.put(Op::Two(Two::Divide, register, rate))?;
                    register = self.put(Op::Two(Two::Add, prev, share))?;
                }
                Type::Differentiated => {
                    // (value - what it was last assigned) * sr
                    let before = match self.hidden_now.get(name) {
                        Some(now) => now[0],
                        None => self.leaf_op(Leaf::Past(self.hidden[name][0], 1))?,
                    };
                    self.hidden_now.insert(name.into(), vec![register]);
                    let rate = self.leaf_op(Leaf::Rate)?;
                    let apart = self.put(Op::Two(Two::Subtract, register, before))?;
                    register = self.put(Op::Two(Two::Multiply, apart, rate))?;
                }
                Type::Measured { measuring: Measuring::Peak, seconds, .. } => {
                    // max(|value|, what it was, falling away)
                    let prev = self.leaf_op(Leaf::Past(state, 1))?;
                    let kept = self.kept(seconds)?;
                    let held = self.put(Op::Two(Two::Multiply, prev, kept))?;
                    let size = self.put(Op::One(One::Abs, register))?;
                    register = self.put(Op::Two(Two::Max, size, held))?;
                }
                Type::Measured { .. } => {
                    register = self.push(CodeOp::Window(self.windows[name], register))?;
                }
                ty => register = self.shaped(ty, register)?,
            }
        }
        self.now.insert(name.into(), register);
        Ok(())
    }

    /// The register of noise drawn for this sample, its filters' states worked out beside it.
    fn noise(
        &mut self,
        name: &str,
        state: u16,
        distribution: Distribution,
        low: f32,
        high: f32,
        speed: f32,
    ) -> Result<u16, FormulaError> {
        let number = |l: &mut Self, n: f32| l.put(Op::Number(n));
        let white = self.push(CodeOp::Rand)?;
        Ok(match distribution {
            Distribution::Uniform => white,
            Distribution::Gaussian => {
                // sqrt(-2 ln u) cos(tau v), u from 0 up to 1 and never 0, scaled to rand's RMS.
                let other = self.push(CodeOp::Rand)?;
                let half = number(self, 0.5)?;
                let u = self.put(Op::Two(Two::Multiply, white, half))?;
                let u = self.put(Op::Two(Two::Subtract, half, u))?;
                let ln = self.put(Op::One(One::Ln, u))?;
                let minus_two = number(self, -2.0)?;
                let size = self.put(Op::Two(Two::Multiply, ln, minus_two))?;
                let size = self.put(Op::One(One::Sqrt, size))?;
                let pi = number(self, std::f32::consts::PI)?;
                let angle = self.put(Op::Two(Two::Multiply, other, pi))?;
                let turn = self.put(Op::One(One::Cos, angle))?;
                let normal = self.put(Op::Two(Two::Multiply, size, turn))?;
                let scale = number(self, 1.0 / 3f32.sqrt())?;
                self.put(Op::Two(Two::Multiply, normal, scale))?
            }
            Distribution::Pink => {
                // Paul Kellet's: six poles and the white sample before, each b = a b + c white.
                const POLES: [(f32, f32); 6] = [
                    (0.99886, 0.0555179),
                    (0.99332, 0.0750759),
                    (0.96900, 0.1538520),
                    (0.86650, 0.3104856),
                    (0.55000, 0.5329522),
                    (-0.7616, -0.0168980),
                ];
                let kept = self.hidden[name].clone();
                let mut now = Vec::with_capacity(7);
                let mut sum = {
                    let c = number(self, 0.5362)?;
                    self.put(Op::Two(Two::Multiply, white, c))?
                };
                for (k, &(a, c)) in POLES.iter().enumerate() {
                    let before = self.leaf_op(Leaf::Past(kept[k], 1))?;
                    let a = number(self, a)?;
                    let c = number(self, c)?;
                    let held = self.put(Op::Two(Two::Multiply, before, a))?;
                    let added = self.put(Op::Two(Two::Multiply, white, c))?;
                    let b = self.put(Op::Two(Two::Add, held, added))?;
                    sum = self.put(Op::Two(Two::Add, sum, b))?;
                    now.push(b);
                }
                // The seventh: the white sample before, times 0.115926.
                let before = self.leaf_op(Leaf::Past(kept[6], 1))?;
                let c = number(self, 0.115926)?;
                let last = self.put(Op::Two(Two::Multiply, before, c))?;
                sum = self.put(Op::Two(Two::Add, sum, last))?;
                now.push(white);
                self.hidden_now.insert(name.into(), now);
                let scale = number(self, PINK_SCALE)?;
                self.put(Op::Two(Two::Multiply, sum, scale))?
            }
            Distribution::Brown => {
                // b = (b + 0.02 white) / 1.02
                let kept = self.hidden[name][0];
                let before = self.leaf_op(Leaf::Past(kept, 1))?;
                let c = number(self, 0.02)?;
                let step = self.put(Op::Two(Two::Multiply, white, c))?;
                let sum = self.put(Op::Two(Two::Add, before, step))?;
                let over = number(self, 1.02)?;
                let b = self.put(Op::Two(Two::Divide, sum, over))?;
                self.hidden_now.insert(name.into(), vec![b]);
                let scale = number(self, BROWN_SCALE)?;
                self.put(Op::Two(Two::Multiply, b, scale))?
            }
            Distribution::Walk => {
                // a step of at most speed / sr from where it was, folded back within its ends
                let before = self.leaf_op(Leaf::Past(state, 1))?;
                let rate = self.leaf_op(Leaf::Rate)?;
                let speed = number(self, speed)?;
                let most = self.put(Op::Two(Two::Divide, speed, rate))?;
                let step = self.put(Op::Two(Two::Multiply, white, most))?;
                let walked = self.put(Op::Two(Two::Add, before, step))?;
                self.shaped(Type::Folded { low, high }, walked)?
            }
        })
    }

    /// The register of an integrated value as it was, leaked for a sample.
    fn leaked(&mut self, _name: &str, state: u16, leak: f32) -> Result<u16, FormulaError> {
        let prev = self.leaf_op(Leaf::Past(state, 1))?;
        if leak <= 0.0 {
            return Ok(prev);
        }
        let kept = self.kept(leak)?;
        self.put(Op::Two(Two::Multiply, prev, kept))
    }

    /// The register of a name's value now.
    fn read_now(&mut self, name: &str) -> Result<u16, FormulaError> {
        if let Some(&register) = self.now.get(name) {
            return Ok(register);
        }
        if self.arrays.contains_key(name) {
            return Err(self.err(format!("{name} is an array: read one of its places, {name}[k]")));
        }
        if let Some(&input) = self.inputs.get(name) {
            let raw = self.leaf_op(Leaf::Input(input))?;
            let raw = self.from_given(name, raw)?;
            let ty = self.declared(name).ty;
            if let (Some(&state), Type::Smoothed { seconds, release }) = (self.smoothed.get(name), ty) {
                let prev = self.leaf_op(Leaf::Past(state, 1))?;
                let glided = self.smooth(prev, raw, seconds, release)?;
                self.now.insert(name.into(), glided);
                return Ok(glided);
            }
            if ty.shapes() {
                let shaped = self.shaped(ty, raw)?;
                self.now.insert(name.into(), shaped);
                return Ok(shaped);
            }
            if let Type::Trigger { edge, threshold } = ty {
                let before = self.leaf_op(Leaf::InputPast(input, 1))?;
                let before = self.from_given(name, before)?;
                let threshold = self.put(Op::Number(threshold))?;
                let over = self.put(Op::Two(Two::Greater, raw, threshold))?;
                let was_over = self.put(Op::Two(Two::Greater, before, threshold))?;
                let fired = match edge {
                    Edge::Rising => self.put(Op::Two(Two::Greater, over, was_over))?,
                    Edge::Falling => self.put(Op::Two(Two::Less, over, was_over))?,
                    Edge::Either => self.put(Op::Two(Two::NotEqual, over, was_over))?,
                };
                self.now.insert(name.into(), fired);
                return Ok(fired);
            }
            return Ok(raw);
        }
        if let Some(&state) = self.states.get(name) {
            // What a state is now, before anything assigns it at this sample: what it was, but
            // for a type that moves by itself.
            let now = match self.declared(name).ty {
                Type::Decaying { seconds } => {
                    let prev = self.leaf_op(Leaf::Past(state, 1))?;
                    let kept = self.kept(seconds)?;
                    self.put(Op::Two(Two::Multiply, prev, kept))?
                }
                Type::Timer => {
                    let prev = self.leaf_op(Leaf::Past(state, 1))?;
                    let step = if self.declared(name).unit == Unit::Samples {
                        self.put(Op::Number(1.0))?
                    } else {
                        let one = self.put(Op::Number(1.0))?;
                        let rate = self.leaf_op(Leaf::Rate)?;
                        self.put(Op::Two(Two::Divide, one, rate))?
                    };
                    self.put(Op::Two(Two::Add, prev, step))?
                }
                Type::Integrated { leak } => self.leaked(name, state, leak)?,
                Type::Differentiated => self.put(Op::Number(0.0))?,
                Type::Noise { distribution, low, high, speed } => {
                    self.noise(name, state, distribution, low, high, speed)?
                }
                _ => return self.leaf_op(Leaf::Past(state, 1)),
            };
            self.now.insert(name.into(), now);
            return Ok(now);
        }
        if name == "sr" {
            return self.leaf_op(Leaf::Rate);
        }
        if name == "n" {
            return Err(self.err("n is the sample now, and is only written in square brackets, as in x[n-1]".into()));
        }
        if self.assigned.contains(name) {
            return Err(self.err(format!("{name} is read before anything assigns it")));
        }
        if self.inputs.contains_key(&format!("{name}.left")) {
            return Err(self.err(format!("{name} has two channels, played together: read {name}.left or {name}.right")));
        }
        Err(self.err(format!("there is no {name}: nothing is declared or assigned by that name")))
    }

    fn leaf_op(&mut self, leaf: Leaf) -> Result<u16, FormulaError> {
        if let Some(&register) = self.leaves.get(&leaf) {
            return Ok(register);
        }
        let op = match leaf {
            Leaf::Rate => CodeOp::Rate,
            Leaf::Input(input) => CodeOp::Input(input),
            Leaf::InputPast(input, back) => CodeOp::InputPast(input, back),
            Leaf::Past(state, back) => CodeOp::Past(state, back),
        };
        let register = self.push(op)?;
        self.leaves.insert(leaf, register);
        Ok(register)
    }

    fn push(&mut self, op: CodeOp) -> Result<u16, FormulaError> {
        if self.ops.len() >= usize::from(u16::MAX) {
            return Err(self.err("the code is too long to play once its loops are unrolled".into()));
        }
        self.ops.push(op);
        Ok((self.ops.len() - 1) as u16)
    }
}

impl Emitter for Lowering<'_> {
    fn put(&mut self, op: Op) -> Result<u16, FormulaError> {
        let op = match op {
            Op::Number(number) => CodeOp::Number(number),
            Op::One(kind, a) => CodeOp::One(kind, a),
            Op::Two(kind, a, b) => CodeOp::Two(kind, a, b),
            Op::Choose(a, b, c) => CodeOp::Choose(a, b, c),
            Op::X | Op::M => unreachable!("code has names of its own, not x and m"),
        };
        self.push(op)
    }

    fn leaf(&mut self, node: &Node) -> Result<u16, FormulaError> {
        let Node::Named(name, back) = node else {
            unreachable!("code has names of its own, not a formula's variables");
        };
        // An array read at a place: never kept, as a write may come between.
        if let (true, Some(index)) = (self.arrays.contains_key(name), back) {
            return self.array_read(name, index);
        }
        if let Some(Node::Places(..)) = back.as_deref() {
            return Err(
                self.err(format!("{name} is not an array of rows and columns, and is read in brackets of one number"))
            );
        }
        let delay = self.declared.iter().find(|d| &d.name == name).and_then(|d| match d.ty {
            Type::Delay { interpolation, .. } => Some(interpolation),
            _ => None,
        });
        let back = match back {
            None => 0,
            Some(index) => {
                // The index at n = 0 and n = 1: n less a constant whole number, or not.
                let at = |n: f64| constant(&with_counts(index, &[("n".into(), n)]));
                let how = || {
                    self.err(format!(
                        "the sample {name} is read at is n less a constant whole number, as in {name}[n-1]{}",
                        if delay.is_some() {
                            format!(", or n less a place that moves, {name}[n - t]")
                        } else {
                            String::new()
                        }
                    ))
                };
                match (at(0.0), at(1.0)) {
                    (Some(at0), Some(at1)) if at1 - at0 == 1.0 && at0.fract() == 0.0 => {
                        if at0 > 0.0 {
                            return Err(self.err(format!("{name}[n+{at0}] is in the future, which cannot be read")));
                        }
                        if -at0 > f64::from(MOST_HISTORY) {
                            return Err(self.err(format!("{name}[n{at0}] reaches further back than anything keeps")));
                        }
                        (-at0) as u32
                    }
                    _ => {
                        // A place that moves, or between samples, n - t: a delay line's alone.
                        let Node::Joined(Sign::Subtract, now, place) = index.as_ref() else {
                            return Err(how());
                        };
                        if !matches!(now.as_ref(), Node::Named(n, None) if n == "n") || names_n(place) {
                            return Err(how());
                        }
                        let Some(interpolation) = delay else {
                            if self.inputs.contains_key(name) || self.states.contains_key(name) {
                                return Err(self.err(format!(
                                    "{name} is read only a whole number of samples back, as in {name}[n-1]; a delay line can be read at a place that moves"
                                )));
                            }
                            return Err(how());
                        };
                        let place = emit(place, self)?;
                        return match (self.inputs.get(name), self.states.get(name)) {
                            (Some(&input), _) => {
                                let read = self.push(CodeOp::InputPastAt(input, place, interpolation))?;
                                self.from_given(name, read)
                            }
                            (_, Some(&state)) => self.push(CodeOp::PastAt(state, place, interpolation)),
                            _ => unreachable!("a delay line is declared"),
                        };
                    }
                }
            }
        };
        if back == 0 {
            return self.read_now(name);
        }
        let reach = |history: u32| {
            if back > history {
                Err(self.err(format!(
                    "{name} keeps {history} sample{} of history, and {name}[n-{back}] reaches further back",
                    if history == 1 { "" } else { "s" }
                )))
            } else {
                Ok(())
            }
        };
        if let Some(&input) = self.inputs.get(name) {
            reach(self.declared(name).history())?;
            if let Some(&state) = self.smoothed.get(name) {
                return self.leaf_op(Leaf::Past(state, back));
            }
            let read = self.leaf_op(Leaf::InputPast(input, back))?;
            return self.from_given(name, read);
        }
        if let Some(&state) = self.states.get(name) {
            reach(self.declared(name).history())?;
            return self.leaf_op(Leaf::Past(state, back));
        }
        if name == "sr" {
            return Err(self.err("sr is the sample rate, and has no history".into()));
        }
        if self.assigned.contains(name) {
            return Err(self.err(format!(
                "{name} is not declared, so it keeps no history; declare it as a state to read {name}[n-{back}]"
            )));
        }
        Err(self.err(format!("there is no {name}: nothing is declared or assigned by that name")))
    }

    fn no_rand(&self) -> FormulaError {
        self.err("rand cannot be here".into())
    }

    fn rand(&mut self) -> Result<u16, FormulaError> {
        self.push(CodeOp::Rand)
    }

    fn no_table(&self) -> FormulaError {
        self.err("code reads no table yet".into())
    }
}

/// The operations with those that hear no state first, each kind in the order made, and where
/// each register went.
fn in_order(ops: Vec<CodeOp>) -> (Vec<CodeOp>, Vec<u16>) {
    let mut hears = vec![false; ops.len()];
    for at in 0..ops.len() {
        hears[at] = match ops[at] {
            CodeOp::Past(..)
            | CodeOp::PastAt(..)
            | CodeOp::ArrayRead(..)
            | CodeOp::ArrayReadAt(..)
            | CodeOp::ArrayWrite(..)
            | CodeOp::Rand
            | CodeOp::Window(..) => true,
            CodeOp::Number(_) | CodeOp::Rate | CodeOp::Input(_) | CodeOp::InputPast(..) => false,
            CodeOp::InputPastAt(_, a, _) => hears[usize::from(a)],
            CodeOp::One(_, a) => hears[usize::from(a)],
            CodeOp::Two(_, a, b) => hears[usize::from(a)] || hears[usize::from(b)],
            CodeOp::Choose(a, b, c) => hears[usize::from(a)] || hears[usize::from(b)] || hears[usize::from(c)],
        };
    }
    let order: Vec<usize> =
        (0..ops.len()).filter(|&at| !hears[at]).chain((0..ops.len()).filter(|&at| hears[at])).collect();
    let mut moved = vec![0u16; ops.len()];
    for (now, &was) in order.iter().enumerate() {
        moved[was] = now as u16;
    }
    let m = |register: u16| moved[usize::from(register)];
    let ops = order
        .iter()
        .map(|&was| match ops[was] {
            CodeOp::One(kind, a) => CodeOp::One(kind, m(a)),
            CodeOp::Two(kind, a, b) => CodeOp::Two(kind, m(a), m(b)),
            CodeOp::Choose(a, b, c) => CodeOp::Choose(m(a), m(b), m(c)),
            CodeOp::InputPastAt(input, a, how) => CodeOp::InputPastAt(input, m(a), how),
            CodeOp::PastAt(state, a, how) => CodeOp::PastAt(state, m(a), how),
            CodeOp::ArrayRead(array, a) => CodeOp::ArrayRead(array, m(a)),
            CodeOp::ArrayReadAt(array, a, how) => CodeOp::ArrayReadAt(array, m(a), how),
            CodeOp::ArrayWrite(array, a, b) => CodeOp::ArrayWrite(array, m(a), m(b)),
            CodeOp::Window(window, a) => CodeOp::Window(window, m(a)),
            plain => plain,
        })
        .collect();
    (ops, moved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use calmsynth_dsp::code::Memory;
    use calmsynth_dsp::program::SPAN;

    const RATE: f32 = 48_000.0;

    /// Runs code of one input and one output over `x` in pieces of `cut`.
    fn run(code: &Code, x: &[f32], cut: usize) -> Vec<f32> {
        let mut memory = Memory::new(code);
        let mut registers = vec![0.0; code.registers() * SPAN];
        let mut out = vec![0.0; x.len()];
        for (x, out) in x.chunks(cut).zip(out.chunks_mut(cut)) {
            if code.inputs() == 1 {
                code.run(&[x], &mut [out], x.len(), RATE, &mut memory, &mut registers);
            } else {
                code.run(&[], &mut [out], x.len(), RATE, &mut memory, &mut registers);
            }
        }
        out
    }

    fn signal() -> Vec<f32> {
        (0..100).map(|k| libm::sinf(k as f32 * 0.37) + if k % 23 < 4 { 0.5 } else { 0.0 }).collect()
    }

    fn refused(text: &str, declared: &[Declared]) -> String {
        compile(text, declared).unwrap_err().to_string()
    }

    fn x_and_y(x_history: u32, y_history: u32) -> Vec<Declared> {
        vec![Declared::new("x", Kind::Input, x_history), Declared::new("y", Kind::Output, y_history)]
    }

    #[test]
    fn a_one_pole_is_its_difference_equation_in_any_spans() {
        let code = compile("y = y + 0.5 * (x - y)", &x_and_y(0, 1)).unwrap();
        let x = signal();
        let mut y = 0.0f32;
        let expected: Vec<f32> = x
            .iter()
            .map(|&x| {
                y = y + 0.5 * (x - y);
                y
            })
            .collect();
        for cut in [1, 5, 32] {
            assert_eq!(run(&code, &x, cut), expected, "in pieces of {cut}");
        }
    }

    #[test]
    fn a_biquad_is_written_as_a_textbook_writes_it() {
        let text = "# a low pass, its coefficients worked out beforehand\n\
                    y = 0.2*x + 0.4*x[n-1] + 0.2*x[n-2] - -0.3*y[n-1] - 0.1*y[n-2]";
        let code = compile(text, &x_and_y(2, 2)).unwrap();
        let x = signal();
        let (mut x1, mut x2, mut y1, mut y2) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let expected: Vec<f32> = x
            .iter()
            .map(|&x0| {
                let y0 = 0.2 * x0 + 0.4 * x1 + 0.2 * x2 - -0.3 * y1 - 0.1 * y2;
                (x2, x1, y2, y1) = (x1, x0, y1, y0);
                y0
            })
            .collect();
        for cut in [1, 5, 32] {
            assert_eq!(run(&code, &x, cut), expected, "in pieces of {cut}");
        }
    }

    #[test]
    fn a_state_turns_by_the_sample_rate_and_the_code_names_its_own() {
        let text = "phase = frac(phase + 440 / sr)\nhalf = sin(tau * phase) * 0.5; out = half + half";
        let declared = [Declared::new("phase", Kind::State, 0), Declared::new("out", Kind::Output, 0)];
        let code = compile(text, &declared).unwrap();
        let mut phase = 0.0f32;
        let expected: Vec<f32> = (0..100)
            .map(|_| {
                let turned = phase + 440.0 / RATE;
                phase = turned - libm::floorf(turned);
                let half = libm::sinf(std::f32::consts::TAU * phase) * 0.5;
                half + half
            })
            .collect();
        assert_eq!(run(&code, &[0.0; 100], 32), expected);
    }

    #[test]
    fn a_loop_is_unrolled_with_its_count_as_a_number() {
        let text = "y = 0\nfor k in 0..4\n  y += x[n-k] / 4\nend";
        let code = compile(text, &x_and_y(3, 1)).unwrap();
        // Nothing here hears a state: it is all run a span at a time.
        assert_eq!(code.hears_state_from(), code.registers());
        let x = signal();
        let at = |k: usize, back: usize| if k >= back { x[k - back] } else { 0.0 };
        let expected: Vec<f32> =
            (0..x.len()).map(|k| 0.0 + at(k, 0) / 4.0 + at(k, 1) / 4.0 + at(k, 2) / 4.0 + at(k, 3) / 4.0).collect();
        for cut in [1, 5, 32] {
            assert_eq!(run(&code, &x, cut), expected, "in pieces of {cut}");
        }
        // Loops within loops, a count reaching back.
        let text = "y = 0\nfor a in 0..2\nfor b in 0..2\ny += x[n-a-b]\nend\nend";
        let code = compile(text, &x_and_y(2, 1)).unwrap();
        let expected: Vec<f32> = (0..x.len()).map(|k| 0.0 + at(k, 0) + at(k, 1) + at(k, 1) + at(k, 2)).collect();
        assert_eq!(run(&code, &x, 32), expected);
    }

    #[test]
    fn a_delay_line_is_read_at_a_place_that_moves() {
        // A comb filter: y = x + 0.5 * y[n - 3.5], its place worked out.
        let declared = [
            Declared::new("x", Kind::Input, 0),
            Declared::typed("y", Kind::Output, Type::Delay { length: 8, interpolation: Interpolation::Linear }),
        ];
        let code = compile("t = 3 + 0.5\ny = x + 0.5 * y[n - t]", &declared).unwrap();
        let x = signal();
        let mut kept = vec![0.0f32; 8];
        let expected: Vec<f32> = x
            .iter()
            .map(|&x| {
                // 3.5 back: halfway from 4 back to 3 back.
                let (a, b) = (kept[kept.len() - 4], kept[kept.len() - 3]);
                let y = x + 0.5 * (a + (b - a) * 0.5);
                kept.push(y);
                y
            })
            .collect();
        for cut in [1, 5, 32] {
            assert_eq!(run(&code, &x, cut), expected, "in pieces of {cut}");
        }
        // An input's delay line, read at a constant place between samples.
        let declared = [
            Declared::typed("x", Kind::Input, Type::Delay { length: 4, interpolation: Interpolation::Linear }),
            Declared::new("y", Kind::Output, 0),
        ];
        let code = compile("y = x[n-1.5]", &declared).unwrap();
        let ramp: Vec<f32> = (0..20).map(|k| k as f32).collect();
        assert_eq!(&run(&code, &ramp, 32)[4..], &(4..20).map(|k| k as f32 - 1.5).collect::<Vec<_>>()[..]);
    }

    #[test]
    fn an_array_is_a_table_of_places_written_and_read_as_the_code_goes() {
        // A FIR filter of four taps, its coefficients the array's values, and a delay of its own
        // in a second array, written round and round.
        let d = [
            Declared::new("x", Kind::Input, 0),
            Declared::typed("h", Kind::State, Type::array(4)).beginning(vec![0.5, 0.25, 0.125, 0.125]),
            Declared::typed("line", Kind::State, Type::array(4)),
            Declared::new("at", Kind::State, 0),
            Declared::new("y", Kind::Output, 0),
        ];
        let text = "at = at + 1\nline[at] = x\ny = 0\nfor k in 0..4\n  y += h[k] * line[at - k]\nend";
        let code = compile(text, &d).unwrap();
        let x = signal();
        let at = |k: usize, back: usize| if k >= back { x[k - back] } else { 0.0 };
        let expected: Vec<f32> = (0..x.len())
            .map(|k| 0.0 + 0.5 * at(k, 0) + 0.25 * at(k, 1) + 0.125 * at(k, 2) + 0.125 * at(k, 3))
            .collect();
        for cut in [1, 5, 32] {
            assert_eq!(run(&code, &x, cut), expected, "in pieces of {cut}");
        }
        let refused = |text: &str| compile(text, &d).map(drop).unwrap_err().to_string();
        assert_eq!(refused("h = 1"), "line 1: h is an array: give one of its places a value, h[k] = ...");
        assert_eq!(refused("y = h"), "line 1: h is an array: read one of its places, h[k]");
        assert_eq!(
            refused("y[0] = 1"),
            "line 1: y is not an array, and only an array's place is given a value in square brackets"
        );
        let timed = [Declared::new("t", Kind::Input, 0).in_unit(Unit::Seconds), d[1].clone(), d[4].clone()];
        assert_eq!(
            compile("y = h[t]", &timed).map(drop).unwrap_err().to_string(),
            "line 1: a place in h is counted in places, a plain number, and t is in seconds"
        );
        assert_eq!(
            compile("y = 1", &[Declared::typed("a", Kind::Output, Type::array(2))]).unwrap_err().to_string(),
            "a is an array, which only a state can be"
        );
    }

    #[test]
    fn an_array_is_read_between_its_places_and_by_rows_and_columns() {
        let ramp =
            Type::Array { length: 4, columns: 1, interpolation: Interpolation::Linear, element: Element::Number };
        let d = [
            Declared::new("x", Kind::Input, 0),
            Declared::typed("a", Kind::State, ramp).beginning(vec![0.0, 1.0, 4.0, 9.0]),
            Declared::new("y", Kind::Output, 0),
        ];
        // Between its places by a line, wrapping round from the last to the first.
        let got = run(&compile("y = a[x]", &d).unwrap(), &[1.5, 3.5, -0.25, 2.0], 32);
        close(&got, &[2.5, 4.5, 2.25, 4.0]);
        // Of rows and columns: 2 rows of 3, each index wrapping within its own.
        let grid =
            Type::Array { length: 2, columns: 3, interpolation: Interpolation::Linear, element: Element::Number };
        let d = [
            Declared::new("x", Kind::Input, 0),
            Declared::typed("m", Kind::State, grid).beginning(vec![1.0, 2.0, 3.0, 10.0, 20.0, 30.0]),
            Declared::new("y", Kind::Output, 0),
        ];
        close(&run(&compile("y = m[1, 2] + m[2, 4]", &d).unwrap(), &[0.0], 32), &[30.0 + 2.0]);
        // Bilinear: half way down and a quarter along from the first; the last column wraps
        // to the first along its own row.
        close(&run(&compile("y = m[0.5, 0.25]", &d).unwrap(), &[0.0], 32), &[0.5 * 1.25 + 0.5 * 12.5]);
        close(&run(&compile("y = m[0, 2.5]", &d).unwrap(), &[0.0], 32), &[2.0]);
        // Written at a row and a column; the flat place reads the same.
        let got = run(&compile("m[1, x] = 7\ny = m[4] + m[1, 1]", &d).unwrap(), &[1.0], 32);
        assert_eq!(got, [14.0]);
        assert_eq!(
            refused("y = x[1, 2]", &d),
            "line 1: x is not an array of rows and columns, and is read in brackets of one number"
        );
        let d1 = [Declared::typed("a", Kind::State, Type::array(4)), Declared::new("y", Kind::Output, 0)];
        assert_eq!(refused("y = a[1, 2]", &d1), "line 1: a is an array of one row: its place is one number, a[k]");
    }

    #[test]
    fn an_arrays_places_act_as_their_element_as_they_are_given_values() {
        let of = |element: Element| {
            let d = [
                Declared::new("x", Kind::Input, 0),
                Declared::typed(
                    "a",
                    Kind::State,
                    Type::Array { length: 2, columns: 1, interpolation: Interpolation::None, element },
                ),
                Declared::new("y", Kind::Output, 0),
            ];
            run(&compile("a[1] = x\ny = a[1]", &d).unwrap(), &[1.25, 1.25, -2.0], 32)
        };
        close(&of(Element::Phase), &[0.25, 0.25, 0.0]);
        close(&of(Element::Clamped { low: -1.0, high: 1.0 }), &[1.0, 1.0, -1.0]);
        close(&of(Element::Whole { rounding: Rounding::Down, modulo: 0 }), &[1.0, 1.0, -2.0]);
        close(&of(Element::Slewed { rise: 48000.0, fall: 48000.0 }), &[1.0, 1.25, 0.25]);
        let c = 1.0 - (-1.0f32).exp();
        close(
            &of(Element::Smoothed { seconds: 1.0 / RATE, release: 1.0 / RATE }),
            &[1.25 * c, 1.25 * c + (1.25 - 1.25 * c) * c, {
                let b = 1.25 * c + (1.25 - 1.25 * c) * c;
                b + (-2.0 - b) * c
            }],
        );
    }

    #[test]
    fn a_complex_resonator_turns_as_its_equation_does() {
        // z = z * r e^(i w) + x: a resonator of one pole, its real part given out.
        let d = [
            Declared::new("x", Kind::Input, 0),
            Declared::typed("z", Kind::State, Type::Complex),
            Declared::new("y", Kind::Output, 0),
        ];
        let code = compile("z = z * polar(0.99, 0.3) + x\ny = z.re", &d).unwrap();
        let x = signal();
        let (mut re, mut im) = (0.0f32, 0.0f32);
        let (c, s) = (0.99 * 0.3f32.cos(), 0.99 * 0.3f32.sin());
        let expected: Vec<f32> = x
            .iter()
            .map(|&x| {
                (re, im) = (re * c - im * s + x, re * s + im * c);
                re
            })
            .collect();
        for cut in [1, 7, 32] {
            close(&run(&code, &x, cut), &expected);
        }
        // The same written by cis and exp, and its history read as z[n-1].
        let by_exp = compile("w = exp(complex(0, 0.3)) * 0.99\nz = z[n-1] * w + x\ny = z.re", &d).unwrap();
        close(&run(&by_exp, &x, 32), &expected);
    }

    #[test]
    fn complex_numbers_divide_conjugate_and_give_their_size_and_angle() {
        let d = [
            Declared::new("x", Kind::Input, 0),
            Declared::typed("z", Kind::State, Type::Complex),
            Declared::new("a", Kind::State, 0),
            Declared::new("b", Kind::State, 0),
            Declared::new("c", Kind::State, 0),
            Declared::new("y", Kind::Output, 0),
        ];
        let text = "p = complex(3, 4)\nq = complex(1, -2)\n\
                    a = abs(p)\nb = arg(conj(q))\nc = re(p / q) + im(p / q) * 10\n\
                    z = complex(z.im, z.re + 1)\ny = re(p ^ 2)";
        let code = compile(text, &d).unwrap();
        let mut memory = Memory::new(&code);
        let mut registers = vec![0.0; code.registers() * SPAN];
        let mut out = [0.0f32; 2];
        code.run(&[&[0.0, 0.0]], &mut [&mut out], 2, RATE, &mut memory, &mut registers);
        // |3 + 4i| = 5; arg(1 + 2i); (3 + 4i) / (1 - 2i) = -1 + 2i; (3 + 4i)^2 = -7 + 24i.
        let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-5, "{a} for {b}");
        near(memory.state(2), 5.0);
        near(memory.state(3), 2f32.atan2(1.0));
        near(memory.state(4), -1.0 + 20.0);
        assert_eq!(out, [-7.0, -7.0]);
        // Its parts swapped, each read as it was: (0, 1), then (1, 1).
        assert_eq!((memory.state(0), memory.state(1)), (1.0, 1.0));
    }

    #[test]
    fn what_is_wrong_with_complex_numbers_is_said() {
        let d = [
            Declared::new("x", Kind::Input, 0),
            Declared::typed("z", Kind::State, Type::Complex),
            Declared::new("y", Kind::Output, 0),
        ];
        assert_eq!(
            refused("y = z", &d),
            "line 1: y is a real number, and z is complex; give y its re, im, abs, or arg"
        );
        assert_eq!(refused("y = sin(z) + 1", &d), "line 1: z is complex: read z.re, z.im, abs(z), or arg(z)");
        assert_eq!(
            refused("y = sin(z * 2) + 1", &d),
            "line 1: z * 2 is complex where a real number is wanted; take its re, im, abs, or arg"
        );
        assert_eq!(
            refused("z = z ^ 0.5", &d),
            "line 1: a complex number is raised only to a whole power from 1 to 16 written in the code"
        );
        assert_eq!(refused("z = cis(1, 2)", &d), "line 1: cis takes 1 value, and 2 were given");
        assert_eq!(
            refused("fn cis(a)\n return a\nend", &d),
            "line 1: cis cannot be a function's name: it is the language's own"
        );
        // A function may make and take complex numbers.
        assert!(
            compile("fn turn(v, w)\n return v * cis(w)\nend\nz = turn(z, 0.1) + x\ny = abs(turn(z, 1))", &d).is_ok()
        );
        assert_eq!(
            refused("y = 1", &[Declared::typed("z", Kind::Output, Type::Complex)]),
            "z is complex, which only a state can be; give its parts to outputs, as y = z.re"
        );
    }

    #[test]
    fn channels_together_are_read_and_given_by_their_names() {
        let d = [
            Declared::new("x.left", Kind::Input, 0),
            Declared::new("x.right", Kind::Input, 0),
            Declared::new("y.left", Kind::Output, 0),
            Declared::new("y.right", Kind::Output, 0),
        ];
        // Each side crossed over: the left given the right.
        let code = compile("y.left = x.right\ny.right = x.left", &d).unwrap();
        let mut memory = Memory::new(&code);
        let mut registers = vec![0.0; code.registers() * SPAN];
        let (mut left, mut right) = ([0.0f32; 2], [0.0f32; 2]);
        code.run(&[&[1.0, 2.0], &[3.0, 4.0]], &mut [&mut left, &mut right], 2, RATE, &mut memory, &mut registers);
        assert_eq!((left, right), ([3.0, 4.0], [1.0, 2.0]));
        let refused = |text: &str| compile(text, &d).map(drop).unwrap_err().to_string();
        assert_eq!(refused("y.left = x"), "line 1: x has two channels, played together: read x.left or x.right");
        assert_eq!(refused("y = 1"), "line 1: y has two channels, played together: give y.left and y.right");
    }

    #[test]
    fn a_name_through_is_read_as_it_comes_until_it_is_given_a_value() {
        let d = [Declared::new("mag", Kind::Through, 1), Declared::new("phase", Kind::Through, 0)];
        // mag halved, as the bin before it was; phase left as it came.
        let code = compile("mag = mag[n-1] * 0.5", &d).unwrap();
        assert_eq!(code.outputs(), 2);
        let mut memory = Memory::new(&code);
        let mut registers = vec![0.0; code.registers() * SPAN];
        let (mut mag, mut phase) = ([0.0f32; 3], [0.0f32; 3]);
        code.run(
            &[&[2.0, 4.0, 6.0], &[0.1, 0.2, 0.3]],
            &mut [&mut mag, &mut phase],
            3,
            RATE,
            &mut memory,
            &mut registers,
        );
        assert_eq!((mag, phase), ([0.0, 1.0, 2.0], [0.1, 0.2, 0.3]));
    }

    #[test]
    fn rand_draws_afresh_each_time_from_a_seed_and_again_when_forgotten() {
        let d = [Declared::new("y", Kind::Output, 0), Declared::new("z", Kind::State, 0)];
        // Two draws a sample, each its own.
        let code = compile("y = rand\nz = rand", &d).unwrap();
        let draw = |seed: u64| {
            let mut memory = Memory::new(&code).seeded(seed);
            let mut registers = vec![0.0; code.registers() * SPAN];
            let mut out = [0.0f32; 64];
            code.run(&[], &mut [&mut out[..32]], 32, RATE, &mut memory, &mut registers);
            let z = memory.state(1);
            code.run(&[], &mut [&mut out[32..]], 32, RATE, &mut memory, &mut registers);
            memory.forget(&code);
            let mut again = [0.0f32; 32];
            code.run(&[], &mut [&mut again], 32, RATE, &mut memory, &mut registers);
            (out, z, again)
        };
        let (out, z, again) = draw(7);
        assert!(out.iter().all(|v| (-1.0..1.0).contains(v)));
        assert!(out.windows(2).all(|w| w[0] != w[1]));
        assert_ne!(z, out[31]);
        // Forgotten, it begins again; the same seed, the same draws; another, others.
        assert_eq!(again, out[..32]);
        assert_eq!(draw(7).0, out);
        assert_ne!(draw(8).0, out);
        let mean = out.iter().sum::<f32>() / 64.0;
        assert!(mean.abs() < 0.3, "{mean}");
    }

    #[test]
    fn a_watched_value_is_read_as_the_code_has_it_not_a_number_and_all() {
        let d = [
            Declared::new("x", Kind::Input, 0).in_unit(Unit::Seconds).given(Unit::Milliseconds).watched(),
            Declared::new("y", Kind::Output, 0).in_unit(Unit::Seconds).watched(),
        ];
        let code = compile("y = x * 2", &d).unwrap();
        assert_eq!(code.watches(), 2);
        let mut memory = Memory::new(&code);
        let mut registers = vec![0.0; code.registers() * SPAN];
        let mut out = [0.0f32; 3];
        code.run(&[&[500.0, f32::NAN, 250.0]], &mut [&mut out], 3, RATE, &mut memory, &mut registers);
        // The input as the code reads it, in seconds; the output before what is not a number is 0.
        assert_eq!(code.watched(&registers, 0, 3)[0], 0.5);
        assert_eq!(code.watched(&registers, 1, 3)[0], 1.0);
        assert!(code.watched(&registers, 1, 3)[1].is_nan());
        assert_eq!(out, [1.0, 0.0, 0.5]);
    }

    #[test]
    fn a_phase_wraps_and_a_smoothed_value_glides() {
        let declared = [
            Declared::new("x", Kind::Input, 0),
            Declared::typed("p", Kind::State, Type::Phase),
            Declared::typed("s", Kind::Output, Type::Smoothed { seconds: 0.001, release: 0.001 }),
        ];
        let code = compile("p = p + 0.3\ns = p", &declared).unwrap();
        let c = 1.0 - libm::expf(-1.0 / 0.001 / RATE);
        let (mut p, mut s) = (0.0f32, 0.0f32);
        let expected: Vec<f32> = (0..50)
            .map(|_| {
                let turned = p + 0.3;
                p = turned - libm::floorf(turned);
                s = s + c * (p - s);
                s
            })
            .collect();
        assert_eq!(run(&code, &[0.0; 50], 32), expected);
        // A smoothed input glides to what comes in.
        let declared = [
            Declared::typed("x", Kind::Input, Type::Smoothed { seconds: 0.001, release: 0.001 }),
            Declared::new("y", Kind::Output, 0),
        ];
        let code = compile("y = x", &declared).unwrap();
        let mut s = 0.0f32;
        let expected: Vec<f32> = (0..50)
            .map(|_| {
                s = s + c * (1.0 - s);
                s
            })
            .collect();
        assert_eq!(run(&code, &[1.0; 50], 7), expected);
    }

    /// Runs code of no inputs and one output for `n` samples, at the test's rate.
    fn played(text: &str, declared: &[Declared], n: usize) -> Vec<f32> {
        let code = compile(text, declared).unwrap();
        run(&code, &vec![0.0; n], 32)
    }

    fn close(got: &[f32], expected: &[f32]) {
        assert_eq!(got.len(), expected.len());
        for (k, (g, e)) in got.iter().zip(expected).enumerate() {
            assert!((g - e).abs() < 1e-4 * e.abs().max(1.0), "sample {k}: {g} for {e}");
        }
    }

    #[test]
    fn a_value_kept_within_its_ends_is_clamped_wrapped_or_folded() {
        let ramp = |ty: Type| {
            let d = [Declared::new("x", Kind::Input, 0), Declared::typed("y", Kind::Output, ty)];
            let code = compile("y = x", &d).unwrap();
            run(&code, &[-1.5, -0.5, 0.25, 1.0, 1.75, 2.5, 3.25], 32)
        };
        close(&ramp(Type::Clamped { low: -1.0, high: 1.0 }), &[-1.0, -0.5, 0.25, 1.0, 1.0, 1.0, 1.0]);
        close(&ramp(Type::Wrapped { low: -1.0, high: 1.0 }), &[0.5, -0.5, 0.25, -1.0, -0.25, 0.5, -0.75]);
        close(&ramp(Type::Folded { low: -1.0, high: 1.0 }), &[-0.5, -0.5, 0.25, 1.0, 0.25, -0.5, -0.75]);
        close(&ramp(Type::Whole { rounding: Rounding::Nearest, modulo: 0 }), &[-2.0, -1.0, 0.0, 1.0, 2.0, 3.0, 3.0]);
        close(&ramp(Type::Whole { rounding: Rounding::TowardsZero, modulo: 3 }), &[2.0, 0.0, 0.0, 1.0, 1.0, 2.0, 0.0]);
        close(&ramp(Type::Saturated { curve: Curve::Hard, limit: 0.5 }), &[-0.5, -0.5, 0.25, 0.5, 0.5, 0.5, 0.5]);
        let cubic = ramp(Type::Saturated { curve: Curve::Cubic, limit: 1.0 });
        close(&cubic, &[-1.0, -0.6875, 0.3671875, 1.0, 1.0, 1.0, 1.0]);
        let tanh = ramp(Type::Saturated { curve: Curve::Tanh, limit: 2.0 });
        assert!((tanh[2] - 2.0 * (0.125f32).tanh()).abs() < 1e-6);
        // An input is given its shape as it comes in.
        let d = [
            Declared::typed("x", Kind::Input, Type::Clamped { low: 0.0, high: 0.5 }),
            Declared::new("y", Kind::Output, 0),
        ];
        assert_eq!(run(&compile("y = x * 2", &d).unwrap(), &[0.75, -1.0], 32), [1.0, 0.0]);
    }

    #[test]
    fn a_value_slews_glides_decays_counts_adds_up_and_is_differentiated() {
        let one = |ty: Type, text: &str, n: usize| played(text, &[Declared::typed("y", Kind::Output, ty)], n);
        // A slew of 4800 a second rises 0.1 a sample at 48 kHz, and falls 0.05 at 2400.
        let up = one(Type::Slewed { rise: 4800.0, fall: 2400.0 }, "y = 1", 12);
        close(&up[..3], &[0.1, 0.2, 0.3]);
        assert_eq!(up[11], 1.0);
        let d = [
            Declared::new("x", Kind::Input, 0),
            Declared::typed("y", Kind::Output, Type::Slewed { rise: 4800.0, fall: 2400.0 }),
        ];
        close(&run(&compile("y = x", &d).unwrap(), &[1.0, 1.0, -1.0, -1.0], 32), &[0.1, 0.2, 0.15, 0.1]);
        // Smoothed rising over one time and falling over another.
        let d = [
            Declared::new("x", Kind::Input, 0),
            Declared::typed("y", Kind::Output, Type::Smoothed { seconds: 1.0 / RATE, release: 2.0 / RATE }),
        ];
        let (rise, fall) = (1.0 - (-1.0f32).exp(), 1.0 - (-0.5f32).exp());
        let got = run(&compile("y = x", &d).unwrap(), &[1.0, 0.0], 32);
        close(&got, &[rise, rise - fall * rise]);
        // Decaying from 1, 63 percent of the way to 0 in a hundred samples.
        let decay = played(
            "y = max(y, if(t == 0, 1, 0)); t = 1",
            &[
                Declared::typed("y", Kind::Output, Type::Decaying { seconds: 100.0 / RATE }),
                Declared::new("t", Kind::State, 1),
            ],
            101,
        );
        assert!((decay[100] - (-1.0f32).exp()).abs() < 1e-4, "{}", decay[100]);
        // A timer in seconds and one in samples, begun again by assigning it 0.
        let timer = one(Type::Timer, "y = y", 3);
        close(&timer, &[1.0 / RATE, 2.0 / RATE, 3.0 / RATE]);
        let samples = played(
            "y = if(y >= 3, 0, y)",
            &[Declared::typed("y", Kind::Output, Type::Timer).in_unit(Unit::Samples)],
            7,
        );
        assert_eq!(samples, [1.0, 2.0, 0.0, 1.0, 2.0, 0.0, 1.0]);
        // Integrated: a rate of 48000 a second adds 1 a sample; leaking, it settles.
        close(&one(Type::Integrated { leak: 0.0 }, "y = 48000", 3), &[1.0, 2.0, 3.0]);
        let leaky = one(Type::Integrated { leak: 10.0 / RATE }, "y = 48000", 2000);
        let settled = 1.0 / (1.0 - (-0.1f32).exp());
        assert!((leaky[1999] - settled).abs() < 1e-2, "{} for {settled}", leaky[1999]);
        // Differentiated: a ramp of 1 a sample changes 48000 a second.
        let d = [Declared::new("x", Kind::Input, 0), Declared::typed("y", Kind::Output, Type::Differentiated)];
        close(&run(&compile("y = x", &d).unwrap(), &[1.0, 2.0, 3.0, 3.0], 32), &[48000.0, 48000.0, 48000.0, 0.0]);
    }

    #[test]
    fn a_trigger_fires_at_the_sample_its_input_crosses() {
        let fired = |edge: Edge| {
            let d = [
                Declared::typed("g", Kind::Input, Type::Trigger { edge, threshold: 0.5 }),
                Declared::new("y", Kind::Output, 0),
            ];
            run(&compile("y = g", &d).unwrap(), &[0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.2], 32)
        };
        assert_eq!(fired(Edge::Rising), [0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
        assert_eq!(fired(Edge::Falling), [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
        assert_eq!(fired(Edge::Either), [0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 1.0]);
        // A count of the rising edges, kept in a state.
        let d = [
            Declared::typed("g", Kind::Input, Type::Trigger { edge: Edge::Rising, threshold: 0.5 }),
            Declared::new("y", Kind::Output, 1),
        ];
        let counted = run(&compile("y += g", &d).unwrap(), &[0.0, 1.0, 1.0, 0.0, 1.0, 0.0, 1.0], 3);
        assert_eq!(counted, [0.0, 1.0, 1.0, 1.0, 2.0, 2.0, 3.0]);
        assert_eq!(
            refused(
                "y = 1",
                &[Declared::typed("t", Kind::State, Type::Trigger { edge: Edge::Rising, threshold: 0.5 })]
            ),
            "t is a trigger, which only an input can be"
        );
    }

    #[test]
    fn noise_is_as_loud_as_rand_and_pink_and_brown_are_duller() {
        let noise = |distribution: Distribution| {
            let d =
                [Declared::typed("y", Kind::Output, Type::Noise { distribution, low: -0.5, high: 0.5, speed: 4800.0 })];
            played("z = 0", &d, 200_000)
        };
        let rms = |v: &[f32]| (v.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / v.len() as f64).sqrt();
        // How much it moves from sample to sample, for its size: white sqrt(2), the duller less.
        let rough = |v: &[f32]| rms(&v.windows(2).map(|w| w[1] - w[0]).collect::<Vec<f32>>()) / rms(v);
        let (white, gauss, pink, brown) = (
            noise(Distribution::Uniform),
            noise(Distribution::Gaussian),
            noise(Distribution::Pink),
            noise(Distribution::Brown),
        );
        for (name, v) in [("white", &white), ("gaussian", &gauss), ("pink", &pink), ("brown", &brown)] {
            assert!((rms(v) - 0.57735).abs() < 0.03, "{name}: RMS {}", rms(v));
        }
        assert!((rough(&white) - 2f64.sqrt()).abs() < 0.02, "{}", rough(&white));
        assert!((rough(&gauss) - 2f64.sqrt()).abs() < 0.02, "{}", rough(&gauss));
        assert!(rough(&pink) < 1.0 && rough(&brown) < rough(&pink) / 3.0, "{} {}", rough(&pink), rough(&brown));
        // A Gaussian is beyond 1 now and then, about 8 percent of the time at this size.
        let beyond = gauss.iter().filter(|v| v.abs() > 1.0).count() as f64 / gauss.len() as f64;
        assert!((beyond - 0.083).abs() < 0.01, "{beyond}");
        // A walk keeps within its ends, stepping at most 0.1 a sample.
        let walk = noise(Distribution::Walk);
        assert!(walk.iter().all(|v| (-0.5..=0.5).contains(v)));
        assert!(walk.windows(2).all(|w| (w[1] - w[0]).abs() <= 0.1 + 1e-6));
        assert_eq!(
            refused(
                "y = 1",
                &[Declared::typed(
                    "y",
                    Kind::Output,
                    Type::Noise { distribution: Distribution::Pink, low: 0.0, high: 1.0, speed: 1.0 }
                )]
            ),
            "line 1: y is noise, drawn afresh each sample, and is read only"
        );
    }

    #[test]
    fn a_measured_value_is_what_it_measures_of_its_last_samples() {
        let measured = |measuring: Measuring, length: u32, x: &[f32]| {
            let d = [
                Declared::new("x", Kind::Input, 0),
                Declared::typed("y", Kind::Output, Type::Measured { measuring, length, seconds: 2.0 / RATE }),
            ];
            run(&compile("y = x", &d).unwrap(), x, 32)
        };
        let x = [1.0, -3.0, 2.0, 0.0, 5.0, -1.0];
        close(&measured(Measuring::Mean, 2, &x), &[1.0, -1.0, -0.5, 1.0, 2.5, 2.0]);
        close(&measured(Measuring::Minimum, 3, &x), &[1.0, -3.0, -3.0, -3.0, 0.0, -1.0]);
        close(&measured(Measuring::Maximum, 3, &x), &[1.0, 1.0, 2.0, 2.0, 5.0, 5.0]);
        close(&measured(Measuring::Rms, 1, &x), &[1.0, 3.0, 2.0, 0.0, 5.0, 1.0]);
        // A peak held, falling away 63 percent in two samples.
        let fall = (-0.5f32).exp();
        close(&measured(Measuring::Peak, 1, &[1.0, 0.0, 0.0]), &[1.0, fall, fall * fall]);
        let d = [
            Declared::new("x", Kind::Input, 0),
            Declared::typed("y", Kind::Output, Type::Measured { measuring: Measuring::Mean, length: 4, seconds: 0.0 }),
        ];
        assert_eq!(refused("y = x\ny = x", &d), "line 2: y is measured, and is given one value a sample");
    }

    #[test]
    fn integrated_and_differentiated_values_are_of_their_units_a_second() {
        let d = [
            Declared::new("f", Kind::Input, 0).in_unit(Unit::Hz),
            Declared::new("t", Kind::Input, 0).in_unit(Unit::Seconds),
            Declared::new("x", Kind::Input, 0),
            Declared::typed("turns", Kind::State, Type::Integrated { leak: 0.0 }).in_unit(Unit::Cycles),
            Declared::typed("rate", Kind::State, Type::Differentiated).in_unit(Unit::Hz),
            Declared::typed("plain", Kind::State, Type::Integrated { leak: 0.0 }),
            Declared::new("y", Kind::Output, 0),
        ];
        let compiles = |text: &str| compile(text, &d).map(drop).map_err(|e| e.to_string());
        // A frequency added up is the cycles turned; a time's rate of change is a plain number.
        assert_eq!(compiles("turns = f; y = sin(tau * turns)"), Ok(()));
        assert_eq!(compiles("rate = x; plain = x; y = rate / sr + plain"), Ok(()));
        assert_eq!(
            compiles("turns = t"),
            Err("line 1: turns is integrated in cycles, so it is given a value in hz, and t is in seconds".into())
        );
        assert_eq!(
            compiles("turns += f"),
            Err("line 1: turns is integrated: it is given a value with = alone, as the rate it is read as the sum of"
                .into())
        );
        assert_eq!(
            refused("y = 1", &[Declared::typed("x", Kind::Input, Type::Timer)]),
            "x is an input, and only a state or an output can be a timer"
        );
        assert_eq!(
            refused("y = 1", &[Declared::typed("w", Kind::State, Type::Wrapped { low: 1.0, high: 1.0 })]),
            "w is kept from 1 to 1, and its low is to be under its high"
        );
        assert_eq!(
            refused("y = 1", &[Declared::typed("w", Kind::State, Type::Timer).in_unit(Unit::Hz)]),
            "w is a timer, which counts seconds or samples, and cannot be in hz"
        );
    }

    #[test]
    fn units_are_checked_as_physics_has_them() {
        let d = [
            Declared::new("f", Kind::Input, 0).in_unit(Unit::Hz),
            Declared::new("t", Kind::Input, 0).in_unit(Unit::Seconds),
            Declared::new("level", Kind::Input, 0).in_unit(Unit::Db),
            Declared::new("d", Kind::Input, 0).in_unit(Unit::None),
            Declared::typed("line", Kind::State, Type::Delay { length: 100, interpolation: Interpolation::Linear }),
            Declared::new("y", Kind::Output, 0),
        ];
        let compiles = |text: &str| compile(text, &d).map(drop).map_err(|e| e.to_string());
        // Hz times seconds is cycles; a frequency over the sample rate the cycles in a sample.
        assert_eq!(compiles("y = sin(tau * f * t)"), Ok(()));
        assert_eq!(compiles("y = y + f / sr"), Ok(()));
        assert_eq!(compiles("y = y + 440 / sr"), Ok(()));
        assert_eq!(compiles("c = exp(-1 / (t * sr)); y = c"), Ok(()));
        // A square root halves a power of time.
        assert_eq!(compiles("y = sqrt(f ^ 2) / f"), Ok(()));
        assert_eq!(
            compiles("y = f + t"),
            Err("line 1: t, in seconds, cannot be added to f, in hz; hz times seconds is cycles, the turns in that time".into())
        );
        assert_eq!(
            compiles("y = y + f"),
            Err("line 1: f, in hz, cannot be added to y, a plain number; a frequency over sr is cycles, the turns in a sample".into())
        );
        assert_eq!(
            compiles("y = sin(tau * f)"),
            Err("line 1: sin takes a plain number, and tau * f is in radians per second; tau * f * t, or tau * f / sr a sample, is an angle".into())
        );
        assert_eq!(
            compiles("y = level * level"),
            Err("line 1: level and level, in db and db, cannot be multiplied or divided: levels in db are added to make one louder, and intervals in semitones to make one wider".into())
        );
        assert_eq!(
            compiles("line = d; y = line[n - t]"),
            Err("line 1: the place line is read at is counted in samples, and t is in seconds; multiply it by sr"
                .into())
        );
        assert_eq!(compiles("line = d; y = line[n - t * sr]"), Ok(()));
        assert_eq!(compiles("a = f\na = t"), Err("line 2: a was given hz before, and t is in seconds".into()));
        assert_eq!(compiles("y = f ^ 2 / f / f"), Ok(()));
        assert_eq!(
            compiles("y = f ^ 0.5"),
            Err("line 1: f is in hz, which has a unit only to a whole power written in the code".into())
        );
        assert_eq!(compiles("y = level"), Err("line 1: y is a plain number, and level is in db".into()));
    }

    #[test]
    fn cycles_and_radians_meet_only_by_tau_and_lengths_over_speeds_are_times() {
        let d = [
            Declared::new("f", Kind::Input, 0).in_unit(Unit::Hz),
            Declared::new("t", Kind::Input, 0).in_unit(Unit::Seconds),
            Declared::new("turns", Kind::Input, 0).in_unit(Unit::Cycles),
            Declared::new("angle", Kind::Input, 0).in_unit(Unit::Radians),
            Declared::new("length", Kind::Input, 0).in_unit(Unit::Metres),
            Declared::new("speed", Kind::Input, 0).in_unit(Unit::MetresPerSecond),
            Declared::typed("ph", Kind::State, Type::Phase),
            Declared::typed("line", Kind::State, Type::Delay { length: 100, interpolation: Interpolation::Linear }),
            Declared::new("y", Kind::Output, 0),
        ];
        let compiles = |text: &str| compile(text, &d).map(drop).map_err(|e| e.to_string());
        // A phase turns in cycles, a share of pi turns them to radians, whichever way it is written.
        assert_eq!(compiles("ph = ph + f / sr; y = sin(tau * ph)"), Ok(()));
        assert_eq!(compiles("y = sin(ph * 2 * pi) + cos(pi * 2 * ph) + sin(tau * f * t) + sin((tau * f) * t)"), Ok(()));
        assert_eq!(compiles("y = sin(angle) + sin(turns * tau) + sin(0.3)"), Ok(()));
        assert_eq!(
            compiles("y = sin(ph)"),
            Err("line 1: sin takes an angle in radians, and ph is in cycles; tau * (ph) is in radians".into())
        );
        assert_eq!(
            compiles("y = cos(f * t)"),
            Err("line 1: cos takes an angle in radians, and f * t is in cycles; tau * (f * t) is in radians".into())
        );
        assert_eq!(
            compiles("y = turns + angle"),
            Err("line 1: angle, in radians, cannot be added to turns, in cycles; tau times cycles is radians, and radians over tau are cycles".into())
        );
        assert_eq!(compiles("y = turns + angle / tau + atan2(1, 2) / tau"), Ok(()));
        // An angle is a plain number to everything but sin, cos, and tan, and a plain number joins it.
        assert_eq!(compiles("c = exp(-tau * f / sr); y = c + turns + 1 + t * sr"), Ok(()));
        // A length over a speed is a time.
        assert_eq!(compiles("line = 0; y = line[n - length / speed * sr]"), Ok(()));
        // A number written takes no unit of its own, so a speed is declared, or the length is.
        assert_eq!(
            compiles("y = length / 343 * sr"),
            Err("line 1: y is a plain number, and length / 343 * sr is in metres per second".into())
        );
        assert_eq!(
            compiles("y = length + t"),
            Err("line 1: t, in seconds, cannot be added to length, in metres; a length over a speed is a time: 343 metres per second is the speed of sound in air".into())
        );
        assert_eq!(
            compiles("y = speed * f + t"),
            Err("line 1: t, in seconds, cannot be added to speed * f, in cycles metres per second squared".into())
        );
    }

    #[test]
    fn angles_lengths_and_cents_come_in_one_unit_and_are_read_in_another() {
        let d = [
            Declared::new("a", Kind::Input, 0).in_unit(Unit::Cycles).given(Unit::Degrees),
            Declared::new("b", Kind::Input, 0).in_unit(Unit::Radians).given(Unit::Cycles),
            Declared::new("c", Kind::Input, 0).in_unit(Unit::Metres).given(Unit::Centimetres),
            Declared::new("d", Kind::Input, 0).given(Unit::Cents),
            Declared::new("g", Kind::Input, 0).in_unit(Unit::Semitones).given(Unit::Cents),
            Declared::new("y", Kind::Output, 0),
            Declared::new("s1", Kind::State, 0),
            Declared::new("s2", Kind::State, 0).in_unit(Unit::Metres),
            Declared::new("s3", Kind::State, 0),
            Declared::new("s4", Kind::State, 0).in_unit(Unit::Semitones),
        ];
        let code = compile("y = a\ns1 = b / tau\ns2 = c\ns3 = d\ns4 = g", &d).unwrap();
        let mut memory = Memory::new(&code);
        let mut registers = vec![0.0; code.registers() * SPAN];
        let mut out = [0.0f32; 1];
        let ins: [&[f32]; 5] = [&[90.0], &[0.5], &[34.3], &[1200.0], &[150.0]];
        code.run(&ins, &mut [&mut out], 1, RATE, &mut memory, &mut registers);
        assert_eq!(out, [0.25]);
        let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-6, "{a} for {b}");
        near(memory.state(1), 0.5);
        near(memory.state(2), 0.343);
        near(memory.state(3), 2.0);
        near(memory.state(4), 1.5);
        assert_eq!(
            refused("y = 1", &[Declared::new("x", Kind::Input, 0).in_unit(Unit::Degrees)]),
            "x cannot be read in degrees: an input may come in it, and be read in another unit"
        );
        assert_eq!(
            refused("y = 1", &[Declared::typed("p", Kind::State, Type::Phase).in_unit(Unit::Radians)]),
            "p is a phase, which turns in cycles, and cannot be in radians"
        );
    }

    #[test]
    fn db_meeting_a_gain_is_taken_as_one_and_each_conversion_is_listed() {
        let d = [
            Declared::new("x", Kind::Input, 0),
            Declared::new("level", Kind::Input, 0).in_unit(Unit::Db),
            Declared::new("g", Kind::State, 0).in_unit(Unit::Gain),
            Declared::new("y", Kind::Output, 0),
        ];
        let (code, conversions) = compile_listing("y = x * (level + 6)\ng = level", &d).unwrap();
        assert_eq!(
            conversions,
            ["line 1: level + 6, in db, taken as its gain", "line 2: level, in db, taken as its gain for g"]
        );
        // -6 dB in, and 6 dB added: a gain of 1, x as it comes.
        let mut memory = Memory::new(&code);
        let mut registers = vec![0.0; code.registers() * SPAN];
        let mut out = [0.0f32; 4];
        code.run(&[&[0.5; 4], &[-6.0; 4]], &mut [&mut out], 4, RATE, &mut memory, &mut registers);
        assert_eq!(out, [0.5; 4]);
    }

    #[test]
    fn an_input_comes_in_one_unit_and_is_read_in_another() {
        let d = [
            Declared::new("delay", Kind::Input, 2).in_unit(Unit::Seconds).given(Unit::Milliseconds),
            Declared::new("ratio", Kind::Input, 0).given(Unit::Semitones),
            Declared::new("y", Kind::Output, 0).in_unit(Unit::Seconds),
            Declared::new("z", Kind::State, 0),
        ];
        let code = compile("y = delay + delay[n-1] * 0\nz = ratio", &d).unwrap();
        let mut memory = Memory::new(&code);
        let mut registers = vec![0.0; code.registers() * SPAN];
        let mut out = [0.0f32; 3];
        code.run(&[&[250.0; 3], &[12.0; 3]], &mut [&mut out], 3, RATE, &mut memory, &mut registers);
        assert_eq!(out, [0.25; 3]);
        // Twelve semitones up is twice the frequency.
        assert_eq!(memory.state(1), 2.0);
        assert_eq!(
            compile("y = 1", &[Declared::new("x", Kind::Input, 0).in_unit(Unit::Hz).given(Unit::Db)])
                .unwrap_err()
                .to_string(),
            "x is read in hz, and cannot come in db"
        );
    }

    #[test]
    fn what_cannot_be_compiled_says_why_and_where() {
        let d = x_and_y(2, 2);
        assert_eq!(refused("x = 1", &d), "line 1: x is an input, and is read only");
        assert_eq!(refused("y = z", &d), "line 1: there is no z: nothing is declared or assigned by that name");
        assert_eq!(refused("y = 1\ny = t\nt = 2", &d), "line 2: t is read before anything assigns it");
        assert_eq!(refused("y = y[n-3]", &d), "line 1: y keeps 2 samples of history, and y[n-3] reaches further back");
        assert_eq!(
            refused("t = 1\ny = t[n-1]", &d),
            "line 2: t is not declared, so it keeps no history; declare it as a state to read t[n-1]"
        );
        assert_eq!(refused("y = x[n+1]", &d), "line 1: x[n+1] is in the future, which cannot be read");
        assert_eq!(
            refused("y = x[2*n]", &d),
            "line 1: the sample x is read at is n less a constant whole number, as in x[n-1]"
        );
        assert_eq!(
            refused("y = n", &d),
            "line 1: n is the sample now, and is only written in square brackets, as in x[n-1]"
        );
        assert_eq!(refused("for k in 0..4\ny = k", &d), "line 1: the loop of k is not closed by end");
        assert_eq!(refused("y = 1\nend", &d), "line 2: end has no loop or function to close");
        assert_eq!(refused("y = 1\n\ny = 1 +", &d), "line 3: the formula ends where a value is wanted");
        assert_eq!(
            refused("for k in 0..x\ny = k\nend", &d),
            "line 1: the loop's last number is not a constant whole number"
        );
        assert_eq!(refused("y == 1", &d), "line 1: a statement is a name, =, and a value, and \"y == 1\" is not");
        assert_eq!(
            refused("y = 1", &[Declared::new("sin", Kind::State, 1)]),
            "sin cannot be a name: it is the language's own"
        );
        assert_eq!(
            refused("y = 1", &[Declared::new("y", Kind::State, 1), Declared::new("Y", Kind::Output, 1)]),
            "y is declared twice"
        );
        assert_eq!(
            refused("y = y[n - x]", &d),
            "line 1: y is read only a whole number of samples back, as in y[n-1]; a delay line can be read at a place that moves"
        );
        assert_eq!(
            refused("y = 1", &[Declared::typed("x", Kind::Input, Type::Phase)]),
            "x is an input, and only a state or an output can be a phase"
        );
    }

    #[test]
    fn a_function_is_put_in_place_where_it_is_called() {
        // A one pole written once and called twice, its state given by name and so itself.
        let text = "fn lowpass(s, input, c)\n\
                    \x20 s = s + c * (input - s)\n\
                    \x20 return s\n\
                    end\n\
                    y = lowpass(a, x, 0.5) + lowpass(b, x * 2, 0.25)";
        let declared = vec![
            Declared::new("x", Kind::Input, 0),
            Declared::new("a", Kind::State, 1),
            Declared::new("b", Kind::State, 1),
            Declared::new("y", Kind::Output, 1),
        ];
        let code = compile(text, &declared).unwrap();
        let by_hand = compile("a = a + 0.5 * (x - a)\nb = b + 0.25 * (x * 2 - b)\ny = a + b", &declared).unwrap();
        let x = signal();
        for cut in [1, 7, 32] {
            assert_eq!(run(&code, &x, cut), run(&by_hand, &x, cut), "in pieces of {cut}");
        }
    }

    #[test]
    fn a_function_calls_others_runs_in_loops_and_may_give_nothing() {
        let text = "fn square(v)\n return v * v\nend\n\
                    fn sum_of_squares(p, q)\n return square(p) + square(q)\nend\n\
                    fn bump(s)\n s += 1\nend\n\
                    total = 0\n\
                    for k in 1..4\n total += sum_of_squares(k, x)\n end\n\
                    bump(c)\n\
                    y = total + c";
        let declared = vec![
            Declared::new("x", Kind::Input, 0),
            Declared::new("c", Kind::State, 1),
            Declared::new("y", Kind::Output, 1),
        ];
        let code = compile(text, &declared).unwrap();
        let x = signal();
        let expected: Vec<f32> =
            x.iter().enumerate().map(|(k, &x)| (1.0 + 4.0 + 9.0) + 3.0 * (x * x) + (k + 1) as f32).collect();
        let got = run(&code, &x, 32);
        for (got, expected) in got.iter().zip(&expected) {
            assert!((got - expected).abs() < 1e-4, "{got} for {expected}");
        }
    }

    #[test]
    fn each_call_of_a_function_has_units_of_its_own() {
        let text = "fn twice(v)\n w = v + v\n return w\nend\nf = twice(pitch)\nt = twice(time)\ny = f * t";
        let declared = vec![
            Declared::new("pitch", Kind::Input, 0).in_unit(Unit::Hz),
            Declared::new("time", Kind::Input, 0).in_unit(Unit::Seconds),
            Declared::new("y", Kind::Output, 1),
        ];
        compile(text, &declared).unwrap();
        assert_eq!(
            refused("fn twice(v)\n return v + v\nend\ny = twice(pitch) + time", &declared),
            "line 4: time, in seconds, cannot be added to what twice gave, call 1, in hz; hz times seconds is cycles, the turns in that time"
        );
    }

    #[test]
    fn a_file_used_lends_its_functions_and_those_of_the_files_it_uses() {
        let library = vec![
            ("Shapes".to_string(), "#! use maths/square\nfn double_square(v)\n return 2 * square(v)\nend".to_string()),
            ("maths/square".to_string(), "# a square\nfn square(v)\n return v * v\nend".to_string()),
        ];
        let text = "#! use shapes\ny = double_square(x) + square(1)";
        let code = compile_using(text, &x_and_y(0, 1), &library).unwrap().0;
        assert_eq!(run(&code, &[3.0], 32), [19.0]);
        assert_eq!(
            uses("#!use a, b/c\n# not #! use d\n  #! use E"),
            [(1, "a".into()), (1, "b/c".into()), (3, "e".into())]
        );
        assert_eq!(used_files(text, &library), Ok(vec!["shapes".to_string(), "maths/square".to_string()]));
    }

    #[test]
    fn what_is_wrong_with_a_file_used_is_said_by_its_name_and_line() {
        let d = x_and_y(0, 1);
        let refused_using = |text: &str, library: &[(&str, &str)]| {
            let library: Vec<(String, String)> = library.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect();
            compile_using(text, &d, &library).unwrap_err().to_string()
        };
        assert_eq!(
            refused_using("y = x\n#! use nothing", &[]),
            "line 2: nothing is used, and the module's library has no file of that name"
        );
        assert_eq!(
            refused_using("#! use a\ny = x", &[("a", "#! use b")]),
            "a uses b, and the module's library has no file of that name"
        );
        assert_eq!(
            refused_using("#! use a\ny = f(x)", &[("a", "fn f(v)\n return v +\nend")]),
            "a, line 2: the formula ends where a value is wanted"
        );
        assert_eq!(
            refused_using("#! use a\ny = x", &[("a", "\nz = 1")]),
            "a, line 2: a file used holds functions alone, and this is outside any function"
        );
        assert_eq!(
            refused_using("#! use a\ny = f(x)", &[("a", "fn f(v)\n return v + x\nend")]),
            "a, line 1: f reads x, which is neither one of its values, its own, nor a variable of the module; give it to f as a value"
        );
        assert_eq!(
            refused_using("#! use a\nfn f(v)\n return v\nend\ny = f(x)", &[("a", "fn f(v)\n return v\nend")]),
            "a, line 1: f is defined here and in the code that uses a, or another file it uses"
        );
    }

    #[test]
    fn what_is_wrong_with_a_function_is_said() {
        let d = x_and_y(0, 1);
        assert_eq!(
            refused("fn f(v)\n return g(v)\nend\nfn g(v)\n return f(v)\nend\ny = f(x)", &d),
            "line 5: f, which calls g, which calls f: a function cannot call itself, as its calls are unrolled as it is compiled"
        );
        assert_eq!(
            refused("fn f(v)\n return v + t\nend\ny = f(x)", &d),
            "line 1: f reads t, which is neither one of its values, its own, nor a variable of the module; give it to f as a value"
        );
        assert_eq!(refused("fn f(v, w)\n return v\nend\ny = f(x)", &d), "line 4: f takes 2 values, and 1 was given");
        assert_eq!(refused("fn f(v)\n t = v\nend\ny = f(x)", &d), "line 4: f gives no value: it has no return");
        assert_eq!(
            refused("fn f(v)\n return v\n t = v\nend", &d),
            "line 3: nothing follows return in f: it is the function's last line"
        );
        assert_eq!(refused("return x", &d), "line 1: return is only in a function, as its last line");
        assert_eq!(
            refused("fn f(v)\n for k in 0..2\n return v\n end\nend", &d),
            "line 3: return is a function's last line, not within a loop"
        );
        assert_eq!(refused("fn f(v)\n return v", &d), "line 1: the function f is not closed by end");
        assert_eq!(refused("y = g(x)", &d), "line 1: there is no function called g");
        assert_eq!(refused("fn y(v)\n return v\nend", &d), "line 1: y is a variable, and cannot also be a function");
        assert_eq!(
            refused("fn sin(v)\n return v\nend", &d),
            "line 1: sin cannot be a function's name: it is the language's own"
        );
        assert_eq!(
            refused("for k in 0..2\nfn f(v)\nend\nend", &d),
            "line 2: a function is defined by itself, not within a loop or another function"
        );
    }

    /// A survey: each noise's RMS over ten million samples, unscaled where its scale is 1.
    /// `cargo test -p calmsynth-wavetables --release survey_noise -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn survey_noise_loudness() {
        for distribution in [Distribution::Uniform, Distribution::Gaussian, Distribution::Pink, Distribution::Brown] {
            let d =
                [Declared::typed("y", Kind::Output, Type::Noise { distribution, low: -1.0, high: 1.0, speed: 1.0 })];
            let out = played("z = 0", &d, 10_000_000);
            let rms = (out.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / out.len() as f64).sqrt();
            println!("{distribution:?}: RMS {rms:.6}, scale to rand's {:.6}", (1.0 / 3f64.sqrt()) / rms);
        }
    }

    /// A survey: what a sample costs through compiled code.
    /// `cargo test -p calmsynth-wavetables --release survey_code -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn survey_code_cost() {
        use std::time::Instant;
        let time = |name: &str, text: &str, declared: &[Declared]| {
            let code = compile(text, declared).unwrap();
            let x: Vec<f32> = (0..SPAN).map(|k| k as f32 / SPAN as f32).collect();
            let mut memory = Memory::new(&code);
            let mut registers = vec![0.0; code.registers() * SPAN];
            let (mut out, mut sum, spans) = (vec![0.0; SPAN], 0.0f32, 200_000);
            let started = Instant::now();
            for _ in 0..spans {
                code.run(&[std::hint::black_box(&x)], &mut [&mut out], SPAN, RATE, &mut memory, &mut registers);
                sum += out[SPAN - 1];
            }
            let each = started.elapsed().as_nanos() as f64 / (spans * SPAN) as f64;
            println!(
                "{name}: {each:.2} ns a sample, {} operations, {} a sample at a time ({sum})",
                code.registers(),
                code.registers() - code.hears_state_from()
            );
        };
        time("one pole", "y = y + 0.5 * (x - y)", &x_and_y(0, 1));
        time("biquad", "y = 0.2*x + 0.4*x[n-1] + 0.2*x[n-2] + 0.3*y[n-1] - 0.1*y[n-2]", &x_and_y(2, 2));
        time("moving average of 16", "y = 0\nfor k in 0..16\ny += x[n-k] / 16\nend", &x_and_y(15, 1));
        let declared = [
            Declared::new("x", Kind::Input, 0),
            Declared::new("phase", Kind::State, 0),
            Declared::new("y", Kind::Output, 0),
        ];
        time("sine oscillator", "phase = frac(phase + 440 / sr)\ny = sin(tau * phase)", &declared);
    }
}
