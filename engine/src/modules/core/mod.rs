//! The core modules, which every patch has and none inserts: the MIDI notes, the note, the voice
//! sum, and the output; and the modulation, which a connection to a parameter makes. Each in a file
//! of its own.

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
