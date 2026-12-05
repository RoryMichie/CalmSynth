//! The code module: a program typed into it, of several lines, run once a sample on variables
//! of its own, for learning DSP and trying ideas out (docs/ideas.md, section 3). The language is
//! calmsynth-wavetables' code.rs, which says how it is written; it is compiled off the audio
//! thread and outside the engine, which knows no languages, by the editing side after every
//! change to the module (`ModuleSpec::code_source`, `calmsynth_patchfile::compiled`), and run by
//! `calmsynth_dsp::code`.
//!
//! An input that comes in as a plain number or a gain may be made to take sound ("takes sound",
//! as the default's x does): then it is an input for sound, which inserting into a path of sound,
//! between, and bypass go by, taking the first such.
//!
//! Its variables are its settings: how many, then each one's name, its kind (an input, a state,
//! or an output), its type (a number, a history, a delay line, a phase, smoothed, an array,
//! clamped, wrapped, folded, saturated, whole, slewed, decaying, a timer, integrated,
//! differentiated, a trigger, noise, measured, or complex), and that type's options; the options of other types are kept, and hidden. Each input is an input of the module, taken straight, and each output an
//! output, in the order the variables are listed; a variable made an input or an output, or no
//! longer one, carries its connections and rests with it (`ModuleSpec::with_setting_moving`,
//! `ModuleSpec::outputs_moved`). Code that does not compile is refused as it is typed; code that
//! a change to the variables leaves uncompiled is kept, says why in its setting, and is silent
//! until it compiles again.
//!
//! The code runs once for each side, left and right, each with a memory of its own; while both
//! sides of every input have been alike since the memory was last forgotten, it runs once and
//! the right is the left. Oversampled, every input is raised by the halfbands of
//! calmsynth_dsp::oversample, the code runs at the higher rate, its `sr` that rate and its
//! histories counted in its samples, and every output is brought back down. Its voicing follows
//! its inputs.
//!
//! The inspector: a variable watched has its statistics kept as the code runs, for each side,
//! as the code reads it, before a value that is not a number is made 0: its value now, lowest
//! and highest, mean (Welford's, in 64 bits) and standard deviation, RMS, peak, zero crossings,
//! the time since they were last forgotten, and how many of its values were not a number,
//! infinite, subnormal, or outside an output's range. They are told as readings, one watched
//! variable at a time in turn, each four times a second, each reading `watch k what`, k the
//! variable's number from 1 (`STATS`); per voice, of the latest note. They are forgotten with the
//! code's memory, and where the hidden input "inspector reset" is set to a new rest: the rest's
//! remainder over 64 is the variable whose statistics are forgotten, or 0 for all, so that the
//! controller sets it to so many presses times 64 plus the variable, each press a new rest.
//!
//! Tested in testing/tests/code.rs.

use std::sync::Arc;

use calmsynth_dsp::code::{Code as Compiled, Interpolation, Memory};
use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};
use calmsynth_dsp::program::SPAN;
use calmsynth_dsp::spectrum::{Stream, Transforms};

use crate::document::EditError;
use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs, Voicing,
    lasting,
};
use crate::settings::{CompiledCode, Setting, SettingChange, SettingValue, options};

/// The most variables a code module has.
pub const MOST_VARIABLES: usize = 32;

/// The longest history or delay line, in samples, as calmsynth-wavetables' code.rs allows.
pub const MOST_HISTORY: i64 = 1 << 21;

/// What a variable is to the module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VariableKind {
    Input,
    State,
    Output,
}

/// What a variable keeps, and how it is read and written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VariableType {
    Number,
    History,
    DelayLine,
    Phase,
    Smoothed,
    Array,
    Clamped,
    Wrapped,
    Folded,
    Saturated,
    Whole,
    Slewed,
    Decaying,
    Timer,
    Integrated,
    Differentiated,
    Trigger,
    Noise,
    Measured,
    Complex,
}

impl VariableType {
    /// Whether the inspector cannot watch it: an array, or a complex value, being many.
    pub fn unwatched(self) -> bool {
        matches!(self, Self::Array | Self::Complex)
    }

    /// Whether it is kept between a low and a high.
    fn ranged(self) -> bool {
        matches!(self, Self::Clamped | Self::Wrapped | Self::Folded)
    }

    /// Whether it takes a time: to glide, to fall away, or to leak.
    fn timed(self) -> bool {
        matches!(self, Self::Smoothed | Self::Decaying | Self::Integrated)
    }
}

/// What a variable is measured in, as the code reads it; and what an input may come in, with
/// milliseconds, octaves, cents, degrees, centimetres, and millimetres besides, as
/// calmsynth-wavetables' units.rs has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeUnit {
    None,
    Hz,
    Seconds,
    Samples,
    Db,
    Gain,
    Semitones,
    Cycles,
    Radians,
    Metres,
    MetresPerSecond,
    Milliseconds,
    Octaves,
    Cents,
    Degrees,
    Centimetres,
    Millimetres,
}

impl CodeUnit {
    pub fn words(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Hz => "hz",
            Self::Seconds => "seconds",
            Self::Samples => "samples",
            Self::Db => "db",
            Self::Gain => "gain",
            Self::Semitones => "semitones",
            Self::Cycles => "cycles",
            Self::Radians => "radians",
            Self::Metres => "metres",
            Self::MetresPerSecond => "metres per second",
            Self::Milliseconds => "milliseconds",
            Self::Octaves => "octaves",
            Self::Cents => "cents",
            Self::Degrees => "degrees",
            Self::Centimetres => "centimetres",
            Self::Millimetres => "millimetres",
        }
    }

    /// What an input read in this unit may come in, its own first, as calmsynth-wavetables'
    /// code.rs allows: semitones as hz and dB as a gain by the input's own map, and the rest
    /// converted by the code.
    pub fn given_options(self) -> &'static [CodeUnit] {
        match self {
            Self::Hz => &[Self::Hz, Self::Semitones],
            Self::Gain => &[Self::Gain, Self::Db, Self::Octaves, Self::Semitones, Self::Cents],
            Self::Seconds => &[Self::Seconds, Self::Milliseconds],
            Self::None => &[Self::None, Self::Octaves, Self::Semitones, Self::Cents],
            Self::Semitones => &[Self::Semitones, Self::Cents],
            Self::Cycles => &[Self::Cycles, Self::Radians, Self::Degrees],
            Self::Radians => &[Self::Radians, Self::Cycles, Self::Degrees],
            Self::Metres => &[Self::Metres, Self::Centimetres, Self::Millimetres],
            Self::Samples => &[Self::Samples],
            Self::Db => &[Self::Db],
            Self::MetresPerSecond => &[Self::MetresPerSecond],
            Self::Milliseconds
            | Self::Octaves
            | Self::Cents
            | Self::Degrees
            | Self::Centimetres
            | Self::Millimetres => &[Self::Semitones],
        }
    }

    /// The input's unit as the controller says it.
    fn spoken(self) -> &'static str {
        match self {
            Self::None | Self::Gain => "",
            Self::Hz => "Hz",
            Self::Db => "dB",
            other => other.words(),
        }
    }
}

