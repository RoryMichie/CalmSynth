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
    Choice {
        chosen: usize,
        options: &'static [&'static str],
    },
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
    Sample {
        name: String,
        missing: bool,
        changed: bool,
        absolute: Option<String>,
        relative: Option<String>,
    },
    /// A formula, as the player typed it: the curve of an MSEG's segment.
    Formula { text: String },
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
    /// A formula for a curve, worked out already, off the audio thread and outside the engine,
    /// which knows no formulas: its value at [`calmsynth_dsp::mseg::TABLE`] + 1 places, evenly
    /// from the start of a segment to its end; and the formula as it was typed.
    Formula(Arc<[f32]>, String),
}

/// A change to the parts a module has so many of, by a setting: an MSEG's points (Rory, 2
/// October 2026). Each names a part by its place, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reshape {
    /// A new part after this one, halfway along it.
    Split(usize),
    /// This part taken out.
    Remove(usize),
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
    pub const OSCILLATOR_RETRIGGERS: &[&str] = &["free running", "every note", "first note"];
    pub const COLOURS: &[&str] = &["white", "pink", "brown"];
    pub const HOLD_SOURCES: &[&str] = &["random", "input"];
    pub const ENVELOPE_MODES: &[&str] = &["gated", "one-shot", "looping"];
    /// Whether an envelope's decay or release is timed as all of it or as a fall of 60 dB.
    pub const STAGE_SHAPES: &[&str] = &["timed", "exponential"];
    /// Whether a sampler plays its sample once or loops it.
    pub const SAMPLE_MODES: &[&str] = &["one-shot", "loop"];
    pub const MATH_OPERATORS: &[&str] =
        &["min", "max", "difference", "absolute value", "crossfade"];
    pub const LOGIC_OPERATORS: &[&str] = &["and", "or", "xor", "a"];
    pub const PROBE_READS: &[&str] =
        &["value", "mean", "range", "peak", "RMS", "note", "frequency"];
    pub const PROBE_WHENS: &[&str] = &["once", "every interval", "at trigger"];
    pub const DISTORTIONS: &[&str] = &["soft", "hard", "fold", "lopsided"];
    pub const EQ_BANDS: &[&str] = &["bell", "low shelf", "high shelf"];
    pub const PASSES: &[&str] = &["low pass", "high pass"];
    pub const DIODE_RESPONSES: &[&str] = &["6 dB", "12 dB", "18 dB", "24 dB"];
    pub const OVERSAMPLING: &[&str] = &["none", "2 times", "4 times", "8 times"];
    pub const SPLITS: &[&str] = &["exact", "Linkwitz-Riley", "linear phase"];
    /// An MSEG's curves, in the order of modules::MsegCurve: REAPER's names for the shapes of
    /// an envelope's points, where it has them, and in its order.
    pub const MSEG_CURVES: &[&str] = &[
        "linear",
        "square",
        "slow start/end",
        "fast start",
        "fast end",
        "curved",
        "steps",
        "formula",
    ];
    pub const MSEG_MODES: &[&str] = &["loop", "oneshot"];
    /// What an MSEG's levels run between, which is what it declares as its lowest and highest.
    pub const MSEG_RANGES: &[&str] = &["-1 to 1", "0 to 1"];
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
    ];
    pub const PROBE_VOICES: &[&str] = &["latest note", "every voice"];
    pub const ALTERNATOR_ORDERS: &[&str] = &["in turn", "at random"];
    pub const RESPONSES: &[&str] = &["low pass", "band pass", "high pass", "notch", "peak"];
    pub const LADDER_RESPONSES: &[&str] =
        &["low pass 24 dB", "low pass 12 dB", "band pass", "high pass"];
    pub const PHASE_WARPS: &[&str] = &[
        "none",
        "sync",
        "formant",
        "quantize",
        "bend",
        "squeeze",
        "pulse width",
    ];
    /// A wavetable oscillator's quality: how finely the harmonics its waves keep follow the pitch.
    pub const QUALITIES: &[&str] = &[
        "exact",
        "sixteenth octave steps",
        "eighth octave steps",
        "quarter octave steps",
    ];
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
