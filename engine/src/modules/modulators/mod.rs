//! The modulators: each a module of its own, in a file of its own. Shapes in time (the envelope,
//! the DX7 LFO, the Lorenz attractor), what the player sends (the macro, the MIDI controller), what
//! the sound or the notes say (the level follower, the alternator, the note timing), and the constant. Shared within:
//! the macro's glide, `glide_to`, which the MIDI controller and the note's wheel and pressures use.
//! The level follower's following is in engine/src/modules/dynamics.rs, shared with the compressors;
//! the DX7 LFO's laws in engine/src/modules/kits/dx7.rs, shared with the classic FM kit.

mod alternator;
mod constant;
mod dx7_lfo;
mod envelope;
mod host_macro;
mod level_follower;
mod lorenz;
mod midi_controller;
mod note_timing;

pub use alternator::{Alternator, AlternatorOrder};
pub use constant::Constant;
pub use dx7_lfo::Dx7Lfo;
pub use envelope::{Envelope, EnvelopeCurves, EnvelopeMode, StageShape};
pub use host_macro::Macro;
pub(crate) use host_macro::glide_to;
pub use level_follower::Follower;
pub use lorenz::Lorenz;
pub use midi_controller::MidiController;
pub use note_timing::{NoteTimingSignal, TimingReads};