const UNITS: [CodeUnit; 11] = [
    CodeUnit::None,
    CodeUnit::Hz,
    CodeUnit::Seconds,
    CodeUnit::Samples,
    CodeUnit::Db,
    CodeUnit::Gain,
    CodeUnit::Semitones,
    CodeUnit::Cycles,
    CodeUnit::Radians,
    CodeUnit::Metres,
    CodeUnit::MetresPerSecond,
];

/// One of the module's variables, with every option of every type, kept whichever type it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Variable {
    pub name: String,
    pub kind: VariableKind,
    pub ty: VariableType,
    /// What the code reads it in, and what an input comes in.
    pub unit: CodeUnit,
    pub given: CodeUnit,
    /// Whether an input is the module's way in for sound, which an insert into a path joins it
    /// by and a bypass passes it, where what it comes in may be sound ([`Variable::may_take_sound`]).
    pub sound: bool,
    /// How far an input come in semitones and read in hz follows the note: 1 counts the
    /// semitones from it, 0 from the A at 440 Hz.
    pub tracking: f64,
    /// Whether an output swings from -1 to 1, or runs from 0 to 1.
    pub unipolar: bool,
    /// Whether the inspector watches it.
    pub watched: bool,
    /// An array's rows, each of `columns` places, and its values as it begins, row by row, as
    /// typed: numbers separated by commas. Of one column, its rows are its places.
    pub length: u32,
    pub columns: u32,
    pub values: String,
    /// What an array's places are, by its place in options::CODE_ELEMENTS: a number, or a type
    /// that acts as it is assigned, with that type's options.
    pub element: usize,
    /// How many samples back a history or a delay line reaches.
    pub history: u32,
    pub interpolation: Interpolation,
    /// How long a smoothed value takes to glide 63 percent of the way, rising; a decaying one
    /// to fall away; an integrated one to leak, 0 for never.
    pub seconds: f64,
    /// How long a smoothed value takes falling, where it is not as long as rising.
    pub release: Option<f64>,
    /// The ends a clamped, wrapped, or folded value is kept within.
    pub low: f64,
    pub high: f64,
    /// A saturated value's curve, by its place in options::CODE_CURVES, and its limit.
    pub curve: usize,
    pub limit: f64,
    /// A whole number's rounding, by its place in options::CODE_ROUNDINGS, and what it wraps
    /// at, 0 for nothing.
    pub rounding: usize,
    pub modulo: u32,
    /// How fast a slewed value may rise and fall, in its unit a second.
    pub rise: f64,
    pub fall: f64,
    /// Which way a trigger fires, by its place in options::CODE_EDGES, and what it crosses.
    pub edge: usize,
    pub threshold: f64,
    /// What noise is drawn from, by its place in options::CODE_DISTRIBUTIONS, and how fast a
    /// walk may go, a second.
    pub distribution: usize,
    pub speed: f64,
    /// What a measured value measures, by its place in options::CODE_STATISTICS; over its
    /// length, or a peak's falling away over its time.
    pub statistic: usize,
    /// Where it rests as an input, carried as its port moves.
    pub rest: f32,
}

impl Variable {
    fn new(name: &str, kind: VariableKind) -> Self {
        Self {
            name: name.into(),
            kind,
            ty: VariableType::Number,
            history: 1,
            interpolation: Interpolation::Linear,
            seconds: 0.01,
            release: None,
            low: -1.0,
            high: 1.0,
            curve: 0,
            limit: 1.0,
            rounding: 0,
            modulo: 0,
            rise: 1.0,
            fall: 1.0,
            edge: 0,
            threshold: 0.5,
            distribution: 0,
            speed: 1.0,
            statistic: 0,
            rest: 0.0,
            unit: CodeUnit::None,
            given: CodeUnit::None,
            tracking: 1.0,
            unipolar: false,
            watched: false,
            sound: false,
            length: 16,
            columns: 1,
            values: String::new(),
            element: 0,
        }
    }

    /// Whether what it comes in may be sound: a plain number or a gain.
    pub fn may_take_sound(&self) -> bool {
        matches!(self.given, CodeUnit::None | CodeUnit::Gain)
    }

    /// Its port, where it is an input: by what it comes in, through the input's own map where
    /// it comes in semitones and is read in hz, or in dB and is read as a gain.
    fn input(&self) -> Input {
        let name = lasting(&self.name);
        let input = match (self.given, self.unit) {
            (CodeUnit::Semitones, CodeUnit::Hz) => Input::pitch(name, self.rest, self.tracking),
            (CodeUnit::Db, CodeUnit::Gain) => {
                Input { signal: crate::module::Signal::Stereo, ..Input::decibels(name, self.rest) }
            }
            (CodeUnit::Hz, _) => Input::frequency(name, self.rest),
            (CodeUnit::None | CodeUnit::Gain | CodeUnit::Samples, _) => {
                Input { audio: self.sound && self.may_take_sound(), ..Input::straight(name, self.rest) }
            }
            (given, _) => Input {
                unit: given.spoken(),
                ..Input::stereo_parameter(name, self.rest, crate::module::Combines::Adds)
            },
        };
        Input { unit: if input.unit.is_empty() { self.given.spoken() } else { input.unit }, ..input }
    }
}

/// When the code's memory is forgotten.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeReset {
    /// When a note begins on this voice.
    EachNote,
    /// When a note begins with no key held before it.
    AllReleased,
    /// Never: a global module's tail rings on through every note.
    Never,
}

/// What the editing side compiles: the code as typed, the variables as they stand, and
/// whether it has been compiled as they stand.
#[derive(Clone, Debug, PartialEq)]
pub struct CodeSource {
    pub text: String,
    pub variables: Vec<Variable>,
    pub together: bool,
    /// The spectrum's code, empty for none, and its window, as bits, and overlap.
    pub spectrum: String,
    pub window_bits: u32,
    pub overlap: usize,
    /// So many bands to an octave, where the spectrum's code runs on bands; none for bins.
    pub bands: Option<u32>,
    /// The files of functions the code and the spectrum may use by `#! use`, by name.
    pub library: Vec<(String, String)>,
    pub compiled: bool,
}

/// The code module.
#[derive(Clone, Debug)]
pub struct CodeModule {
    pub text: Arc<str>,
    pub variables: Vec<Variable>,
    /// Whether the code runs once for both channels, its inputs and outputs read and given as
    /// `x.left` and `x.right`, or once for each side.
    pub together: bool,
    /// Code run on every bin of every window of each output, empty for none; and the window,
    /// as bits, and how many windows overlap.
    pub spectrum: Arc<str>,
    pub window_bits: u32,
    pub overlap: usize,
    /// Whether the spectrum's code runs on bands rather than bins, and how many to an octave.
    pub banded: bool,
    pub bands_per_octave: u32,
    pub oversampling: Factor,
    pub reset: CodeReset,
    /// Where `rand`'s sequences begin: each voice, side, and spectrum's stream of its own from it.
    pub seed: u32,
    /// What the code compiled to with the variables as they stand: the code, or why there is
    /// none; nothing where it is still to be compiled.
    pub compiled: Option<Result<CompiledCode, String>>,
    /// The files of functions its code may use by `#! use`, each by its name, as they were when
    /// the code was last given them: kept with the patch, so that it plays where the files are
    /// not.
    pub library: Arc<[(String, String)]>,
}

