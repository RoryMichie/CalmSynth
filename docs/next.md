# CalmSynth: Next

What the next session is to do. Read it first; rewrite it when a session ends.

## 1. Where things stand

The docs were restructured on 6 October 2026 into the topic tree CLAUDE.md section 3 describes. The old files (decided, open, proposed, built, tests, internals, formulas, running, analysis, docs/kits) are gone and live in git history. Every unbuilt design and known problem is now in the "Open" section of its file; docs/ideas.md holds those with no file of their own.

The workspace suite passed on the workstation after the taps, tempo sync, and the audio-rate crossfade, the random patches with it; no file took over 10 s. The benchmarks have not been run since tempo sync: an unsynced input costs one comparison more a span, and a synced one a multiply a sample.

### 1.1. Drum patches to be heard

Four drum patches by Claude are in CalmSynth-Factory, patches/drum, each measured to the README's loudness and its macros swept, none yet heard:

* **Tuned Sine Kick:** tail at the key, designed at G1 (49 Hz); mono with its phase free running, so a hit cuts the last without a click, and each hit after the first starts at another phase. Listen for whether later hits sound alike.
* **Snappy Snare:** a membrane at the Bessel ratios, wires following the head, a 22 dB soft clip holding the stick's spike. Designed at G3. Listen for whether the clip is heard as crunch at soft velocities.
* **Round Tom:** the snare's head without wires, softer stick, 2 semitones of tension bend at 0.8. Designed at C3, for fills up the keys.
* **Metallic Hat:** six squares at the 808's frequencies, band passed at 8 kHz, at fixed frequencies whatever the key; mono, so a closed hit chokes an open one. Macros open, bright, sizzle.

Which key each is designed at, and whether the hat should follow the key as the others do, are Rory's to change.

### 1.2. Macros from -1 to 1, and set from the controller, built, to be tried in REAPER

Protocol 30: the plugin and the controller want rebuilding together, with REAPER closed.

* **A macro's range** (docs/modules/modulators/macro.md, section 3.1): a setting, "0 to 1" or "-1 to 1", on the macro module. The host's parameter stays 0 to 1; from -1 to 1 the module gives out 2 v - 1, the host shows that, and its default is 0.5 from the next full rescan. Changing the range keeps every modulation's line ("adds 0 to 0.1875" becomes "adds -0.1875 to 0.1875") and moves the macro to its middle or to 0, telling the host.
* **Set from the controller** (docs/controller/tree.md, section 4): a macro module's "value" line, after its outputs, in the module's own range; Enter types it, Ctrl+Up and Down nudge by a twentieth. The host moving it changes the line silently. The command line's `--macro` takes the module's units too.
* To try: a macro set to -1 to 1 in REAPER, that the host's knob and automation read -1 to 1 and the lane follows the controller's nudges; and whether REAPER takes the default of 0.5 after the plugin is restarted. Endless Riser's speed could then fall below its centre; not yet changed in the factory patch.

## 2. Fixed after the rewrite, to be heard

Checking the old docs against the code found nine places the code did not do what was meant; all are fixed. Two change the sound:

* **The spring reverb's chaos now reaches its targets** (docs/modules/effects/spring-reverb.md, section 3). Surge's never did, so its chaos moved the delay by a fraction of a percent; now it spans the full 7 percent, along raised-cosine segments of 50 ms. At a chaos of 1 that bends the pitch by up to about 3 semitones; chaos^3 keeps the lower half of the knob subtle. Rory to hear it against Surge's, and say whether the range wants scaling down. The knock gate is read every sample now, so a gate of any length knocks.
* **A macro moves to a new value in a straight line over 5 ms,** as a rest does, where it used to ease.

The rest: the instrument kit's and function's descriptions (about.rs), `calmsynth migrate` keeping the author, PROTOCOL.md's version, the granulator's mix held to 0 to 1, and the function giving 0 for infinity as for no number.

