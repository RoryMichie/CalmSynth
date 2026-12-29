//! The note timing: what the host's score says of the note a voice plays, as a signal (Rory, 15
//! December 2026: "the note length modulator"). A key says when it goes down and when it comes up,
//! and a host that has the score knows more as the note begins: how long it is written, where in
//! the song and in its section it begins, and how long it is until the next. One of the four, by
//! its setting, each a time in minims: seconds at the tempo sync's 120 beats a minute
//! (docs/engine/tempo.md), so that the length into a synced envelope's time in seconds makes a
//! stage as long as the note is written, at any tempo. A minim is 1, a crotchet 0.5.
//!
//! The engine keeps what the host said with each voice's note (`Note::timing`, `NoteTiming`;
//! docs/engine/voices.md, section 1.2), so this is one line: it holds what its note began with
//! for as long as the voice sounds, and a note moved to legato takes the new note's. Per voice to
//! begin with; global, it is the latest note's.
//!
//! Only a host that has a score says any of it, by an event of its own (docs/plugin/clap.md,
//! section 3.2), which CalmDAW does; in any other, every note is a crotchet at the start with the
//! next a crotchet on, and the player's list of modules leaves this one out
//! (`crate::kinds::needs_score`).
//!
//! Tested in testing/tests/midi.rs: `note_timing_gives_each_voice_what_the_host_said_of_its_note`
//! and `note_timing_is_a_crotchet_at_the_start_until_a_host_says`.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// Which of what the score says of a note the note timing gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimingReads {
    /// How long the note is written.
    Length,
    /// How far into the song it begins.
    Song,
    /// How far into its section it begins: the section the note is written in, and not one that
    /// section is put in.
    Section,
    /// How long after it begins the next note does.
    Next,
}

const READS: [TimingReads; 4] = [TimingReads::Length, TimingReads::Song, TimingReads::Section, TimingReads::Next];

/// What the host's score says of the note, in minims: its length, where it begins in the song or
/// in its section, or how long until the next note. Held for as long as the note sounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoteTimingSignal {
    pub reads: TimingReads,
}

impl Default for NoteTimingSignal {
    fn default() -> Self {
        Self { reads: TimingReads::Length }
    }
}

struct TimingVoice {
    reads: TimingReads,
}

impl ModuleSpec for NoteTimingSignal {
    fn name(&self) -> &'static str {
        "note timing"
    }

    fn short_name(&self) -> &'static str {
        "timing"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "reads",
            value: SettingValue::Choice {
                chosen: READS.iter().position(|&reads| reads == self.reads).unwrap_or(0),
                options: options::NOTE_TIMINGS,
            },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "reads" => Ok(Arc::new(Self { reads: READS[change.choice(options::NOTE_TIMINGS)?] })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn outputs(&self) -> Vec<Output> {
        // A semibreve at the top: a modulation from it spreads the usual lengths, and a position
        // goes past it as far as the song does.
        vec![Output::mono("value", 0.0, 2.0).sound()]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<TimingVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || TimingVoice { reads: self.reads })
    }
}

impl Voice for TimingVoice {
    fn process(&mut self, note: &Note, _: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let value = match self.reads {
            TimingReads::Length => note.timing.length,
            TimingReads::Song => note.timing.song,
            TimingReads::Section => note.timing.section,
            TimingReads::Next => note.timing.next,
        };
        outputs.mono(0).fill(value);
    }
}
