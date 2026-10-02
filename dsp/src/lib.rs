//! DSP primitives for CalmSynth.
//!
//! Nothing in this crate allocates, and nothing in it knows about modules, patches, hosts, or
//! plugins. Where a primitive needs storage, the caller hands it in.
//!
//! Transcendental functions come from `libm` and not from the platform's C library, so that the
//! same patch gives the same samples on every machine.

#![forbid(unsafe_code)]

pub mod analog;
pub mod crossover;
pub mod decibels;
pub mod delay;
pub mod envelope;
pub mod eq;
pub mod fft;
pub mod hilbert;
pub mod files;
pub mod ladder;
pub mod line;
pub mod mallet;
pub mod modal;
pub mod mseg;
pub mod oscillator;
pub mod oversample;
pub mod pitch;
pub mod reverb;
pub mod sample;
pub mod shaper;
pub mod spectral;
pub mod string;
pub mod svf;
pub mod tube;
pub mod warp;
pub mod wavetable;
