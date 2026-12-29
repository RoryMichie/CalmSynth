# 8. Flows

A flow is a module that holds other modules. The modules it holds are still modules of the patch: they are connected, voiced and processed exactly as they would be outside it, so a flow costs what its modules cost and sounds as they would without it. What changes is the tree. The modules leave the top level, the flow takes their place as one line, and inside that line are the flow's controls.

A control is a module too, inserted inside the flow by whoever makes it. A number control inserted before a filter's cutoff appears on the flow as a line with the label, range, unit and description its maker gave it, and a value set or modulated on that line drives the cutoff. Sound in and sound out controls are where the rest of the patch connects to the flow's sound. Nothing else inside the flow is shown in the patch's tree, and nothing else inside it is given to the host as a parameter.

A flow is therefore a panel, built by hand, over a group of modules: a complete synthesizer with the knobs of the original (section 8.8), or one knob that moves ten parameters. The panel is where the work is, since each control is inserted, labelled, ranged and described separately. That makes flows an advanced part of CalmSynth. To reuse part of one patch in another with its modules as they are, From a patch (section 2.3.1) does it directly: it copies the modules you choose into the patch, connections included, and they remain ordinary modules at the top level of the tree. A flow is the tool when the modules are to be played through a panel and no longer edited one by one.

A flow is saved as a .calmflow file with everything inside it. Each patch that uses a flow holds its own copy, so changing the file changes no patch until the flow is updated there (section 8.5.4).

## 8.1. Inserting a flow

Every insert dialog (Ctrl+T, Ctrl+B, Ctrl+E and Ctrl+F) has a Flow button next to the From a patch button. The Replace dialog (Ctrl+R) has one too. The button opens the file browser. Choose a .calmflow file, and the flow is connected in the same way a module would be:

* Insert Between: the sound goes in through the flow's sound inputs and comes out through its outputs.
* Insert Before an input: whatever came into the input now passes through the flow first. Before a parameter, the flow's outputs modulate the parameter.
* Insert Before an output: whatever the output went to now comes from the flow, and the output goes into the flow.
* Insert Beside a module: the flow's outputs go to the same places as that module's outputs.
* Insert Free: nothing is connected.
* Replace: the flow takes the place of the module under the cursor. Whatever came into the module goes into the flow, and the flow's outputs go where the module's outputs went.

Some flows have no outputs of their own. A complete synthesizer is one example. It plays straight into the voice sum, so you insert it beside something, or free. CalmSynth refuses to insert it between or before.

A flow that is an effect after the voices, such as an ensemble, goes between the voice sum and whatever the voice sum fed. That way, you do not hear the voices both through the flow and around it.

### 8.1.1. My flows

Every flow you save or insert is listed under My flows, at the end of each insert dialog's list. The newest is first.

* Enter inserts the flow.
* Alt+Space reads its file path.
* Delete removes it from the list.

A flow is always read fresh from its file, so you always get the file as it is now. If the file is gone, the entry is removed, and a message tells you why.

## 8.2. Playing a flow

A flow sits in the tree as one module. Press Right arrow on it to show its controls. They are laid out the way the flow's maker arranged them, in categories, and sometimes in categories inside categories.

Inside a category, if a control's label begins with the category's name, that part of the name is not spoken. For example, the Minimoog's filter cutoff is under Filter, so it is spoken simply as "cutoff".

A control works like any other line of the tree:

* Enter sets it.
* Ctrl+Up and Ctrl+Down nudge it.
* Shift connects to it.
* Delete removes its connections.
* Right arrow follows its connections.

From outside the flow, a connection to a control names both the flow and the label. For example, an LFO on the Minimoog's cutoff reads "Minimoog filter cutoff".

### 8.2.1. Kinds of control

* A number, such as "cutoff 5". It stays inside its range however hard you modulate it, like a real knob turned to its stop.
* A choice, such as "shape saw". Enter shows the options, and a nudge steps to the next one. Switching crossfades over 5 milliseconds, so it does not click.
* Sound in and sound out. These are the flow's ports for sound, spoken by their labels, such as "osc in" and "bass out".
* A wavetable, such as "wave saw". Enter shows the flow's tables by name, then a choice called custom, which asks you for a file. Alt+E edits the table. Changing the table can click on a note that is being held.
* Exposed. This is a line of a module inside the flow, shown just as it is, under the control's label. It can be one input, one setting, or a whole module, such as an MSEG with all its points.

### 8.2.2. Descriptions and units

Press Alt+Space on a control to hear its description. The flow's maker can have the description work out the real value. For example, a panel knob that goes from 0 to 10 can tell you its value in hertz at its current position.

