//! DSP primitives for CalmSynth.
//!
//! Nothing in this crate allocates, and nothing in it knows about modules, patches, hosts, or
//! plugins. Where a primitive needs storage, the caller hands it in.
//!
//! Transcendental functions come from `libm` and not from the platform's C library, so that the
//! same patch gives the same samples on every machine, with one exception: the string's allpass
//! chains use the fused multiply-add where the processor has it (string::chains), which rounds
//! once where two instructions round twice, so a machine with it and one without differ in the
//! last bits; speed before determinism across machines, as docs/principles.md, section 8, has it.
//!
//! Unsafe code is denied, and allowed in one place: calling a function compiled for the fused
//! instruction once the processor has said it has it.

#![deny(unsafe_code)]

pub mod additive;
pub mod air;
pub mod airwindows;
pub mod analog;
pub mod autotune;
pub mod band_reject;
pub mod binaural;
pub mod chamberlin;
pub mod clasp;
pub mod clouds;
pub mod code;
pub mod comb_reverb;
pub mod convolve;
pub mod crossover;
pub mod decibels;
pub mod delay;
pub mod denormals;
pub mod digital_ladder;
pub mod drift;
pub mod envelope;
pub mod electra;
pub mod eq;
pub mod feedback_comb;
pub mod fft;
pub mod files;
pub mod filter_table;
pub mod foley;
pub mod formant;
pub mod grains;
pub mod hall;
pub mod hilbert;
pub mod hologram;
pub mod hyper;
pub mod imager;
pub mod ladder;
pub mod limiter;
pub mod line;
pub mod mallet;
pub mod material;
pub mod modal;
pub mod mseg;
pub mod oscillator;
pub mod oversample;
pub mod piano;
pub mod pitch;
pub mod pitch_tracker;
pub mod plaits;
pub mod plate;
pub mod program;
pub mod quad_chorus;
pub mod resynthesis;
pub mod reverb;
pub mod reverb1;
pub mod reverb2;
pub mod sample;
pub mod saturating_ladder;
pub mod shape;
pub mod shaper;
pub mod shaper_table;
pub mod spectral;
pub mod spectral_compressor;
pub mod spectral_match;
pub mod spectral_waves;
pub mod spectrum;
pub mod spread_phaser;
pub mod spring;
pub mod stage_phaser;
pub mod stft;
pub mod string;
pub mod superfilter;
pub mod surge;
pub mod svf;
pub mod sweep_flanger;
pub mod tape;
pub mod three_band;
pub mod tube;
pub mod ultracomb;
pub mod warp;
pub mod wavetable;
pub mod whipcrack;
pub mod world;
