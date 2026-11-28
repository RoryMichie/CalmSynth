//! Metamodules (docs/engine/metamodules.md): modules that change how other modules are played,
//! and give no signal a player connects. Each is joined by its meta output to the meta input of
//! every module it governs ([`Document::govern`](crate::Document::govern)).

mod compander;
mod rate;
mod time_multiplier;

pub use compander::Compander;
pub use rate::{Oversampler, Undersampler};
pub use time_multiplier::TimeMultiplier;
