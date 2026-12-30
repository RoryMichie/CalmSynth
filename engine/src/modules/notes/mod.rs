//! Notes: the sources of notes other than the keys, each a module of its own in a file of its own,
//! and the transport. A source of notes is per input note, its voicing fixed: each of its channels
//! is a note, so what follows it is copied for each, and into a note module's inputs a group plays
//! its notes in place of the keys (docs/engine/voices.md, sections 2.2 and 2.4). Its gate carries
//! the note's number while it sounds, declared as giving note numbers (`Output::giving_numbers`),
//! so a note at a gate of 1 is a note of its own even with no gap between: an envelope or a trigger
//! hearing the numbers begins again at each. The step sequencer, the polyphonic sequencer, and the
//! arpeggiator make notes, and the pitch detector makes them from a sound's pitch; the stack
//! joins sources into one. Shared within: the root the sequencers
//! count their pitches from, the timing they and the arpeggiator keep, and the numbering of notes.
//!
//! The transport gives where the host's song is as signals, and is here as the sequencers keep time
//! with the host by the same (`crate::module::Transport`).
//!
//! Tested in testing/tests/sequencers.rs; the random patches add each source, of quick steps and
//! loops, often cabled into a group's note, and transports and sequencers keeping time with the
//! host.

mod arpeggiator;
mod pitch_detector;
pub mod polyphonic_sequencer;
pub mod stack;
mod step_sequencer;
mod transport;

pub use arpeggiator::{ArpMode, Arpeggiator, Chord};
pub use pitch_detector::PitchDetector;
pub use polyphonic_sequencer::{PolySequencer, SequencedNote};
pub use stack::Stack;
pub use step_sequencer::{Step, StepKind, StepSequencer};
pub use transport::TransportSignals;

/// Where a sequencer's pitches are counted from: the key held most lately, or a key of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Root {
    HeldKey,
    Fixed(u8),
}

const ROOTS: &[&str] = &["held key", "fixed"];

/// When a sequencer or an arpeggiator plays: from the first key, begun again whenever a key goes
/// down with none held; or with the host, while the song plays and a key is held, its steps or its
/// loop laid on the song from its start, so that they fall on the host's beats and bars. A key
/// pressed mid-step joins the pattern where the song is; while the song is stopped, it keeps time
/// from the first key.
///
/// Open: the host's loop points are not read, a loop being taken as the jump it makes; and with the
/// host it does not yet begin from the bar it is pressed in, as an arpeggiator that waits for the
/// next bar would.
const TIMINGS: &[&str] = &["from the first key", "with the host"];

/// The number after `number`, in the 24 bits a gate carries exactly, past 0, which is no note.
fn following(number: u32) -> u32 {
    if number >= (1 << 24) - 1 { 1 } else { number + 1 }
}
