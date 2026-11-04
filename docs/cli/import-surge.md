# Importing Surge XT presets

`calmsynth import` for Surge XT presets, as for Serum's (docs/cli/import.md) and the DX7's (import-dx7.md). It is built in two stages: reading a preset into what Surge holds once it has loaded it (section 1, done), and mapping that onto CalmSynth's ports of Surge's modules (docs/surge.md), to come.

## 1. What is read

The surge crate's patch module (surge/src/patch.rs, with patch/params.rs and patch/upgrade.rs) reads a Surge .fxp, or a bare chunk or bare XML, into `Patch`: every parameter Surge has, by its streaming name, with its value and flags; the modulation routings; each LFO's step sequence, MSEG and formula; the macros; the oscillators' wavetables and extra settings; the tuning; and the rest of the patch that bears on its sound. Surge's upgrades for older revisions are applied as Surge applies them, so a revision-4 patch comes out as Surge XT at revision 31 holds it. `surge-host read <preset.fxp>` shows a reading.

### 1.1. The file

A .fxp is a 60-byte FXP header (`CcnK`, plugin `cjs3`) round Surge's chunk: the tag `sub3`, the XML's size and the sizes of six wavetables (scene A's oscillators 1 to 3, then B's, little-endian), the XML, each wavetable in turn (a 12-byte header of samples per frame, frames and flags, then its frames, 16-bit or float), and last an optional zstd-packed block of effect data (the Convolution's impulse response, wavetable snapshots), kept as it is in `Patch::arbitrary_block`. A chunk not tagged `sub3` is read as bare XML, as Surge does.

Surge loads a patch two ways, and `Patch::read(bytes, as_preset)` takes which. As a preset opened from a file (`true`, what the import wants) Surge names the patch after the file, and so does not read the meta name and category, drops the global volume of a patch before revision 17 and the FX bypass of any, and reads no modwheel. As its state (`false`, what a DAW session and the CLAP host's state load do) it reads all of them. The meta is kept either way.

### 1.2. Parameters

`Patch::params` has all 766 of Surge's parameters in SurgePatch's order (`patch::specs()` gives each one's name, scene, and place), and `Patch::param("a_osc1_type")` finds one by streaming name. A name is a scene prefix (`a_`, `b_`, or none for a global), a group (`osc1_` to `osc3_`, `filter1_`, `filter2_`, `env1_` the amp envelope and `env2_` the filter's, `fx1_` to `fx16_`), and the name Surge gives: `a_osc1_param0` to `param6`, `a_lfo0_rate` (LFOs 0 to 5 the voice LFOs, 6 to 11 the scene LFOs), `fx3_p0` to `p11`, `a_ws_type`, `a_pan2` (the width). The views group them: `patch.scene(0).osc(1).param("param3")`, `.filter(0)`, `.env(1)`, `.lfo(7)`, `.param("volume")` for a scene's own; `patch.fx(4).kind()` and `.param(2)`. The FX slots are numbered as Surge streams them: fx1 and fx2 scene A's first two inserts, fx3 and fx4 scene B's, fx5 and fx6 sends 1 and 2, fx7 and fx8 global 1 and 2, then fx9 to fx16 the third and fourth of each (`patch::FX_SLOTS`). `patch::OSC_TYPES`, `FX_TYPES`, `LFO_TYPES` and `MOD_SOURCES` name Surge's numbers.

Each `Param` has its `value`, an integer (booleans among them) or a float in the parameter's own value type (`Value::i`, `Value::f` and `Value::b` read Surge's union whichever it is), and its flags as Surge holds them: `temposync`, `extend_range`, `absolute`, `deactivated`, `deform_type`, and the portamento's `porta_constrate`, `porta_gliss`, `porta_retrigger` and `porta_curve`. `streamed` says the XML named it. A flag means something only where the parameter has it: `deactivated` is true for every parameter that cannot be deactivated, as Surge leaves it, and what an oscillator's or effect's parameter can do is its type's.

What Surge holds for a parameter its XML does not name is read from Surge itself into surge/src/patch/defaults.tsv by `surge-host defaults`; each effect parameter's value type and range, and each oscillator parameter's value type, into ranges.tsv by `surge-host ranges`. Both are the 1.4.0 nightly's of 2 November 2026, and are written again from a newer Surge by the same commands.

### 1.3. The rest

* Routings (`Patch::routings`, `routings_onto(name)`): each `<modrouting>`, its target by its place in `params`, its source's number in `MOD_SOURCES` (`ms_lfo1` and the rest), the source's output for an LFO of several (`source_index`), its scene, depth, `muted`, and which of Surge's three lists it is in (global, or a scene's of scene-level or of voice-level sources), in Surge's order. A routing onto an integer parameter, or out of range, is dropped, as Surge drops it; before revision 9 a source past Macro 7 moves up one, and before 21 a routing onto the global volume is dropped.
* Each scene's `SceneData`: the mono voice priority and envelope modes, the repeated-key mode, the hard clip, the modwheel (a state's), each oscillator's `OscData` (its wavetable, the table's name, the Lua that made it, and `extra`, the oscillator type's extraConfig: Alias's harmonic levels), and each LFO's `LfoData`: its 16 steps with loop and trigger mask, its MSEG (segments with all their fields, edit, loop and endpoint modes, loop points), its formula as Lua text, its extra amplitude, and its outputs' names. All three shapes of every LFO are kept, as Surge keeps them, though only the one its shape plays is saved again; an LFO without them has Surge's init ones.
* The macros: value, bipolar, and label (cut to 19 bytes, as Surge's is).
* The patch's tuning (`.scl` and `.kbm` text), the tuning application mode, the hard clip, the sustain pedal as a modulator only, the tempo the patch was saved at, the comb filter's tuning, and the DAW extra state's settings that bear on sound (MPE, its bend range, the DAW's tuning).
* A wavetable as Surge holds it: its header as written, frames of the stated type, a sample padded to end in three silent frames as Surge pads it (counted in `n_tables`), and its flags after the upgrades. `built` is false for one Surge refuses (more than 512 frames with the padding, or frames longer than 4,096): Surge then plays whatever table the oscillator had.

