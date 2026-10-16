//! Flows (docs/engine/flows.md): the flow, the control, and the morph. Shared within: the units a
//! control or a morph's target may be in.

mod control;
mod flow;
mod morph;

pub use control::{CHOICE_FADE_SECONDS, Control, ControlType, Distribution, MOST_OPTIONS};
pub use flow::Flow;
pub use morph::{MOST_SNAPSHOTS, MOST_TARGETS, Morph, MorphSpace, MorphTarget};

/// The units a control or a morph's target may be in, as the player chooses them; "none" is a
/// plain number.
pub const UNITS: &[&str] = &[
    "none",
    "Hz",
    "seconds",
    "milliseconds",
    "semitones",
    "dB",
    "cycles",
    "octaves",
    "times",
];

/// A unit of [`UNITS`] as an input says it, "" for none.
fn unit_words(unit: usize) -> &'static str {
    match UNITS.get(unit) {
        Some(&"none") | None => "",
        Some(words) => words,
    }
}

/// Whether a value in this unit is best moved between in equal ratios rather than equal steps:
/// a frequency, a time, a multiplier.
pub fn unit_is_exponential(unit: &str) -> bool {
    matches!(unit, "Hz" | "seconds" | "milliseconds" | "times")
}

/// The place in [`UNITS`] of a unit as an input says it, or none's where it is not there.
pub fn unit_index(unit: &str) -> usize {
    match unit {
        "" => 0,
        _ => UNITS.iter().position(|&each| each == unit).unwrap_or(0),
    }
}