/// A module's library as its hidden setting holds it: each file a line `#! file name`, and its
/// text after.
pub fn library_text(library: &[(String, String)]) -> String {
    let mut text = String::new();
    for (name, held) in library {
        text.push_str(&format!("#! file {name}\n{}\n", held.trim_end()));
    }
    text
}

/// A library from its hidden setting's text.
pub fn library_from(text: &str) -> Vec<(String, String)> {
    let mut library: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("#! file ") {
            library.push((name.trim().to_string(), String::new()));
        } else if let Some((_, held)) = library.last_mut() {
            held.push_str(line);
            held.push('\n');
        }
    }
    library
}

/// Where one of `rand`'s sequences begins: of the module's seed, a voice, and a stream, 0 and 1
/// the sides of the code and 2 on the spectrum's.
fn seeded(seed: u32, voice: usize, stream: usize) -> u64 {
    (u64::from(seed) << 32) ^ ((voice as u64) << 12) ^ stream as u64
}

const FACTORS: [Factor; 4] = [Factor::One, Factor::Two, Factor::Four, Factor::Eight];
const KINDS: [VariableKind; 3] = [VariableKind::Input, VariableKind::State, VariableKind::Output];
const TYPES: [VariableType; 20] = [
    VariableType::Number,
    VariableType::History,
    VariableType::DelayLine,
    VariableType::Phase,
    VariableType::Smoothed,
    VariableType::Array,
    VariableType::Clamped,
    VariableType::Wrapped,
    VariableType::Folded,
    VariableType::Saturated,
    VariableType::Whole,
    VariableType::Slewed,
    VariableType::Decaying,
    VariableType::Timer,
    VariableType::Integrated,
    VariableType::Differentiated,
    VariableType::Trigger,
    VariableType::Noise,
    VariableType::Measured,
    VariableType::Complex,
];
/// Noise's walk, by its place in options::CODE_DISTRIBUTIONS.
const WALK: usize = 4;
/// A measured value's peak, by its place in options::CODE_STATISTICS.
const PEAK: usize = 4;
/// What an array's places may be, in the order of options::CODE_ELEMENTS, as the types they
/// act as.
const ELEMENTS: [VariableType; 9] = [
    VariableType::Number,
    VariableType::Phase,
    VariableType::Clamped,
    VariableType::Wrapped,
    VariableType::Folded,
    VariableType::Saturated,
    VariableType::Whole,
    VariableType::Smoothed,
    VariableType::Slewed,
];

const INTERPOLATIONS: [Interpolation; 3] = [Interpolation::None, Interpolation::Linear, Interpolation::Cubic];

impl Default for CodeModule {
    /// An input, x, given out as it comes, y: the simplest code there is.
    fn default() -> Self {
        Self {
            text: Arc::from("y = x"),
            variables: vec![
                Variable { sound: true, ..Variable::new("x", VariableKind::Input) },
                Variable::new("y", VariableKind::Output),
            ],
            together: false,
            spectrum: Arc::from(""),
            window_bits: 11,
            overlap: 4,
            banded: false,
            bands_per_octave: 3,
            oversampling: Factor::One,
            reset: CodeReset::EachNote,
            seed: 1,
            compiled: None,
            library: Arc::from(Vec::new()),
        }
    }
}

impl CodeModule {
    pub const CODE: &'static str = "code";
    pub const SPECTRUM: &'static str = "spectrum";
    /// The hidden input whose rest set anew forgets a watched variable's statistics.
    pub const INSPECTOR_RESET: &'static str = "inspector reset";
    /// The hidden setting that keeps its library.
    pub const LIBRARY: &'static str = "library";

    /// Each watched variable, by its place among all of them, the range it is outside of, where
    /// it is an output, and whether the code watches it as two, its channels played together.
    fn watched(&self) -> Vec<(usize, Option<(f32, f32)>, bool)> {
        self.variables
            .iter()
            .enumerate()
            .filter(|(_, variable)| variable.watched && !variable.ty.unwatched())
            .map(|(k, variable)| {
                let range = (variable.kind == VariableKind::Output).then_some(if variable.unipolar {
                    (0.0, 1.0)
                } else {
                    (-1.0, 1.0)
                });
                (k, range, self.together && variable.kind != VariableKind::State)
            })
            .collect()
    }