### 1.4. Checked against Surge

`surge-host check <folder>` reads each preset with the patch module, loads it into Surge over the CLAP host (after a patch that leaves every deform type 0, then Init Saw, so each lands in a Surge as fresh as can be had), takes back the state Surge saves, and compares the two: every parameter's value and each flag Surge writes, every routing in order, and the meta, macros, voice modes, hard clips, tuning, oscillators' extra data and wavetables, and each LFO's sequence, MSEG or formula as its shape has it; numbers as Surge writes them (14 decimals for a parameter, 6 for an MSEG). It runs in up to 8 copies, each its own Surge.

On all 3,561 presets Surge carries (resources/data, factory and third-party, revisions 4 to 31; the 1.4.0 nightly, 4 November 2026), 3,558 agree in everything. The three others are what Surge takes from the patch before, which no reading can know: a Wavetable oscillator in each of factory FX Space Adventure 1 and Aggero carrying no wavetable, which plays Surge's last one, and LinnStrument MPE's Bowed String, whose two 512-frame samples Surge refuses. Read without the upgrades, 1,625 agree. Surge crashed twice in early runs, on Slowboat presets it then loaded; check starts a copy again at the preset Surge fell over on.

What the check cannot see: the upgrades only patches before revision 4 need, as no preset is that old, which follow Surge's code; a preset opened as a preset rather than as state, whose differences are few and tested in surge/tests/patch.rs; and the convolution's data, kept unread.

### 1.5. For the importer

* Read values with the accessor their type wants. A float parameter an old patch wrote as an integer (Audio In's scene A settings, a Sine's detune) reads as the tiny float Surge plays; the reading gives it in its type already.
* Extended ranges and absolute modes are flags beside the value; docs/surge.md, section 5, has what the ports take.
* An effect's parameters are its effect's, held to their ranges; an Airwindows slot's are its chosen effect's (`fx1_p0`), and an integral one of its holds a float's bits as an integer, as Surge leaves it on its first block.
* The step sequence's trigger mask is kept for scene LFOs, though Surge saves it only for voice LFOs.
* A Wavetable or Window oscillator with no wavetable of its own plays the one Surge had; the import must choose one (Surge's first factory table, as a fresh Surge does).
