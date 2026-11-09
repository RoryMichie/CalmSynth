# Safety

What keeps the engine's sound safe to hear, whatever a patch does (Rory, 21 October 2026). The object-based kit's levels are physical, and some of its blows peaked 22 dB over full scale; a player without a limiter of their own after the plugin could be hurt by one. The code is engine/src/safety.rs.

## 1. The limiter

On the final output, after everything the patch does, wherever the sound is heard: the plugin turns it on for the engine it plays (plugin/src/lib.rs), and so does the command line's render (render/src/notes.rs), which plays as the plugin does (`Engine::set_safety`). The render's `--no-limiter` leaves it off, for measuring a patch's own sound against a synth that does not limit (docs/cli/commands.md). It is off until turned on, so an engine within a module (the instrument kit's), the wavetable editor's, and the tests leave it off: the tests take the output for a measuring point, and send it pitches, gates, and note numbers far over 1. Turned on for every engine, 33 of the tests' files failed, and the DX7 measured against Dexed, whose law test voice goes over full scale, was 3.6 dB down.

What it does:

* Both channels go by one gain, so the image does not move.
* The gain falls at once, in the sample, to what keeps the louder channel at full scale, and comes back with a time constant of 0.1 s (`RELEASE_SECONDS`).
* It looks ahead at nothing, so it adds no latency; its first sample over is turned down in that sample, which on a single-sample blow is a clip, and on anything longer a dip.
* A sound that stays at or under full scale is untouched, to the bit.
* A sample that is not a number or infinite is made silence. The module that gave it is told of and built anew as before (docs/engine/state.md, section 7).

It is worked sample by sample on the stream, so it is the same in any blocks (principle 8).

## 2. Telling the player

Where the patch's own sound, before the limiter, went over full scale, the engine gives a reading from the output module that reads "over full scale" (`OVER`), its one number the loudest peak in dB over full scale, the same in both channels; and it is told though no voice sounds. It is told 0.1 s after the output first goes over (`GATHERED_SECONDS`), the loudest in that time: told at once, it was the first 64-sample chunk's, a sine 20 dB over told of as 12 as it rose. Then at most once a second (`TOLD_EVERY_SECONDS`), the loudest since it was last told: one blast is one message, and a patch that is too loud all the time says so once a second. Only the final output is told of, not each module's (Rory).

The controller says it, "Objects egg shaker: 22 dB over full scale, limited", by the patch's name, to a tenth of a dB under 10 and a whole one above (controller/CalmSynth/Readings.cs, `SayOver`). The command line's render prints it among the readings.

## 3. Off

The controller's safety dialog (docs/controller/dialogs.md, section 13) may turn the limiter off, in every instance, for a player who limits after the plugin (Rory, 9 November 2026, at a friend's ask): `set_safety` in the protocol, `Engine::set_limiting`. Off, the output is the patch's own, over full scale as it may be; a sample that is not a number is still made silence, and going over is still told, the controller saying "not limited" in place of "limited". The plugin turns it on again whenever it is loaded; the controller turns it off again as each instance connects, while the dialog has it off.

## 4. The level tone

A sine whose pitch says how loud an instance's output is, for hearing a level without a meter (Rory, 9 November 2026), set in the same dialog. The plugin plays it, so it comes out wherever the host's audio goes, an ASIO interface included, which the controller cannot reach. It is either mixed into the main output, after the limiter, and clipped there to full scale while the limiter is on; or played on the plugin's second output port, "Level tone", alone, which is silent unless the host routes it (in REAPER, the track's channels 3 and 4 to a hardware output with the master send left as it is). Either way it is never measured itself. Code: plugin/src/safety.rs.

What it hears is the loudest sample of each block of the final output before the limiter (`Engine::take_output_peak`), so it hears what the patch made, over full scale or not. That is the instance's output, not the host's master bus, which a plugin never sees. The level it follows rises at once and falls at 24 dB a second.

Its pitch is the level in dB laid straight onto semitones, 3 dB a semitone, from C4 at -36 dB to C5 at full scale:

* dB is a logarithm of amplitude and a semitone a logarithm of frequency, so a straight line between them is all the logarithm needed: every ratio of amplitude is the same interval wherever it falls. A level twice as loud, +6 dB, is two semitones up from anywhere.
* 3 dB a semitone puts the levels worth knowing on plain notes: -18 dB is F sharp 4, -12 dB G sharp 4, -9 dB A4, -6 dB A sharp 4, -3 dB B4.
* Under -36 dB it stays on C4 and fades, its gain falling in a line to nothing at -48 dB.
* Over full scale it wobbles from C5 up to E5 and back, the worst over held for 0.75 s so that a single blast is long enough to hear: at 3 wobbles a second just over, twice as fast for every 6 dB over, so 6 a second at 6 dB and 12 at 12 dB, at most 24.

It is a sine at -18 dB, its pitch, gain, and wobble gliding over 10 ms. Off, it is silent and starts again from nothing; with several instances each plays its own.

## 5. Tests

* engine/src/safety.rs: a sound under full scale untouched to the bit; a blast 22 dB over in one channel held to full scale in both, told once 0.1 s on, the gain back most of the way two time constants on, and the next told after a second with the loudest since; what is not a number made silence.
* engine/src/safety.rs also: turned off, a blast told but untouched, what is not a number still silence, and the peak before the limiter taken once.
* plugin/src/safety.rs: the level laid on the octave; a steady output a steady pitch at -18, -9, and -3 dB; silence falling at its rate and fading away; a tone never heard never sounding; the wobble's rate, its range over full scale, and its hold. plugin/src/editing.rs: `set_safety` reaching the audio thread's settings and building no plan.
* controller/CalmSynth.Tests (SafetyTests): the dialog's boxes sent to every instance, the defaults never sent, a warning silenced and kept, the history and its reset, and a new instance told as it connects.
* testing/tests/safety.rs: off, a patch 20 dB too loud is its own and nothing is said; on, it comes out no louder than full scale, told of twice in two seconds, the first by its own peak to a tenth of a dB.
