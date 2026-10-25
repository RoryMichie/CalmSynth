//! MIDI notes: the keys the host plays, as notes a patch can work on before they become voices
//! (docs/ideas.md, section 2). It has a channel for every key, and every module after it is copied
//! once for every key held. No inputs and no settings; every patch has one, and it is not
//! removed (patch format 8 gives one to a patch saved before; docs/files/patchfile.md, section 4).
//!
//! Its voicing is per input note, and fixed. A module that follows is copied for its notes where
//! something copied for them feeds it, the voices of a group feeding it first
//! (`Document::voice_groups`, `Copies::Notes`). The planner makes its notes a group of their own
//! after the groups of voices (`VoiceGroup::notes`), of `CHANNELS` channels, split among the
//! shards as voices are; the engine plays them from the keys as they come (`Keys` in
//! engine/src/engine.rs), before any group's release hold or the pedal: a key's channel begins
//! with its key and ends with it, and has no tail. To a global module it gives every key's added,
//! or the newest key's from a modulation, as a group's voices do. Into a note's gate in, through
//! anything copied for its channels, it gives that note's group its notes in place of the keys
//! (docs/engine/voices.md, section 2.2): a constant of 4 added with its pitch into a gain on the
//! way, or a function of x + 4 with its range any, plays every key a major third up; a function
//! over 0 to 1 holds the pitch there, and does not.
//!
//! Tested in testing/tests/notes.rs: each key held a channel, its gate its note's number, a key
//! pressed again a new number; what follows it copied for its notes, the same in any blocks, as
//! the reference, and split among shards; groups playing them by their note's inputs, among them
//! `the_ways_the_controller_transposes_by_a_third_play_every_key_a_third_up`. And in
//! patchfile/tests/migrate.rs, `every_patch_comes_to_have_midi_notes`.

use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output as OutputPort, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};

/// The keys the host plays, as notes: a channel for each key, its pitch, its gate, its velocity,
/// and its pressure, each module after it copied once for every key held ("per input note").
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MidiNotes;

impl MidiNotes {
    /// The pitch, in semitones from the A above middle C.
    pub const PITCH: usize = 0;
    /// The gate: the note's number while its key is held, and 0 once it is let go. Notes are
    /// numbered from 1 over every key, in the order pressed, going back to 1 after 2^24 - 1 (as
    /// the arpeggiator's `following`). A new number is a new note, so a key pressed again needs no
    /// gap.
    pub const GATE: usize = 1;
    /// The velocity, 0 to 1.
    pub const VELOCITY: usize = 2;
    /// The pressure on the key, 0 to 1.
    pub const PRESSURE: usize = 3;
    /// How many channels it has: one for every key.
    pub const CHANNELS: usize = 128;
}

struct MidiNotesVoice;

impl ModuleSpec for MidiNotes {
    fn name(&self) -> &'static str {
        "MIDI notes"
    }

    fn short_name(&self) -> &'static str {
        "MIDI notes"
    }

    fn is_core(&self) -> bool {
        true
    }

    fn own_inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![
            OutputPort::mono("pitch", -69.0, 58.0).sound(),
            OutputPort::mono("gate", 0.0, 1.0).sound().giving_numbers(),
            OutputPort::mono("velocity", 0.0, 1.0).sound(),
            OutputPort::mono("pressure", 0.0, 1.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerInputNote
    }

    fn note_channels(&self) -> Option<usize> {
        Some(Self::CHANNELS)
    }

    fn plays_keys(&self) -> bool {
        true
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<MidiNotesVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || MidiNotesVoice)
    }
}

impl Voice for MidiNotesVoice {
    fn process(&mut self, note: &Note, _: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        outputs.mono(MidiNotes::PITCH).fill(f32::from(note.key) - 69.0);
        // A note's number as the float it is held in: every whole number to 2^24 exactly.
        let gate = if note.gate { note.number as f32 } else { 0.0 };
        outputs.mono(MidiNotes::GATE).fill(gate);
        outputs.mono(MidiNotes::VELOCITY).fill(note.velocity);
        outputs.mono(MidiNotes::PRESSURE).fill(note.pressure);
    }
}
