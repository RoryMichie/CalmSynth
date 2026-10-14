# Arpeggiator

## 1. What it is

Plays the keys held one at a time, a step each, by the host's tempo (docs/ideas.md, section 2.5): a source of notes, each note on a channel of its own for its note length, so notes may overlap, and a step that comes back to a note still sounding begins it again on its channel, as RMPx's arpeggiator closes its voice's gate for a sample and opens it (CalmSynth-Factory's RMPx CL). Into a note's inputs a group plays its notes in place of the keys (docs/engine/voices.md, section 2.2). Code: `Arpeggiator` in engine/src/modules/arpeggiator.rs. Voicing: per input note, fixed.

## 2. Ports and settings

* Inputs: step length, in beats, 1/64 to 16, resting at 0.25, following the tempo always (`Pace::Beats`); note length, seconds, resting at 0.5; lowest key and highest key, MIDI numbers, resting at 0 and 127, the keys it plays.
* Outputs, each mono and sound: pitch, the key and 12 semitones an octave; gate, the note's number while it sounds, declared as giving note numbers; velocity, the key's.
* Inputs too, so that a flow's controls drive them and anything may move them: octaves, 1 to 4, whole, resting at 1; in the category "pattern", pattern, a gate resting closed, and step 1 to step 16, gates resting open.
* Settings: mode (off, forward, back, forward and back, back and forward, forward and back with the ends twice, back and forward with the ends twice); timing, from the first key or with the host (docs/modules/notes/transport.md, section 4); keys sound until played, a switch, off to begin with; notes at once, 1 to 32, 8 to begin with, its channels.

## 3. How it works

* **The keys.** The keys held (`Voices::keys_held`, MIDI notes' channels), from the lowest key to the highest, in the order they were pressed, by their notes' numbers. With none held, it stops, and begins again from its start when one goes down.
* **Steps.** Its beats count from when it begins, as the polyphonic sequencer counts them (docs/modules/notes/polyphonic-sequencer.md, section 3), or, with the host while the song plays, are the song's; a step falls wherever the beats over the step length pass a whole number. With the pattern on, each step takes the next of its sixteen places, from the first when it begins, and a place that is off plays nothing.
* **Order.** Its places are every key held at each octave, the first octave's keys first: with n keys and o octaves, n times o places, a place's key its place modulo n and its octave its place over n. Forward begins at the first place and goes up, round to the first after the last; back begins at the last and goes down, round to the last. Forward and back begins at the first, back and forward at the last, each turning at the ends without playing them twice; with the ends twice, each end is played twice as it turns. A step goes on from the key it last played, its place among however many keys are held now, so a key pressed or let go between steps changes the walk where it is, as RMPx's does.
* **Off.** Off, or with the pattern on and no place in it on, it plays the keys as they are held: each key in range its own note, the next number, on the lowest channel free, for as long as it is held, a key pressed again a new note; as RMPx plays them with its arpeggiator off, or on a gate pattern with no step on.
* **Keys sound until played.** With this switch on, a key new since the last sample sounds as itself, a note of its own on the lowest channel free, from its press until the arpeggiator first plays it at its own octave, when the step finds it sounding and begins it again, a new number on its channel, for its note length; as RMPx's arpeggiator opens a held key's voice until its first hit (CalmSynth-Factory's RMPx CL, measured against the plugin).
* **Notes.** A step's note sounds for its note length, its key let go ending it sooner. A step that comes to the same key and octave while it sounds begins it again on its channel, the next number, for its note length, as its key let go and pressed at once would; with the note's "reuse old voice if key is played again", in its voice.
* **Every shard alike.** Each module of it works out all its channels, the same in every shard, a span once however many times its voices are asked for, and gives out its own.

## 4. Tests

testing/tests/sequencers.rs: every mode's order, at two octaves, keys pressed out of order; a pattern's off place; a group playing its notes as the same keys played, to the bit, notes overlapping, and notes returned to beginning again; each the same in any blocks, as the reference, and split. The random patches add arpeggiators of quick steps, often cabled. The reference scheduler, asking one voice at a time, found it stepping once for each channel, which working a span out once mended.

## 5. Open

* Orders by pitch, up and down, and at random, beside the order pressed.
* Notes held by the pedal are not held keys to it.
