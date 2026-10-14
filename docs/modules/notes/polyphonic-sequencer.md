# Polyphonic sequencer

## 1. What it is

Notes placed in a loop of beats, each with its own start, length, pitch, and velocity, as many sounding at once as overlap, played while a key is held, by the host's tempo, from the key held most lately or a fixed root (docs/ideas.md, section 2.5). Each note sounds on a channel of its own, so what follows it is copied for each channel, and into a note's inputs a group plays its notes in place of the keys (docs/engine/voices.md, section 2.2). Import MIDI clip fills it from a MIDI file. Code: `PolySequencer` in engine/src/modules/sequencer.rs; the import in editing/src/clip.rs. Voicing: per input note, fixed; as many channels as its notes take.

## 2. Ports and settings

* No inputs.
* Outputs, each mono and sound: pitch, in semitones from the A at 440 Hz; gate, the note's number while it sounds and 0 between, declared as giving note numbers; velocity, the held key's times the note's.
* Settings: loop length, in beats, 0.25 to 1024, 4 to begin with; notes, 1 to 1024, a note added being the last one again a beat later round the loop; timing, from the first key or with the host (docs/modules/notes/transport.md, section 4); root, held key or fixed; root key, 0 to 127, 60 to begin with, unused with the held key.
* Each note is a category, "note 3", holding note 3 start (beats from the loop's start), note 3 length (beats, from a sixty-fourth to the loop), note 3 semitones (-127 to 127, whole), and note 3 velocity (0 to 1). A note is split in two and taken out as an MSEG's point is: split, two halves, the second starting where the first ends.
* A new one has four notes a beat apart, 0, 4, 7, and 12 semitones, each a beat and a half long but the last, a beat: two channels.

## 3. How it works

* **Channels.** The notes are put in the order they start, the lower pitch first where two start together; each takes the lowest channel on which no note already placed sounds at any moment it does, the loop taken as a circle, so that a note running past the loop's end overlaps the notes at its start, and every time round a note is on the same channel (`Schedule` in sequencer.rs). Beyond 64 channels a note is not played. The channels are worked out when the module is made, and each channel's copy plays its own notes from them.
* **Time.** Begun from the loop's start when a key goes down with none held, and stopped when the last comes up. The beats played are counted as samples over the samples in a beat at the host's tempo (`Voices::pace`), the count taken up afresh where the tempo changes, so a note on a beat begins on its exact sample at a steady tempo.
* **Notes.** At each sample, a channel plays the note of its own sounding there, begun this time round or, running on past the loop's end, the last time round, but never before the first. A note begun takes its pitch from the root then and its velocity from the held key's; its number is its place in the order of starts, counted from 1 over every channel and every time round, back to 1 after 2^24 - 1. The gate is the number while the note sounds and 0 between; two notes joined on a channel change the number with no gap. The pitch and velocity stay where they were between notes.

## 4. Import MIDI clip

The palette's Import MIDI clip, on a polyphonic sequencer or anything in it, asks for a MIDI file (.mid) in the folder last used for one and fills the sequencer with its notes (`import_midi_clip`, protocol/PROTOCOL.md; `calmsynth clip <module> <file>`); the plugin says how many notes, over how many beats, on how many channels. Every track and channel's notes together, each a note on paired with the first note off of its key and channel after it, and one still on at the file's end ending there; starts and lengths in beats by the file's ticks a beat, or, timed by frames, at 120 beats a minute; pitches from a fixed root of middle C, 60; velocities over 127. The loop is the whole bars that hold the last note's end, by the file's first time signature or four beats a bar. More than 1024 notes, the first 1024 are kept and the rest said to be left out.

## 5. Tests

testing/tests/sequencers.rs: each note on the lowest channel free for the whole of it round the loop, a note past the end overlapping one at the start; numbered in the order they start, every time round; a note past the end carrying on into the next time round, but not before the first; a group playing its notes as the same notes from the keys, to the bit; a note split into halves and removed; each the same in any blocks, as the reference, and split. editing/src/clip.rs: a clip's notes by beats from middle C in whole bars of its time signature, a held note ending at the file's end, and a file that is not MIDI or has no notes refused. The controller's: Import MIDI clip on a polyphonic sequencer sends the file and says the reply, and elsewhere is refused. The random patches add polyphonic sequencers of quick loops, often cabled.

## 6. Open

* The notes' list is long to walk in the tree for a clip of many notes; a view of them by bars, or reading one bar at a time, would help.
* Quantizing, transposing, and stretching the notes as a whole, and saving them back to a MIDI file.
