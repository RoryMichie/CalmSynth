//! A module's settings: what about it is not an input, and so is not moved by anything connected,
//! but set by the player - an oscillator's shape, an envelope's times, which wavetable. Changing
//! one makes a new spec, which the patch puts in the old one's place, building the module anew.

use std::sync::Arc;

use calmsynth_dsp::wavetable::Wavetable;

use crate::document::EditError;

/// One setting of a module, as it stands.
#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    pub name: &'static str,
    pub value: SettingValue,
    /// The category the controller's tree shows it under, or empty for none, as an input's.
    pub category: &'static str,
}

impl Setting {
    /// The same setting, shown under a category in the controller's tree.
    pub fn in_category(self, category: &'static str) -> Self {
        Self { category, ..self }
    }
}

/// A setting's value, and what it may be.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingValue {
    /// A number, in the unit named: "seconds", "semitones", or nothing.
    Number { value: f64, unit: &'static str },
    /// A whole number from `least` to `most`.
    Whole { value: i64, least: i64, most: i64 },
    /// One of a list of options.
    Choice { chosen: usize, options: &'static [&'static str] },
    /// On or off.
    Switch(bool),
    /// A wavetable, by the name it was given.
    Table { name: String },
    /// A key of the keyboard, as MIDI numbers keys, spoken by its name ("C 4" for 60); set by
    /// [`SettingChange::Whole`].
    Key { value: u8 },
    /// A sample, by its file's name; whether its audio is missing, having been found neither
    /// through the controller nor at its path; whether it was found changed since the patch was
    /// saved, by its hash; and its paths, absolute and within the controller's sample folder,
    /// for the controller to find it by.
    Sample { name: String, missing: bool, changed: bool, absolute: Option<String>, relative: Option<String> },
    /// A formula, as the player typed it, and what it is a formula of.
    Formula { text: String, about: FormulaAbout },
    /// Words of the player's: a flow's control's label, category, or description.
    Text { text: String },
    /// The code module's code, as the player typed it; why it does not compile with the
    /// variables as they now stand, where it does not; and every conversion of units compiling
    /// made, by line, where it does.
    Code { text: String, problem: Option<String>, conversions: Vec<String> },
}

/// What a formula setting is a formula of, which says what it may name and how many values
/// are worked out of it for the engine, which knows no formulas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormulaAbout {
    /// The curve of an MSEG's segment, of `t` from 0 to 1 along it: its value at
    /// [`calmsynth_dsp::mseg::TABLE`] + 1 places, evenly from the start to the end.
    Curve,
    /// Where a resonator's modes are, of `n`, the mode's number from 1: each mode's frequency
    /// as a multiple of the pitch, for every `n` up to [`calmsynth_dsp::modal::MOST_MODES`].
    ModeRatio,
    /// How strongly each of a resonator's modes sounds, of `n` likewise: 1 as it is.
    ModeLevel,
    /// A function module's function of its input, `x`: its value at twice
    /// [`calmsynth_dsp::mseg::TABLE`] + 1 places, evenly from -1 to 1, whatever the module's
    /// range, which is applied by the module; a place where it is not a number is kept so.
    Function,
    /// An autostack's function of `k`, the copy, `m`, the member, each from 1, and `n`, how many
    /// copies there are: its value for every count up to
    /// [`MOST_COPIES`](crate::grouped::MOST_COPIES), within each every member up to
    /// [`MOST_MEMBERS`](crate::grouped::MOST_MEMBERS), and within each every copy up to the most.
    Copies,
}

impl FormulaAbout {
    /// How many values the engine is handed for a formula of this kind.
    pub fn places(self) -> usize {
        match self {
            Self::Curve => calmsynth_dsp::mseg::TABLE + 1,
            Self::ModeRatio | Self::ModeLevel => calmsynth_dsp::modal::MOST_MODES,
            Self::Function => 2 * calmsynth_dsp::mseg::TABLE + 1,
            Self::Copies => crate::grouped::MOST_COPIES * crate::grouped::MOST_MEMBERS * crate::grouped::MOST_COPIES,
        }
    }
}

