# Step sequencer

## 1. What it is

A loop of steps that plays notes of its own while a key is held, by the host's tempo: one channel of notes, each step a note, a rest, or a glide, pitched from the key held most lately or from a fixed root (docs/ideas.md, section 2.5). Its outputs are a source of notes as MIDI notes' are: into a note's inputs, the note's group plays them in place of the keys (docs/engine/voices.md, section 2.2), and what follows it is copied for its channel. Code: `StepSequencer` in engine/src/modules/sequencer.rs. Voicing: per input note, fixed; one channel.

## 2. Ports and settings

* Input: step length, in beats, 1/64 to 16, resting at 0.25, a sixteenth. Its unit "beats" follows the host's tempo always, heard as seconds at 60 over the tempo (`Pace::Beats`); the module offers no tempo sync of its own.
* Input: gate length, the share of a step its note's gate is open, 0 to 1, resting at 0.5.
* Outputs, each mono and sound: pitch, in semitones from the A at 440 Hz; gate, the note's number while it sounds and 0 between, declared as giving note numbers (`Output::numbers`); velocity, the held key's times the step's.
* Settings: steps, 1 to 64, a step added being the last one again; root, held key or fixed; root key, 0 to 127, 60 to begin with, unused with the held key.
* Each step is a category, "step 3", holding step 3 kind (note, rest, glide), step 3 semitones (-48 to 48, whole), and step 3 velocity (0 to 1); a rest's semitones and velocity are unused. A step is split in two and taken out as an MSEG's point is (`ModuleSpec::reshaped`): split, the same step again after it.
* A new one has four notes: 0, 3, 7, and 12 semitones.

## 3. How it works

Its channel hears the keys' latest note as its root, a gate open while any key is held, as every channel of a source other than the keys does (docs/engine/voices.md, section 2.4). Each sample, in order:

1. With no key held it stops, its gate closed. A key going down with none held begins it from its first step, at the first sample of its span.
2. Running, a step is as long as the step length heard there, in samples; each time the samples into the step reach it, the next step begins, the last going back to the first.
3. A step begun: a note takes the next number, counted from 1 and back to 1 after 2^24 - 1, opens the gate, and takes its pitch, the root and its semitones, and its velocity; a glide where the gate is open keeps the number and takes the pitch and velocity, a tie, and where it is closed is a note; a rest closes the gate, the pitch staying where it was.
4. Past the gate length's share of its step, the gate closes, unless the step after is a glide.

The pitch and velocity change only where a step begins, so a key pressed within a step roots the next. The numbers make a note at a gate of 1 its own note even with no gap: an envelope or a trigger hearing them begins again at each (docs/ideas.md, section 2.2).

## 4. Tests

testing/tests/sequencers.rs: each step a note numbered after the last, open for half its step, at its pitch; a glide keeping the number and moving the pitch, a rest closing the gate; begun again by a key after silence, the held key rooting the next step, a fixed root its own; the step length following the tempo; a group cabled from it playing as the same notes played from the keys, to the bit, poly and mono; an envelope copied for its notes beginning again at each number where its gate hears numbers, and not by way of a gain; each the same in any blocks, as the reference, and split. The random patches add step sequencers of quick steps, often cabled into a group's note.

## 5. Open

* Starting on the host's bar, which needs the host's song position (the transport, docs/ideas.md, section 2.5).
* A step's semitones as inputs, so that they may be modulated.
