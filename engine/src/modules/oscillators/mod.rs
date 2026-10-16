//! The oscillators.

mod bow;
mod breath;
mod granular;
mod mallet;
pub(crate) mod mseg;
mod noise;
mod sample_and_hold;
mod sampler;
mod unison;
mod va;
mod wavetable;

pub use bow::Bow;
pub use breath::{Breath, BreathKind};
pub use granular::GranularOscillator;
pub use mallet::Mallet;
pub use mseg::{Mseg, MsegCurve, MsegMode, MsegPoint, MsegRange};
pub use noise::{Noise, NoiseColour};
pub use sample_and_hold::{HoldSource, SampleAndHold};
pub use sampler::Sampler;
pub use unison::SpreadMode;
pub use va::{Oscillator, Shape, Smoothing};
pub use wavetable::{ALIASED, FrameInterpolation, SyncMode, SyncSmoothing, WavetableOscillator};