/// A new value for a setting.
#[derive(Clone, Debug)]
pub enum SettingChange {
    Number(f64),
    Whole(i64),
    Choice(usize),
    Switch(bool),
    /// A wavetable and the name to call it by.
    Table(Arc<Wavetable>, String),
    /// A sample.
    Sample(crate::samples::SampleChange),
    /// A formula, worked out already, off the audio thread and outside the engine, which knows
    /// no formulas: its value at as many places as the setting's [`FormulaAbout::places`], for a
    /// curve evenly from the start of a segment to its end, for a resonator's modes at each
    /// mode's number from 1, and for a function evenly from -1 to 1; and the formula as it was
    /// typed.
    Formula(Arc<[f32]>, String),
    /// A function's formula as a program for the audio thread as well (calmsynth_dsp::program),
    /// made where the table is: for a function whose input runs over any range, or that has a
    /// memory its formula hears, neither of which a table can be.
    Program(Arc<calmsynth_dsp::program::Program>, Arc<[f32]>, String),
    /// Words.
    Text(String),
    /// Code as it was typed, and what was made of it off the audio thread and outside the
    /// engine, which knows no languages: the code to run, or why there is none; or nothing yet,
    /// where it is still to be compiled, as a patch's code is until its variables are loaded.
    Code {
        text: String,
        compiled: Option<Result<CompiledCode, String>>,
    },
}

/// Code as it was compiled: what the audio thread runs, and every conversion of units made, by
/// line, "line 2: level, in db, taken as its gain".
#[derive(Clone, Debug)]
pub struct CompiledCode {
    pub code: Arc<calmsynth_dsp::code::Code>,
    pub conversions: Arc<[String]>,
    /// The spectrum's code, run on every window's bins, where there is any.
    pub spectrum: Option<Arc<calmsynth_dsp::code::Code>>,
}

/// How the wavetable editor reads a module's table: as waves an oscillator plays, as filter
/// responses, harmonic h the gain at h / the cutoff harmonic times the cutoff (the filter table),
/// or as curves from input to output (the shaper table).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableReads {
    Wave,
    Response,
    Curve,
}

/// A change to the parts a module has so many of, by a setting: an MSEG's points (Rory, 2
/// October 2026). Each names a part by its place, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reshape {
    /// A new part after this one, halfway along it.
    Split(usize),
    /// This part taken out.
    Remove(usize),
    /// As [`Reshape::Split`], of the parts the other way round, what a port's `across` names: a
    /// superfilter's snapshots, where its parts are its filters.
    SplitAcross(usize),
    /// As [`Reshape::Remove`], of the parts the other way round.
    RemoveAcross(usize),
}

impl SettingChange {
    pub(crate) fn number(&self) -> Result<f64, EditError> {
        match self {
            Self::Number(value) => Ok(*value),
            _ => Err(EditError::WrongKindOfValue),
        }
    }

    pub(crate) fn whole(&self, least: i64, most: i64) -> Result<i64, EditError> {
        match self {
            Self::Whole(value) if (least..=most).contains(value) => Ok(*value),
            Self::Whole(_) => Err(EditError::OutOfRange),
            _ => Err(EditError::WrongKindOfValue),
        }
    }

    pub(crate) fn text(&self) -> Result<&str, EditError> {
        match self {
            Self::Text(text) => Ok(text),
            _ => Err(EditError::WrongKindOfValue),
        }
    }

    pub(crate) fn switch(&self) -> Result<bool, EditError> {
        match self {
            Self::Switch(on) => Ok(*on),
            _ => Err(EditError::WrongKindOfValue),
        }
    }

    pub(crate) fn choice(&self, options: &[&str]) -> Result<usize, EditError> {
        match self {
            Self::Choice(chosen) if *chosen < options.len() => Ok(*chosen),
            Self::Choice(_) => Err(EditError::OutOfRange),
            _ => Err(EditError::WrongKindOfValue),
        }
    }
}

