//! What the reverbs ported from Surge XT share.

use crate::module::{Combines, Input};

/// The sound mixed with the wet sound by `mix`, held from 0 to 1.
#[inline(always)]
pub(super) fn mixed(dry: f32, wet: f32, mix: f32) -> f32 {
    let m = if mix.is_finite() { mix.clamp(0.0, 1.0) } else { 0.0 };
    dry * (1.0 - m) + wet * m
}

pub(super) fn seconds(name: &'static str, rest: f32, nudge: f32) -> Input {
    Input::parameter(name, rest, Combines::Adds)
        .unit("seconds")
        .depth(0.0, 1.0)
        .nudged_by(nudge)
}

pub(super) fn hertz(name: &'static str, rest: f32, lowest: f32, highest: f32) -> Input {
    Input::parameter(name, rest, Combines::Multiplies)
        .unit("Hz")
        .range(lowest, highest)
}