    /// The category variable `k`'s settings are shown under, from 0.
    fn category(k: usize) -> &'static str {
        lasting(&format!("variable {}", k + 1))
    }

    fn setting_name(k: usize, part: &str) -> &'static str {
        lasting(&format!("variable {} {part}", k + 1))
    }

    /// Which variable, from 0, and which part of it a setting's name is about.
    fn variable_setting(name: &str) -> Option<(usize, &str)> {
        let rest = name.strip_prefix("variable ")?;
        let (number, part) = rest.split_once(' ')?;
        let k: usize = number.parse().ok()?;
        (k >= 1).then_some((k - 1, part))
    }

    /// The variables of a kind, each by its place among all of them.
    fn of_kind(&self, kind: VariableKind) -> impl Iterator<Item = usize> + '_ {
        self.variables.iter().enumerate().filter(move |(_, v)| v.kind == kind).map(|(k, _)| k)
    }

    /// The same, with every input's rest as the patch has it, `rests` in the order of the inputs.
    fn at(&self, rests: &[f32]) -> Self {
        let mut at = self.clone();
        for (port, k) in self.of_kind(VariableKind::Input).enumerate() {
            if let Some(&rest) = rests.get(port) {
                at.variables[k].rest = rest;
            }
        }
        at
    }

    /// Where each of `before`'s ports of `kind` is among this one's, by the variable it is.
    fn moved(before: &Self, after: &Self, kind: VariableKind) -> Vec<Option<usize>> {
        let now: Vec<usize> = after.of_kind(kind).collect();
        before.of_kind(kind).map(|k| now.iter().position(|&j| j == k)).collect()
    }

    /// The same with a change that may move its ports, the code left to be compiled again.
    fn changed(&self, name: &str, change: &SettingChange) -> Result<Self, EditError> {
        let mut changed = self.clone();
        if name == "variables" {
            let count = change.whole(0, MOST_VARIABLES as i64)? as usize;
            let mut k = changed.variables.len();
            while changed.variables.len() < count {
                k += 1;
                changed.variables.push(Variable::new(&format!("v{k}"), VariableKind::State));
            }
            changed.variables.truncate(count);
        } else {
            let (k, part) = Self::variable_setting(name).ok_or(EditError::NoSuchSetting)?;
            let variable = changed.variables.get_mut(k).ok_or(EditError::NoSuchSetting)?;
            match part {
                "name" => variable.name = change.text()?.trim().to_string(),
                "kind" => variable.kind = KINDS[change.choice(options::CODE_KINDS)?],
                "type" => variable.ty = TYPES[change.choice(options::CODE_TYPES)?],
                "history" => variable.history = change.whole(1, MOST_HISTORY)? as u32,
                "interpolation" => {
                    variable.interpolation = INTERPOLATIONS[change.choice(options::CODE_INTERPOLATIONS)?]
                }
                "unit" => {
                    variable.unit = UNITS[change.choice(options::CODE_UNITS)?];
                    variable.given = variable.unit;
                }
                "given in" => {
                    let given = variable.unit.given_options();
                    let names: Vec<&str> = given.iter().map(|unit| unit.words()).collect();
                    variable.given = given[change.choice(&names)?];
                }
                "key tracking" => {
                    let tracking = change.number()?;
                    if !(0.0..=1.0).contains(&tracking) {
                        return Err(EditError::OutOfRange);
                    }
                    variable.tracking = tracking;
                }
                "takes sound" => variable.sound = change.switch()?,
                "range" => variable.unipolar = change.choice(options::CODE_RANGES)? == 1,
                "watch" => variable.watched = change.switch()?,
                "length" => variable.length = change.whole(1, MOST_HISTORY)? as u32,
                "columns" => variable.columns = change.whole(1, MOST_HISTORY)? as u32,
                "elements" => variable.element = change.choice(options::CODE_ELEMENTS)?,
                "values" => variable.values = change.text()?.trim().to_string(),
                "time" | "release" => {
                    let seconds = change.number()?;
                    if !(0.0..=60.0).contains(&seconds) {
                        return Err(EditError::OutOfRange);
                    }
                    if part == "time" {
                        variable.seconds = seconds;
                    } else {
                        // A release as long as the time follows it, as one never set does.
                        variable.release = (seconds != variable.seconds).then_some(seconds);
                    }
                }
                "low" | "high" | "limit" | "rise" | "fall" | "threshold" | "speed" => {
                    let value = change.number()?;
                    let least = match part {
                        "limit" => f64::MIN_POSITIVE,
                        "rise" | "fall" | "speed" => 0.0,
                        _ => f64::MIN,
                    };
                    if !value.is_finite() || value < least {
                        return Err(EditError::OutOfRange);
                    }
                    match part {
                        "low" => variable.low = value,
                        "high" => variable.high = value,
                        "limit" => variable.limit = value,
                        "rise" => variable.rise = value,
                        "fall" => variable.fall = value,
                        "threshold" => variable.threshold = value,
                        _ => variable.speed = value,
                    }
                }
                "edge" => variable.edge = change.choice(options::CODE_EDGES)?,
                "distribution" => variable.distribution = change.choice(options::CODE_DISTRIBUTIONS)?,
                "statistic" => variable.statistic = change.choice(options::CODE_STATISTICS)?,
                "curve" => variable.curve = change.choice(options::CODE_CURVES)?,
                "rounding" => variable.rounding = change.choice(options::CODE_ROUNDINGS)?,
                "modulo" => variable.modulo = change.whole(0, 1 << 24)? as u32,
                _ => return Err(EditError::NoSuchSetting),
            }
        }
        changed.compiled = None;
        Ok(changed)
    }

    fn runs(&self) -> Option<&Arc<Compiled>> {
        self.compiled.as_ref()?.as_ref().ok().map(|compiled| &compiled.code)
    }

    /// The spectrum's code, where it has some and it compiled.
    fn spectrum_runs(&self) -> Option<&Arc<Compiled>> {
        self.compiled.as_ref()?.as_ref().ok()?.spectrum.as_ref()
    }

    /// How many ports of output it has: one for each output variable.
    fn output_ports(&self) -> usize {
        self.of_kind(VariableKind::Output).count()
    }
}

