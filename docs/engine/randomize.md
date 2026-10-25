# Randomize

Randomize moves a module, a flow, or the whole patch part of the way towards values drawn at random, and keeps the result only after hearing it. Code: editing/src/randomize.rs (the roll, the check, undoing), engine/src/rolling.rs (what may roll, and the default pins), `Input::random_range` in engine/src/module.rs. A flow's controls are rolled as docs/engine/flows.md, section 7 says; this file covers everything else and the check over both.

## 1. What a roll covers

* **A module** (`Command::Randomize`): a flow rolls its controls, or one category of them. Any other module rolls its settings first, as a setting may change which inputs it listens to, then its inputs, then the modulations into it. A modulation on its own rolls its minimum and maximum.
* **The patch** (`Command::RandomizePatch`): every module of the patch itself, as above, each flow by its controls, and every modulation of the patch itself. Modules within a flow are not rolled one by one; the flow's maker chose what its controls reach.
* **Never rolled:** the core modules (the note, the voice sum, the master), the controls, flows, and morphs as modules, and probes. A modulation into another modulation's minimum or maximum, as what it reaches is an offset of an offset.

Each part is moved `amount` of the way, from 0 to 1, towards a value drawn, from `seed` by splitmix64 in the module's order, so the same seed rolls the same again.

## 2. Pins

A module whole, or any input or setting of it by name, is pinned against Randomize (`Document::pinned`, `PinPart`). A pin is by name so that it follows its port where a setting renumbers the ports. The document keeps only the pins that differ from the default, so a default changed reaches old patches; the patch file writes them likewise (docs/files/patchfile.md).

Pinned by default: the `pitch` input and the `key tracking` setting of a module that has both: the oscillators, the kits, and the tuned resonators (string, tube, comb, resonator, static phaser). A roll then changes a sound but keeps it in the key it is played in. A filter's key tracking, which moves its cutoff, and an effect's pitch shift are not pinned.

A flow's control is pinned by its own setting, "pinned", kept through Update flow.

## 3. Inputs: where a rest is drawn from

