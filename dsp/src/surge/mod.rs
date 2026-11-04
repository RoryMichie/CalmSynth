//! Surge XT's oscillators and what they share, ported from Surge's source (GPL-3.0-or-later;
//! CREDITS.md, section 1; docs/surge.md). Each oscillator is a file of its own; this one holds the
//! pieces Surge keeps in SurgeStorage and sst-basic-blocks for all of them:
//!
//! * its block: Surge works out its controls once every 32 samples at the host's rate, and its
//!   oscillators run at twice that rate, 64 samples a block;
//! * its pitch: notes as Surge numbers them, 0 at 8.1758 Hz and 69 at 440, and the ratio of a note
//!   to note 0, `note_to_pitch`, as Surge's table has it in equal temperament (which it reads
//!   between entries closely enough that 2^(n / 12) is the same to a few parts in ten million);
//! * its windowed sinc (tables.rs), its smoothers (common.rs), and its drift, unison, and
//!   character filter (common.rs).

pub mod alias;
pub mod analog_filters;
pub mod blocks;
pub mod bonsai;
pub mod chorus;
pub mod classic;
pub mod comb;
pub mod common;
pub mod conditioner;
pub mod cytomic;
pub mod delay;
pub mod distortion;
pub mod effects;
pub mod ensemble;
pub mod envelope;
pub mod exciter;
pub mod filter;
pub mod filter_block;
pub mod filter_types;
pub mod filter_unit;
pub mod flanger;
pub mod floaty_delay;
pub mod fm2;
pub mod fm3;
pub mod fx;
pub mod fx_modulated;
pub mod fx_tone;
pub mod ladders;
pub mod lanczos;
pub mod lfo;
pub mod modern;
pub mod mseg;
pub mod neuron;
pub mod obxd;
pub mod parametric_eq;
pub mod phaser;
pub mod rotary;
pub mod sample_hold;
pub mod scene_waveshaper;
pub mod sine;
pub mod string;
pub mod table;
pub mod tables;
pub mod treemonster;
pub mod tripole;
pub mod twist;
pub mod warp;
pub mod waveshaper_effect;
pub mod waveshapers;
pub mod wavetable;
pub mod window;
// The scene's combinators, noise, and low cut.
pub mod combinator;
pub mod low_cut;
pub mod noise;

/// Samples a block at the host's rate, Surge's BLOCK_SIZE.
pub const BLOCK: usize = 32;
/// Samples a block at the oscillators' rate, twice the host's: Surge's BLOCK_SIZE_OS.
pub const BLOCK_OS: usize = 2 * BLOCK;
/// The most unison voices an oscillator has.
pub const MOST_UNISON: usize = 16;
/// The frequency of note 0, in hertz.
pub const NOTE_ZERO_HERTZ: f64 = 8.175_798_915;

/// The ratio of note `x`'s frequency to note 0's, Surge's `note_to_pitch` in equal temperament,
/// held where Surge's table is, 256 notes either side of 0.
#[inline]
pub fn note_to_pitch(x: f32) -> f32 {
    libm::exp2f(x.clamp(-256.0 + 1e-4, 256.0 - 1e-4) / 12.0)
}

/// One over [`note_to_pitch`]: a note's period as a share of note 0's.
#[inline]
pub fn note_to_pitch_inv(x: f32) -> f32 {
    libm::exp2f(-x.clamp(-256.0, 256.0 - 1e-4) / 12.0)
}

/// The note of a frequency in hertz, as Surge numbers notes.
#[inline]
pub fn note_of(hertz: f32) -> f32 {
    69.0 + 12.0 * libm::log2f(hertz.max(1e-3) / 440.0)
}

/// Decibels as a gain, Surge's `db_to_linear`.
#[inline]
pub fn db_to_linear(db: f32) -> f32 {
    libm::powf(10.0, 0.05 * db)
}
