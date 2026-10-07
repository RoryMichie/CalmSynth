# CalmSynth: Next

What the next session is to do. Read it first; rewrite it when a session ends.

## 1. Where things stand

Built and not yet heard:

* **patches/raindrop piano.calmsynth**: the piano kit set from the recording of a solo piece (Raindrop Postlude, a .webm in the knowledge base's root), measured as docs/modules/kits/instrument-kit.md, section 7, says: tuned to A 444, a softer hammer with 26 dB of dynamics, decays about half the preset's, a high shelf of -21 dB above 1.2 kHz and a room at a mix of 0.22 for the recording's darkness and width, the treble level +26 dB to hold the top up under the shelf. To hear: the opening's repeated D4 at a low velocity against the recording's first bars; a chord at full velocity; the top two octaves, which are 13 dB under C1 at one velocity and may want the level pair moved. The recording's remaining distance from the patch is structural and is listed in the kit's Open section: the felt's spectrum falls too steeply above its corner, the pairs are one geometric line where the piano has a knee, a repeated key starts a second set of strings, and the board.
* **demos/track_note.py and demos/onsets.py**: Python that reads a polyphonic recording note by note, which `partials` cannot (docs/cli/analysis.md, section 12). `partials --note <note> --at <seconds>` and a velocity table are what the command line is to gain from them.
* **The measures in the controller** (docs/controller/dialogs.md, section 11): the palette's category "Analysis" has Analyze, Tap, Compare with a recording, Differ two recordings, Partials, Movement, Show report, and Open report. Each runs the command line in the background and shows the report as a tree, which Save report writes as JSON and Open report reads back. The command names, the report titles, the words said ("Analysing.", "Measured; the report is ready.", "Not measured: ..."), and the shape of the tree are Claude's and are Rory's to change; no keys are bound yet. To hear it: an instance in REAPER, Analyze at a note; Tap standing on a modulated cutoff; Compare against a render. The command line needs to be built in release (`cargo build --release -p calmsynth-cli`) or set with Set command line.
* **Mid side split and join** (docs/modules/mixing/mid-side.md): two kinds under mixing. The names are Claude's and are Rory's to change. public-manual.md, section 5.6, does not mention them yet.
* **A module found not a number is built anew** (docs/engine/state.md, section 7): the player hears "filter1 not a number, made anew" (the words are Claude's suggestion, in Readings.cs). Not yet heard in REAPER: the way to hear it is a feedback loop past the voice sum with a gain in it turned far up, then the gain turned down.

No engine code changed this session, so the workspace suite is not due.

**The granulized sub is to be rebuilt before it is committed again.** patches/granulized sub.calmsynth embeds sub.wav, a Virtual Riot sample that is paid for and cannot be given away; the working copy's re-save of it (format 5, density 640, periods 2) is not to be committed. The sub is to be replaced by a render of the superclean square, embedded in its place, and the patch then added to CalmSynth-Factory under bass. The version in this repository's history since the first commit of the patch also embeds the sample; the repository is private, and the history must be rewritten before it is ever made public.

## 2. How to start

1. `git pull`; `cargo build --release -p calmsynth-cli`; `.\build-clap.ps1` with REAPER closed; `dotnet build` in controller.
2. Read this file, then the files of whatever is being worked on.
