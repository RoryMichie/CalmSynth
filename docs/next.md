# CalmSynth: Next

What the next session is to do. Read it first; rewrite it when a session ends.

## 1. Where things stand

The docs were restructured on 6 October 2026 into the topic tree CLAUDE.md section 3 describes. The old files (decided, open, proposed, built, tests, internals, formulas, running, analysis, docs/kits) are gone and live in git history. Every unbuilt design and known problem is now in the "Open" section of its file; docs/ideas.md holds those with no file of their own.

The workspace suite has not been run since the taps changed the engine's process loop; it is due on the workstation.

## 2. Fixed after the rewrite, to be heard

Checking the old docs against the code found nine places the code did not do what was meant; all are fixed. Two change the sound:

* **The spring reverb's chaos now reaches its targets** (docs/modules/effects/spring-reverb.md, section 3). Surge's never did, so its chaos moved the delay by a fraction of a percent; now it spans the full 7 percent, along raised-cosine segments of 50 ms. At a chaos of 1 that bends the pitch by up to about 3 semitones; chaos^3 keeps the lower half of the knob subtle. Rory to hear it against Surge's, and say whether the range wants scaling down. The knock gate is read every sample now, so a gate of any length knocks.
* **A macro moves to a new value in a straight line over 5 ms,** as a rest does, where it used to ease.

The rest: the instrument kit's and function's descriptions (about.rs), `calmsynth migrate` keeping the author, PROTOCOL.md's version, the granulator's mix held to 0 to 1, and the function giving 0 for infinity as for no number.

## 3. Resampling as Serum does, awaiting Rory

reference/serum-resample.md has Serum's resample, read from its binary, and why the hypergrowl went to static: the recipe followed had a sine on the frame where Au5's has a ramp, and stopped before the clean-up that makes the growl (section 5 there). Rory to decide, when ready:

* Whether CalmSynth's resample becomes Serum's (F0 at 2048 times its frequency, 256 periods in order), as an option or in its place; the Note and Seconds of the dialog would go.
* "Normalize each", the one step of Au5's recipe CalmSynth lacks: each frame to its own peak, a table edit beside `normalize`.

The renders, and the whole recipe built as a patch, are in Rory's desktop folder "hypergrowl renders"; the tables were made by a script that follows Serum's procedure, not by the plugin.

## 4. Carried over

* **The fitter in the controller** is built; Rory to try it on note.wav, with a vibrato envelope or the chorus's rate held lower (docs/cli/analysis.md).
* **Serum's static filters:** the comb's flange form and the static phaser to be heard on a growl bass, keytracked, against Serum (docs/modules/filters/comb.md, static-phaser.md).
* **The controller and plugin want rebuilding** for the last session's changes. No protocol change.
* The bow's friction, the pan flute's sharp top, the piano's soundboard, half-pedalling, the pluck as a displacement, and the kit's evening are in docs/modules/kits/instrument-kit.md and the parts' files, under Open.

## 5. How to start

1. `git pull`; `cargo build --release -p calmsynth-cli`; `.\build-clap.ps1` with REAPER closed; `dotnet build` in controller.
2. Read this file, then the files of whatever is being worked on.
