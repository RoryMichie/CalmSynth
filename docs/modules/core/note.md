# Note

## 1. What it is

The note being played, given out as signals: velocity, gate, key, pitch, and the sustain pedal. Every patch has one (the starting patch adds it, editing/src/lib.rs, `starting_patch`), and it cannot be inserted, deleted, or replaced. Code: `NoteSignals` in engine/src/modules.rs.

Every module is told its note without connections: an oscillator takes its frequency, an envelope its gate. The note module is for sending the note where a connection can take it, such as velocity to a filter's cutoff or pitch to an effect's time.

## 2. Outputs

No inputs and no settings. Every output is mono and declared as sound, with the range a modulation made from it takes:

* velocity: 0 to 1.
* gate: 1 while the key is held, 0 after. While the sustain pedal is down the release is held back, so the gate stays open.
* key: the key played, in whole semitones from the A at 440 Hz (MIDI key minus 69). It jumps straight to a key glided to. Range -69 to 58, MIDI 0 to 127.
* pitch: the note's pitch in semitones from the A at 440 Hz, `12 * log2(frequency / 440)`. It glides with the note. Range -69 to 58.
* pedal: 1 while the sustain pedal is down, 0 when up. The pedal is the patch's, not the note's. The pedal already holds releases with nothing wired (docs/engine/voices.md); this output is for a patch that wants more, such as a damper that follows the pedal and not only the key.

Each output is constant over a span.

## 3. Voicing

Per voice by default, and may be set global. Per voice, each voice hears its own note. Global, the note is made of all voices: the pitch, key, and velocity of the key pressed most lately, and a gate open while any key is held (`Note` in engine/src/module.rs).

## 4. Tests

* testing/tests/voices.rs: `the_note_module_sends_each_voice_s_own_velocity_gate_and_key`; `the_note_module_says_while_the_pedal_is_down`.
