# CalmSynth: Next

What the next session is to do. Read it first; rewrite it when a session ends.

## 1. Where things stand

Built and not yet heard:

* **The spacing and the board**, two additions to the instrument kit (docs/modules/kits/instrument-kit.md, sections 4.1, 4.6, 6.1, and 6.8), made because the recording of Raindrop Postlude is wide from the first millisecond of a note where the kit's attack was a panned point, and because the kit's plate is a violin's body under a piano. The spacing input puts a note's far side late by its distance from the middle of the keyboard, as a pair of microphones over the bridge hears it. The board body is a piano's board as statistics: hundreds of modes evenly spread in hertz, each heard on two sides at a magnitude and a phase of its own, alike in the bass and apart above 1.5 kHz, with a soundboard width input. **To hear: demos/raindrop piano, four renders of one phrase**, 1 the plate as the patch had it, 2 with the spacing, 3 through the board alone (patches/raindrop piano board.calmsynth), 4 the board at half width; measurements.txt beside them. Listen for the width of the attack on the bass note and the treble run between 1 and 2, and on everything between 1 and 3; and for the tone through the board, whether it is still too dark or now has the mids. The width and the spacing numbers are Claude's first; the board's level, decay, frequency, shelf, and room were fitted to the recording's quiet D4 and may want moving by ear. Every preset rests at no spacing and the plate, so nothing already made has changed.
* **patches/raindrop piano.calmsynth**: the piano kit set from the recording (instrument-kit.md, section 7): tuned to A 444, a softer hammer with 26 dB of dynamics, decays about half the preset's, a high shelf of -21 dB above 1.2 kHz and a room for the recording's darkness, the treble level +26 dB to hold the top up under the shelf. The recording's remaining distance is in the kit's Open section: the felt's spectrum falls too steeply above its corner, the pairs are one geometric line where the piano has a knee, a repeated key starts a second set of strings, and the board is flat where a real one rises toward coincidence.
* **demos/track_note.py and demos/onsets.py**: Python that reads a polyphonic recording note by note, which `partials` cannot (docs/cli/analysis.md, section 12). `partials --note <note> --at <seconds>` and a velocity table are what the command line is to gain from them.
* **The measures in the controller** (docs/controller/dialogs.md, section 11): the palette's category "Analysis" has Analyze, Tap, Compare with a recording, Differ two recordings, Partials, Movement, Show report, and Open report. Each runs the command line in the background and shows the report as a tree, which Save report writes as JSON and Open report reads back. The command names, the report titles, the words said, and the shape of the tree are Claude's and are Rory's to change; no keys are bound yet. The command line needs to be built in release or set with Set command line.
* **Mid side split and join** (docs/modules/mixing/mid-side.md): two kinds under mixing. The names are Claude's and are Rory's to change. public-manual.md, section 5.6, does not mention them yet.
* **A module found not a number is built anew** (docs/engine/state.md, section 7): the player hears "filter1 not a number, made anew". Not yet heard in REAPER.

The engine changed (the kit's inputs, a new body, `modal::run_stereo`): **the workspace suite is due on the workstation.** The kit, allocation, kinds, saving, and dsp modal tests pass; the clap has not been rebuilt this session, so REAPER has the old kit until `.\build-clap.ps1` is run.

**The granulized sub is to be rebuilt before it is committed again.** patches/granulized sub.calmsynth embeds sub.wav, a Virtual Riot sample that is paid for and cannot be given away; the working copy's re-save of it is not to be committed. The sub is to be replaced by a render of the superclean square, embedded in its place, and the patch then added to CalmSynth-Factory under bass. The repository's history also embeds the sample and must be rewritten before it is ever made public.

## 2. How to start

1. `git pull`; `cargo build --release -p calmsynth-cli`; `.\build-clap.ps1` with REAPER closed; `dotnet build` in controller.
2. Read this file, then the files of whatever is being worked on.
