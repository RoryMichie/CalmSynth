//! The modulators.

mod alternator;
mod constant;
mod dx7_lfo;
mod envelope;
mod host_macro;
mod level_follower;
mod lorenz;
mod midi_controller;

pub use alternator::{Alternator, AlternatorOrder};
pub use constant::Constant;
pub use dx7_lfo::Dx7Lfo;
pub use envelope::{Envelope, EnvelopeCurves, EnvelopeMode, StageShape};
pub use host_macro::Macro;
pub use level_follower::Follower;
pub use lorenz::Lorenz;
pub use midi_controller::MidiController;
