//! Ports the SXT mid-side tool, frequency shifter, and ring modulator share: Surge's mix, its
//! audible frequencies in hertz, and its decibels.

use crate::module::{Combines, Input};

/// A frequency in hertz across Surge's audible range, 13.75 Hz to 25,087.71 Hz (-60 to 70
/// semitones from 440 Hz), multiplying.
pub(crate) fn audible(name: &'static str, rest: f32) -> Input {
    Input::parameter(name, rest, Combines::Multiplies).unit("Hz").range(13.75, 25_087.707)
}

/// A gain in decibels from `lowest` to `highest`, adding.
pub(crate) fn decibels(name: &'static str, rest: f32, lowest: f32, highest: f32) -> Input {
    Input::parameter(name, rest, Combines::Adds).unit("dB").range(lowest, highest).nudged_by(1.0)
}

/// A mix from 0 to 1, adding.
pub(crate) fn mix(rest: f32) -> Input {
    Input::parameter("mix", rest, Combines::Adds).range(0.0, 1.0)
}
