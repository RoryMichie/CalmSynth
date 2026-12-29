# The patch tree

The controller is a Lightspeed program written with SRUI, in controller/ (controller/CLAUDE.md has building and testing). It is CalmSynth's whole interface: the plugin has no window of its own (docs/plugin/clap.md). The book (book/src) is the player's account of the same gestures; this file is the developer's.

The files: CalmSynthProgram.cs (the program, instances, clients, settings), Link.cs and ClientLink.cs (the sockets), Protocol.cs (the protocol's C# side), PatchView.cs (one instance's tree and its gestures), PatchView.Fitting.cs and Fitting.cs (the fitter, docs/controller/dialogs.md, section 10), PatchTree.cs (the tree widget and its node kinds), Readings.cs (probe readings), Recent.cs (From patches), Samples.cs, Snippets.cs, KeyNames.cs, WavetableEditor.cs.

## 1. Instances

The controller listens while its task is open. Each plugin that connects becomes a tree of its own (a `PatchTree` over a `PatchView`), named by the patch's name where the player has given one, else by the host's name for the instance, else "Instance 1", "Instance 2", in order of arrival. Where another is called that already, letter case aside, it has the first number free after it, from 2 (Viv, 20 December 2026, REAPER naming every track "CalmSynth"): "CalmSynth2", or "Pad 1 2" after a name that ends in a digit. It keeps its number until it is named otherwise, whatever others come and go (`Call`); the number is the controller's alone, given to clients too but never sent to the plugin or saved. Tab goes from one instance's tree to the next; an instance coming or going adds or removes its tree. With nothing connected there is only a label, "No instances connected"; a plugin refused (another protocol) or a socket that could not listen is shown on that label and not announced, since a plugin tries again every second.

**An instance just added** (Viv, 20 December 2026, a friend's idea) takes the player to it: every dialog is closed, as Escape closes it, and its tree is focused (`GoTo`). The plugin says which those are (`info`'s `just_added`, docs/plugin/clap.md, section 8), so a project opened, a track duplicated, or the controller opened after its instances moves nobody. Code being typed is kept, and its setting opens on it again (`PatchView.KeepCode`); a fit, running or waiting to be kept, is left open, and the player in it. A controller built into another program does none of this.

An instance that arrives while a dialog is open is sent the folders and the safety at once, but its tree is made when the dialog closes (`MakeTrees`): made before, it would be in the dialog's layer and go with it.

The listeners own only their sockets and hand what they hear to the program through a channel drained on a ticker (20 ms, up to 32 events a tick), never pushed; the link holds no widget, as Lightspeed's MUD session does.

## 2. What a patch arriving does

The whole patch arrives after every change. `PatchView` keeps the tree's nodes by key from one patch to the next ("m3" a module, "m3i2" its third input, "m3o0c7" connection 7 under its first output, "m3g<category>", "m3q<pair>", "m3s<setting>", "m3v" its voicing), so a patch arriving changes what nodes say and not which node the cursor is on: the reader hears what changed, not the whole line again.

A patch loaded from a file is numbered afresh, so after one the tree starts again: nothing is kept, and the cursor lands on the note. The first patch also lands on the note.

`rests` messages (rests the host moved) change the input lines in place and say nothing, since a lane moving a rest is no news each time it moves; the patch's revision does not move.

## 3. The roots, in order

1. "MIDI velocity add 0" (docs/plugin/clap.md, section 7). Tab into a tree, the first patch, a patch loaded, and a cursor whose module has gone all land on the note below it, not on this, and typeahead skips it so that typing m finds an MSEG.
2. The modules, in the order of the sound (section 3.1). A modulation shown as a connection is not a root.

### 3.1. The order of the modules

`PatchView.Ordered`. Sound flows downward, in rows across the patch, as a desk is read across rather than down one strip (Rory, 18 October 2026): the oscillators beside one another, then their volumes, then their pans, each row's modulators above it. Operators sounding into others are a row above them, so an FM patch reads as a netlist, its algorithm a row at a time. The order is predictable:

    links: the connections shown, plus each connection into a modulation's
           minimum or maximum counted as a link to what that modulation moves;
           delayed connections are left out, so what is left has no cycle
           in the patch; but a flow is one module here, and a flow that
           sends its voices to the voice sum and takes the sum back for its
           effects (CS-80 CL, Juno-106 CL, Kruudster CL) is a cycle, flow to
           voice sum to flow
    begins(m): for a module nothing sounds into, its own number (the order
               made); for another, the least begins of what sounds into it
    feeders of m: sorted sound inputs first, then parameters, then by input
                  number, then the sounds into one input by begins, so that
                  osc A's chain is walked before osc B's whichever was
                  connected first (Rory, 3 December 2026), then by connection
                  number (the order made)
    walk(m): depth first, without recursion, place every feeder before m,
             but one the walk came to m from, which closes a cycle: that
             feeder is left out of m's floor, so the voice sum goes above
             such a flow
    order = walk(MIDI notes), walk(note), walk(each macro), then walk(master)

    a modulator feeds only parameters; every other module is on the sound path
    floor(m) = the most, over each feeder f of m, of
               floor(f) + 1  where f sounds into m, or feeds a modulator m from
                             the sound path
               floor(f)      otherwise
               and 0 where nothing feeds m
    layer(m) = floor(m) on the sound path; for a modulator, taken from the
               bottom of the order up, max(floor(m), least layer of what it moves)
    sort order stably by (MIDI notes, the note, macros, the rest),
        then layer, then modulators before the sound

    for each module the walks did not reach (it leads nowhere, or only back
        round a cycle: a probe, a delay that feeds back):
        put it below the row of the last of what feeds it, after any put there
        before it; if nothing placed feeds it, at the bottom, in the patch's order

