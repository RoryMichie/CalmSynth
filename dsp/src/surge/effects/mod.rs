//! Surge XT's effects that are not reverbs, delays, or modulation effects, each ported from its
//! own file in Surge's source (GPL-3.0-or-later; CREDITS.md, section 1) and each a module of its
//! own in engine/src/modules/surge/. What they share is in [`fx`](super::fx). Each runs at the
//! host's rate in Surge's blocks of 32, counted inside itself so that it is the same whatever
//! blocks the host uses, with its controls worked out at each block's start.
pub mod ms_tool;
pub mod frequency_shifter;
pub mod ring_modulator;

pub mod chow;
pub mod chowdsp;
pub mod tape;
pub mod resonator;
pub mod combulator;

pub mod vocoder;
pub mod convolution;
