//! Notes: sources of notes other than the keys, and the transport.

mod arpeggiator;
pub mod polyphonic_sequencer;
pub mod stack;
mod step_sequencer;
mod transport;

pub use arpeggiator::{ArpMode, Arpeggiator};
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

/// When a sequencer plays: from the first key, begun again whenever a key goes down with none
/// held; or with the host, its steps or its loop laid on the host's song from its start, so that
/// they fall on the host's beats and bars, while the song plays.
const TIMINGS: &[&str] = &["from the first key", "with the host"];