/// Settings as they are written in a module's spec, for the three kinds of option list the
/// modules share.
pub(crate) mod options {
    pub const SHAPES: &[&str] = &["sine", "triangle", "saw", "square"];
    pub const RETRIGGERS: &[&str] = &["every note", "first note"];
    /// An oscillator's retriggers, which may also run free.
    pub const OSCILLATOR_RETRIGGERS: &[&str] = &["free running", "every note", "first note", "every trigger"];
    /// A sampler's or granulator's retriggers, which begin with a note or with a trigger.
    pub const SOURCE_RETRIGGERS: &[&str] = &["every note", "first note", "every trigger"];
    pub const COLOURS: &[&str] = &["white", "pink", "brown"];
    pub const HOLD_SOURCES: &[&str] = &["random", "input"];
    pub const ENVELOPE_MODES: &[&str] = &["gated", "one-shot", "looping"];
    /// Whether an envelope's decay or release is timed as all of it, as a fall of 60 dB, or as
    /// all of a fall from full, of which a shorter fall lasts its share.
    pub const STAGE_SHAPES: &[&str] = &["timed", "exponential", "timed from full"];
    /// Whether a sampler plays its sample once or loops it.
    pub const SAMPLE_MODES: &[&str] = &["one-shot", "loop"];
    /// How a sampler reads between its sample's frames: through a sinc, clean at any speed, or
    /// in a line or a cubic between the frames about it, as simpler samplers do.
    pub const SAMPLE_READINGS: &[&str] = &["sinc", "line", "cubic"];
    pub const MATH_OPERATORS: &[&str] = &["min", "max", "difference", "absolute value", "crossfade"];
    /// How a map looks its input up among its entries, in the order of modules::Lookup.
    pub const LOOKUPS: &[&str] = &["nearest", "step", "linear"];
    pub const LOGIC_OPERATORS: &[&str] = &["and", "or", "xor", "a"];
    pub const PROBE_READS: &[&str] = &["value", "mean", "range", "peak", "RMS", "note", "frequency"];
    pub const PROBE_WHENS: &[&str] = &["once", "every interval", "at trigger"];
    pub const DISTORTIONS: &[&str] = &[
        "soft",
        "hard",
        "fold",
        "lopsided",
        "tube",
        "soft knee",
        "diode",
        "diode sine",
        "linear fold",
        "sine fold",
        "zero square",
        "asymmetric",
        "rectify",
        "sine shaper",
        "stomp box",
        "tape",
    ];
    /// A tube's mouth, in the order of calmsynth_dsp::tube::Mouth.
    pub const MOUTHS: &[&str] = &["closed", "open"];
    /// What a breath blows with, in the order of modules::BreathKind.
    pub const BREATHS: &[&str] = &["reed", "jet"];
    /// How a mallet's blow is given, in the order of calmsynth_dsp::mallet::BlowShape.
    pub const BLOWS: &[&str] = &["round", "felt"];
    /// The instrument kit's exciters, and what every note of it is heard through.
    pub const EXCITERS: &[&str] = &["felt hammer", "round hammer", "pluck", "bow", "reed", "jet"];
    pub const PARTS: &[&str] = &["strings", "bar", "tine", "membrane", "plate", "modal string", "closed tube", "bore"];
    pub const BODIES: &[&str] = &["plate", "none", "board"];
    pub const INSTRUMENTS: &[&str] = &["piano", "marimba", "clarinet", "flute", "pan flute", "bowed string"];
    /// Where the grand piano kit's microphones stand, in the order of calmsynth_dsp::piano::bank::MICROPHONES.
    pub const PIANO_MICROPHONES: &[&str] = &["player", "close", "wide", "audience"];
    /// What a resonator is, in the order of modules::ResonatorKind.
    pub const RESONATOR_KINDS: &[&str] = &["bar", "tine", "membrane", "plate", "string", "closed tube", "formula"];
    pub const EQ_BANDS: &[&str] = &["bell", "low shelf", "high shelf"];
    pub const PASSES: &[&str] = &["low pass", "high pass"];
    pub const DIODE_RESPONSES: &[&str] = &["6 dB", "12 dB", "18 dB", "24 dB"];
    pub const OVERSAMPLING: &[&str] = &["none", "2 times", "4 times", "8 times"];
    pub const CODE_KINDS: &[&str] = &["input", "state", "output"];
    pub const CODE_TYPES: &[&str] = &[
        "number",
        "history",
        "delay line",
        "phase",
        "smoothed",
        "array",
        "clamped",
        "wrapped",
        "folded",
        "saturated",
        "whole",
        "slewed",
        "decaying",
        "timer",
        "integrated",
        "differentiated",
        "trigger",
        "noise",
        "measured",
        "complex",
    ];
    /// What a code array's places are, in the order of calmsynth-wavetables' code::Element.
    pub const CODE_ELEMENTS: &[&str] =
        &["number", "phase", "clamped", "wrapped", "folded", "saturated", "whole", "smoothed", "slewed"];
    /// What a measured code variable measures, in the order of calmsynth-wavetables'
    /// code::Measuring.
    pub const CODE_STATISTICS: &[&str] = &["mean", "rms", "minimum", "maximum", "peak"];
    /// Which way a trigger fires, in the order of calmsynth-wavetables' code::Edge.
    pub const CODE_EDGES: &[&str] = &["rising", "falling", "either"];
    /// What noise is drawn from, in the order of calmsynth-wavetables' code::Distribution.
    pub const CODE_DISTRIBUTIONS: &[&str] = &["uniform", "gaussian", "pink", "brown", "walk"];
    /// A saturated code variable's curves, in the order of calmsynth-wavetables' code::Curve.
    pub const CODE_CURVES: &[&str] = &["tanh", "cubic", "sine", "hard"];
    /// A whole code variable's roundings, in the order of calmsynth-wavetables' code::Rounding.
    pub const CODE_ROUNDINGS: &[&str] = &["nearest", "down", "up", "towards zero"];
    pub const CODE_CHANNELS: &[&str] = &["apart", "together"];
    pub const SPECTRUM_WINDOWS: &[&str] = &["256", "512", "1024", "2048", "4096", "8192", "16384", "32768"];
    pub const SPECTRUM_OVERLAPS: &[&str] = &["4", "8", "16"];
    pub const SPECTRUM_SECTIONS: &[&str] = &["bins", "bands"];
    pub const SPECTRUM_BANDS: &[&str] = &["1", "2", "3", "4", "6", "8", "12", "24"];
    pub const CODE_INTERPOLATIONS: &[&str] = &["none", "linear", "cubic"];
    pub const CODE_RESETS: &[&str] = &["each note", "all notes released", "never"];
    pub const CODE_UNITS: &[&str] = &[
        "none",
        "hz",
        "seconds",
        "samples",
        "db",
        "gain",
        "semitones",
        "cycles",
        "radians",
        "metres",
        "metres per second",
    ];
    pub const CODE_RANGES: &[&str] = &["-1 to 1", "0 to 1"];
    pub const SPLITS: &[&str] = &["exact", "Linkwitz-Riley", "linear phase"];
    /// What a supertap's taps read from, in the order of modules::Tape.
    pub const TAPES: &[&str] = &["separate", "one tape"];
    /// A supertap tap's filters: its low and high cuts, or a band between them.
    pub const TAP_FILTERS: &[&str] = &["cuts", "band"];
    pub const SUPERFILTER_RESPONSES: &[&str] = &["bell", "low shelf", "high shelf", "comb", "vowel"];
    pub const FILTER_TABLE_PHASES: &[&str] = &["minimum", "linear", "original", "raw"];
    pub const OVERFLOWS: &[&str] = &["repeat", "hold", "mirror"];
    /// What the note's order counts.
    pub const ORDER_COUNTS: &[&str] = &["held keys", "sounding voices"];
    /// An MSEG's curves, in the order of modules::MsegCurve: REAPER's names for the shapes of
    /// an envelope's points, where it has them, and in its order.
    pub const MSEG_CURVES: &[&str] =
        &["linear", "square", "slow start/end", "fast start", "fast end", "curved", "steps", "formula"];
    pub const MSEG_MODES: &[&str] = &["loop", "oneshot"];
    /// What an MSEG's levels run between, which is what it declares as its lowest and highest.
    pub const MSEG_RANGES: &[&str] = &["-1 to 1", "0 to 1"];
    pub const FUNCTION_RANGES: &[&str] = &["-1 to 1", "0 to 1", "any"];
    /// What a macro gives out over the host's travel: 0 to 1, or -1 to 1 with its centre at 0.
    pub const MACRO_RANGES: &[&str] = &["0 to 1", "-1 to 1"];
    pub const FUNCTION_MEMORIES: &[&str] = &["off", "max", "min", "formula"];
    pub const FUNCTION_RESETS: &[&str] = &["each note", "all notes released", "reset input"];
    /// The FM kit's waves, the TX81Z's eight, in the order of modules::FmWave.
    pub const FM_WAVES: &[&str] = &[
        "sine",
        "sine squared",
        "half sine",
        "half sine squared",
        "double sine",
        "double sine squared",
        "double bumps",
        "double bumps squared",
        "saw",
        "square",
        "quarter pulse",
        "tenth pulse",
        "organ",
        "full organ",
        "Shepard",
    ];
    /// The FM kit's laws: its own, or the DX7's.
    pub const FM_LAWS: &[&str] = &["free", "DX7"];
    pub const PROBE_VOICES: &[&str] = &["latest note", "every voice"];
    /// The sample interleaver's smoothing of its turns.
    /// The filter wheel's kinds of filter, in the order of modules::WheelKind.
    pub const WHEEL_KINDS: &[&str] =
        &["low pass", "band pass", "high pass", "notch", "peak", "comb", "negative comb", "vowel"];
    pub const INTERLEAVER_SMOOTHING: &[&str] = &["off", "polyBLEP", "fade"];
    pub const ALTERNATOR_ORDERS: &[&str] = &["in turn", "at random"];
    /// What the note timing gives of what the host's score says of a note.
    pub const NOTE_TIMINGS: &[&str] = &["length", "position in song", "position in section", "time until next note"];
    pub const RESPONSES: &[&str] =
        &["low pass", "band pass", "high pass", "notch", "peak", "low pass 6 dB", "high pass 6 dB"];
    /// The part a mid side processor has its modules work on.
    pub const MID_SIDE: &[&str] = &["mid", "side", "both"];
    /// How steep a band reject's edges are: the poles of the low pass it is made from.
    pub const BAND_REJECT_SLOPES: &[&str] = &["6 dB", "12 dB", "24 dB"];
    /// How a filter clasp's low pass and high pass are joined, in the order of
    /// calmsynth_dsp::clasp::Wiring.
    pub const CLASP_WIRINGS: &[&str] = &["side by side", "in a row"];
    /// Where an Ultracomb's combs lie, how they move, and the signs they are added up with, in
    /// the order of calmsynth_dsp::ultracomb's Pattern, Motion, and Signs.
    pub const ULTRACOMB_PATTERNS: &[&str] = &["scattered", "even", "geometric", "harmonic"];
    pub const ULTRACOMB_MOTIONS: &[&str] = &["drift", "sines", "wave", "sweep", "still"];
    pub const ULTRACOMB_SIGNS: &[&str] = &["alternating", "same"];
    /// The spectral waves' modes, in the order of calmsynth_dsp::spectral_waves::Mode.
    pub const SPECTRAL_WAVES_MODES: &[&str] = &["pan wave", "shimmer", "phaser", "flanger", "chorus", "water"];
    pub const CHAMBERLIN_RESPONSES: &[&str] = &[
        "low pass",
        "band pass",
        "high pass",
        "notch",
        "peak",
        "low pass 6 dB",
        "high pass 6 dB",
        "low band high",
        "low peak high",
        "low notch high",
        "band peak notch",
        "add bass",
        "low shelf",
        "bell",
        "high shelf",
        "low shelf 6 dB",
        "high shelf 6 dB",
    ];
    pub const DIGITAL_LADDER_RESPONSES: &[&str] =
        &["low pass 6 dB", "low pass 12 dB", "low pass 18 dB", "low pass 24 dB"];
    pub const COMB_LOOP_FILTERS: &[&str] = &["none", "low pass", "high pass", "both"];
    pub const PHASER_STAGES: &[&str] = &["2", "4", "6", "8"];
    pub const RINGS: &[&str] = &["one", "two"];
    pub const DISTORTED_COMB_LINES: &[&str] = &["nested", "filtered"];
    pub const DISTORTED_COMB_RESPONSES: &[&str] = &["low pass", "band pass"];
    pub const VOWEL_TABLES: &[&str] = &["sung", "spoken", "shifted"];
    pub const COMB_REVERB_FORMS: &[&str] = &["combs and allpasses", "combs", "allpasses"];
    pub const COMB_FORMS: &[&str] = &["rings", "flange"];
    pub const LADDER_RESPONSES: &[&str] =
        &["low pass 24 dB", "low pass 12 dB", "band pass", "high pass", "low pass 6 dB", "low pass 18 dB"];
    pub const PHASE_WARPS: &[&str] = &[
        "none",
        "sync",
        "formant",
        "quantize",
        "bend",
        "squeeze",
        "pulse width",
        "half curves",
        "midpoint",
        "mirror",
        "front pulse",
        "steps",
        "flip",
        "sync at start",
        "sync tapered",
        "sync windowed",
        "remap once",
        "remap twice",
        "remap three times",
        "remap four times",
    ];
    /// A wavetable oscillator's quality: how finely the harmonics its waves keep follow the pitch.
    pub const QUALITIES: &[&str] =
        &["exact", "sixteenth octave steps", "eighth octave steps", "quarter octave steps", "aliased"];
    pub const FRAME_INTERPOLATIONS: &[&str] =
        &["crossfade", "audio-rate crossfade", "smoothed step", "instant step", "spectral", "sweep", "audio-rate step"];
    pub const SYNC_MODES: &[&str] = &["off", "hard", "reverse", "window"];
    /// Whether a jump is smoothed over the sample either side: an oscillator's or an MSEG's
    /// edges, or a wavetable oscillator's sync.
    pub const SMOOTHINGS: &[&str] = &["smooth", "none"];
    pub const RANDOM_SEEDS: &[&str] = &["by note", "by time"];
    /// Where the notes' random values begin: the patch's seed, or the clock.
    pub const NOTE_SEEDS: &[&str] = &["fixed", "by time"];
    /// The highest seed a player may give.
    pub const MOST_SEED: f64 = 1_000_000.0;
    /// How a unison's copies are placed between the channels: Vital's or Serum's.
    pub const SPREAD_MODES: &[&str] = &["sides", "spaced"];
    pub const BLEND_LAWS: &[&str] = &["even", "rising"];
    /// Where the warp and frame spreads move a unison's copies: by each copy's place in pitch,
    /// or as Serum's Uni Warp and Uni WTPos do.
    pub const SPREAD_LAWS: &[&str] = &["by place", "Serum's"];
    /// How a unison's copies are placed in pitch towards the outermost: by Vital's curve, or as
    /// one of Serum's unison modes, its linear being Vital's curve at 0.
    pub const DETUNE_LAWS: &[&str] =
        &["by the detune curve", "super", "towards the middle", "towards the edges", "scattered"];
    pub const SPECTRAL_WARPS: &[&str] = &[
        "none",
        "vocode",
        "formant scale",
        "harmonic stretch",
        "inharmonic stretch",
        "smear",
        "random amplitudes",
        "low pass",
        "high pass",
        "phase disperse",
        "skew",
    ];
}
