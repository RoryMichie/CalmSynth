# Note

## 1. What it is

The note being played, given out as signals: velocity, gate, key, pitch, the sustain pedal, the mod wheel, the pitch wheel, channel and key pressure, a random number, and its order among the notes. Every patch has one (every patch the editing crate makes adds it, editing/src/lib.rs, `bare`), and it cannot be inserted, deleted, or replaced. Code: `NoteSignals` in engine/src/modules.rs.

Every module is told its note without connections: an oscillator takes its frequency, an envelope its gate. The note module is for sending the note where a connection can take it, such as velocity to a filter's cutoff or pitch to an effect's time.

## 2. Inputs, outputs, and settings

Four inputs, in the category "notes in", each resting at 0, what is connected adding, straight and never by way of a modulation, as a cable (docs/engine/voices.md, section 2.2): pitch in, in semitones from the A at 440 Hz; gate in; velocity in; pressure in. With the gate in connected from something copied for MIDI notes' channels, the note's group plays the notes they bring in place of the keys; with it not, the inputs are not heard.

Every output is mono and declared as sound, with the range a modulation made from it takes:

* velocity: 0 to 1.
* gate: 1 while the key is held, 0 after. While the sustain pedal is down the release is held back, so the gate stays open.
* key: the key played, in whole semitones from the A at 440 Hz (MIDI key minus 69). It jumps straight to a key glided to. Range -69 to 58, MIDI 0 to 127.
* pitch: the note's pitch in semitones from the A at 440 Hz, `12 * log2(frequency / 440)`. It glides with the note, and is bent by the pitch wheel. Range -69 to 58.
* pedal: 1 while the sustain pedal is down, 0 when up. The pedal is the patch's, not the note's. The pedal already holds releases with nothing wired (docs/engine/voices.md); this output is for a patch that wants more, such as a damper that follows the pedal and not only the key.
* mod wheel: MIDI controller 1 on any channel, with its fine part, 0 to 1. The patch's.
* pitch bend: the pitch wheel, -1 to 1, at rest at 0. The patch's. Every note is bent by it already (the bend range); this is for sending it elsewhere.
* aftertouch: channel pressure, 0 to 1. The patch's.
* pressure: the pressure on the note's own key, 0 to 1: MIDI poly aftertouch, or CLAP's pressure expression. Nothing when the key goes down.
* random: -1 to 1, drawn when the note begins and held for it: the top 24 bits of splitmix64 of the count of keys pressed before it, XORed with the seed turned 32 bits (`random_place`), so that seed 0 draws as before there were seeds, the same in any blocks.
* random 2: drawn the same way at the place with its top bit set (`SECOND_RANDOM`), a second number apart from the first.
* order: how many keys were held when the note began, plus one, or how many voices sounded, by the order counts setting; held for the note. A modulation made from it reaches 1 to 8.

The mod wheel, aftertouch, and pressure each glide to a new value in a straight line over the rest's glide (5 ms), as a macro does, so that their seven-bit steps do not click; each voice's glides start afresh, at the value, with its note. The pitch wheel's fourteen bits do not glide, and nor does the bend in the pitch.

Settings:

* mod wheel at start: where the mod wheel is, 0 to 1, until a message moves it; 0 to begin with. The engine takes it from the note (`ModuleSpec::wheel_start`, `Document::wheel_start`) when a plan is installed, as long as no message has moved the wheel; the reference scheduler gives it every note. A patch imported from Serum takes the place its preset keeps the wheel at.
* bend range: semitones the pitch wheel bends every note at its ends, 0 to 48; 2 to begin with. The engine takes it from the note (`ModuleSpec::bend_range`, `Document::bend_range`) and bends the frequency every module playing a pitch follows (docs/engine/voices.md, section 1).
* random seed: fixed or by time. Fixed draws from the seed setting, the same numbers every time the patch is loaded; by time from a number the plugin draws from the clock, with a count of its starts, as it starts the engine (`Engine::set_time_seed`), so they differ each session. A rendering on the command line draws by time from 0 unless given `--seed`, and the reference scheduler from 0, so tests and measures are the same every time. A patch the editing crate makes, and so every new instance and import, is by time; a patch saved before the setting loads fixed at 0, as it played.
* seed: 0 to 1,000,000, whole; 0 to begin with.
* order counts: held keys, sounding voices. Held keys, to begin with, counts the voices whose gates are open, held or kept by the pedal, so a new phrase starts at 1 while tails ring; sounding voices counts every voice sounding but those fading out.
* In the category "polyphony", how the notes become voices (`VoiceSettings` in engine/src/polyphony.rs; docs/ideas.md, section 2.6): polyphony, notes held, smart glide, chord window, glide by, glide time, glide rate, glide halfway, glide always, release hold, old notes, spares, fade time, and reuse old voice if key is played again, as docs/engine/voices.md, section 3, has each. The release hold, the fade time, and the chord window are in milliseconds, kept so, so that a patch saved and loaded has them to the bit. A setting the others leave unused is said to be (`ModuleSpec::unused_settings`), and kept: a mono note's notes held and smart glide; the chord window but with smart glide retargeting or nearest; the glide where the voices do not glide, mono retriggering or poly with smart glide off; and whichever of the glide's time and rate it is not by. Each number has a nudge (`ModuleSpec::setting_nudge`). The patch's are its first note's, as its bend range is; `Document`'s methods for each read and set them there, making a note where there is none.

Each output but the three that glide is constant over a span.

## 3. Voicing

Per voice by default, and may be set global. Per voice, each voice hears its own note. Global, the note is made of all voices: the pitch, key, and velocity of the key pressed most lately, and a gate open while any key is held (`Note` in engine/src/module.rs).

## 4. Tests

* testing/tests/voices.rs: `the_note_module_sends_each_voice_s_own_velocity_gate_and_key`; `the_note_module_says_while_the_pedal_is_down`.
* testing/tests/midi.rs: the bend and its range, the mod wheel and its fine part, the wheel starting where the note says until it is moved, the pressures, random, order, the same in any blocks.
