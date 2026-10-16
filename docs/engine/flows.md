# Flows

A flow is a patch within the patch, played as one module: its modules are inside it, and outside it shows only its controls, each named, ranged, and described by its maker, in categories of its own. A whole synthesizer behind its own panel (a Minimoog, laid out as its panel is), or one knob that does the work of many (a growl), is a flow. The kinds are engine/src/modules/flows/flow.rs, control.rs, and morph.rs; the controller's side is docs/controller/tree.md, section 12; this file is how the patch holds them.

## 1. Membership

A flow holds its modules by membership, not by containment: every module of a flow is a module of the document like any other, and says which flow holds it (`Document::flow`, `Placed::flow` in engine/src/document.rs). The planner, the scheduler, the reference, cycles, voicing, latency, and the pruning of outputs nothing hears see one flat patch, so a flow costs what its modules cost and plays to the bit as they would without it. No expansion is done before planning because there is nothing to expand.

* A module is in one flow or none. A flow may hold a flow, to any depth; `set_flow` refuses a flow holding itself or a flow that holds it (`FlowInItself`), and anything but a flow as the holder (`NotAFlow`).
* `members(flow)` are those it holds itself; `within(flow)` everything inside it, at any depth; `flows_around(module)` the flows a module is within, nearest first.
* Names stay unique across the whole patch, flows or not, because a patch file and the command line name modules by them. A control's label (engine/src/modules/flows/control.rs) is what the player meets outside, so two flows may each have a "cutoff".
* The note, the voice sum, and the output are the patch's, never a flow's. A flow's modules connect to them directly.
* A flow's voicing (engine/src/modules/flows/flow.rs) is "as its modules", each playing as its own voicing says; "its own voices", which makes it a group of voices (docs/engine/voices.md, section 2.1), with a note of its own made within it when it is chosen; or "all voices": everything within it, at any depth, is global whatever its own voicing says (`Document::for_all_voices`, and `Document::per_voice` passing over it), so an effect made a flow plays once for the patch however its modules were set, and a module added later joins it. Each module keeps its own voicing, and has it again when the flow is "as its modules"; meanwhile it cannot be changed (`VoicingByFlow`), and the protocol gives the module as global with its voicing fixed, so the tree has no voicing line for it. A module per voice by its nature, as the instrument kit is, cannot be within a flow for all voices: the flow is not made so while it holds one, and one is not put into it, nor made by replacing a module within it (`PerVoiceInFlowForAllVoices`). Sound per voice into such a flow is the voices summed, and a modulation per voice into it the newest voice's, as into any global module (docs/engine/voices.md, section 5).

Why membership and not a document within the module: the planner carries state by module number within one document (docs/engine/state.md, section 3), and a module that is a document would need its numbers mapped into the patch's at every plan, with every carried state keyed through the map; a document within a document would also be a second graph to keep the rule of cycles in, across its edge. Membership keeps one numbering, one graph, one rule.

## 2. Modulations

A modulation belongs to the nearest flow that holds both its ends (`Document::shared_flow`), set as it is made: from a control to a filter inside, the flow; from an LFO outside to a control, the patch. Making or dissolving a flow puts every modulation into the nearest flow holding everything it joins (`settle_modulations` in editing/src/flows.rs).

## 3. Gestures

engine/src/gestures.rs:

* **Inserting:** a module goes into the flow its place is in (`gestures::flow_for`): between two modules, the nearest flow that holds both; before an input, the input's module's flow, or the one outside a flow whose control the input is (an LFO put on a control from outside is outside); beside a module, that module's flow; free, the patch, unless the request names a flow (`Command::Insert`'s `flow`), as the controller does in a flow opened. The flow is set before anything is connected, so a modulation the insert makes belongs where it should.
* **Deleting a flow** deletes everything within it, and every modulation left moving nothing or moved by nothing, as deleting a module does.
* **Duplicating a flow** copies everything within it, each into the copy of its own flow, with every modulation that moves anything within it from outside, from the same modulator; the connections among them and to the rest of the patch are made again in their order. A module inside a flow, duplicated, stays in its flow.
* **Replacing** keeps a module's flow; a flow is neither replaced nor made by replacing (`FlowReplaced`).
* **Muting a flow** mutes everything within it. **Soloing a flow** solos everything within it whose sound goes outside it (engine/src/silence.rs). A flow cannot be bypassed: it has no ports.
* **Connecting** a morph's target, an output in the units of what it goes to (`Output::in_units`), to a parameter is straight, adding, and takes up the input's rest the first time (`take_up` in engine/src/gestures.rs).

