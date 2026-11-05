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

## 3. Tests

* engine/src/safety.rs: a sound under full scale untouched to the bit; a blast 22 dB over in one channel held to full scale in both, told once 0.1 s on, the gain back most of the way two time constants on, and the next told after a second with the loudest since; what is not a number made silence.
* testing/tests/safety.rs: off, a patch 20 dB too loud is its own and nothing is said; on, it comes out no louder than full scale, told of twice in two seconds, the first by its own peak to a tenth of a dB.