What holds, and is tested on 500 random patches (`InAnyPatchEveryConnectionGoesDownwardAndTheSourcesAreOneRun`): every connection goes downward, and the modules nothing sounds into are one unbroken row, with no modulator and nothing a sound goes through among them. Everything a module moves has a floor at least its own, so a modulator's layer is never below what it moves; one fed from the sound, as a follower, lies below what feeds it, and pushes what it moves down a row with it. A module the walk did not reach goes below a row, never into it.

The cost: a modulator is above its row, not directly above its module, wherever the row holds more than one. Beside one another and beside their own chains cannot both hold in a line: a run of oscillators has two neighbours outside it, so at most two of their modulators can touch one. An oscillator connected to nothing is not reached, and stays at the bottom until it is.

A modulator shared by several modules lands above the first row of them. The walk keeps its own stack, as a patch may be a chain of thousands. Nothing is said when the order changes, and the cursor stays on its node. The order is the patch's alone, so two machines show the same, and it changes only when a connection does. The order is not a setting, and there is no way back to the order of making.

Why a rule and not an optimum: putting a graph's nodes in a line with connected ones nearest is the minimum linear arrangement problem, which is NP-hard, and the heuristics that do well at it (spectral ordering, Cuthill-McKee) reshuffle the whole list after a small edit. A predictable rule was put before the shortest distances. The cost: a module's place by count no longer holds across an edit; typed letters and the staircase do not need it.

### 3.2. Sound only

Rory, 3 December 2026: "The broad idea is to give you a more hyperfocused view, that you see only what generates and processes audio, and not the knobs, gains, envelopes and such that modulate them"; "I really only want the oscillators, filters, voice sum, effects, note, and lonely". The Sound only command, F8, turns it on and off for every tree, said "Sound only." and "Everything."; it is `CalmSynthSettings.SoundOnly`, saved. A tree built for the other view is built again on the next tick (`PatchView.KeepView`), the cursor on the line it was on, or, from lonely, where a patch opened lands.

    sounding = the output, and every module a connection into an input for
               sound leads from to one sounding, the delayed too; in a flow
               opened, from the flow's outs
    plumbing = gain, pan, dry wet, mid side split, mid side join, DC blocker,
               and the logic: comparator, logic gate, arithmetic, formula,
               DSP code, lookup table, clock divider, flip-flop,
               probability gate
    root     = a core module but MIDI notes (the note, the voice sum, the
               output), or sounding and not plumbing

The phase inverter, width, imager, and binaural pan are not plumbing: they do to a sound what the minimixer cannot. The roots keep the order they have with everything shown (section 3.1, worked out over every module), so the view changing moves none of them past another.

Every other module is inside a connection that leads to it (`PatchNode.Leads`), its own line the one thing inside that connection's line, keyed as ever, "m5", so that every gesture, landing, and kept cursor finds it as before. Which connection: the one it was last come to by (`_homes`, forgotten when a patch is loaded), or else the first the tree comes to, nearest the roots, taken from a queue as the lines are made and not by a call within a call, a patch being perhaps a chain of thousands. Right on a connection that leads to such a module puts the module inside it and lands on the module's line, not on the port; Left on that line goes out to the connection, and Left there to its port, so Left goes back the way Right came. A module last come to from within itself (an LFO from the envelope that moves its rate, inside it) cannot be inside that connection, and goes in the first passed by. Typed letters still pass over connections and find the module's line, in whichever connection it is. Delete on a module inside a connection stands on that connection's port.

What no connection leads to from the roots is inside "lonely", the last root (`Part.Lonely`), passed over by typed letters: first, in the order of the roots, each module that is not plumbing, not a metamodule, and moves no other lonely module's parameter, with what is connected to it inside its connections, and then what is left. A sound made and never heard, an oscillator into a gain into nothing, is the oscillator with the gain inside its output.

Tested by the four `SoundOnly` tests of CalmSynthTests.cs.

## 4. Inside a module

A module's line is its name, then " (x8)" where its autostack setting is above 1, by its count (docs/engine/graph.md, section 6.1), then ", bypassed" where it is, then ", muted", ", soloed", ", muted, soloed", or ", silenced" (section 8.6). Inside it, in this order:

1. Its outputs, "audio out", each with its connections inside.
   A macro module then has its macro where the host has it, as the module gives it out, "value 0.25", or "value -0.5" where its range is -1 to 1 (engine/src/modules/modulators/host_macro.rs). It is the host's: the host moving it changes the line and says nothing, as a rest the host moves does. A patch saved to a file keeps where it is, and the file opened puts it back (docs/files/patchfile.md, section 1).
