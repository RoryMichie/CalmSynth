# CalmSynth: Next

What the next session is to do. Read it first; rewrite it when a session ends.

## 1. Where things stand

The docs were restructured on 6 October 2026 into the topic tree CLAUDE.md section 3 describes. The old files (decided, open, proposed, built, tests, internals, formulas, running, analysis, docs/kits) are gone and live in git history. Every unbuilt design and known problem is now in the "Open" section of its file; docs/ideas.md holds those with no file of their own.

The workspace suite has not been run since the taps changed the engine's process loop; it is due on the workstation.

## 2. Found by the rewrite: code that does not do what was meant

Each was found by checking the old docs against the code. Comments that were simply stale have been fixed; these want a decision or a code change.

1. **The spring reverb's chaos never reaches a target.** A new target is drawn every 32 samples and the 50 ms ramp toward it restarts each time, so the delay moves 32/2400 of the way and wanders as a smoothed random walk. Either fix it to reach each target, or keep the walk if it sounds right and say so in docs/modules/effects/spring-reverb.md.
2. **The spring's knock gate is read every 32 samples,** so a gate shorter than that is missed.
3. **engine/src/about.rs, the instrument kit's description:** the knock is said to be -60 in every preset (the piano's is -18), the pan flute is missing, and the setting is called "instrument" where it is "preset".
4. **engine/src/about.rs, the function's description:** says the output is held to the formula's lowest and highest, which is true only for the ranges -1 to 1 and 0 to 1.
5. **`calmsynth migrate` loses a patch's author,** saving with `save` and not `with_author` (docs/files/patchfile.md, Open).
6. **protocol/PROTOCOL.md says version 24;** the code is 25.
7. **A macro eases toward its value** (about two thirds of the way in 5 ms), where rests move in a straight line over 5 ms. Probably fine; worth deciding whether macros should glide as rests do.
8. **The granulator's mix is not held to 0 to 1,** unlike every other effect's.
9. **Function results:** infinity passes through the program path, where the table path makes it 0.

## 3. Carried over

* **The fitter in the controller** is built; Rory to try it on note.wav, with a vibrato envelope or the chorus's rate held lower (docs/cli/analysis.md).
* **Serum's static filters:** the comb's flange form and the static phaser to be heard on a growl bass, keytracked, against Serum (docs/modules/filters/comb.md, static-phaser.md).
* **The controller and plugin want rebuilding** for the last session's changes. No protocol change.
* The bow's friction, the pan flute's sharp top, the piano's soundboard, half-pedalling, the pluck as a displacement, and the kit's evening are in docs/modules/kits/instrument-kit.md and the parts' files, under Open.

## 4. How to start

1. `git pull`; `cargo build --release -p calmsynth-cli`; `.\build-clap.ps1` with REAPER closed; `dotnet build` in controller.
2. Read this file, then the files of whatever is being worked on.