impl ModuleSpec for CodeModule {
    fn name(&self) -> &'static str {
        "DSP code"
    }

    fn settings(&self) -> Vec<Setting> {
        let problem = match &self.compiled {
            Some(Err(problem)) => Some(problem.clone()),
            None => Some("the code is not compiled yet".into()),
            Some(Ok(_)) => None,
        };
        let conversions = match &self.compiled {
            Some(Ok(compiled)) => compiled.conversions.to_vec(),
            _ => Vec::new(),
        };
        let mut settings = vec![
            Setting {
                category: "",
                name: Self::CODE,
                value: SettingValue::Code {
                    text: self.text.to_string(),
                    problem: problem.clone(),
                    conversions: conversions.clone(),
                },
            },
            Setting {
                category: "",
                name: Self::SPECTRUM,
                value: SettingValue::Code {
                    text: self.spectrum.to_string(),
                    problem: problem.clone(),
                    conversions: conversions.clone(),
                },
            },
            Setting {
                category: "",
                name: "window",
                value: SettingValue::Choice {
                    chosen: (self.window_bits.saturating_sub(8) as usize).min(options::SPECTRUM_WINDOWS.len() - 1),
                    options: options::SPECTRUM_WINDOWS,
                },
            },
            Setting {
                category: "",
                name: "overlap",
                value: SettingValue::Choice {
                    chosen: (self.overlap / 4).trailing_zeros() as usize,
                    options: options::SPECTRUM_OVERLAPS,
                },
            },
            Setting {
                category: "",
                name: "sections",
                value: SettingValue::Choice { chosen: usize::from(self.banded), options: options::SPECTRUM_SECTIONS },
            },
            Setting {
                category: "",
                name: "bands per octave",
                value: SettingValue::Choice {
                    chosen: options::SPECTRUM_BANDS
                        .iter()
                        .position(|&b| b.parse() == Ok(self.bands_per_octave))
                        .unwrap_or(2),
                    options: options::SPECTRUM_BANDS,
                },
            },
            Setting {
                category: "",
                name: "variables",
                value: SettingValue::Whole {
                    value: self.variables.len() as i64,
                    least: 0,
                    most: MOST_VARIABLES as i64,
                },
            },
            Setting {
                category: "",
                name: "oversampling",
                value: SettingValue::Choice {
                    chosen: FACTORS.iter().position(|&f| f == self.oversampling).unwrap_or(0),
                    options: options::OVERSAMPLING,
                },
            },
            Setting {
                category: "",
                name: "channels",
                value: SettingValue::Choice { chosen: usize::from(self.together), options: options::CODE_CHANNELS },
            },
            Setting {
                category: "",
                name: "seed",
                value: SettingValue::Whole { value: i64::from(self.seed), least: 0, most: i64::from(i32::MAX) },
            },
            Setting {
                category: "",
                name: "reset",
                value: SettingValue::Choice {
                    chosen: match self.reset {
                        CodeReset::EachNote => 0,
                        CodeReset::AllReleased => 1,
                        CodeReset::Never => 2,
                    },
                    options: options::CODE_RESETS,
                },
            },
            Setting {
                category: "",
                name: Self::LIBRARY,
                value: SettingValue::Text { text: library_text(&self.library) },
            },
        ];
        for (k, variable) in self.variables.iter().enumerate() {
            let category = Self::category(k);
            let mut push = |part: &str, value: SettingValue| {
                settings.push(Setting { category, name: Self::setting_name(k, part), value });
            };
            push("name", SettingValue::Text { text: variable.name.clone() });
            push(
                "kind",
                SettingValue::Choice {
                    chosen: KINDS.iter().position(|&kind| kind == variable.kind).unwrap_or(0),
                    options: options::CODE_KINDS,
                },
            );
            push(
                "type",
                SettingValue::Choice {
                    chosen: TYPES.iter().position(|&ty| ty == variable.ty).unwrap_or(0),
                    options: options::CODE_TYPES,
                },
            );
            push("history", SettingValue::Whole { value: i64::from(variable.history), least: 1, most: MOST_HISTORY });
            push(
                "interpolation",
                SettingValue::Choice {
                    chosen: INTERPOLATIONS.iter().position(|&i| i == variable.interpolation).unwrap_or(1),
                    options: options::CODE_INTERPOLATIONS,
                },
            );
            push("time", SettingValue::Number { value: variable.seconds, unit: "seconds" });
            push(
                "release",
                SettingValue::Number { value: variable.release.unwrap_or(variable.seconds), unit: "seconds" },
            );
            push("low", SettingValue::Number { value: variable.low, unit: "" });
            push("high", SettingValue::Number { value: variable.high, unit: "" });
            push("curve", SettingValue::Choice { chosen: variable.curve, options: options::CODE_CURVES });
            push("limit", SettingValue::Number { value: variable.limit, unit: "" });
            push("rounding", SettingValue::Choice { chosen: variable.rounding, options: options::CODE_ROUNDINGS });
            push("modulo", SettingValue::Whole { value: i64::from(variable.modulo), least: 0, most: 1 << 24 });
            push("rise", SettingValue::Number { value: variable.rise, unit: "a second" });
            push("fall", SettingValue::Number { value: variable.fall, unit: "a second" });
            push("edge", SettingValue::Choice { chosen: variable.edge, options: options::CODE_EDGES });
            push("threshold", SettingValue::Number { value: variable.threshold, unit: "" });
            push(
                "distribution",
                SettingValue::Choice { chosen: variable.distribution, options: options::CODE_DISTRIBUTIONS },
            );
            push("speed", SettingValue::Number { value: variable.speed, unit: "a second" });
            push("statistic", SettingValue::Choice { chosen: variable.statistic, options: options::CODE_STATISTICS });
            push(
                "unit",
                SettingValue::Choice {
                    chosen: UNITS.iter().position(|&unit| unit == variable.unit).unwrap_or(0),
                    options: options::CODE_UNITS,
                },
            );
            let given = variable.unit.given_options();
            push(
                "given in",
                SettingValue::Choice {
                    chosen: given.iter().position(|&unit| unit == variable.given).unwrap_or(0),
                    options: crate::module::lasting_options(given.iter().map(|unit| unit.words().to_string())),
                },
            );
            push("key tracking", SettingValue::Number { value: variable.tracking, unit: "" });
            push("takes sound", SettingValue::Switch(variable.sound));
            push(
                "range",
                SettingValue::Choice { chosen: usize::from(variable.unipolar), options: options::CODE_RANGES },
            );
            push("watch", SettingValue::Switch(variable.watched));
            push("length", SettingValue::Whole { value: i64::from(variable.length), least: 1, most: MOST_HISTORY });
            push("columns", SettingValue::Whole { value: i64::from(variable.columns), least: 1, most: MOST_HISTORY });
            push("elements", SettingValue::Choice { chosen: variable.element, options: options::CODE_ELEMENTS });
            push("values", SettingValue::Text { text: variable.values.clone() });
        }
        settings
    }

    /// Each variable's options its type does not use; an array's places are of their own type,
    /// which shows its options.
    fn unused_settings(&self) -> Vec<&'static str> {
        // The library is never shown: it is what `#! use` reads.
        let mut unused = vec![Self::LIBRARY];
        for (k, variable) in self.variables.iter().enumerate() {
            let ty = variable.ty;
            let array = ty == VariableType::Array;
            // What its options are for: its own type, or its places'.
            let acts = if array { ELEMENTS[variable.element.min(ELEMENTS.len() - 1)] } else { ty };
            let peak = ty == VariableType::Measured && variable.statistic == PEAK;
            let walks = ty == VariableType::Noise && variable.distribution == WALK;
            let mut hide = |part: &str, shown: bool| {
                if !shown {
                    unused.push(Self::setting_name(k, part));
                }
            };
            hide("history", matches!(ty, VariableType::History | VariableType::DelayLine));
            hide("interpolation", matches!(ty, VariableType::DelayLine | VariableType::Array));
            hide("time", acts.timed() || peak);
            hide("release", acts == VariableType::Smoothed);
            hide("low", acts.ranged() || walks);
            hide("high", acts.ranged() || walks);
            hide("speed", walks);
            hide("curve", acts == VariableType::Saturated);
            hide("limit", acts == VariableType::Saturated);
            hide("rounding", acts == VariableType::Whole);
            hide("modulo", acts == VariableType::Whole);
            hide("rise", acts == VariableType::Slewed);
            hide("fall", acts == VariableType::Slewed);
            hide("edge", ty == VariableType::Trigger);
            hide("threshold", ty == VariableType::Trigger);
            hide("distribution", ty == VariableType::Noise);
            hide("statistic", ty == VariableType::Measured);
            hide("given in", variable.kind == VariableKind::Input && variable.unit.given_options().len() >= 2);
            hide(
                "key tracking",
                variable.kind == VariableKind::Input
                    && variable.given == CodeUnit::Semitones
                    && variable.unit == CodeUnit::Hz,
            );
            hide("takes sound", variable.kind == VariableKind::Input && variable.may_take_sound());
            hide("range", variable.kind == VariableKind::Output);
            hide("watch", !ty.unwatched());
            hide("length", array || (ty == VariableType::Measured && !peak));
            hide("columns", array);
            hide("elements", array);
            hide("values", array);
        }
        unused
    }

    fn setting_nudge(&self, name: &str) -> Option<f64> {
        Self::variable_setting(name).and_then(|(_, part)| match part {
            "time" | "release" => Some(0.001),
            "key tracking" | "low" | "high" | "limit" => Some(0.1),
            "rise" | "fall" | "speed" => Some(1.0),
            "threshold" => Some(0.1),
            _ => None,
        })
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            Self::CODE | Self::SPECTRUM => match change {
                SettingChange::Code { text, compiled } => {
                    if name == Self::CODE {
                        changed.text = Arc::from(text.as_str());
                    } else {
                        changed.spectrum = Arc::from(text.as_str());
                    }
                    changed.compiled = compiled.clone();
                }
                _ => return Err(EditError::WrongKindOfValue),
            },
            "window" => {
                changed.window_bits = 8 + change.choice(options::SPECTRUM_WINDOWS)? as u32;
                changed.compiled = None;
            }
            "overlap" => changed.overlap = 4 << change.choice(options::SPECTRUM_OVERLAPS)?,
            "sections" => {
                changed.banded = change.choice(options::SPECTRUM_SECTIONS)? == 1;
                changed.compiled = None;
            }
            "bands per octave" => {
                let chosen = change.choice(options::SPECTRUM_BANDS)?;
                changed.bands_per_octave = options::SPECTRUM_BANDS[chosen].parse().unwrap_or(3);
                changed.compiled = None;
            }
            "oversampling" => changed.oversampling = FACTORS[change.choice(options::OVERSAMPLING)?],
            "seed" => changed.seed = change.whole(0, i64::from(i32::MAX))? as u32,
            "channels" => {
                changed.together = change.choice(options::CODE_CHANNELS)? == 1;
                changed.compiled = None;
            }
            Self::LIBRARY => {
                changed.library = Arc::from(library_from(change.text()?));
                changed.compiled = None;
            }
            "reset" => {
                changed.reset = match change.choice(options::CODE_RESETS)? {
                    0 => CodeReset::EachNote,
                    1 => CodeReset::AllReleased,
                    _ => CodeReset::Never,
                }
            }
            _ => changed = self.changed(name, change)?,
        }
        Ok(Arc::new(changed))
    }

    /// The count of variables, and a variable's kind, move the module's ports.
    fn with_setting_moving(
        &self,
        name: &str,
        change: &SettingChange,
        rests: &[f32],
    ) -> Option<Result<(Arc<dyn ModuleSpec>, Vec<Option<usize>>), EditError>> {
        let moves = name == "variables" || Self::variable_setting(name).is_some_and(|(_, part)| part == "kind");
        if !moves {
            return None;
        }
        let at = self.at(rests);
        Some(at.changed(name, change).map(|changed| {
            let mut moved = Self::moved(&at, &changed, VariableKind::Input);
            // The inspector's reset, after them all.
            moved.push(Some(changed.of_kind(VariableKind::Input).count()));
            (Arc::new(changed) as Arc<dyn ModuleSpec>, moved)
        }))
    }

    fn outputs_moved(&self, before: &dyn ModuleSpec) -> Option<Vec<Option<usize>>> {
        let source = before.code_source()?;
        let before = CodeModule { variables: source.variables, together: source.together, ..CodeModule::default() };
        Some(Self::moved(&before, self, VariableKind::Output))
    }

    fn code_source(&self) -> Option<CodeSource> {
        Some(CodeSource {
            text: self.text.to_string(),
            variables: self.variables.clone(),
            together: self.together,
            spectrum: self.spectrum.to_string(),
            window_bits: self.window_bits,
            overlap: self.overlap,
            bands: self.banded.then_some(self.bands_per_octave),
            library: self.library.to_vec(),
            compiled: self.compiled.is_some(),
        })
    }

    fn own_inputs(&self) -> Vec<Input> {
        self.of_kind(VariableKind::Input)
            .map(|k| self.variables[k].input())
            .chain(std::iter::once(Input::straight(Self::INSPECTOR_RESET, 0.0).stepping().used(false)))
            .collect()
    }

    fn reports(&self) -> bool {
        self.variables.iter().any(|variable| variable.watched)
    }

    fn outputs(&self) -> Vec<Output> {
        self.of_kind(VariableKind::Output)
            .map(|k| {
                let variable = &self.variables[k];
                let lowest = if variable.unipolar { 0.0 } else { -1.0 };
                Output::stereo(lasting(&variable.name), lowest, 1.0).sound()
            })
            .collect()
    }

    /// A change of code is a change to what the signal is, heard through the modulations made
    /// from it.
    fn keeps_modulation_ends(&self, before: &dyn ModuleSpec) -> bool {
        before.name() == self.name()
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    /// A window and a hop, where there is a spectrum.
    fn latency(&self, _: &EngineConfig) -> usize {
        if self.spectrum_runs().is_some() { Transforms::latency_of(self.window_bits, self.overlap) } else { 0 }
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        let Some(code) = self.runs() else {
            return Each::<CodeVoice>::memory(voices);
        };
        let (inputs, outputs, watches) = (code.inputs(), code.outputs(), code.watches());
        let each = (code.registers() + inputs + outputs) * SPAN * size_of::<f32>()
            + 2 * Memory::bytes(code)
            + inputs * size_of::<[Raiser; 2]>()
            + outputs * size_of::<[Lowerer; 2]>()
            + watches * (size_of::<[Watch; 2]>() + size_of::<Watched>());
        // The spectrum's transforms, shared, and a stream for each channel of each output.
        let (shared, streams) = match self.spectrum_runs() {
            Some(spectrum) => (
                size_of::<[usize; 2]>()
                    + size_of::<Transforms>()
                    + Transforms::bytes(self.window_bits)
                    + if self.banded { Transforms::band_bytes(self.window_bits, self.bands_per_octave) } else { 0 },
                2 * self.output_ports()
                    * (size_of::<Stream>()
                        + Stream::bytes(
                            spectrum,
                            self.window_bits,
                            self.overlap,
                            self.banded.then_some(self.bands_per_octave),
                        )),
            ),
            None => (0, 0),
        };
        Each::<CodeVoice>::memory(voices) + shared + voices * (each + streams)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let code = self.runs().cloned();
        let (inputs, outputs) = code.as_ref().map_or((0, 0), |code| (code.inputs(), code.outputs()));
        // What each watched variable's readings read, made once for every voice.
        let mut watches = 0;
        let watched: Vec<Watched> = self
            .watched()
            .into_iter()
            .map(|(k, range, paired)| {
                let left = watches;
                watches += 1 + usize::from(paired);
                Watched {
                    variable: k + 1,
                    left,
                    right: paired.then_some(left + 1),
                    reads: STATS.map(|stat| lasting(&format!("watch {} {stat}", k + 1))),
                    range,
                }
            })
            .collect();
        let watched = if code.as_ref().is_some_and(|code| code.watches() == watches) { watched } else { Vec::new() };
        let rate = config.sample_rate;
        let spectrum = self.spectrum_runs().cloned();
        let transforms = spectrum.as_ref().map(|_| {
            let transforms = Transforms::new(self.window_bits, self.overlap);
            Arc::new(if self.banded { transforms.banded(self.bands_per_octave, rate as f32) } else { transforms })
        });
        let ports = self.output_ports();
        let mut voice = 0;
        Each::build(numbering.count, || CodeVoice {
            streams: match (&spectrum, &transforms) {
                (Some(spectrum), Some(transforms)) => (0..2 * ports)
                    .map(|stream| Stream::new(spectrum, transforms, seeded(self.seed, voice, 2 + stream)))
                    .collect::<Vec<_>>()
                    .into(),
                _ => Box::new([]),
            },
            spectrum: spectrum.clone(),
            transforms: transforms.clone(),
            number: {
                voice += 1;
                numbering.seed(voice - 1)
            },
            stats: vec![[Watch::EMPTY; 2]; watched.len()].into(),
            watched: watched.clone().into(),
            since: 0,
            // A watched variable told in turn, each four times a second.
            period: ((rate / 4.0) as usize / watched.len().max(1)).max(1),
            next: 0,
            due: false,
            reset_seen: f32::NAN,
            memory: code.as_ref().map(|code| {
                [
                    Memory::new(code).seeded(seeded(self.seed, voice, 0)),
                    Memory::new(code).seeded(seeded(self.seed, voice, 1)),
                ]
            }),
            registers: vec![0.0; code.as_ref().map_or(0, |code| code.registers() * SPAN)].into(),
            code: code.clone(),
            rate: config.sample_rate as f32,
            factor: config.beyond(self.oversampling),
            raisers: vec![[Raiser::default(); 2]; inputs].into(),
            lowerers: vec![[Lowerer::default(); 2]; outputs].into(),
            high_in: vec![0.0; inputs * SPAN].into(),
            high_out: vec![0.0; outputs * SPAN].into(),
            reset: self.reset,
            forget: false,
            together: self.together,
            alike: true,
        })
    }
}