## 3. Tempo sync, Serum's resample, and duplicate, built, to be tried in REAPER

* **Tempo sync** (docs/engine/tempo.md): a "tempo sync" switch on every module with an input in hertz or seconds; on, hertz times and seconds over the host's tempo / 120. The plugin reads the tempo from CLAP's transport. To try: an LFO synced in REAPER, the tempo changed while it plays.
* **The resample is Serum's** (docs/files/wavetables.md, section 4.1; reference/serum-resample.md): Length, "Tempo sync, length in minims", Frames, Pre-roll seconds, and a Normalize list (each frame, the default; whole table; off) in the dialog; 2 minims is Serum's bar. Au5's hypergrowl is confirmed in the plugin with the 2-bar ramp synced. A new wavetable oscillator is spectral between frames. The editor has Normalize each frame on Ctrl+Shift+N and the snippet "take out the fundamental". Rory is trying the normalize list on growls; the dialog's names are his to change.
* The resample takes the left channel, as Serum does, where it took the mean; a wide patch resamples differently.

* **Duplicate, Ctrl+C** (docs/controller/tree.md, section 8.5; docs/engine/graph.md, section 7): a copy of the module with its settings and connections, each to the same module as the original's, its modulations copied with it. Protocol 27. To try: duplicate an oscillator that an LFO modulates, and an LFO that moves something; the name of the copy, and whether mutes and solos should be copied (they are not), are Rory's to change.

* **Audio-rate crossfade and the rebuild time** (docs/modules/oscillators/wavetable.md, sections 3.1 and 3.8): a sixth interpolation that reads the table's mipmaps sample by sample, so the frame can be moved at audio rate with nothing folding back, and a "rebuild time" setting in milliseconds, 7 to begin with, any time above 0. The spectral warp does nothing in the audio-rate crossfade. Measured and tested; not yet heard. To try: a wavetable's frame moved by an oscillator at 100 to 400 Hz, audio-rate against crossfade at 7 ms and at 1 ms; and how long a 256-frame table takes to make its mipmaps when the choice is first made (79 MB; the unison wall's default table took 18 ms more to plan).

The renders of the hypergrowl, Serum's way by a script and the plugin's own ("built in, 2-bar ramp, pass 5"), and the whole recipe as a patch, are in Rory's desktop folder "hypergrowl renders".

## 4. Carried over

* **The fitter in the controller** is built; Rory to try it on note.wav, with a vibrato envelope or the chorus's rate held lower (docs/cli/analysis.md).
* **Serum's static filters:** the comb's flange form and the static phaser to be heard on a growl bass, keytracked, against Serum (docs/modules/filters/comb.md, static-phaser.md).
* **The controller and plugin want rebuilding** together, with REAPER closed: protocol 29, `info`'s `worst_debt`. The controller now speaks only when the instance falls more than 10 ms behind, a debt that each block adds its time to and takes its budget from, in place of any block over 100 percent (docs/plugin/clap.md, section 10). Played live, blocks of 150 percent were heard as nothing, where Rory heard one sample of silence in a held FM chord in a blind test. To try: the 80s FM Piano held with the pedal, which spiked before; Ctrl+I says "behind at most". CALMSYNTH_THREADS is set to 1 in Rory's user environment on the workstation, to see whether the slow blocks thin out without the host's pool; remove it (`reg delete HKCU\Environment /v CALMSYNTH_THREADS /f`, then restart REAPER) once that is known, or when tracks with many patches show whether the pool pays.
* The bow's friction, the pan flute's sharp top, the piano's soundboard, half-pedalling, the pluck as a displacement, and the kit's evening are in docs/modules/kits/instrument-kit.md and the parts' files, under Open.

## 5. How to start

1. `git pull`; `cargo build --release -p calmsynth-cli`; `.\build-clap.ps1` with REAPER closed; `dotnet build` in controller.
2. Read this file, then the files of whatever is being worked on.
