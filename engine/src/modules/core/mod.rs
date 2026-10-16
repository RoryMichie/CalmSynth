//! The core modules.

mod midi_notes;
mod modulation;
mod note;
mod output;
mod voice_sum;

pub use midi_notes::MidiNotes;
pub use modulation::Modulation;
pub use note::{MOST_BEND, NoteSignals};
pub use output::Output;
pub use voice_sum::SummedVoices;