## 4. Files and the flow gestures

editing/src/flows.rs; the protocol's commands in protocol/PROTOCOL.md.

* **Make flow** (`MakeFlow`): a new flow, "flow1", holding the modules chosen, which must all be in the same flow or none; the new flow goes there.
* **A flow in place of a module** (`InsertFlow` with `replace`, `replace_with_flow`): what came into the module's first sound input goes to the flow's sound in controls, and where each of its outputs went goes from the flow's out controls, the last out taking the outputs beyond; the module is deleted. A flow with no out control keeps its sound where it was saved to go; one with no sound in leaves what came in unconnected, and says so.
* **Dissolve flow** (`DissolveFlow`): everything the flow holds goes to the flow around it, and the flow is deleted. The sound does not change.
* **Save flow** (`SaveFlow`): the flow, everything within it, and the note, the voice sum, and the output, with the connections among them, written as a patch file, `.calmflow` by custom (docs/files/patchfile.md). What joined the flow to the rest of the patch is left behind, and so is a modulation left moving nothing; a modulation from the note, the voice sum, or the output into the flow, which belongs to the patch as no flow holds both its ends, comes with it. The flow remembers the file, in its `file` setting.
* **Insert flow** (`InsertFlow`): the flow a flow file holds, joined where its place says as a module inserted there is (`insert_flow_at`), its sound coming in through its sound in controls and going out through its out controls: between two modules, through them; before an input for sound, what came there into the sound in controls and the out controls into it; before a parameter, the out controls modulating it; beside a module, the out controls going wherever it goes; free, nothing. In a place, the out controls' connections to the voice sum and the output as the file has them, and the sound in controls' from the note and the voice sum, are not made, the place standing for them. A flow with no out control, as a whole synthesizer is, goes beside a module with its sound going where it was saved to go, the voice sum, and is refused between and before. A flow that carries the voice sum to the output, as an ensemble after the voices does, is put between the voice sum and what it fed: what within it went to the output goes there instead, so the voices are not heard both through it and past it (`after_voices`). It goes into the flow named, or else the flow its place is in. It is added by the same graft that inserts from a patch (editing/src/graft.rs, `graft_into`), every module into the copy of the flow that held it. Its connections to the note, the voice sum, and the output are made to this patch's own; names already taken are numbered afresh. A file whose outermost modules are not one flow is refused.
* **Update flow** (`UpdateFlow`): the flow's contents replaced by what its file holds now. The flow keeps its name and the flow it is in. Each control found again by its label, of the same type, keeps where it rests (an exposed input, where its input rests) and everything connected to it from outside; a control whose type changed starts afresh, and is said. What is said: "Lead from version 1 to 2.", then "New: drive." and "Gone: tone." where controls came or went. A patch holds its own copy of every flow, so a file changed changes no patch until it is updated; a small change to a flow can change a sound a great deal, so nothing updates unasked.

## 5. Host parameters

Within a flow nothing takes a host slot but the controls of a flow that no flow holds, each its outside input alone, a number or a choice, named "<flow> <label>": "Mini filter cutoff". A choice's slot shows and takes its options by name. A wavetable control's choice takes one, "<flow> <label>", by its tables' names. An exposed control's part takes the slot that part would take outside a flow, named "<flow> <label>"; a whole module exposed, a slot for each of its parts, "<flow> <label> <part>"; a part exposed twice keeps the first name. A flow's and a control's own settings are their maker's, and take no slot anywhere (plugin/src/params.rs, `control_slot`). The rests inside a flow are its design, not the player's to automate; a player who wants one automated adds a control for it.

## 6. Descriptions

