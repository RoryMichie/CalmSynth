//! The effects: each a module of its own, in a file of its own. Delays and echoes (the delay, echo,
//! supertap, pitch shifter), modulated lines (the chorus, flanger, phaser, and Serum's unison, quad
//! chorus, sweep flanger, and spread phaser), reverbs (CalmSynth's own, Serum's hall and plate,
//! Surge XT's classic, lush, and spring, and Nimbus), dynamics (the compressor, the multiband and
//! three-band compressors, the spectral compressor), the tape, and the rest (the convolver,
//! frequency shifter, vocoder, granulator, buffer glitch, erosion, texture).
//!
//! Shared within: lines.rs, the measures every delay line keeps; swing.rs, the chorus's and
//! flanger's voice; surge.rs, what Surge's reverbs share. Most effects that keep a line or a tail
//! are global when made, so that a patch does not quietly keep one for every voice.

mod autotune;
mod buffer_glitch;
mod chorus;
mod classic_reverb;
mod compressor;
mod convolver;
mod delay;
mod echo;
mod erosion;
mod flanger;
mod frequency_shifter;
mod granulator;
mod hall_reverb;
pub(crate) mod lines;
mod lush_reverb;
mod multiband_compressor;
mod nimbus;
mod phaser;
mod pitch_shifter;
mod plate_reverb;
mod quad_chorus;
mod reverb;
mod spectral_compressor;
mod spectral_match;
mod spread_phaser;
mod spring_reverb;
mod supertap;
mod surge;
mod sweep_flanger;
mod swing;
mod tape;
mod texture;
mod three_band_compressor;
mod unison_effect;
mod vocoder;

pub use autotune::Autotune;
pub use buffer_glitch::BufferGlitch;
pub use chorus::Chorus;
pub use classic_reverb::Reverb1;
pub use compressor::{Compressor, compressed, raised};
pub use convolver::Convolver;
pub use delay::Delay;
pub use echo::Echo;
pub use erosion::{Erosion, ErosionMode};
pub use flanger::Flanger;
pub use frequency_shifter::FrequencyShifter;
pub use granulator::Granulator;
pub use hall_reverb::HallReverb;
pub use lush_reverb::Reverb2;
pub use multiband_compressor::{Multiband, MultibandBand};
pub use nimbus::Nimbus;
pub use phaser::Phaser;
pub use pitch_shifter::PitchShifter;
pub use plate_reverb::PlateReverb;
pub use quad_chorus::QuadChorusEffect;
pub use reverb::Reverb;
pub use spectral_compressor::{SpectralCompressor, SpectralWay};
pub use spectral_match::SpectralMatch;
pub use spread_phaser::SpreadPhaserEffect;
pub use spring_reverb::SpringReverb;
pub use supertap::{MOST_TAPS, Supertap, Tap, Tape};
pub use sweep_flanger::SweepFlangerEffect;
pub use tape::TapeMachine;
pub use texture::{Texture, TextureMode};
pub use three_band_compressor::ThreeBandCompressor;
pub use unison_effect::UnisonEffect;
pub use vocoder::Vocoder;
