# CalmSynth: Next

What the next session is to do. Read it first; rewrite it when a session ends.

## 1. Where things stand

The docs were restructured on 6 October 2026 into the topic tree CLAUDE.md section 3 describes. The old files (decided, open, proposed, built, tests, internals, formulas, running, analysis, docs/kits) are gone and live in git history. Every unbuilt design and known problem is now in the "Open" section of its file; docs/ideas.md holds those with no file of their own.

The workspace suite has not been run since the taps changed the engine's process loop, nor since tempo sync changed how every input is heard; it is due on the workstation. The benchmarks have not been run since tempo sync either: an unsynced input costs one comparison more a span, and a synced one a multiply a sample.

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

The renders of the hypergrowl, Serum's way by a script and the plugin's own ("built in, 2-bar ramp, pass 5"), and the whole recipe as a patch, are in Rory's desktop folder "hypergrowl renders".

## 4. Carried over

* **The fitter in the controller** is built; Rory to try it on note.wav, with a vibrato envelope or the chorus's rate held lower (docs/cli/analysis.md).
* **Serum's static filters:** the comb's flange form and the static phaser to be heard on a growl bass, keytracked, against Serum (docs/modules/filters/comb.md, static-phaser.md).
* **The controller and plugin want rebuilding** for the last session's changes, together: protocol 28.
* The bow's friction, the pan flute's sharp top, the piano's soundboard, half-pedalling, the pluck as a displacement, and the kit's evening are in docs/modules/kits/instrument-kit.md and the parts' files, under Open.

## 5. How to start

1. `git pull`; `cargo build --release -p calmsynth-cli`; `.\build-clap.ps1` with REAPER closed; `dotnet build` in controller.
2. Read this file, then the files of whatever is being worked on.
