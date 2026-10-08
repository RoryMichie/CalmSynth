# CalmSynth: Next

What the next session is to do. Read it first; rewrite it when a session ends.

## 1. Where things stand

Built and not yet heard:

* **Edge smoothing, a setting of the VA oscillator and the MSEG** (docs/modules/oscillators/va.md, sections 2 and 3.1; mseg.md, sections 2.3 and 3.4): smooth or none. Smooth is the polyBLEP as it was; none leaves the shape plain at every sample. A module inserted free has none, so a free saw is a true ramp; one inserted as a sound has smooth, and an existing patch loads as it played. The cause: smoothed, the saw's sample nearest its jump is pulled toward the middle, as far as 0, which is nothing as a wave but a click once a cycle to a fade shaped to be 0 at the ends, and a wrong value to a sample and hold or a comparator; the Endless Riser in CalmSynth-Factory met it and takes its fades from sines instead, which still holds. To hear: a free VA saw into a Function `1 - abs(x)` into a gain, at 4 Hz, with the setting each way; smooth clicks four times a second, none does not. The name "edge smoothing" and its options are Claude's and are Rory's to change.
* **The piano preset is heard through its board** (docs/modules/kits/instrument-kit.md, sections 5.1 and 6.8): 768 modes, the strings silent, the board's lowest modes one to a key so no bass note is dead, its radiation level up to a coincidence input (1500 Hz) and falling beyond, the sides alike in the bass and apart in the treble. Every saved patch keeps the body it was saved with. The kit evens itself at the patch's own rests now (section 6.7, and docs/engine/graph.md, section 4, `ModuleSpec::at_rests`), so a patch whose hammer or board differs from the preset's is as even as the preset. To hear: a new piano in REAPER against patches/piano kit.calmsynth, which keeps the plate.
* **patches/arius grand.calmsynth** (instrument-kit.md, section 7): the piano through its board, no room, no shelf, tuned to A 440 with a stretch from the recording of Clair de Lune on a Yamaha Arius in the knowledge base's root, its stiffness and decays read from the recording and its hammer set by its partials at four notes. Nothing was fitted, the recording being chords under the pedal throughout. To hear: whether the treble is still too bright (its F5's second partial is 10 dB over the recording's) and whether the bass fundamentals, now on a mode each, sit right. Its hammer, 300 to 8000 Hz, and the board's coincidence are the knobs.
* **The demos are re-rendered** with the final board (demos/raindrop piano, measurements.txt): all four within 2 dB of one another now that each is evened at its own rests.
* **The spacing and the board** as before (sections 4.1, 4.6, 6.1, 6.8), the board now with the coincidence input; the raindrop board patch refitted to it.
* **demos/track_note.py and demos/onsets.py**, the per-note reading of a polyphonic recording, which `partials` is to gain (docs/cli/analysis.md, section 12).
* **The measures in the controller** (docs/controller/dialogs.md, section 11), **mid side split and join** (docs/modules/mixing/mid-side.md), and **a module found not a number is built anew** (docs/engine/state.md, section 7): as before, not yet heard; the names and words are Claude's and are Rory's to change.

Fixed on the way, in the engine and the command line, so the controller has them too: a modulation now takes its source's new ends when a setting or a rest moves the source's range, keeping the minimum and maximum the player set (docs/engine/modulation.md, section 3; a macro's still keep their line), where it kept the ends it was made with and a stretch meant to add 0.005 semitones added 0.47; and `--tap "free fn1 out"` finds the output named "out", where it read "out" as the side (docs/cli/analysis.md, section 2; the controller always adds the side and was unaffected).

The workspace suite has passed on the workstation with everything but the edge smoothing in, after one gesture test's bound was widened (three notes through the board peak 2.3 times one, where three kits added would be three). The edge smoothing passed dsp's oscillator tests and testing's mseg, gestures, kinds, saving, signals, allocation, and wavetable files, and the plugin's, patch file's, and engine's; the workspace suite is due on the workstation. The clap in build/ is not rebuilt with it: REAPER held the file. The controller did not change, as settings reach it by name.

**The granulized sub is to be rebuilt before it is committed again.** patches/granulized sub.calmsynth embeds sub.wav, a Virtual Riot sample that is paid for and cannot be given away; the working copy's re-save of it is not to be committed. The sub is to be replaced by a render of the superclean square, embedded in its place, and the patch then added to CalmSynth-Factory under bass. The repository's history also embeds the sample and must be rewritten before it is ever made public.

## 2. How to start

1. `git pull`; `cargo build --release -p calmsynth-cli`; `.\build-clap.ps1` with REAPER closed; `dotnet build` in controller.
2. Read this file, then the files of whatever is being worked on.