/// What a watched variable's statistics are told as, `watch k` and each of these: the value now;
/// the lowest and highest; the mean; the standard deviation; the RMS; the peak; the zero
/// crossings and the frequency they make; the seconds and samples since they were forgotten;
/// how many values were not a number and infinite; and how many subnormal and outside the
/// range.
pub const STATS: [&str; 10] =
    ["value", "range", "mean", "deviation", "rms", "peak", "crossings", "time", "faults", "small"];

/// What a watched variable's readings read, and the range it is counted outside of.
#[derive(Clone, Copy, Debug)]
struct Watched {
    /// The variable's number, from 1.
    variable: usize,
    /// The code's watch of its left side, and of its right where its channels are played
    /// together and it has two.
    left: usize,
    right: Option<usize>,
    reads: [&'static str; STATS.len()],
    range: Option<(f32, f32)>,
}

/// One side of a watched variable's statistics since they were last forgotten.
#[derive(Clone, Copy, Debug)]
struct Watch {
    /// How many values were heard, and how many of those were finite.
    count: u64,
    finite: u64,
    last: f32,
    lowest: f32,
    highest: f32,
    /// Welford's running mean and sum of squared distances from it, and the sum of squares.
    mean: f64,
    m2: f64,
    squares: f64,
    peak: f32,
    crossings: u64,
    /// The sign of the last value that was not 0.
    sign: i8,
    not_numbers: u64,
    infinite: u64,
    subnormal: u64,
    outside: u64,
}

impl Watch {
    const EMPTY: Self = Self {
        count: 0,
        finite: 0,
        last: 0.0,
        lowest: f32::INFINITY,
        highest: f32::NEG_INFINITY,
        mean: 0.0,
        m2: 0.0,
        squares: 0.0,
        peak: 0.0,
        crossings: 0,
        sign: 0,
        not_numbers: 0,
        infinite: 0,
        subnormal: 0,
        outside: 0,
    };