A control's description is said on Alt+Space outside its flow. Each formula in braces in it is worked out whenever the patch is sent (`flows::worked`), in the formula language of the wavetables (docs/files/wavetables.md, section 2.1), of `value`, the control's own rest (an exposed input's rest for an exposed control), and of every other control of its flow by its label, lower case, each run of anything but letters and digits made one underscore ("Filter cutoff" is `filter_cutoff`). A name followed by a bracket is the language's function, whatever a control is called. The number is said to three significant figures, whole from 100 up, with no exponent. A formula that cannot be worked out is said as it was written, braces and all. So a panel's knob from 0 to 10 says what it is in hertz; its name is not said again, as the line has just said it:

    From 0 to 10, each step an octave: at {value}, {100 * 2 ^ value} Hz.

This is the one place a number a player meets may be in units other than natural ones (docs/principles.md): the control's own number may be a panel's, and the description gives the natural value beside it.

## 7. Randomizing

Randomize (`flows::randomize`, `Command::Randomize`) rolls a flow's controls, or one category's and the categories within it: every number, choice, and wavetable control whose maker lets it be randomized (`randomized`, on for a new number or choice, off for a new wavetable control, as a table swapped can click) and the player has not pinned (`pinned`, the player's, kept through Update flow by label), hidden ones too, as a hidden control is one that does not change the sound. Each is moved `amount` of the way, from 0 to 1, towards a value drawn, from `seed` by splitmix64, in the controls' order:

    a number, in its space (logarithms for hertz, seconds, milliseconds, and times
    with a range above 0; the numbers themselves otherwise):
        a, b = the random lowest and highest in that space
        uniform: drawn = a + u (b - a)
        normal:  drawn = mean + sigma n, mean = a + m (b - a), sigma = s (b - a),
                 n by Box and Muller, drawn again until a <= drawn <= b, 64 times at
                 most, then the mean held to the range
        new = old + amount (drawn - old)
    a choice, or a wavetable control's table: an option drawn by its weights, taken
        with a chance of amount

Equal ratios because a cutoff drawn evenly in hertz from 20 Hz to 20 kHz lies below 632 Hz, the geometric middle, a thousandth of the time; in octaves, half. A truncated normal, drawn again rather than held to the range, because holding heaps the overflow on the ends. The amount moves a sound a little where 1 rolls it afresh.

A flow's roll is heard before it is kept, and undone by the instance, as any roll is (docs/engine/randomize.md, sections 6 and 7); `SetControls` still sets controls to given values, a rest each or a wavetable control's table chosen.

## 8. Tests

testing/tests/flows.rs: a flow made of a patch's modules plays as they did, to the bit; modulations belong to the nearest flow holding both ends; a number control held to its range; sound through an out control unchanged to the bit; a choice fading from option to option in a straight line over 5 ms with nothing heard of the options between, and its number stepping at once; a choice and a morph the same bits in any blocks; a morph straight and exponential between three snapshots; a morph connected taking up the cutoff's rest, the patch the same to the bit; a patch with flows within flows saved and loaded, each module in its flow, playing the same; a flow saved to a file and inserted into another patch, its control at its rest, playing as it did, and inserted twice with every name unique; a flow updated from its file keeping its name, its control's rest, and the LFO on it, and saying the versions and the new control; deleting a flow taking everything within it and the modulation on its control; duplicating a flow whole with the modulation from outside; dissolving a flow playing as before; a flow muted silent and soloed silencing a saw beside it; inserts going into the flow of their place; a description worked out, its unreadable formula kept; a flow refused as its own holder and as a replacement; a flow for all voices playing to the bit as its modules each made global, a module within refused a voicing of its own, saved and loaded so, and back to its modules' own voicings playing as made; a piano refused into a flow for all voices, whole or within a flow, the flow refused all voices while it holds one, and a module within refused replacement by one; a pedal (sound in, a gain at half, out) inserted before the output playing the saw at half, its out alone into the output; a flow with no out control beside an oscillator into the voice sum, and refused between; a modulation from the note into a flow saved with it and inserted again; a flow carrying the voice sum to the output put between the voice sum and the output, the voices no longer going past it; an exposed control naming its part and saying its value, naming nothing outside its flow, and playing nothing; an exposed input kept through an update; a wavetable control putting the table chosen into its oscillator and custom leaving it, its tables kept through a flow file; a randomize drawing hertz in equal ratios (about half of 2,000 below the geometric middle) and the same again from the same seed; a normal within its range about its mean, not heaped at the top; what is pinned, not randomized, or outside the category left, an amount of 0 moving nothing and a half halfway, and the values set back; a choice drawn by its weights, a weight of 0 never. plugin/src/params.rs: a flow's controls take slots named for the flow and their labels, a choice by its options, and nothing within the flow takes one. editing/src/flows.rs: numbers to three figures, labels as names, functions kept over controls of the same name.

## 9. Open

* **Exposed parts, limited.** An exposed module (engine/src/modules/flows/control.rs) shows all of itself; its maker cannot yet hold it to a count of points or to some fields of each.
* **A choice per voice.** An option not chosen stands still where its level silences a gain and the choice plays for all voices (docs/engine/planning.md, section 9); a choice per voice runs every option.
* **More flows.** flows/README.md has a Minimoog Model D, a Yamaha DX7, and nine analog classics on flows/analog.py: the Juno-106, Prophet-5, MS-20, TB-303, OB-Xa, Jupiter-8, CS-80, ARP Odyssey, and SH-101.
