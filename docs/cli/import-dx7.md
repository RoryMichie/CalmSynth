# Importing DX7 voices

`calmsynth import <file.syx> -o <out>` makes CalmSynth patches from Yamaha DX7 sysex. A file holding one voice makes the patch file `out`; a bank, or any file of several voices, makes a folder `out` with a patch for each, named by its number and the voice's name ("11 E.PIANO 1.calmsynth"). Each is the DX7 flow (flows/README.md, section 2) set to the voice, so every voice of the DX7's large library plays on the DX7's laws (engine/src/modules/kits/classic_fm.rs, `Laws::Dx7`). `--force` writes over what is there.

The controller's Open patch, on a .syx, does the same in the plugin, a voice at a time (docs/controller/dialogs.md, section 7; `import_dx7_quietly` in cli/src/app.rs), the patch made in %TEMP%\calmsynth-import and loaded.

Code: dx7/src/lib.rs reads the sysex (reference/dx7-sysex.md); dx7/src/import.rs gives the steps; cli/src/app.rs, `import_dx7`, carries them out as the Serum import's are (docs/cli/import.md), by `build`, and writes the batch beside each patch, the report its description.

## 1. What is read

The single voice dumps and bank dumps among a file's sysex messages, in order; or, with no sysex, 4096 bytes as a bank's data or 155 as a voice. Said, and gone on from: a checksum that disagrees with its data, read all the same; a message that is not a DX7 voice or bank (function data, a TX802's performance), left out; a parameter above its range, as some banks of the time have, held to its range and named ("Voice 7, BRASS 2: operator 3 detune held to the DX7's range."). A file with no voice is refused.

## 2. What is made

On the saw patch (calmsynth_editing::saw_patch), as the Serum import begins:

1. The patch is named after the voice, and its saw taken away.
2. The DX7 flow inserted free (`insert-flow`). The flow is carried inside the command line, and written to %LOCALAPPDATA%\CalmSynth\flows\DX7.calmflow where that file differs from it, so the patch's flow has a file to update from.
3. Every one of the voice's numbers set: an operator's on the kit, "operator 1 output level" and the rest, detune less 7 as the kit counts it from -7; the voice's on the kit and the LFO, the algorithm plus 1, the transpose less 24 as the kit's pitch in semitones; and the oscillator mode, curves, oscillator key sync, LFO wave, and LFO key sync as their choice controls' options.

Nothing is stood in for: the flow is the DX7. Left as the flow has them, and said: the modulation wheel's and aftertouch's ranges and assignments, which are the DX7's function settings and not in a voice. The report also says the algorithm, its carriers, the feedback, the LFO, and each operator's keyboard level scaling.

A bank of 32 imports in under a second.

## 3. Measured

The flow plays with the Mark I's grit (engine/src/modules/kits/classic_fm.rs, `FmKit::grit`), so every voice imported does. Every voice of a DX7 factory bank and of Dexed's first bank, imported, plays as Dexed's own engine plays it within a median of 0.1 dB heard, 0.7 with the clean sine (engine/src/modules/kits/dx7.rs). A voice made to reach most of the laws, imported, is within 0.04 dB of Dexed in every 50 ms of a note.

Against Dexed itself, its VST2 (0.9.4, C:\admin\plugins\Dexed.dll) hosted by `dexed-host` (dx7/src/bin/dexed-host.rs, through the serum crate's host, which hands it the voice as a single voice dump): the factory bank's 32 voices at C3, held 2 s, a median of 0.3 dB heard apart with grit and all but one within 1.9, where the clean sine was 0.8 and 4.3. The one, TRAIN, is a tremolo whose speed law Dexed changed after 0.9.4, to the table the kit follows. Phrases levelled to -16 LUFS, with grit: an electric piano's chords 0.2 dB, a brass's 0.7, a bell's 0.0 to 0.1, and a bass's quick notes 0.5 to 0.6, where the clean sine was 1.5 to 1.9, 0.8 to 1.2, 0.1 to 0.2, and 2.7 to 4.6.

## 4. Tests

dx7/src/lib.rs: a voice packed and unpacked is itself; a bank dump reads as its 32 voices, with sysex around it or without; single voice dumps read in order with a message that is not a voice said and left out; a checksum that disagrees and a value out of range said; the checksum makes the sum whole 128s; a file with no voice refused. dx7/src/import.rs: the carriers are the DX7's; a voice sets every number and choice; every step names a module and an input of the flow the command line carries; a file name keeps what a file name can hold. plugin/src/editing.rs: a bank's eleventh voice imported and planned, nothing said and its report the description; a voice the file does not hold refused, nothing changed. The controller's: the voices' names read from a bank, a single voice, messages among others, and data with no sysex; Import DX7 sysex saying the first voice's name; the brackets stepping through a bank's voices, round to the previous file's last voice and on to the next file's first; a file with no voice sent to the plugin with nothing said.

## 5. Open

* A voice's operator on or off, which the DX7's panel keeps and its voice data does not, is not read; Dexed keeps it in a 156th byte of its own.
