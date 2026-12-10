# The host input

What the host sends into the plugin, heard in the patch as sound (Rory, 6 November 2026): for CalmSynth as an effect, a vocoder's modulator, a sidechain, or anything else that works on sound from outside. The module is engine/src/modules/mixing/host_input.rs; the plugin's side is docs/plugin/clap.md, section 3.1.

## 1. The ports

The engine has five stereo input ports: the main input, sidechains 1 to 3, and the track's channels 1 and 2. Ten channels in all (`HOST_INPUT_CHANNELS`), in that order, left then right. The host decides what reaches each, as REAPER's pin connector does. CLAP gives a plugin no reliable way to know which ports the host has routed, so the layout is fixed, and the plugin measures what arrives instead (section 5).

REAPER plays whatever is on a track's channels through an instrument as well as into it, and no pin setting keeps it out (Rory, 7 November 2026, from the Cockos forum, "VSTi acting as an audio pass-through, even with no output"): audio sent to an instrument's channels 1 and 2 is heard dry on top of the instrument's output. So the instrument shows the host its channels 1 and 2 port first, where its output replaces them, then the main input, which REAPER's default pins put on channels 3 and 4, and the sidechains on 5 to 10, which a stereo track does not send on. The effect has no such trouble, its output replacing its input, and keeps its main input on channels 1 and 2; there the engine's channels 1 and 2 port is the main input again. Channels 1 and 2 come last among the engine's ports so that a patch saved with four keeps its port, and the controller says them with a warning (docs/plugin/clap.md, section 3.1).

## 2. How the input reaches a module

`Engine::process_with_input` takes the block's channels beside its events. The engine passes them down with every span as a `HostInput`, the channels and the sample of the stream the block began at, the way it passes where the host's song is (`Transport`). A module reads a channel over its span by `Voices::host_input`, which works out where in the block the span is from the sample the span begins at. Nothing is copied on the way; the plugin copies the host's buffers once, so that the output may be written while the input is read.

A channel the host does not send is silence, and so is anything outside the block. A flow oversampled counts its own samples, so within one the host input is silence: `Zoned` hands its modules no input (engine/src/zones.rs).

The renderer takes the input as whole channels from the start (`render_with_input`, `notes::render_with_input`), and the reference scheduler likewise (`render_one_sample_at_a_time_with_input`), so the engine in any blocks is held to the reference.

## 3. The module

The host input has an output for every port, main, sidechain 1 to 3, and channels 1 and 2, so that one module gives a patch its sound and its sidechains (Rory, 10 December 2026: "it should just have all the outputs it can, so you don't have to make a new one for a sidechain"); until patch format 15 it gave one port, chosen by a setting, from an output called "audio" (docs/files/patchfile.md, section 4). Its one setting is the channels, for every port alike: stereo, the left or the right alone on both sides, or the mid, (left + right) / 2, or the side, (left - right) / 2, on both sides, as the mid side split has them. It is a setting and not an input: which wire comes in is a choice, and an input would want a crossfade between wires. It is not late. A patch may have as many as it likes.

Its voicing is global, and fixed: the host sends one signal, whatever the keys. So where it goes decides when it is heard:

* after the voice sum: always, as it came, so the patch is an effect, keys or none;
* into the voice sum: once, through the sum's amplitude and dB as the newest voice has them (engine/src/modules/core/voice_sum.rs; docs/engine/voices.md, section 5). With nothing on the sum's amplitude it is heard always, at the level the sum rests at; with an envelope there it is heard as the newest note's envelope opens, and not between notes;
* into a module per voice: every voice hears it, and it sounds through the voices while they sound. A resonator per voice tuned to its note rings the input at the chord held.

## 4. The effect

The plugin file holds a second plugin, CalmSynth Effect, the same code with features audio effect and stereo, which starts from the host's input straight into the output, after the voice sum (`calmsynth_editing::effect_patch`), not the player's init patch (docs/plugin/clap.md, section 1.3).

## 5. What is arriving

The audio thread keeps the loudest sample of each port since the link last read (`Running::count_inputs`), and `info` carries them once a second (`inputs`, protocol version 54). Instance information has a line of what arrived on each in the last second, "main, peak -12 dB" or "sidechain 2, silent"; the controller said the same beside each choice of the port setting while there was one (docs/controller/tree.md, section 9).

## 6. Tests

testing/tests/host_input.rs: the main input into the voice sum is heard as sent to the bit, with no key held and under a chord; every port, channels 1 and 2 among them, with every choice of channels gives what it says; nothing sent is silence; through a gain per voice it sounds only while a voice does; and the same in any blocks as the reference, into the sum and through the voices. plugin/src/patch.rs: the effect's starting patch passes its input straight through, keys or none. plugin/src/lib.rs: the instrument shows the host channels 1 and 2 first and the effect its main input, each port with the ID it had.

## 7. Open

* CLAP's `audio-ports-activation`, where a host tells a plugin a port is inactive, would let the plugin skip a port the host has not routed and say so without waiting for a second of silence. Whether REAPER implements it is not known.
* A flow oversampled could hear the input raised to its rate, as a crossing raises sound.
* Initialize in an effect instance loads the player's init patch, an instrument's.
* Built on it, 9 November 2026: the pitch detector, YIN giving pitch, a gate, and an onset detector's new notes as a source of notes (engine/src/modules/notes/pitch_detector.rs). Still open: an onset detector giving triggers on its own.
