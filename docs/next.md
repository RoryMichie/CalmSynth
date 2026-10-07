# CalmSynth: Next

What the next session is to do. Read it first; rewrite it when a session ends.

## 1. Where things stand

Two things were built and not yet heard:

* **Mid side split and join** (docs/modules/mixing/mid-side.md): two kinds under mixing. The names are Claude's and are Rory's to change. public-manual.md, section 5.6, does not mention them yet; a sentence is suggested in the session's report.
* **A module found not a number is built anew** (docs/engine/state.md, section 7): the engine finds it, the player hears "filter1 not a number, made anew" (the words are Claude's suggestion, in Readings.cs, and are Rory's to change), and the plugin's link builds it anew with the rings at its ports. Not yet heard in REAPER: the way to hear it is a feedback loop past the voice sum with a gain in it turned far up, then the gain turned down; before, the instance stayed silent.

The workspace suite has passed on the workstation since the handover and the planner changed; nothing is due.

**The granulized sub is to be rebuilt before it is committed again.** patches/granulized sub.calmsynth embeds sub.wav, a Virtual Riot sample that is paid for and cannot be given away; the working copy's re-save of it (format 5, density 640, periods 2) is not to be committed. The sub is to be replaced by a render of the superclean square, embedded in its place, and the patch then added to CalmSynth-Factory under bass. The version in this repository's history since the first commit of the patch also embeds the sample; the repository is private, and the history must be rewritten before it is ever made public.

## 2. How to start

1. `git pull`; `cargo build --release -p calmsynth-cli`; `.\build-clap.ps1` with REAPER closed; `dotnet build` in controller.
2. Read this file, then the files of whatever is being worked on.