This is the one place in CalmSynth where a number may not be in natural units, because the knob belongs to the instrument being recreated. The description gives you the real value next to it.

### 8.2.3. Hidden controls

Some controls are only shown while a choice is set a certain way. For example, an oscillator's pulse width is only shown while its shape is a pulse. A hidden control keeps its value and its connections. It is only left out of the tree while it has no effect.

### 8.2.4. Choices cost nothing

An option that is not chosen costs nothing. If a flow has ten filters behind one choice, only the chosen filter is processed, so you can switch freely. This works when the flow plays for all voices. If the choice changes from voice to voice, because a voice's own modulator moves it, every option runs.

## 8.3. Opening a flow

Open flow, in the command palette, opens the flow under the cursor as a tree of its own. This tree comes after the instances' trees, and it is named for the flow and its instance, such as "Minimoog in Bass".

The modules inside the flow are at the top level of this tree. You edit them like any other modules. If you use Insert Free here, the new module goes inside the flow.

After the modules come the flow's own settings: its description, version, file and voicing.

Close flow removes the flow's tree and takes you back to the instance. Edits you make in either tree show up in the other one.

Flow information, in the command palette, reads the details of the flow under the cursor, or of the flow that is open: its name, description, version, file, voicing and number of controls.

## 8.4. A flow's voicing

A flow has its own voicing setting. You find it when you open the flow. It has three options:

* As its modules. This is the default. Every module inside plays as its own voicing says.
* All voices. Everything inside plays once for the whole patch, whatever its own voicing is. This includes any modules you add later. This option is for effects: make a chain of effects into a flow, set it to all voices, and it is heard once, after the voices. If you set it back to as its modules, each module goes back to the voicing it had before.
* Its own voices. The flow gets voices of its own, with a note module inside it and its own polyphony and glide. This way, one part of a patch can be mono while another part is poly.

Some modules always play once per voice, such as the instrument kit. These cannot go inside a flow that is set to all voices.

## 8.5. Making your own

Make flow, in the command palette, shows the tree's modules as a checklist. The module under the cursor is already checked.

* Space checks a module.
* Shift+Space checks a module together with everything that feeds it.
* Enter makes the flow.

The new flow is called flow1, and it sounds exactly the same as the modules did before. Press F2 to rename it.

### 8.5.1. Adding controls

A new flow has no controls, so nothing inside it can be seen from outside. To add controls, open the flow and insert them from the Flows category of the insert dialog.

A control is a module like any other. For example, if you insert a control before a filter's cutoff, the cutoff appears on the flow's panel.

### 8.5.2. A control's settings

A control is defined by its settings:

* Type: number, choice, sound in, sound out, exposed, wavetable, or section.
* Label: its name outside the flow. If you leave it empty, it uses the module's own name.
* Category: where it sits outside the flow. To put a category inside another, separate them with commas, such as "Oscillators, Oscillator 2".
* Description: what Alt+Space reads. A formula in braces is worked out each time the description is read. {value} is the control's own value. Every other control of the flow can be used too, by its label in lower case, with underscores instead of spaces. For example: "From 0 to 10, each step an octave: at {value}, {100 * 2 ^ value} Hz."
* Shown by and shown on. Shown by is the label of a choice control in the same flow. Shown on is a list of that choice's options, separated by commas. The control is only shown while one of those options is chosen. If you leave these empty, the control is always shown.
* For a number: its unit, and its lowest and highest values. The unit can be none, Hz, seconds, milliseconds, semitones, dB, cycles, octaves, or times.
* For a choice: its options, separated by commas, up to 16 of them.
* For an exposed control: the module it shows, and which part. The part is the name of an input or setting. Leave it empty to show the whole module.
* For a wavetable control: the wavetable oscillator it controls, how many tables it holds (1 to 16), and each table, loaded from a file.
* For numbers, choices and wavetables: how Randomize treats the control (chapter 9). You can choose whether it is randomized at all. For a number, you can also choose the range its values are drawn from, and whether they are drawn evenly or around a centre.

A section is a category's own line. Its description is read when you press Alt+Space on the category. Its shown by and shown on settings hide the whole category at once.

### 8.5.3. Switching with a choice

A choice outputs the number of the option that is chosen. It also outputs a level for each option: 1 while that option is chosen, and 0 otherwise.

To switch between whole arrangements of modules, multiply each option's modules by that option's level, through a gain's amplitude.

### 8.5.4. Saving and updating

Save flow writes the flow under the cursor to a .calmflow file, with everything inside it. Its connections to the rest of the patch are not saved. The flow remembers its file, and it is added to My flows.

