//! The oscillators: each a module of its own, in a file of its own. Sounds (the VA, wavetable,
//! and granular oscillators, the sampler, and noise), modulators that are oscillators too (the
//! sample and hold and the MSEG), and parts of instruments that drive a resonator, string, or
//! tube (the mallet, the breath, and the bow).
//!
//! Shared within: unison.rs, the copies and their spread that the wavetable oscillator and the
//! sampler share; and breath.rs's tongue, over which the bow lands and lifts as the breath starts
//! and stops.

mod bow;
mod breath;
mod granular;
mod mallet;
pub(crate) mod mseg;
mod noise;
mod oversampled;
mod sample_and_hold;
mod sampler;
mod unison;
mod va;
mod wavetable;

pub use bow::Bow;
pub use breath::{Breath, BreathKind};
pub use granular::GranularOscillator;
pub use mallet::Mallet;
pub use mseg::{Mseg, MsegCurve, MsegMode, MsegPoint, MsegRange, MsegRelease};
pub(crate) use noise::Stream as NoiseStream;
pub use noise::{Noise, NoiseColour};
pub use sample_and_hold::{HoldSource, SampleAndHold};
pub use sampler::Sampler;
pub use unison::SpreadMode;
pub use va::{Oscillator, Shape, Smoothing};
pub use wavetable::{ALIASED, FrameInterpolation, SyncMode, SyncSmoothing, WavetableOscillator};
