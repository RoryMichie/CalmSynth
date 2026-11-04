//! Ports and settings the SXT sine, FM2, FM3, and S&H noise oscillators share with one another
//! and, in their units, with the SXT classic oscillator.

use crate::module::{Combines, Input};

/// The feedback's deform type in Surge's Sine, FM2, and FM3: the last output fed back, or the
/// mean of the last two (Surge's "Vintage FM").
pub(crate) const FEEDBACK_TYPES: &[&str] = &["Surge", "vintage FM"];

/// A low or high cut in hertz, as far as Surge's audible frequencies reach, 13.75 Hz to
/// 25,087.71 Hz (-60 to 70 semitones from 440 Hz).
pub(crate) fn cut_input(name: &'static str, rest: f32) -> Input {
    Input::parameter(name, rest, Combines::Adds).unit("Hz").range(13.75, 25_087.707).depth(0.0, 1000.0).nudged_by(50.0)
}

/// The unison detune, in cents or in hertz, as the SXT classic oscillator has it.
pub(crate) fn detune_input(rest: f32, absolute: bool) -> Input {
    if absolute {
        Input::parameter("unison detune", rest, Combines::Adds).unit("hertz").range(0.0, 192.0).nudged_by(0.5)
    } else {
        Input::parameter("unison detune", rest, Combines::Adds).unit("cents").range(0.0, 1200.0).nudged_by(1.0)
    }
}

/// The unison detune in Surge's units: semitones, or sixteenths of a hertz where absolute.
pub(crate) fn surge_detune(detune: f32, absolute: bool) -> f32 {
    if absolute { detune / 16.0 } else { detune / 100.0 }
}
