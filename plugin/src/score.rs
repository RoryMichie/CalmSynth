//! What a host that has the score says of a note as it begins (Rory, 15 December 2026;
//! docs/plugin/clap.md, section 3.2): an event of our own, in an event space of our own, which
//! CLAP has for what its core events do not say. A host that knows the space gives its number
//! through CLAP's event registry; a host that does not has no number for it, sends none, and the
//! instance leaves the note timing out of the modules it lists (`link::Shared::has_score`).
//!
//! CalmDAW's host has the same event, written out again in its `host\src\score.rs`: the two must
//! agree, and nothing else joins them.

use std::ffi::CStr;

use clack_plugin::events::spaces::{EventSpace, EventSpaceId};
use clack_plugin::events::{Event, EventHeader, UnknownEvent};

/// The events of the space "com.calmcomputers.score".
#[derive(Clone, Copy)]
pub enum ScoreEventSpace<'a> {
    NoteTiming(&'a NoteTimingEvent),
}

// SAFETY: the name is the space's, and `from_unknown` gives an event only where the header says
// it is that event, at that event's size.
unsafe impl<'a> EventSpace<'a> for ScoreEventSpace<'a> {
    const NAME: &'static CStr = c"com.calmcomputers.score";

    unsafe fn from_unknown(event: &'a UnknownEvent) -> Option<Self> {
        let header = event.header();
        if header.type_id() == NoteTimingEvent::TYPE_ID && header.size() as usize == size_of::<NoteTimingEvent>() {
            // SAFETY: the caller says the event is of this space, and its type and size are this
            // event's.
            Some(Self::NoteTiming(unsafe { event.as_event_unchecked() }))
        } else {
            None
        }
    }

    fn as_unknown(&self) -> &'a UnknownEvent {
        match self {
            Self::NoteTiming(event) => event.as_unknown(),
        }
    }
}

/// What the score says of the notes that begin at this event's sample or after it, until the
/// next such event: a host sends one straight before each note on. Each is a time in beats, as
/// CLAP counts them, crotchets: how long the note is written, how far into the song and into
/// its section it begins, and how long after it begins the next note does.
///
/// In C: a `clap_event_header` of type 0 in the space, then four doubles, 48 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NoteTimingEvent {
    header: EventHeader<Self>,
    pub length: f64,
    pub song: f64,
    pub section: f64,
    pub next: f64,
}

// SAFETY: the event is of the score's space, type 0 there, and is laid out as C lays out a
// header and four doubles.
unsafe impl Event for NoteTimingEvent {
    const TYPE_ID: u16 = 0;
    type EventSpace<'a> = ScoreEventSpace<'a>;
}

impl AsRef<UnknownEvent> for NoteTimingEvent {
    fn as_ref(&self) -> &UnknownEvent {
        self.as_unknown()
    }
}

impl NoteTimingEvent {
    /// The note's timing as the engine has it, in minims, a beat being half of one.
    pub fn timing(&self) -> calmsynth_engine::NoteTiming {
        let minims = |beats: f64| (beats * 60.0 / calmsynth_engine::SYNC_TEMPO) as f32;
        calmsynth_engine::NoteTiming {
            length: minims(self.length),
            song: minims(self.song),
            section: minims(self.section),
            next: minims(self.next),
        }
        .sound()
    }
}

/// No host has given the space a number.
pub const NO_SCORE: u32 = u32::MAX;

/// The space's number as an instance keeps it, from what the host's registry answered.
pub fn kept(space: Option<EventSpaceId<ScoreEventSpace<'_>>>) -> u32 {
    space.map_or(NO_SCORE, |space| u32::from(space.id()))
}

/// The space, from the number an instance kept.
pub fn space_of(kept: u32) -> Option<EventSpaceId<ScoreEventSpace<'static>>> {
    let space = EventSpaceId::new(u16::try_from(kept).ok()?)?;
    // SAFETY: the number is the one the host's registry gave for this space's name.
    Some(unsafe { space.into_unchecked() })
}
