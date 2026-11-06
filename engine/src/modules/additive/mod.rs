//! Additive synthesis: modules joined by partials (docs/engine/partials.md, engine/src/partials.rs)
//! rather than by sound. A source makes a list of sines, what follows changes their frequencies,
//! levels, pans, and phases, and the renderer turns the list into sound once, at the end. Working
//! on a partial costs a few operations a frame; sounding it is the renderer's, a sine a sample.

mod harmonics;
mod render;

pub use harmonics::{HarmonicShape, Harmonics};
pub use render::Render;
