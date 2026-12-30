# Writing an import

What the imports of other synths' presets share, and how one for another synth is written (Rory, 3 December 2026: "I have plans to add other synths as well later, so it might be worth some abstraction"). There are four: Serum's (import.md; the serum crate), Surge XT's (import-surge.md; the surge crate), the DX7's (import-dx7.md; the dx7 crate), and Tone2 Electra X's (import-electra.md; the electra crate). Each reads a preset into what its synth holds and gives the steps that make a CalmSynth patch of it; the command line carries the steps out, and the plugin's import is the command line's.

## 1. The kit

All of it is the steps crate (steps/src/lib.rs) but for `make`, the command line's.

* **`Step`:** one of the command line's own edits, with its names and values as a batch line has them: insert a module under a name, set where an input rests, set a setting, connect, modulate through a named modulation with its minimum and maximum, say whether it adds or multiplies, govern (a connection from "meta" to "meta"), mute, bypass, load a wavetable or a sample, tidy. `Step::line` is its batch line. An import is nothing but steps, so that a patch built from them and one built by reading the batch are the same file (tested in the command line's `a_surge_import_built_from_its_steps_is_the_patch_its_batch_makes`), and what an import does a player can do by hand.
* **`Maker`:** what the steps are made with. It keeps the steps, the report, and the names taken, beginning with the saw patch's (the note, the voice sum, the output "master", MIDI notes, and the saw, "waves1"): `add(kind, name, flow)`, `set`, `setting`, `connect`, `govern`, `modulate`, `combines`, `voicing`, `remove`, `function`, `tidy`, `say` for a line of the report, `taken` and `fresh` for a name not yet used. The Surge import's builder holds one; the Serum import's, written before it, keeps steps of its own in the same shape.
* **`Import`:** what an import hands back: the steps, their batch, the report, and the synth's macros' values by number, from 0 to 1 as a host has them. `Maker::finish(macros)` makes it.
* **`make(out, &import)`** (cli/src/app.rs): writes the batch beside the patch file, carries the steps out on the saw patch (`build`, by name from a list kept as modules are made), puts the macros where the preset has them, makes the report the patch's description, and writes the file. `import_serum_quietly`, `import_surge_quietly`, and `import_dx7_voice` are each a reading of the preset and then this, and a new synth's is a fourth, with a line in `Action::Import` that knows its files.

## 2. What an import makes, and what it leaves

An import says what the synth has, part by part, in the synth's own names, and leaves the shape of the patch to what follows it.

* **Levels, pans, and mixes** are made the plain way: a gain where the synth has a level, a pan where it has a pan, a dry wet where it has a mix, joined as the synth joins them. The last step is `tidy` (docs/engine/tidy.md), which folds each one that trims a single module into that module's minimixer, takes out each at rest, and leaves the few that trim more than one thing. So the import need not know what is on either side of a level, and a sum made for a send that turns out to have one sender costs nothing.
* **A knob that bends** is a function of its formula (`Maker::function`): a modulation from each source into its "x", in the knob's own 0 to 1, and one out of its "out" onto the input, given the lowest and highest the function has over 0 to 1, as a modulation spans what its source declares. Work those out from the function's own table (`calmsynth_wavetables::function`, the places from the middle on), not from the curve, or the two differ by a rounding and everything through the modulation is scaled. A knob that is a table, measured points or a staircase, is a map. A knob that is a straight line and is never held at its ends needs no module: the modulation's minimum and maximum are the line.
* **Numbers in a formula** are written as short as they are true: seven figures for a synth's single-precision floats, and nothing that does nothing (import-surge.md, section 2.4).
* **What the synth runs faster** is governed by an oversampler (docs/engine/metamodules.md, section 5.1), not put in a flow for it.
* **A flow** is made only for what needs one: a part with voices of its own beside another's (Surge's two scenes), or a flow file (the DX7's). One part alone is the patch: its note the patch's note, its voices the voice sum's.
* **What is not made** is said in the report, a line to each thing, in the synth's names; an import refuses nothing it can stand in for.

## 3. Units

A parameter's value becomes an input's by the synth's own curve, found in this order: the synth's code where it can be read, what the synth shows for the knob, and a fit to its sound last. import.md, section 2, and docs/surge.md, section 5, are the two tables of them. A routing is made as the synth applies it: Serum adds to the knob and then bends; Surge adds in the parameter's own units and then bends; so each import's modulation is its own (import.md, section 3; import-surge.md, section 2.4).

## 4. Checking an import against the one before

tools/import_ab.py imports every preset of a folder with two builds of the command line, renders each import with the same phrase, and compares the two renderings; `run` writes a line of results a preset and `report` says what they add up to: the imports that failed, the modules a preset and which kinds changed, how many renderings are the same to the bit, how far under the sound the rest are when subtracted, and how far apart their band levels are. Copy target/release/calmsynth.exe aside before a change to have the build before. It keeps no renderings, so a corpus of thousands takes a quarter of an hour and no room.

* A change that should leave the sound alone, as tidying does, is read by the subtraction: the same to the bit or far under.
* A change that moves a curve a little is read by the band levels: a modulated pitch or cutoff a hair off leaves the phase behind, and the subtraction says the two are different sounds when they are the same to hear.
* A few presets make much of nothing: feedback through a distortion turns a difference of a part in ten million into another waveform at the same level. Put the change behind a switch for a run to tell these from a fault.
* What is right, where the two differ, is the synth: serum-host and surge-host render a preset through each (import.md, section 4; surge-host.md), and `compare` draws the two side by side.

3 December 2026, the imports with the tidying, the oversampler, the scene alone, and functions for maps against the imports before them: import.md, section 4.1, and import-surge.md, section 3.2.