    fn hear(&mut self, values: &[f32], range: Option<(f32, f32)>) {
        for &value in values {
            self.count += 1;
            self.last = value;
            if value.is_nan() {
                self.not_numbers += 1;
                continue;
            }
            if value.is_infinite() {
                self.infinite += 1;
                continue;
            }
            if value != 0.0 && value.abs() < f32::MIN_POSITIVE {
                self.subnormal += 1;
            }
            if range.is_some_and(|(lowest, highest)| value < lowest || value > highest) {
                self.outside += 1;
            }
            self.finite += 1;
            self.lowest = self.lowest.min(value);
            self.highest = self.highest.max(value);
            self.peak = self.peak.max(value.abs());
            let x = f64::from(value);
            let delta = x - self.mean;
            self.mean += delta / self.finite as f64;
            self.m2 += delta * (x - self.mean);
            self.squares += x * x;
            let sign = if value > 0.0 {
                1
            } else if value < 0.0 {
                -1
            } else {
                0
            };
            if sign != 0 {
                if self.sign != 0 && sign != self.sign {
                    self.crossings += 1;
                }
                self.sign = sign;
            }
        }
    }

    /// What one of [`STATS`] is, by its place: its numbers, one or two.
    fn told(&self, stat: usize, rate: f32) -> (usize, [f32; 2]) {
        let none = f32::NAN;
        let over = |sum: f64| if self.finite == 0 { none } else { (sum / self.finite as f64) as f32 };
        let seconds = self.count as f32 / rate;
        match stat {
            0 => (1, [self.last, 0.0]),
            1 if self.finite == 0 => (2, [none, none]),
            1 => (2, [self.lowest, self.highest]),
            2 => (1, [if self.finite == 0 { none } else { self.mean as f32 }, 0.0]),
            3 => (1, [over(self.m2).sqrt(), 0.0]),
            4 => (1, [over(self.squares).sqrt(), 0.0]),
            5 => (1, [self.peak, 0.0]),
            6 => (2, [self.crossings as f32, if seconds > 0.0 { self.crossings as f32 / 2.0 / seconds } else { none }]),
            7 => (2, [seconds, self.count as f32]),
            8 => (2, [self.not_numbers as f32, self.infinite as f32]),
            _ => (2, [self.subnormal as f32, self.outside as f32]),
        }
    }
}

struct CodeVoice {
    /// The patch's number for the voice.
    number: usize,
    /// The spectrum's code and transforms, where there is a spectrum, and a stream for each
    /// channel of each output, port after port.
    spectrum: Option<Arc<Compiled>>,
    transforms: Option<Arc<Transforms>>,
    streams: Box<[Stream]>,
    /// Each watched variable's statistics, for each side, and what they are told as.
    stats: Box<[[Watch; 2]]>,
    watched: Box<[Watched]>,
    /// Samples since a watched variable was last told, how many between, which is next, and
    /// whether it is due.
    since: usize,
    period: usize,
    next: usize,
    due: bool,
    /// Where the inspector's reset was last heard to rest; not a number before it was.
    reset_seen: f32,
    code: Option<Arc<Compiled>>,
    /// Each side's memory.
    memory: Option<[Memory; 2]>,
    registers: Box<[f32]>,
    rate: f32,
    factor: Factor,
    /// Each input's halfbands up, and each output's down, for each side.
    raisers: Box<[[Raiser; 2]]>,
    lowerers: Box<[[Lowerer; 2]]>,
    /// The inputs at the code's rate, and what it gives there, [`SPAN`] for each.
    high_in: Box<[f32]>,
    high_out: Box<[f32]>,
    reset: CodeReset,
    /// Whether the code runs once for both channels.
    together: bool,
    forget: bool,
    /// Whether both sides of every input have been alike since the memory was last forgotten,
    /// so that the right side's memory is the left's.
    alike: bool,
}

impl CodeVoice {
    /// Every channel of every output through the spectrum, where there is one, the module's
    /// inputs held for each window as they are where it ends.
    fn spectra(&mut self, inputs: &VoiceInputs<'_>, outputs: &mut VoiceOutputs<'_>) {
        let (Some(spectrum), Some(transforms)) = (&self.spectrum, &self.transforms) else {
            return;
        };
        // The module's inputs, and then the channel.
        let held_count = spectrum.inputs() - 4;
        let rate = self.rate;
        for (stream_at, stream) in self.streams.iter_mut().enumerate() {
            let (port, channel) = (stream_at / 2, stream_at % 2);
            let written = outputs.channel(port, channel);
            for (j, sample) in written.iter_mut().enumerate() {
                let mut held = [0.0f32; 2 * MOST_VARIABLES + 1];
                for (input, value) in held.iter_mut().enumerate().take(held_count - 1) {
                    *value = inputs.channel(input, channel)[j];
                }
                held[held_count - 1] = channel as f32;
                *sample = stream.next(*sample, spectrum, transforms, &held[..held_count], rate);
            }
        }
    }