An input rolls where it is a parameter the module listens to as it is set (`Input::rolls`): not sound, not one taken straight (a gate, a comparison's input, whose rest is a signal rather than a setting), not a minimixer's (docs/engine/minimixer.md), the player's mix rather than the sound's design, and not unused. Its range (`Input::random_range`) is what the input declares (`Input::random`), and otherwise its automation range, narrowed where the whole of that is mostly not worth hearing:

    hertz, seconds, milliseconds, highest above 0:
        from max(lowest, highest / 1000) to highest, evenly in the logarithms
    a level in dB (by its unit, or a name ending "dB"):
        from max(lowest, -36) to min(highest, 12), evenly
    a Q:
        from max(lowest, 0.5) to min(highest, 12), evenly in the logarithms
    anything else:
        the automation range, evenly
    a range narrowed to nothing is drawn whole

    drawn = a + u (b - a)              in the range's space, u uniform from 0 to 1
    new   = rest + amount (drawn - rest)    in the same space; a rest at or below 0
                                            in a range of ratios is taken as its lowest

Equal ratios for frequencies and times for the reason flows draw them so (docs/engine/flows.md, section 7). A stepping input is drawn as a whole number.

Declared ranges: the classic FM kit's index from 0 to 4, as one into the output is its gain, 1 being full scale, so its automation range's 20 is 26 dB too loud; and its feedback from 0 to 1.5, past which it is mostly noise.

## 4. Settings

Choices and switches roll, and a key tracking that is a number, from 0 to 1 (`rolling::setting_rolls`). A choice is taken with a chance of `amount`, an option drawn evenly among its options but a formula, which wants one typed, unless the module weights them (`ModuleSpec::drawn_options`): a superfilter's types are drawn as fourteen bells in twenty, two combs, two vowels, and a shelf of each kind, as Virtual Riot's chain is mostly bells; a switch likewise, on or off evenly; a key tracking as an input is. Whole numbers do not roll, as they are counts that reshape a module or multiply its cost (bands, operators, points, unison voices), nor do other numbers, which are its plumbing (a delay's longest time).

Never rolled, by name (`rolling::NEVER`): what costs the processor rather than changes the sound (oversampling, quality, grain limit, overlap, window), what says where a module listens or what it reports (a MIDI channel or controller, a compressor's sidechain, a probe's reading and when, a map's lookup), what draws its random afresh (random seed), what the morph's 0 and 1 mean (a superfilter's loop, which an LFO driving it relies on), a superfilter's or filter table's auto gain, a filter table's phase mode, which changes its latency, a shaper table's DC filter, a sample embedded, a function's memory, the wavetable's spread law, the voices a MIDI module hears, tuning, sum, and the patch's tempo sync, which turns a time into beats.

A setting whose change would give the module other inputs or outputs is not rolled, as what is connected to them would be lost. The rests a setting's change makes the module forget are kept with the change, for undoing.

## 5. Modulations

A modulation that adds swings its input between two values drawn from the input's own range, as its rest would be drawn: the minimum and maximum become those values less the input's rest. One that multiplies swings it between two values drawn from 0 to 1. Each end is then moved `amount` of the way there from where it was, in the input's units.

## 6. Heard before it is kept

A roll is made on a copy and heard (`randomize::heard`): C4 at velocity 0.8 held for a second and heard for a second after, at the instance's rate, tempo, and macros; its loudest 400 ms in LUFS, by BS.1770 (render/src/loudness.rs). It is kept unless:

* something that is not a number came out, where the patch before gave numbers;
* it reaches past `LOUDEST`, -8 LUFS, and past a dB louder than the patch was;
* the player has not allowed silence, the patch before was not silent (-60 LUFS), and the roll is below -60 LUFS or more than `QUIETER`, 24 dB, quieter than the patch was.

Otherwise it is drawn again from the same stream, up to `MOST_ROLLS`, 12, and refused where none is kept, the patch as it was: "every one of 12 rolls was silent" or "none of 12 rolls was safe to hear". A patch already louder than -8 LUFS may be rolled a dB louder than it is, and no more.

The ceiling and the quiet line are from the factory library (CalmSynth-Factory, 534 patches) heard as the check hears: their loudest moments run from -23 to -10 LUFS, -16 in the middle, and only two are above -10 (Reverse Cymbal Beat at -7.3, Superclean Square at +0.4). A roll is mostly quieter than its patch, every gain, envelope, and cutoff on the way drawn afresh: rolled fully, the factory patches came out between -20 and -55 LUFS. Silence as the player hears it is therefore relative to the patch.

Measured over 42 factory patches rolled whole at 0.3 and at 1 (84 rolls): 81 kept, most in under 0.5 s and 3.5 s at most (Breathy Clarinet, heavy to render); the three refused were full rolls of struck percussion (a gong, a cymbal, a xylophone), silent all 12 times.

The plugin hears a roll on a copy with the lock let go, as a rendering is (plugin/src/link.rs, `randomized`), and then puts what it moved on the patch as it stands, so an edit made meanwhile is kept.

## 7. Undoing

A roll is a list of changes, each with where the part was and where it went (`randomize::Change`): a rest, a setting with the rests it made its module forget, or a flow's wavetable control's table. The instance keeps the last (`Editing::last_roll`), and `UndoRandomize` sets each part back, last first, keeping every edit made since and passing over a part since gone. Only the last roll is kept; a patch loaded forgets it.

## 8. Tests

testing/tests/randomize.rs: a module's cutoff, Q, response, and the modulation into its cutoff drawn within their ranges; what is pinned, the core modules, and an oscillator's pitch and key tracking left, and pitch rolled once unpinned, nothing of a module pinned whole; an amount of 0 moving nothing, a half moving a cutoff to the geometric middle, and the same seed rolling the same; a roll put on another copy the same as the copy rolled, and undone the patch as it was, to the patch file's text; every kind rolled fully three times, its ports unchanged and undone as it was; a compressor's sidechain and a distortion's oversampling never rolled; a gain's dB rolled and heard, every roll kept within the ceiling and 24 dB of the patch, and quieter ones kept where silence is allowed; pins saved unlike their defaults and loaded. editing/src/randomize.rs: the judgement of a roll by its loudness. plugin/src/editing.rs: a randomize undone keeping a rename since, and only once.

## 9. Open

* **Whole numbers and other numbers** do not roll. Some are sound (a phaser's stages, a chorus's copies, unison voices), and a list of those to roll, each with a cap on what it may cost, would let them.
* **A modulation into a modulation** is not rolled.
* **Declared ranges** are on the FM kit alone. Other inputs whose automation range is mostly not worth hearing are found as the patches rolled from them are heard.
* **The check hears one note**, C4. A patch that is silent at C4 but not elsewhere (a kit keyed to drums) counts as silent before, so the check does not hold its rolls to being heard.
* **Levels are drawn from -36 to 12 dB whatever they rest at,** and cutoffs half the time below 632 Hz, so rolls come out 6 to 27 dB quieter than their patches, even at 0.3, and the check refuses or quiets many. Drawing a level about its rest, within 12 dB either way, would keep rolls nearer their patch's loudness. The check's lines (a ceiling of -8 LUFS, 24 dB counting as silent) and the default pins are chosen, not tuned by ear.
