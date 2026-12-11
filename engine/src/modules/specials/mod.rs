//! Rory's Specials: modules made for the fun of them, some of which turned out to be serious tools.

mod filter_clasp;
mod filter_wheel;
mod sample_interleaver;
mod whipcrack;

pub use filter_clasp::{FilterClasp, Slope as ClaspSlope, Wiring as ClaspWiring};
pub use filter_wheel::{FilterWheel, WheelKind};
pub use sample_interleaver::{InterleaverSmoothing, SampleInterleaver};
pub use whipcrack::Whipcrack;
