# MIDI notes

## 1. What it is

The keys the host plays, as notes a patch can work on before they become voices (docs/ideas.md, section 2): a channel for every key, and every module after it copied once for every key held. Code: `MidiNotes` in engine/src/modules.rs; the keys in engine/src/engine.rs (`Keys`).

## 2. Outputs

Each one channel, for every key:

* pitch: semitones from the A above middle C, the key's.
* gate: while the key is held, the note's number, and 0 once it is let go (docs/ideas.md, section 2.2). Notes are numbered from 1 over every key, in the order they are pressed, and the number goes back to 1 after 2^24 - 1, every whole number below which a float holds exactly. A new number is a new note, so a key pressed again needs no gap.
* velocity: 0 to 1.
* pressure: the key's own, 0 to 1, as the note module's.

No inputs and no settings. Every patch has one, and it is not removed: a new patch has it, and patch format 8 gives one to a patch saved before (docs/files/patchfile.md, section 4).

## 3. How it works

Its voicing is per input note, fixed (`Voicing::PerInputNote`). A module that follows is copied for its notes where something copied for them feeds it, and the voices of a group feeding it first (`Document::voice_groups`, `Copies::Notes`). The planner makes its notes a group of their own after the groups of voices (`VoiceGroup::notes`), of as many channels as it says (`ModuleSpec::note_channels`, 128), split among the shards as voices are; the engine plays them from the keys as they come, before any group's release hold or the pedal: a key's channel begins with its key, its modules told of a note on it, and ends with it, its modules told it ended. A channel has no tail.

What it gives to a global module is every key's added, or the newest key's from a modulation, as from a group's voices. Into a note's gate in, through anything copied for its channels, it gives that note's group its notes in place of the keys (docs/engine/voices.md, section 2.2).

## 4. Tests

testing/tests/notes.rs: each key held a channel, its gate its note's number, a key pressed again a new number; what follows it copied for its notes; copies for notes the same in any blocks, as the reference has them, and split among shards; a group playing them by its note's inputs (docs/engine/voices.md, section 8). patchfile/tests/migrate.rs: every patch comes to have it.
