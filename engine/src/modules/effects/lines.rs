//! What the effects made of delay lines share: the setting of seconds a line keeps and the
//! samples and bytes it takes, and the small arithmetic every line's loop needs.
//!
//! Each line is a calmsynth_dsp::line::Line, a power of two of samples at least the longest plus
//! four, read between samples by the Catmull-Rom cubic through the four samples about the delay:
//!
//! ```text
//! read(d):  w = floor(d), t = d - w;  p0..p3 the samples w - 1 .. w + 2 before the newest
//!           p1 + t/2 (p2 - p0 + t (2 p0 - 5 p1 + 4 p2 - p3 + t (3 (p1 - p2) + p3 - p0)))
//! ```
//!
//! which passes through every sample, so a whole delay reads the sample exactly. A delay is held
//! from 1 to what the line keeps, and NaN reads as 1. Pushed before it is read, a line's delay of
//! one is the sample before; read before it is pushed, as the echo's and supertap's loops are,
//! the shortest echo is two samples.

use calmsynth_dsp::line::Line;

use crate::document::EditError;
use crate::module::EngineConfig;
use crate::settings::{Setting, SettingChange, SettingValue};

/// The most seconds a delay or echo may be set to keep.
pub(crate) const LONGEST_KEPT: f64 = 30.0;

pub(crate) fn seconds_setting(name: &'static str, value: f64) -> Setting {
    Setting {
        category: "",
        name,
        value: SettingValue::Number {
            value,
            unit: "seconds",
        },
    }
}

/// A setting of seconds a line keeps, from a millisecond to [`LONGEST_KEPT`].
pub(crate) fn kept(change: &SettingChange) -> Result<f64, EditError> {
    match change.number()? {
        seconds if (0.001..=LONGEST_KEPT).contains(&seconds) => Ok(seconds),
        _ => Err(EditError::OutOfRange),
    }
}

/// Samples of `seconds` at the engine's rate, for a line's longest.
pub(crate) fn samples(seconds: f64, config: &EngineConfig) -> usize {
    (seconds * config.sample_rate).ceil().max(2.0) as usize
}

/// Bytes of two lines, one a channel, keeping `seconds`.
pub(crate) fn lines_memory(seconds: f64, config: &EngineConfig) -> usize {
    2 * Line::storage_len(samples(seconds, config)) * size_of::<f32>()
}

/// A sine of a phase in cycles, the same on every machine.
#[inline(always)]
pub(crate) fn sine(cycles: f64) -> f32 {
    libm::sin(std::f64::consts::TAU * cycles) as f32
}

/// dB to a factor; at or below -120 dB, nothing.
#[inline(always)]
pub(crate) fn from_decibels(decibels: f32) -> f32 {
    if decibels <= -120.0 || decibels.is_nan() {
        0.0
    } else {
        libm::powf(10.0, decibels / 20.0)
    }
}

/// A one-pole filter's coefficient for a cutoff: g / (1 + g) of the trapezoidal integrator, with
/// g = tan(pi f / rate).
#[inline(always)]
pub(crate) fn one_pole(hertz: f32, period: f32) -> f32 {
    let g = calmsynth_dsp::crossover::warped(hertz, period);
    g / (1.0 + g)
}