2. Its inputs in use: a parameter as its name and rest with the unit, "pitch 0 semitones" (a unit is singular at 1 either way, "1 semitone", "-1 cycle"); an input for sound as "audio in". An input not used as the module is set (an oscillator's frequency while key tracking is on, a halfway of a straight MSEG segment) is kept and saved but not shown. An input a setting has labelled is said by its label, as everywhere the controller names it, and Alt+Space says what it does as labelled: Twist's harmonics is "detune 0.5" with the Waveforms engine and "bank 0.5" with the Wavetable, as Surge labels them (`label` in the protocol, `Input::label` in the engine; Rory, 6 November 2026). Its name, which files, commands, and the host's parameters keep, does not change.
3. Its voicing, where its nature does not settle it: "voicing per voice", "voicing all voices", or "voicing follows its inputs".
4. Its settings: "shape saw", a number with its unit, a whole number, a choice's words, "on" or "off", a key's name ("C 4"), a table's name, a sample's name (", missing" where it is not found), or a formula's text.
5. Its categories (section 4.1).
6. Its meta ports, last, after the minimixer (Rory, 29 November 2026; docs/engine/metamodules.md): a metamodule has "meta out", with the modules it governs inside, each by its name, ", delayed" where it is; every other module but those every patch has and modulations has "meta in", with the metamodules that govern it inside, empty until one does. Right on either's connection leads to the other end; Delete takes the governing away. A metamodule is placed above what it governs, as a modulator is.

Inputs come before settings within a module and within a category, but for a setting some input follows (`follows` in the protocol, `Input::following` in the engine; Rory, 12 December 2026, of the spectral waves: "I wouldn't like a category, I just want them next to each other"): that setting is among the inputs, straight before the first input in use that follows it, and not among the settings. So a spectral waves reads "mix 1", "mode water", "rate 0.5 Hz", "drift 0.25 Hz", and on through what the water has, each input by its label, then the voicing and the other settings. A setting no input in use follows is among the settings as ever. `ASettingItsInputsFollowIsAmongTheInputsStraightBeforeThem` holds it.

### 4.1. Categories

Every input, output, and setting has a category, empty for none (`in_category` in the engine, `category` in the protocol). The ports and settings of one category go under a node named for it, "operator 3 (4)", after the module's own, in the order the categories first appear, so a kit's overview is heard before its detail. Inside it a name that begins with the category and something after is spoken without it, "operator 3 ratio" being "ratio"; a name that is the category alone, an output "operator 3", keeps it. Port names stay unique within the module for the command line and the patch file; only the speaking strips them. An MSEG's points are categories, "point 3".

A module whose ports form a grid gives each input a second category, its across (`across` in the engine and the protocol): a superfilter's "filter 3 snapshot 2 Q" is in filter 3 and across in snapshot 2. Change view (the palette) shows the module under the cursor the other way round, or back, and says "By snapshot." or "By filter.", the kind of category now shown: each input goes under its across, a setting and an input without one keep their categories, after, and inside a category found within a name the category is taken out, "filter 3 Q" under snapshot 2. The cursor keeps the port it is on, or from a category goes to the first of the other view's. Which modules are turned is kept while the controller runs.

### 4.2. Pairs

Two inputs of one category named "bass x" and "treble x", both in use and neither for sound, are one line, a `Part.Pair`: "hardness 2170 Hz at C 4", what the pair comes to at middle C, and inside it the two as "bass 450 Hz" and "treble 15000 Hz", each still a port to nudge, set, and connect to. The figure at middle C is the instrument kit's rule (engine/src/modules/kits/instrument.rs, `between`), kept beside it in `PatchView.AtMiddleC`:

    along = (60 - 21) / (108 - 21)            ends at A0 and C8
    if unit is not dB and both ends > 0:
        at = bass * (treble / bass) ^ along   geometric
    else:
        at = bass + (treble - bass) * along   straight
    said to three significant figures

Shift on a pair says "Not a port; its bass and treble are inside." Alt+Space on a pair gives its bass end's description.

### 4.3. Sides

A parameter with two channels (pitch, phase, cutoff, pan and the like) has "left" and "right" inside it, after its connections, each with the connections to that side alone. Shift onto a side connects to that side. The rest is the input's own, for both sides: Enter and the nudges do nothing on a side. An input for sound shows its sides only where something is connected to one side, which only the command line makes; otherwise every sound input would say "(2)" for branches a pan does the work of. What one side hears of a signal with two channels is that side's channel, so "both" is left and right to the bit.

## 5. Connections

Under each port, its connections, each named by the module at the other end, with the port where that module has more than one on that side: "lfo 1", "filter 1 cutoff". Those most lately followed come first (section 6).

* **Modulations.** A modulation module between one source and one input is shown as one connection, "lfo 1, adds -1 to 1 semitones", and is not a root. A multiplying one is said without the input's unit, "lfo 1, times 0 to 1", since a multiplier is a plain number. A modulation is a module in the tree only where it has more than one modulator, moves more than one input, or hears another modulation as its signal (or is heard by one as its signal). Of modulations that move one another's ends round in a ring, the first found is shown as a module.
* **A modulation's minimum and maximum** are modulated on its line, not as nodes of their own. The connections that move them are listed after it, under the input it moves, "osc 1 to lfo 1 maximum, adds -0.1 to 0.1 semitones", in the units of the input at the end of the chain, each followed by those that move its own. From the output's side they read "maximum of lfo 1 to osc 1 pitch, adds -0.1 to 0.1 semitones", and Right leads to the modulation's line. Enter and Delete on such a line act on its own range and itself. Minimum and maximum were not made nodes inside the line because Right already leads through a connection, so the way in would need a key of its own, and every modulation would say "(2)" for a way in that Right does not take.
* A plain connection that multiplies says ", multiplies"; a delayed one ", delayed"; one into an input not used as its module is set ", not used".
* From an output's side, a connection to one side reads "filter 1 cutoff left, adds 0 to 5000 Hz".

## 6. Moving

The tree is a staircase through the patch: modules at the root, ports inside, connections inside ports.

* **Right on a connection** goes to the port at its other end, and puts that connection first under both its ports from then on. Following one into an input not used says "That input is not used as its module is set."
* **Left on a port, setting, or category** goes to its parent: from a port in a category to the category, from the category to the module. Left goes out of a branch at once.
* No line says whether a branch is open or shut, only how many items it has, "(3)" at the end (SRUI's `showsExpansion: false`): the tree is walked by stepping in and out, where open or shut is never news.
* **Typed letters** find modules, ports, and settings. They pass over connections (which carry the names of the modules they lead to, and landing on one was taken for landing on the module), over sides (so "r" does not find the nearest "right"), and over the velocity add (`TreeNode.SkipsTypeahead`). SRUI's typeahead searches inside closed branches and opens what it lands on.

## 7. The polyphony

How the notes become voices is the note module's (docs/ideas.md, section 2.6): its settings in the category "polyphony", inside the note, the root just below MIDI notes. They are settings like any other: "polyphony 16 voices" (Enter offers mono with glide, mono retriggering, then 1 to 64 voices), "notes held all", "smart glide off", "chord window N milliseconds", "glide by time", "glide time N seconds" or "glide rate N semitones per second", "glide halfway N", "glide always off", "release hold N milliseconds", "old notes as the polyphony suits", "spares N", and "fade time N milliseconds". A setting the others leave unused is not shown: a mono note's notes held and smart glide, the chord window but with smart glide retargeting or nearest, the glide where the voices do not glide, and whichever of the glide's time and rate it is not by. Ctrl+Up and Ctrl+Down nudge each number by what its setting says (protocol/PROTOCOL.md, a setting's `nudge`): a millisecond for the chord window and the release hold, half a millisecond for the fade time, a hundredth of a second or a semitone a second for the glide, and a twentieth for its halfway; the spares by one. docs/engine/voices.md has what each does.

## 8. Keys

Every command that cannot act where the player is says why, and is never refused in silence.

### 8.1. In the tree

* **Enter** edits (section 8.3).
* **Delete** on a connection asks the plugin to delete it and stands on its port when the patch comes back; on a module, deletes it and stands on the next root (the one before where it was last); a core module is refused there and then, "note is always there; it cannot be deleted."; on an MSEG point's own line, removes the point and says "Point 2 removed.", as the next point takes its number and the line may read the same; on a step, a superfilter's filter, or its snapshot shown by snapshot, likewise, "Step 2 removed.", "Filter 2 removed.", "Snapshot 2 removed." What a delete reconnects is calmsynth-engine's gestures (docs/engine/graph.md): deleting a module joins what fed its sound to where its sound went; deleting a sound connection that leaves its source feeding nothing joins it onward; neither joins a source for every voice to anything but a module per voice, so a per-voice oscillator cut from the voice sum is left feeding nothing, not joined to the output; deleting a modulation reconnects nothing and takes the modulations of its minimum and maximum with it; deleting a module takes the modulations it moved things through or was moved through.
* **Shift**, pressed on one node and released on another, connects them (section 8.2), or moves or swaps them (section 8.2.1), as comma, period, and slash choose.
* **Ctrl+Up and Ctrl+Down** nudge (section 8.4).
* **Alt+Space** (Describe) says what the part under the cursor is, or its module where it has no description of its own, in one go, its lines joined. **Alt+Shift+Space** (Show description) shows it in a read-only box of many lines, to be read line by line, Escape going back (Rory, 6 November 2026). Alt+Space reaches the tree because SDL does not pass it to Windows as the system menu.

### 8.2. Connecting with Shift

SRUI reports Shift pressed and released as keys of their own. Shift pressed on an output, an input, a side, or a modulation's line starts a connection; the arrows with Shift held move rather than select. Released on another such node:

* output and input, in either order: `connect`. Sound to sound is a plain connection; anything else is made through a new modulation at the depth the input declares, and its range dialog opens as soon as the patch shows it (docs/controller/dialogs.md, section 6). A side connects to that side.
* output and a modulation's line: a list, "Modulate", minimum or maximum (the cursor on maximum), then a connection to that input of the modulation, which makes a modulation of its own, whose range is asked for in turn; the reading is held between the two dialogs.
* output onto a module: its one audio input in use, where it has exactly one; otherwise "vocoder 1 has 2 audio inputs; end on one of them." or "lfo 2 has no audio input; nothing connected." Begun on a module, nothing starts, there being many outputs.

* a module and a metamodule, in either order, each by its own line, a meta out, or a meta in: `govern`, the metamodule governing the module (Rory, 29 November 2026), said once the patch comes where Shift was released on a module's own line, "time 1 applies to lfo 1." (Rory, 29 November 2026: applies to, not governs; and nothing said where it was dropped on a meta port, whose line changes and is read), or refused in the plugin's words, "that module has nothing for it to change: no input in hertz, seconds, or beats". So Shift begun on a module's line does start something where the other end is a metamodule. A meta port and an ordinary port: "Meta connects only to meta; nothing connected."; two meta ins or two meta outs, "Both are meta inputs; nothing connected." and "Both are meta outputs; nothing connected." Shift pressed on a meta connection: "A meta connection can't be modulated."; it is neither moved nor swapped.

Refused: "Both are outputs; nothing connected.", "Both are inputs; nothing connected.", "Neither is an output; nothing connected.", "Not a port; nothing connected."

Shift pressed where nothing can be connected says so as Shift comes up in the tree: "Settings can't be modulated." on a setting or a voicing; "A plain connection can't be modulated."; "Not a port; the ports are inside." on a category. It was said as Shift went down until 10 December 2026, and so at every Shift and Tab out of the tree from such a line (Rory: "it will only speak 'settings can't be modulated' when you release shift, such that if you press shift tab, you won't be on it anymore"); now the release of a Shift and Tab goes to wherever the player went, and nothing is said. Moving and swapping say theirs, "Can only move a module or a connection.", the same way. The tree also passes over a release whose press it never heard (`_shiftHeld`), as when the player comes into it by Shift and Tab, and forgets what a Shift began whenever it is come into (`PatchTree.OnFocusGained`, `ForgetShift`): a press on a port, left by Shift and Tab, used to stay begun, and the release of the Shift and Tab that came back finished it, connecting or refusing. On a module nothing is said as Shift goes down, since Shift is pressed there for Shift+Tab and the like; if the player then goes elsewhere with it held, the release says "Can only connect from an input, an output, or a modulation."

#### 8.2.1. Moving and swapping

What Shift does is chosen by comma (connect), period (move), and slash (swap), plain keys bound on the tree (Rory, 5 November 2026; typed letters never needed punctuation), said "Connect drop", "Move drop", "Swap drop" (Rory, 6 November 2026: the mode first) It is `CalmSynthSettings.Drag`, one for every tree, not saved, so the controller starts on connect. Moving and swapping start on a module or a connection, saying nothing as Shift goes down, since a module is pressed on with Shift for Shift+Tab and the like; anything else says "Can only move a module or a connection." or "Can only swap modules or connections." at once. What each sends is calmsynth-engine's (docs/engine/graph.md, section 7), and is said once the patch after it comes, as the line under the cursor may not change: "Moved filter 1.", "Swapped drive 1 and filter 1.", "Moved.", "Swapped."; a refusal is said in the plugin's words, "that would make a feedback loop".

Moving, released:

* a module on a plain connection: `move_module` between; on a modulation's line, "Can't move into a modulation."
* a module on a module: before its first audio input in use, or "lfo 2 has no audio input; nothing moved."; on an input for sound, before it; elsewhere "Not a place in the sound; nothing moved."
* a connection on an output: `move_connection` from it; on an input or a side, to it, and a modulation remade there has its range asked, as a connection's is; on a modulation's line, the list "Modulate", minimum or maximum, then to that; elsewhere "End on an input or an output; nothing moved."

Swapping, released: a module on a module, `swap_modules`; a connection on a connection, `swap_connections`; otherwise "Can only swap a module with a module; nothing swapped." or "Can only swap a connection with a connection; nothing swapped."

### 8.3. Enter

* a parameter: its rest, in a box; a modulation's line: its range dialog;
* a number or whole-number setting: a box (a whole number outside its bounds, "From 1 to 64.", keeps the box open);
* every box that takes a number, here and in the dialogs (the modulation's, the fit's, the render's seconds, the wavetable editor's), also takes a fraction, "1/7", and a note, "C4", "f sharp 2", "Db3" (`Values.Parse` in Values.cs; Rory, 6 December 2026). A note is a value by the unit of what is asked for: in Hz its frequency, C4 being 261.63; in seconds or milliseconds the time of one cycle of it; and in anything else its semitones from the A above middle C, as the note's key and a pitch with no key tracking count, C4 being -9. A number alone is a number, and never a key by its MIDI number; a fraction's parts are numbers, not notes. Boxes for a count (frames, a point) take whole numbers only;
* a choice: a list; the host input's port each with what arrived on it in the last second, "main, peak -12 dB", "sidechain 1, silent", and channels 1 and 2 with a warning that REAPER plays them dry through the instrument too (docs/engine/host-input.md, sections 1 and 5); a key: a box taking "C 4", "C sharp 4", "D flat 4", or a MIDI number (middle C is C 4, key 60; a sharp is spoken as a word, as "C#4" is read unevenly by screen readers);
* a switch, or a voicing: changed at once with no dialog, heard changing where the player is (voicing goes per voice, all voices, follows its inputs, and round);
* a formula: a box with its snippets beside it (docs/controller/dialogs.md, section 8); one the plugin refuses is said in the plugin's words;
* a table: Lightspeed's file dialog in the wavetable folder last used; a sample: the file dialog in the folder a sample was last opened from, which previews the file under its cursor (docs/controller/dialogs.md, section 7, A sample's preview), then, the first time in a session with no sample folder set, an offer to use that folder ("Use <folder>" or "Not now"; Escape is Not now);
* the velocity add: a whole number from -127 to 127, "A whole number from -127 to 127." otherwise;
* a macro's value: a number in its range, "From 0 to 1." or "From -1 to 1." otherwise, sent with `set_macro` and so to the host;