    /// One side over the span, into the outputs' channel `side`.
    fn run_side(&mut self, side: usize, inputs: &VoiceInputs<'_>, outputs: &mut VoiceOutputs<'_>) {
        let together = self.together;
        // Where the code's input or output `i` is: its port and channel, and its halfbands' side.
        let place = move |i: usize| if together { (i / 2, i % 2, 0) } else { (i, side, side) };
        let (Some(code), Some(memory)) = (&self.code, &mut self.memory) else {
            return;
        };
        let memory = &mut memory[side];
        let span = inputs.span();
        let times = self.factor.times();
        let each = SPAN / times;
        let rate = self.rate * times as f32;
        let mut from = 0;
        while from < span {
            let to = (from + each).min(span);
            let low = to - from;
            let high = low * times;
            for input in 0..code.inputs() {
                let (port, channel, halves) = place(input);
                let x = &inputs.channel(port, channel)[from..to];
                let raised = &mut self.high_in[input * SPAN..(input + 1) * SPAN];
                if times == 1 {
                    raised[..low].copy_from_slice(x);
                } else {
                    for (j, &sample) in x.iter().enumerate() {
                        self.raisers[input][halves].raise(self.factor, sample, &mut raised[j * times..(j + 1) * times]);
                    }
                }
            }
            {
                let mut ins: [&[f32]; 2 * MOST_VARIABLES] = [&[]; 2 * MOST_VARIABLES];
                for (input, place) in ins.iter_mut().enumerate().take(code.inputs()) {
                    *place = &self.high_in[input * SPAN..input * SPAN + high];
                }
                let mut outs: [&mut [f32]; 2 * MOST_VARIABLES] = std::array::from_fn(|_| Default::default());
                for (output, place) in self.high_out.chunks_mut(SPAN).enumerate() {
                    outs[output] = &mut place[..high];
                }
                code.run(&ins[..code.inputs()], &mut outs[..code.outputs()], high, rate, memory, &mut self.registers);
            }
            for (stats, watched) in self.stats.iter_mut().zip(self.watched.iter()) {
                let left = code.watched(&self.registers, watched.left, high);
                if together {
                    stats[0].hear(left, watched.range);
                    let right = watched.right.map_or(left, |right| code.watched(&self.registers, right, high));
                    stats[1].hear(right, watched.range);
                } else {
                    stats[side].hear(left, watched.range);
                }
            }
            for output in 0..code.outputs() {
                let made = &mut self.high_out[output * SPAN..(output + 1) * SPAN];
                let (port, channel, halves) = place(output);
                let written = &mut outputs.channel(port, channel)[from..to];
                if times == 1 {
                    written.copy_from_slice(&made[..low]);
                } else {
                    for (j, sample) in written.iter_mut().enumerate() {
                        *sample =
                            self.lowerers[output][halves].lower(self.factor, &mut made[j * times..(j + 1) * times]);
                    }
                }
            }
            from = to;
        }
    }
}

impl Voice for CodeVoice {
    /// One watched variable's statistics in turn, where one is due.
    fn report(&mut self, out: &mut dyn FnMut(crate::module::Report)) {
        if !self.due || self.watched.is_empty() {
            return;
        }
        self.due = false;
        let watch = self.next % self.watched.len();
        self.next = (watch + 1) % self.watched.len();
        let rate = self.rate * self.factor.times() as f32;
        let [left, right] = &self.stats[watch];
        for (stat, &reads) in self.watched[watch].reads.iter().enumerate() {
            let (values, l) = left.told(stat, rate);
            let (_, r) = right.told(stat, rate);
            out(crate::module::Report {
                voice: Some(self.number),
                at: 0,
                latest_only: true,
                // A global module plays on with no voice sounding, and is watched as it does.
                always: true,
                reads,
                values,
                left: l,
                right: r,
            });
        }
    }

    fn note_on(&mut self, first: bool) {
        self.forget |= match self.reset {
            CodeReset::EachNote => true,
            CodeReset::AllReleased => first,
            CodeReset::Never => false,
        };
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let Some(code) = self.code.clone() else {
            for port in 0..outputs.ports() {
                for channel in 0..2 {
                    outputs.channel(port, channel).fill(0.0);
                }
            }
            return;
        };
        if self.forget {
            self.forget = false;
            if let Some(memory) = &mut self.memory {
                memory[0].forget(&code);
                memory[1].forget(&code);
            }
            self.raisers.fill([Raiser::default(); 2]);
            self.lowerers.fill([Lowerer::default(); 2]);
            self.stats.fill([Watch::EMPTY; 2]);
            if let Some(spectrum) = &self.spectrum {
                for stream in self.streams.iter_mut() {
                    stream.forget(spectrum);
                }
            }
            self.alike = true;
        }
        // The inspector's reset set anew forgets its variable's statistics, or all for 0.
        let span = inputs.span();
        if span > 0 && !self.stats.is_empty() {
            // After the module's own inputs, which with the channels together are half the code's.
            let ports = if self.together { code.inputs() / 2 } else { code.inputs() };
            let reset = inputs.channel(ports, 0)[span - 1];
            if self.reset_seen.is_nan() {
                self.reset_seen = reset;
            } else if reset.to_bits() != self.reset_seen.to_bits() {
                self.reset_seen = reset;
                let variable = (reset.round() as i64).rem_euclid(64) as usize;
                for (stats, watched) in self.stats.iter_mut().zip(self.watched.iter()) {
                    if variable == 0 || watched.variable == variable {
                        *stats = [Watch::EMPTY; 2];
                    }
                }
            }
            self.since += span;
            if self.since >= self.period {
                self.since = 0;
                self.due = true;
            }
        }
        if self.together {
            self.run_side(0, &inputs, &mut outputs);
            self.spectra(&inputs, &mut outputs);
            return;
        }
        let alike_now = (0..code.inputs()).all(|input| {
            let [left, right] = inputs.stereo(input);
            crate::modules::same(left, right)
        });
        if self.alike && !alike_now {
            // The sides part: the right begins from where the left has been.
            if let Some([left, right]) = &mut self.memory {
                right.copy_from(left);
            }
            for pair in self.raisers.iter_mut() {
                pair[1] = pair[0];
            }
            for pair in self.lowerers.iter_mut() {
                pair[1] = pair[0];
            }
            self.alike = false;
        }
        if self.alike {
            self.run_side(0, &inputs, &mut outputs);
            for output in 0..code.outputs() {
                let [left, right] = outputs.stereo(output);
                right.copy_from_slice(left);
            }
            for stats in self.stats.iter_mut() {
                stats[1] = stats[0];
            }
        } else {
            self.run_side(0, &inputs, &mut outputs);
            self.run_side(1, &inputs, &mut outputs);
        }
        self.spectra(&inputs, &mut outputs);
    }
}
