//! What Surge XT's three reverbs share, the classic, lush, and spring reverbs: their mix and the
//! shapes of their seconds and hertz inputs. Each is a port of an sst-effects reverb in dsp
//! (calmsynth_dsp::reverb1, reverb2, and spring), with its controls in natural units where Surge's
//! are not: seconds for its powers of two, hertz for its semitones from 440, multipliers for its
//! decibels of width.

use crate::module::{Combines, Input};

/// The sound mixed with the wet sound by `mix`, held from 0 to 1, as Surge's spring reverb holds
/// it.
#[inline(always)]
pub(super) fn mixed(dry: f32, wet: f32, mix: f32) -> f32 {
    let m = if mix.is_finite() { mix.clamp(0.0, 1.0) } else { 0.0 };
    dry * (1.0 - m) + wet * m
}

/// The sound mixed with the wet sound by `mix` as it comes, modulated past 0 to 1, as Surge's
/// classic and lush reverbs take it (past 1 the dry is taken out of phase, below 0 the wet); for
/// safety alone held to 8 either way.
#[inline(always)]
pub(super) fn mixed_past(dry: f32, wet: f32, mix: f32) -> f32 {
    let m = if mix.is_finite() { mix.clamp(-8.0, 8.0) } else { 0.0 };
    dry * (1.0 - m) + wet * m
}

/// An input in seconds, adding, its depth reaching a second.
pub(super) fn seconds(name: &'static str, rest: f32, nudge: f32) -> Input {
    Input::parameter(name, rest, Combines::Adds).unit("seconds").depth(0.0, 1.0).nudged_by(nudge)
}

/// An input in hertz from `lowest` to `highest`, multiplying.
pub(super) fn hertz(name: &'static str, rest: f32, lowest: f32, highest: f32) -> Input {
    Input::parameter(name, rest, Combines::Multiplies).unit("Hz").range(lowest, highest)
}
