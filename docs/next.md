# CalmSynth: Next

What the next session is to do. Read it first; rewrite it when a session ends.

## 1. Where things stand

Two things were built and not yet heard:

* **Mid side split and join** (docs/modules/mixing/mid-side.md): two kinds under mixing. The names are Claude's and are Rory's to change. public-manual.md, section 5.6, does not mention them yet; a sentence is suggested in the session's report.
* **A module found not a number is built anew** (docs/engine/state.md, section 7): the engine finds it, the player hears "filter1 not a number, made anew" (the words are Claude's suggestion, in Readings.cs, and are Rory's to change), and the plugin's link builds it anew with the rings at its ports. Not yet heard in REAPER: the way to hear it is a feedback loop past the voice sum with a gain in it turned far up, then the gain turned down; before, the instance stayed silent.

The workspace suite is due on the workstation: the handover and the planner changed (`cargo test --workspace`). The suites run here passed: unsound, edits, rests, probe, kinds, allocation, saving, taps, effects, the plugin, and the controller.

## 2. How to start

1. `git pull`; `cargo build --release -p calmsynth-cli`; `.\build-clap.ps1` with REAPER closed; `dotnet build` in controller.
2. Read this file, then the files of whatever is being worked on.
