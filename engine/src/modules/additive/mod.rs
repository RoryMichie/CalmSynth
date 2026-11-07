//! Additive synthesis: modules joined by partials (docs/engine/partials.md, engine/src/partials.rs)
//! rather than by sound. A source makes a list of sines, what follows changes their frequencies,
//! levels, pans, and phases, and the renderer turns the list into sound once, at the end. Working
//! on a partial costs a few operations a frame; sounding it is the renderer's, a sine a sample.
//!
//! Every module that changes partials one at a time is a [`Shaper`] of a [`Shape`] (shaper.rs),
//! and chooses which partials it works on the same way (choose.rs).

mod choose;
mod combine;
mod compressor;
mod envelopes;
mod excitable;
mod filter;
mod flutter;
mod follower;
mod harmonics;
mod imprint;
mod intervals;
mod lag;
mod level;
mod loudest;
mod magnet;
mod notches;
mod operators;
mod phase;
mod render;
mod resynthesis;
mod saturator;
mod shaper;
mod sidebands;
mod sources;
mod not_harmonic;
mod other_spectral_delay;
mod spectral_delay;
mod spread;
mod stack;
mod stretch;
mod sync;
mod tilt;

pub use choose::{Choose, Mode as ChooseMode, Numbers};
pub use combine::{Mix, Morph};
pub use compressor::PartialCompressor;
pub use flutter::Flutter;
pub use follower::Follower;
pub use imprint::Imprint;
pub use intervals::{IntervalMode, Intervals};
pub use lag::Lag;
pub use excitable::ExcitableMorph;
pub use loudest::{Loudest, LoudestShape};
pub use magnet::{Magnet, Targets as MagnetTargets};
pub use phase::{Phase, PhaseShape, Phasing};
pub use operators::{Algorithm, Operators};
pub use stack::Stack;
pub use envelopes::{Envelopes, EnvelopesShape};
pub use filter::{FilterShape, PartialFilter, Response as PartialResponse};
pub use harmonics::{HarmonicShape, Harmonics};
pub use level::{Level, LevelShape};
pub use notches::{Notches, NotchesShape, Spacing as NotchSpacing};
pub use render::Render;
pub use resynthesis::{Locking as ResynthesisLocking, Resynthesis};
pub use saturator::Saturator;
pub use not_harmonic::NotHarmonic;
pub use other_spectral_delay::OtherSpectralDelay;
pub use spectral_delay::SpectralDelay;
pub use sync::{Sync as SyncPartials, SyncShape};
pub use sources::{ModeBody, ModePartials, WavetablePartials};
pub use sidebands::{Modulation as SidebandModulation, Sidebands};
pub use shaper::{Shape as PartialShape, Shaper};
pub use spread::{Placing, Spread, SpreadShape};
pub use stretch::{Stretch, StretchShape};
pub use tilt::{Tilt, TiltShape};
