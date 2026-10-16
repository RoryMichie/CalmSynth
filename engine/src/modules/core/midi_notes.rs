//! The MIDI notes.



use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering,
    Output as OutputPort, Voice, VoiceInputs, VoiceOutputs, Voicing,
};

/// The keys the host plays, as notes (docs/ideas.md, section 2): a channel for each key, its
/// pitch, its gate, its velocity, and its pressure, each module after it copied once for every
/// key held ("per input note"). The gate carries the note's number, counted over every key from
/// 1, while the key is held, and 0 once it is let go; a new number is a new note. It is the
/// patch's, one, and every patch may have it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MidiNotes;

impl MidiNotes {
    /// The pitch, in semitones from the A above middle C.
    pub const PITCH: usize = 0;
    /// The gate: the note's number while its key is held, and 0 after.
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

    fn inputs(&self) -> Vec<Input> {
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