### 8.4. Nudging

Ctrl+Up and Ctrl+Down nudge a parameter's rest by its nudge (`Input::nudge`): where it adds, as far as a new modulation reaches either way (a tenth, a semitone for pitch); where it multiplies, a tenth; or a step the input declares. A macro's value goes by a twentieth and stops at its range's ends ("1 is the most."). A whole-number setting, the velocity add, the chord window, and the release hold go by one, a glide by a hundredth of a second or one semitone a second; whole numbers stop at their ends and say "64 is the most." A nudge is heard as the value alone, "1 semitone", not the whole line. A nudge made before the patch comes back counts from the one sent, so a held key loses nothing. Anywhere else: "Can only nudge a number."

#### 8.4.1. A table or a sample

On a table or a sample, Ctrl+Down loads the next file of its folder and Ctrl+Up the previous, as arrows move in a list (Rory, 1 December 2026: "down goes to next"; a host could already do this through the table's or sample's parameter, docs/plugin/clap.md, section 4.5, and the controller could not), `PatchView.StepFile`:

* **The folder.** A sample's is its file's own: where the sample folder or its path has it, otherwise the folder of its path, the folder a sample was last opened from, or the sample folder, the first that exists. A table has no path, so its folder is the wavetable folder last used, and the table is the file there whose name without the extension is the table's name.
* **The files** are those the setting loads, .wav and .wt for a table and .wav, .flac, .mp3, .ogg, and .opus for a sample, in a reader's order by the name without its extension, "Kick", "Kick 2", "Kick 10", and round from the last to the first. From a table or sample that is not in the folder, a sampler's "none" or a table drawn in the editor, down goes to the first file and up to the last.
* **What is said.** The file's name without its extension, at once; its line is not read again when the patch with it arrives. "Only one file in the folder." where it is the only one; "No files to step through. Press Enter to choose one." with no folder or none of its files.
* **A held key.** A step before the last has arrived counts from the file last stepped to (`_fileSteps`), until the patch shows that file. A setting that shows a name the steps never passed was changed by other means, and the next step counts from what it shows. A sample is decoded on its own thread as from Enter; while one decodes, only the newest stepped to waits, and those between are never decoded or sent.
* **What is loaded.** A table by `load_wavetable`, or `load_table_into` for a table setting of another name. A sample by `supply_sample`, newly chosen as from Enter, so it plays whole with its root key and loop from its file. Neither changes a remembered folder.
* **A file that can't be read** is said, "x could not be read." for a sample and in the plugin's words for a table, and the next step goes on past it.

