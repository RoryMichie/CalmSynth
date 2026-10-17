# 8. Flows

A flow is a patch within your patch, played as one module. Its modules are inside it; outside, you only see its controls, each named, ranged and described by whoever made it, sorted into categories of its own. A whole synthesizer behind its own panel is a flow, and so is a single knob that does the work of ten. Flows are saved as .calmflow files, so you can carry one from patch to patch.

A flow costs exactly what its modules cost, and plays exactly as they would without it: it is a way of organising, not a box that changes the sound.

## 8.1. Inserting a flow

Every insert dialog (Ctrl+T, Ctrl+B, Ctrl+E, Ctrl+F) has a Flow button beside From a patch, and so does Replace (Ctrl+R). The button goes straight to the file browser; choose a .calmflow file, and the flow is joined where the insert says, just like a module:

* Between two modules, the sound goes in through the flow's sound inputs and out through its outputs.
* Before an input, what came into it goes through the flow; before a parameter, the flow's outputs modulate it.
* Beside a module, the flow's outputs go wherever that module's go.
* Free, nothing is connected.
* Replace puts the flow in place of the module under the cursor: what came into the module goes into the flow, and where the module's outputs went, the flow's now go.

A flow with no outputs of its own, such as a whole synthesizer, plays straight into the voice sum, so insert it beside something or free; between and before are refused. A flow that is an effect after the voices, like an ensemble, goes between the voice sum and whatever it fed, so you don't hear the voices both through it and past it.

Every flow you have saved or inserted is listed under My flows, last in each insert dialog's list, newest first. Enter inserts one; Alt+Space says its path; Delete takes it off the list. A flow is always read fresh from its file, so you get the file as it is now. If the file has gone, the entry is removed and you're told why.

## 8.2. Playing a flow

A flow sits in the tree as one module. Press right arrow on it to find its controls, in their categories, categories within categories, laid out as the maker arranged them. Inside a category, a label that begins with the category's name is said without it: the Minimoog's filter cutoff, under Filter, is just "cutoff".

A control works exactly like any other line of the tree: Enter to set it, Ctrl+Up and Ctrl+Down to nudge it, Shift to connect to it, Delete on its connections, right arrow through them. Seen from outside, a connection to a control names the flow and the label, so an LFO on the Minimoog's cutoff says "Minimoog filter cutoff".

* A number: "cutoff 5". It stays within its range however hard you modulate it, like a real knob at its stop.
* A choice: "shape saw". Enter offers the options; a nudge steps to the next. Switching fades over 5 ms, so it doesn't click.
* Sound in and out: the flow's way in and out for sound, said by their labels: "osc in", "bass out".
* A wavetable: "wave saw". Enter offers the flow's tables by name, then custom, which asks for a file of your own. Ctrl+Shift+W edits the table. A new table can click on a held note.
* Exposed: a line of a module inside the flow, shown as it is, by the control's label. It may be one input, one setting, or a whole module, an MSEG with all its points, say.

Alt+Space on a control reads its description, and the maker can have it work out the natural units for you: a panel's knob from 0 to 10 tells you what it is in hertz at the value it's on right now. This is the one place in CalmSynth where a number may not be in natural units, because the knob is the instrument's own; the description gives the real value beside it.

Some controls only show while a choice is set a certain way: an oscillator's pulse width, say, only while its shape is a pulse. A hidden control keeps its value and connections; it is only left out of the tree while it does nothing.

A choice that nothing hears costs nothing. A flow with ten filters behind one choice plays only the one you've chosen, as long as the flow plays for all voices, so switch freely. (A choice that changes per voice, from a voice's own modulator, runs every option.)

## 8.3. Opening a flow

Open flow, in the palette, opens the flow under the cursor as a tree of its own, after the instances' trees: "Minimoog in Bass". Its roots are the modules inside, which you edit like any others; Insert free there puts the new module into the flow. After the modules come the flow's own settings: its description, version, file and voicing. Close flow takes the tree away and returns you to the instance. Any edit you make in a flow's tree shows in the instance's, and the other way round.

Flow information, in the palette, reads the flow's name, description, version, file, voicing, and how many controls it has, for the flow under the cursor, or the one you have open.

## 8.4. A flow's voicing

A flow has a voicing setting of its own, found when you open it:

* As its modules: the default. Every module inside plays as its own voicing says.
* All voices: everything inside plays once for the whole patch, whatever its own voicing says, including anything you add later. This is for effects: make a chain of effects a flow, set it to all voices, and it is heard once after the voices. Set it back to as its modules, and each module goes back to the voicing it had.
* Its own voices: the flow gets voices of its own, with a note module inside it, and its own polyphony, glide and so on, so one part of a patch can be mono while another is poly.

A module that is per voice by nature, like the instrument kit, can't be inside a flow for all voices.

## 8.5. Making your own

Make flow, in the palette, offers the modules of the tree as a checklist, the one under the cursor already checked: Space checks one, Shift+Space checks it and everything that feeds it, Enter makes the flow. It arrives as flow1, playing exactly as before; F2 renames it.

A new flow has no controls, so nothing of it shows outside. Open it and insert controls, from the Flows category of the insert dialog. A control is a module like any other: insert one before a cutoff and the cutoff is now on the flow's panel. Its settings say what it is:

* Type: number, choice, sound in, out, exposed, wavetable, or section.
* Label: what it's called outside; the module's own name if left empty.
* Category: where it sits outside. Separate categories within categories with commas: "Oscillators, Oscillator 2".
* Description: read on Alt+Space. A formula in braces is worked out each time: {value} is the control's own value, and every other control of the flow is there by its label in lower case, with underscores for spaces: "From 0 to 10, each step an octave: at {value}, {100 * 2 ^ value} Hz."
* Shown by and shown on: the label of a choice control in the same flow, and the options, separated by commas, during which this control is shown. Leave them empty to always show it.
* For a number: its unit (none, Hz, seconds, milliseconds, semitones, dB, cycles, octaves, or times), and its lowest and highest.
* For a choice: its options, separated by commas, up to 16. A choice gives out the number of the option chosen, and a level for each option, 1 while it's chosen and 0 otherwise: multiply each option's modules by its level, through a gain's amplitude, and you have a switch between whole arrangements of modules.
* For an exposed control: the module it shows, and the part, an input or setting by name, or empty for the whole module.
* For a wavetable control: the wavetable oscillator it chooses for, how many tables it holds (1 to 16), and each table, loaded from a file.
* A section is a category's own line: its description is read on Alt+Space on the category, and its shown by and shown on hide the whole category at once.
* For numbers, choices and wavetables, how Randomize treats it (chapter 9): whether it is randomized at all, and for a number, the range it's drawn from and whether evenly or around a middle.

Save flow writes the flow under the cursor to a .calmflow file, with everything inside it. What connected it to the rest of the patch stays behind. The flow remembers the file, and it joins My flows.

Every patch keeps its own copy of each flow it uses, so changing a flow file changes no patch until you ask. Update flow reads the file again into the flow under the cursor. Each control found again by its label keeps its value and everything connected to it from outside; you're told the versions, and which controls are new or gone: "Lead from version 1 to 2. New: drive. Gone: tone." The version is a setting of the flow, for you to count up as you change it.

Dissolve flow takes the modules out of the flow and deletes the flow. The sound does not change.

Deleting a flow deletes everything inside it; duplicating one copies it all, modulations from outside included; muting it mutes everything inside; soloing it solos what it sends out.

## 8.6. The morph

The morph, in the Flows category, moves many things with one position. Each target holds a value for each of up to 8 snapshots, spread evenly from the position's 0 to its 1, and the morph glides between them as the position moves. Modulate the position and the whole set sweeps at once: a growl knob that moves a filter, a drive and a warp, each along its own path.

Connect a target to a parameter and it takes that parameter over, in the parameter's own units: every snapshot starts at where the parameter was, and the parameter itself goes to 0, so nothing changes until you change a snapshot. Frequencies and times move in equal ratios (from 100 Hz to 1600 Hz, a quarter of the way is 200 Hz), everything else in a straight line; the target's space setting chooses. One target connected to two parameters moves both alike.

## 8.7. Flows in the host

Each control of a flow takes a parameter in the host, named for the flow and the label: "Minimoog filter cutoff". A choice is shown and set by its options' names. So a flow's panel is automatable in REAPER like a plugin's own. The modules inside a flow take no parameters of their own: they are the flow's design. If you want one automated, give it a control. Flows within flows show only the outermost flow's controls.

## 8.8. The factory flows

The factory library has a flows folder of synthesizers, each played as one module behind its own panel. The classics keep their panels' numbers (0 to 10, for most knobs) and sections, in panel order, and every description says what the number means in hertz, seconds or decibels. Polyphony and glide are the patch's, and each flow's description says how many voices the original had, or how to set the patch where it matters.

* Minimoog Model D: three oscillators, the mixer with noise, the ladder filter and its contour, the loudness contour, and the mod wheel's mix of oscillator 3 and noise, knob for knob.
* DX7: six operators, all 32 algorithms, the envelopes, keyboard scaling, pitch envelope and LFO, every parameter in the DX7's own names and its 0 to 99. Import DX7 sysex, in the palette, loads the first voice of a .syx file, a single voice or a bank of 32, as a patch on this flow; Ctrl+Right bracket and Ctrl+Left bracket then step through the file's voices, saying each name, and on to the next file in the folder.
* Juno-106: the DCO with saw, pulse and PWM, sub and noise, the four-place high pass, the filter, envelope and VCA, and the chorus, I, II, or both.
* Prophet-5: two oscillators with sync, Poly-Mod, the wheel's modulation, and the filter and amp envelopes.
* MS-20: its two screaming filters in series, high pass then low pass, with its two envelopes and modulation generator. Monophonic: the patch is set to mono, and its portamento is the patch's glide.
* TB-303: saw or square into the diode filter, with env mod, decay and accent; a note at velocity 108 or above is accented, and the description says how to set the patch's glide for its slide.
* OB-Xa: two oscillators, a 12 or 24 dB filter, voice detune, and the LFO with its wheel depth.
* Jupiter-8: two VCOs with sync and cross mod, the high pass, a 12 or 24 dB filter, and two envelopes with key follow.
* CS-80: two whole channels a voice, touch response from velocity and aftertouch, the sub oscillator, keyboard scaling, chorus or tremolo, and the ring modulator.
* ARP Odyssey: sample and hold, ring modulation, two VCOs with sync, and both filter revisions, the two-pole and the four-pole.
* SH-101: one VCO with its sub types, the filter, the modulator, and the envelope's three trigger modes. The description says how to set the patch for its portamento.

Sounds made with each are in the factory patches, in patches\flows, a folder to each.
