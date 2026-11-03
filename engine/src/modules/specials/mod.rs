//! Rory's Specials: modules made for the fun of them, some of which turned out to be serious tools.

mod filter_wheel;
mod sample_interleaver;

pub use filter_wheel::{FilterWheel, WheelKind};
pub use sample_interleaver::{InterleaverSmoothing, SampleInterleaver};