### 8.5. The palette and its keys

Each command is in Lightspeed's command palette, category "Patch", most with a key:

* Insert between Ctrl+T, Insert before Ctrl+B, Insert beside Ctrl+E, Insert free Ctrl+F (docs/controller/dialogs.md, sections 1 to 4). Insert before on a meta in makes a new metamodule that applies to the module, and on a meta out a new module the metamodule applies to, in the module's flow (Rory, 29 November 2026); only a kind from the list, "Only a new module goes on a meta port." for modules from a patch. Insert between on a meta connection: "Can't insert into a meta connection."
* Replace Ctrl+R (dialogs, section 5).
* Copy Ctrl+C and Cut Ctrl+X (dialogs, section 4.1).
* Duplicate, palette only: a copy of the module under the cursor, or the module of the part it is on, with its settings and connections, each to or from the same module as the original's (docs/engine/graph.md, section 7); the cursor goes to the copy, as after an insert. An effect, a module that works on sound, is copied before itself: what came into its first sound input goes into the copy's, and the copy's first sound output into the original's, so the sound goes through both. Named as the original with the next free number, "VA2" from "VA1", or "Bass 2" from "Bass". On a connection, "Can only duplicate a module."; on a core module, "The output can't be duplicated."
* Rename F2, the module under the cursor; Rename instance F3, which names the instance in its patch, so the name is saved with it.
* Save patch Ctrl+S, Open patch Ctrl+O, Initialize Ctrl+N, Next patch Ctrl+Right bracket, Previous patch Ctrl+Left bracket (dialogs, section 7).
* Render patch Ctrl+Shift+R (dialogs, section 9).
* Edit Alt+E, enabled only in a module with a table or an object-based kit, and said in the palette as what it opens: "Edit wavetable", the table (docs/controller/wavetable-editor.md), or "Edit room", the kit's plan and the things in it (docs/object-based-kit.md, section 9.2). One key for both, and Alt+E rather than Ctrl+Shift+W, which was a slip from Ctrl+W, closing the program (Rory, 1 November 2026). Lightspeed refuses no Alt+letter binding: a dialog's own Alt+letter comes first where it has one.
* Load code and Save code, palette only, enabled only on a code module: a .ccm file read into it, its connections and rests following its variables by name, or it written to one (docs/files/ccm.md). The folder of the last opened or saved is the code folder, where the next is; it is not the library.
* Repair objects Ctrl+Shift+M, enabled only in an object-based kit: every dent, crack, and broken piece forgotten, by its repair input's rest set to 1 and back to 0 (docs/object-based-kit.md, section 8).
* Split point Ctrl+L, on an MSEG point or a wavetable oscillator's remap point, a step, or a superfilter's filter or snapshot, or anything in one: splits it and goes to the new point; "Can only split a point of an MSEG, a remap curve, or a sound script, a step, or a superfilter's filter or snapshot." elsewhere. A superfilter's filter is copied after itself at 0 dB, its snapshot (shown by snapshot) a new one halfway along the morph to the next. Remove point, palette only. (L for split, S and P being taken.)
* Copy octave to all, palette only: in an octave of a granular module's custom pitch quantize, or on it, copies its ticked semitones to every other octave, the hidden ones too, in one step, and says "Copied octave 2 to every octave."; "Only in an octave of a custom scale." elsewhere (Rory, 6 November 2026).
* Sound only F8: only what a sound goes through at the roots, or everything again (section 3.2).
* Change view, palette only: a module whose ports have an across, a superfilter, shown the other way round (section 4.1); "Sift has one view." on another.
* Choose for fitting Ctrl+Space, Fit Ctrl+A (dialogs, section 10). Ctrl+Space, not Space alone, which typeahead uses.
* Mute F5, Solo F6, Bypass F7, Unmute all Shift+F5, Unsolo all Shift+F6, Unbypass all Shift+F7 (section 8.6).
* Instance information Ctrl+I (section 9).
* Safety Alt+Shift+L (Alt+L until 10 December 2026, which is the timeline's in Music Editor): the limiter's warnings, the limiter, the level tone, and what it caught (docs/controller/dialogs.md, section 13).
* Paste Ctrl+V: a copied or cut module, or the file on Lightspeed's file clipboard, where the cursor is (dialogs, section 4.1 and Paste file).
* Describe Alt+Space.
* Show description Alt+Shift+Space.
* Here: the palette, whichever way it is opened (Ctrl+Shift+P, an Alt tap, the Applications key, Shift+F10), lists the commands about the module under the cursor first in All, and in a list of their own, Here (Lightspeed's `Command.Here`): Edit on a table or a kit, Load code and Save code on a code module, Repair objects on a kit, Split point and Remove point on a point, Copy octave to all in an octave of a custom scale, Import MIDI clip on a polyphonic sequencer, Import DX7 sysex on a classic FM kit or a DX7 LFO, and the tutorial's Next, Skip, Hints, and Close while one is open.
* Palette only: Set author, Set description, Choose sample folder, Choose library folder (where code's `#! use` files are read from after a .ccm file's own folder, which the plugin is told), Set command line (where calmsynth.exe is, for the fitter and the measures), Clear from patches.
* In the category "Analysis", palette only: Analyze, Tap (on an input or an output), Compare with a recording, Differ two recordings, Partials, Movement, Show report, Open report (docs/controller/dialogs.md, section 11).

### 8.6. Muting and soloing

F5 mutes or unmutes the module under the cursor, F6 solos or unsolos it; on a connection, "Can only mute a module." Shift+F5 unmutes all, Shift+F6 unsolos all, or "Nothing is muted." What each does is the engine's (engine/src/silence.rs; docs/engine/graph.md). What is said, once the patch after it comes and not as the line it changed: "Muted.", "Unmuted.", "Soloed; silenced lfo 1 and gain 1.", "Unmuted 2 modules." A patch that arrives, opened or on connecting, with mutes or solos says so: "osc 1 soloed; gain 1 muted."

F7 bypasses or puts back the module under the cursor, its sound going straight past it (docs/engine/graph.md, section 6), "Bypassed." or "Unbypassed."; Shift+F7 puts back every one, "Unbypassed 2 modules.", or "Nothing is bypassed." A module without both sound in and sound out is refused by the plugin, "only a module with sound in and sound out can be bypassed": mute a source instead. A patch arriving with bypasses names them after its mutes, "chorus 1 bypassed."

## 9. What the tree says unasked

* **Instance information**, Ctrl+I: a list of how the instance last said it runs, a line to a fact, numbers first: "load 4.2 percent, worst block 7.9"; "behind at most 0.5 milliseconds"; the thread pool and its tasks, or none; voices sounding of the patch's; memory in megabytes; rate and largest block; latency in samples; where the plugin has inputs, what arrived on each in the last second, "inputs: main peak -12 dB, sidechain 1 silent, sidechain 2 silent, sidechain 3 silent, channels 1 and 2 silent"; blocks in the last second; the host's name and version; and last, who the patch is credited to, "author Rory A. Michie (CalmComputers), tag RAM", the author or the tag alone where only one is set, or "no author"; and then the description, "description" and a line to each of its lines, or "no description". Before the first info: "The instance hasn't said how it runs yet."
* **Falling behind**: when an instance's info says it fell more than 10 ms behind (`worst_debt`, docs/plugin/clap.md, section 10; `PatchView.MostDebt`), the controller says so once, "Bass: fell 12 milliseconds behind, 0.25 seconds into the sound, 3 voices." or "with nothing sounding", the place being the worst block's, and not again until a second has passed without it, so that a patch too heavy for the machine is not said every second. A slow block that the quick ones after it make up is covered by the audio a driver holds ahead, and is not said; 10 ms is more than most drivers hold.
* **Probe readings** (Readings.cs): each pass of the ticker says each probe's latest readings as one line, the latest of each voice: "440 Hz"; "cutoff, 2300 Hz" where another probe also reads frequency; "Lead, probe 1, -6.0 dB" where a probe of the same name reads the same way in another instance; "A4 plus 12 cents, voice 1; C4, voice 3" for every voice. Decibels to a tenth, "silence" for nothing, a note by its nearest with cents, a range as "from 0.1 to 0.9", other numbers to four figures, "not finite", and "left 0.25, right 0.5" where the sides differ. A reading that reads "not a number" is from a module the engine found giving out what is not finite and built anew (docs/engine/state.md, section 7), and is said by the module's name: "filter1 not a number, made anew".
* **Samples**: a sample missing when a patch arrives is looked for once, in the sample folder and then at its path, and decoded where found; otherwise "x is missing from sampler1. Press Enter on its sample to find it." A sample found changed since the patch was saved is said once.
* A client's edits (the command line's `--live`) are not announced: the tree shows them as any patch that arrives, and the cursor stays where it is.

## 10. Holding the reading

Every dialog that changes the patch (an insert, a replace, a patch opened, a value or setting set in its box or list, a modulation's range and operator, either rename, a wavetable or sample loaded) holds the screen reader's reading (SRUI's `HoldReading`) from its closing until the patch after the last of its requests' replies, so the tree is read once as it has become and never first as it was. For an insert the hold lasts until the patch that answers it has put the cursor on the new module. A refusal releases it and is heard before where the player is.

A file chosen in Lightspeed's file dialogs is sent once the dialog has closed (`AfterClosing`, SRUI's `Post`), since the dialogs give the path before closing and a dialog closing ends a hold: held in the callback, the tree was read first with the old table's name. A sample is decoded off the ticker's thread, and the reading is held from the dialog's closing until the patch with the sample in it; a file that cannot be read releases it and is said. Saving, which changes nothing, does not hold; a switch or a voicing, changed with no dialog, is heard changing where the player is.

## 11. Tests

controller/CalmSynth.Tests, xUnit through Lightspeed's headless harness, each asserting what a reader hears; `dotnet test` in controller/ runs them in a second or so. CalmSynthTests.cs walks the tree through every gesture against a plugin played by the test over a real socket: instances coming and going, every fixture read and written back, the order of the roots (a patch made out of order read down its roots; a module that moves above what it is connected to with the cursor on it and nothing said), categories, pairs (`ABassAndATrebleAreOneLineSayingMiddleCWithTheEndsInside`), sides, modulations of a modulation's ends, ending a connection on a module (`FromAnOutputAModuleWithOneAudioInputTakesItThere`), the velocity add, a macro's value set and nudged in its range with the host's moves unsaid (`AMacroIsSetOnItsModuleInItsRangeAndTheHostsMovesAreNotSaid`), mutes and solos, falling behind (`FallingBehindIsSaidOnceUntilASecondWithoutIt`), the host input's ports with what each hears (`TheHostInputsPortsSayWhatTheyHear`), and a multiplying modulation said without its unit. FitTests.cs, RenderTests.cs, SaveTests.cs, and WavetableEditorTests.cs hold the dialogs and the editor. FlowTests.cs holds flows: a flow a root of its controls under their categories and its members not roots, a choice chosen by its options, a control's description, a connection to a control named for the flow and label, a flow opened as its own tree with nothing read between and Insert free going into it, the flow commands sent or refused in words, an exposed control's part and whole module, and a flow inserted kept among the recent and inserted again from Insert free by its name. Scenario files under CalmSynth.Tests are recorded speech; `SRUI_RECORD=1 dotnet test` records them afresh.

## 12. Flows

A flow (docs/engine/flows.md) is a root, named as a module is, in the order of the sound, a module within it standing for it when the roots are ordered; what it holds is not a root. Inside it, its controls, each by its label under its categories, categories within categories as the commas in its category say, in the order they were added. The flow's own settings, its description, version, file, and voicing, are not lines of it: Flow information (the palette) says them in a list, with how many controls it shows, for the flow under the cursor, or else the flow opened. A control whose shown by names a choice of the flow is left out while the choice rests on none of its shown on options, and a section's whole category with it, worked out from the rests the controller has, so a choice the host's automation moves shows and hides them too; a hidden control keeps its value, connections, and host parameter. A section's description is said by Alt+Space on its category. Inside its category, a label that begins with the category's name is said without it, as a port's is: "oscillator 1 range" under Oscillator 1 is "range". A control's line is its port outside, keyed as that port is, so that Shift, Enter, the nudges, Delete on its connections, and Right through them work on it as on any port:

* a number: "cutoff 5", its rest and unit; Enter asks the number;
* a choice: "shape saw", the option it rests on; Enter offers the options, and sends the one chosen as the rest, its number from 1; a nudge steps an option;
* sound in: "audio in" by its label, "osc in";
* out: an output by its label, "bass out", with its connections.
* wavetable: "wave saw", the table chosen; Enter offers the tables by name and then custom, which asks for a file and loads it into the oscillator; Alt+E edits the oscillator's table. On the control itself, Enter on a "table 2" setting loads a file into that table.
* exposed: the input or setting it shows, by its label, as that line is, "pitch 0 semitones"; or the whole module, by its label, with everything inside it as the module's own. Alt+Space gives the control's description where its maker wrote one.

A connection to or from a control, seen from outside its flow, names the flow and the label, "Mini cutoff". Alt+Space on a control says its description as the plugin worked it out; on the flow, its description where it has one, and otherwise what a flow is.

Opened (Open flow), a flow is a tree of its own, after the instances', named "Mini in Bass", whose roots are what it holds itself, a flow within it a root as above; it has no velocity add; after its modules come the flow's own settings, its description, version, file, and voicing, to be changed there; and the cursor starts on its first root. The tree is made at the next tick of the program's ticker, not inside the palette's command, because a tree made while the palette is open is taken into the palette's layer, and the palette closing puts the focus back; the tree it was opened from is not read on the way. Opening a flow already open goes to its tree. An edit there is the instance's like any other, and every tree of the instance shows it; Insert free there puts the new module into the flow. Each view numbers its requests from its own base (the instance's from 0, each flow's from the next multiple of 2^40), so a reply goes to the view that asked. The tree goes when its flow does, or its instance.

The palette's Flows commands: Open flow; Close flow, in a flow opened, which takes its tree away and goes back to its instance's, made on the next tick as opening is; Make flow, choosing among the roots of the tree, the module under the cursor checked, as an insert from a patch chooses; Dissolve flow; Save flow, by Lightspeed's file dialog, .calmflow, the folder remembered apart from patches'; and Update flow, whose report is said once the patch has come. Each acts on the flow under the cursor, or the flow a control's line belongs to, and says "Can only update a flow." and the like elsewhere.

A flow is inserted by the Flow button of every insert's dialog, beside From a patch, and of Replace's, which puts the flow in place of the module (`insert_flow` with `replace`); the button goes straight to the file browser. Every one of those dialogs also lists, last in its tree, "My flows": every flow file saved or inserted, newest first, by its path, kept in %LOCALAPPDATA%\CalmSynth\recent-flows.json (`RecentFlows`, Recent.cs), each said by its file's name without the extension, Delete taking one out and Alt+Space saying its path. The flow chosen is joined at the insert's place. It is read from its file afresh, so it is the file as it is now; one whose file has gone is forgotten, and "Entry removed." said after why.

Inside a flow opened, a choice control's line is said as the option it rests on, "choice saw", as its line outside is.

Randomize (docs/engine/randomize.md; a flow's, docs/engine/flows.md, section 7), the palette's Randomize commands: Alt+R rolls what is under the cursor by the randomize amount (Set randomize amount, from 0 to 1, 0.3 until set, remembered): on a flow's own line, the whole flow; on a category of one, that category; on a control's line, the category it is in; in a flow opened, on a control's line, its category; on a modulation's connection, the modulation; on any other module's line or a line within it, the module. Ctrl+Alt+R (Randomize whole) rolls the whole flow from anywhere in it or in a flow opened, and the whole patch elsewhere; Randomize patch rolls the patch from anywhere. Shift with any rolls fully, an amount of 1. What is said, once the patch has come: "Randomized Filter.", "Randomized VA1.", or "Randomized patch."; a roll refused says why, "Every one of 12 rolls was silent; the patch is as it was". Allow silent randomize turns on and off whether a silent roll is kept, said "Silent rolls allowed." and "Silent rolls refused.", remembered; a far louder roll is never kept. Undo randomize sets back what the last roll moved, the last alone, keeping every edit since.

Alt+P pins or unpins what is on the line: a flow's control; an input or a setting Randomize rolls; a modulation, from its connection; or a module, from its own line. It is said "Pinned." and "Unpinned." and nothing else, the line not read again, and the line ends ", pinned", before the count of what is inside it: "pitch 0 semitones, pinned (1)". A line Randomize does not roll says "Randomize leaves this as it is." An oscillator's pitch and key tracking are pinned until unpinned (docs/engine/randomize.md, section 2).

A setting of words (a control's label, category, description, or options) is said as it is, "none" where it is empty, and Enter asks for it in a box.

## 13. Open

* Insert from a patch in a flow opened puts what it inserts free into the patch, not the flow.
* Within a category, inputs are listed before settings, so a unison's count comes after its detune, blend, and spread. Whether to change that for every module is open.
* Nudging a pair's own line to move both its ends is not built.
* No history of probe readings to arrow through, and the readings the engine drops when its room is full do not reach the controller.
* A wavetable is chosen from a file, not from a list.
* The range an input can reach is not shown, and derived numbers in general are not said.
* There is no cue when the Shift gesture starts.
* The analysis tools (the region list first) are wanted in the controller (docs/cli/analysis.md, section 12).
* The controller has no undo, so a fit kept or an insert made is undone by hand.