Every patch keeps its own copy of each flow it uses. So if you change a flow file, no patch changes until you ask it to.

Update flow reads the file again into the flow under the cursor. Each control that is found again by its label keeps its value and its connections from outside. The update reports the old and new versions, and which controls are new or gone: "Lead from version 1 to 2. New: drive. Gone: tone." The version is a setting of the flow. Its maker counts it up.

### 8.5.5. Dissolving, deleting and copying

Dissolve flow moves the modules out of the flow and deletes the flow. The sound does not change.

* Deleting a flow deletes everything inside it.
* Duplicating a flow copies all of it, including modulations from outside.
* Muting a flow mutes everything inside it.
* Soloing a flow solos what it sends out.

## 8.6. The morph

The morph is in the Flows category. It moves many things with one position.

Each of the morph's targets holds a value for each snapshot, up to 8 snapshots. The snapshots are spread evenly along the position, from 0 to 1. As the position moves, the morph glides between them. Modulate the position, and the whole set sweeps at once. For example, a growl knob can move a filter, a drive and a warp, each along its own path.

When you connect a target to a parameter, the target takes that parameter over, in the parameter's own units. Every snapshot starts at the parameter's value, and the parameter itself goes to 0. So nothing changes until you change a snapshot.

The target's space setting chooses how it moves. Frequencies and times move in equal ratios: from 100 Hz to 1600 Hz, a quarter of the way is 200 Hz. Everything else moves in a straight line. One target connected to two parameters moves both of them in the same way.

## 8.7. Flows in the host

Each control of a flow becomes a host parameter, named for the flow and the label, such as "Minimoog filter cutoff". A choice is shown and set by its options' names. So a flow's panel can be automated in REAPER just like a plugin's own parameters.

The modules inside a flow do not get host parameters of their own. They are part of the flow's design. If one of them should be automated, the flow's maker gives it a control.

When there are flows inside flows, only the outermost flow's controls are shown.

## 8.8. The factory flows

The factory library has a flows folder of synthesizers. Each one is played as one module behind its own panel.

The classic synthesizers keep the numbers on their panels (0 to 10 for most knobs) and their sections, in the same order as the panel. Every description tells you what the number means in hertz, seconds or decibels.

Polyphony and glide belong to the patch, not the flow. Each flow's description gives the original's number of voices, or tells you how to set the patch where it matters.

* Minimoog Model D: three oscillators, the mixer with noise, the ladder filter and its contour, and the loudness contour. It also has the mod wheel's mix of oscillator 3 and noise. It matches the original knob for knob.
* DX7: six operators, all 32 algorithms, the envelopes, keyboard scaling, the pitch envelope and the LFO. Every parameter has the DX7's own name and its range of 0 to 99. See section 8.8.1 for importing DX7 voices.
* Juno-106: the DCO with saw, pulse and PWM, the sub oscillator and noise, the four-position high pass, the filter, the envelope and the VCA. It also has the chorus: I, II, or both.
* Prophet-5: two oscillators with sync, Poly-Mod, the wheel's modulation, and the filter and amp envelopes.
* MS-20: its two screaming filters in series, high pass then low pass, with its two envelopes and its modulation generator. It is monophonic: the patch is set to mono, and its portamento is the patch's glide.
* TB-303: saw or square into the diode filter, with env mod, decay and accent. A note at velocity 108 or above is accented. The description explains how to set the patch's glide for its slide.
* OB-Xa: two oscillators, a 12 or 24 dB filter, voice detune, and the LFO with its wheel depth.
* Jupiter-8: two VCOs with sync and cross mod, the high pass, a 12 or 24 dB filter, and two envelopes with key follow.
* CS-80: two complete channels for each voice, touch response from velocity and aftertouch, the sub oscillator, keyboard scaling, chorus or tremolo, and the ring modulator.
* ARP Odyssey: sample and hold, ring modulation, and two VCOs with sync. It has both versions of the filter, the two-pole and the four-pole.
* SH-101: one VCO with its sub types, the filter, the modulator, and the envelope's three trigger modes. The description explains how to set the patch for its portamento.

The factory patches include sounds made with each of these, in patches\flows. Each flow has its own folder there.

### 8.8.1. Importing DX7 voices

Open patch (Ctrl+O) opens a .syx file. The file can hold a single voice or a bank of 32. Its first voice is loaded as a patch on the DX7 flow.

After that, Ctrl+Right bracket and Ctrl+Left bracket step through the file's voices, speaking each one's name. At the end of the file, they go on to the next file in the folder.
