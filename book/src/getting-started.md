# 2. Getting Started

The CalmSynth controller is installed through Lightspeed. The plugin itself is a file called CalmSynth.clap. Put it in the same folder as your other CLAP plugins. On Windows, the default folder is:

C:\Program Files\Common Files\CLAP

This chapter covers the basics of the user interface. Chapter 3 shows you how to build your first patch.

Each instance of the plugin connects to the controller by itself. If you open an instance before the controller, it keeps trying until the controller is running. It does the same if it loses its connection.

When you add a new instance to a track while the controller is running, the controller closes any open dialog and moves to the new instance. Opening a project or duplicating a track does not move you, and neither does adding an instance while a fit is open.

If several instances have the same name, the controller numbers them: CalmSynth, CalmSynth2, CalmSynth3. The numbers are not saved. Press F3 to give an instance a name of its own.

CalmSynth still plays when no controller is connected. Automation and playback work as normal, so you can open and play a project on a machine that does not have Lightspeed. You only need the controller to edit a patch.

## 2.1. Instances and the tree

Each instance of the plugin has its own patch. Press Tab to move between instances. Press F3 to rename an instance; the name is saved with its patch.

These keys work on the whole patch:

* Ctrl+S saves the patch.
* Ctrl+O opens a patch.
* Ctrl+N starts again from the init patch.
* Ctrl+Right bracket and Ctrl+Left bracket open the next or previous patch in the same folder.
* Ctrl+Shift+R renders the patch to a WAV file.

Section 2.4 explains these in more detail.

Every command is also in Lightspeed's command palette. Open it with Ctrl+Shift+P, a tap of Alt, the Applications key, or Shift+F10; it is the same palette each way. The commands about the module under the cursor come first, such as Edit wavetable on a wavetable oscillator, and they also have a list of their own, called Here.

Ctrl+I reads information about the instance. It tells you:

* the processing load, and how far the instance has fallen behind
* the thread pool
* how many voices are sounding
* memory use
* the sample rate and block size
* the latency
* the host
* who made the patch
* the patch's description, last of all.

If an instance falls more than 10 milliseconds behind, the controller tells you once. It says how far into the sound this happened and how many voices were playing.

### 2.1.1. The tree

The modules of a patch are shown in a tree view. Each module has its own item at the top level of the tree.

The tree is sorted so that sound flows downward. It is laid out in rows, like reading across a mixing desk. The oscillators come first, next to each other. Below them are the modules they feed, such as their volume controls. Below those are the modules that those feed, and so on, down to the output. Each row's modulators are just above it. The macros are at the top, under the note.

A number in brackets after an item means that it has more items inside it. Press Right arrow to open it. On a module, this shows its parameters and ports. Some modules also contain smaller modules, such as the operators of the FM kit or the points of an MSEG. Right arrow opens these too.

### 2.1.2. Mute, solo and bypass

* F5 mutes the module under the cursor.
* F6 solos it.
* F7 bypasses it. A bypassed module passes its sound straight through, unchanged.

Press the same key again to undo it. Shift+F5, Shift+F6 and Shift+F7 unmute, unsolo and unbypass every module at once.

You can only bypass a module that has a sound input and a sound output. An oscillator has no sound input, so you mute it instead.

When you open a patch that has anything muted, soloed or bypassed, the controller tells you.

### 2.1.3. The lines above the modules

The first line of the tree belongs to the instance, not to the patch. It is called MIDI velocity add. It adds a number, from -127 to 127, to the velocity of every note the host plays. This is useful for testing a sound at velocities that a virtual keyboard cannot reach. It is not saved with the patch.

Below it are two more lines:

* MIDI notes: the keys you are holding (chapter 5).
* The note: this holds the patch's polyphony (chapter 4).

### 2.1.4. Showing only the sound

A large patch has many modules that only move other modules: envelopes, LFOs, macros, gains and lookup tables. F8 hides them from the top level of the tree. The controller says "Sound only." Press F8 again to show everything, and it says "Everything."

While only the sound is shown, the top level holds:

* the note
* the modules that a sound passes through on its way to the output: oscillators, filters and effects
* the voice sum and the output
* an item called lonely, at the bottom, if the patch needs it.

Gains, pans, dry wet mixers, DC blockers, mid side splits and joins, and the logic modules are hidden too, even when a sound passes through them.

A hidden module is not gone. It is inside a connection that leads to it:

1. Go to the port that the module is connected to, such as a filter's cutoff.
2. Go to the connection, such as "envelope 1, adds 0 to 5000 Hz".
3. Press Right arrow. You are now on the module's own line, and everything about it is inside.
4. Press Left arrow to go back out to the connection.

A module that is connected to several things is inside one of those connections. When you press Right arrow on another of them, the module moves inside that one, so Left arrow always takes you back the way you came.

Typed letters find hidden modules too. They land on the module's own line, never on a connection to it.

Lonely holds the modules that you cannot reach this way, because nothing connects them to the sound. A new LFO that you have not connected yet is there.

The setting is for every instance, and the controller remembers it.

## 2.2. Parameters and connections

### 2.2.1. Changing a parameter

Press Alt+Space on a module or a parameter to hear its description. Press Alt+Shift+Space to open it in a text box instead, where you can read it line by line.

Press Enter on a parameter to type an exact value. Anywhere you type a number, you can also type a fraction, such as 1/7, or a note, such as C4 or F#2. A note becomes a value in the parameter's own units. In hertz it is the note's frequency, so C4 is about 261.63. In seconds or milliseconds it is the length of one cycle of that note, which tunes a delay or a comb to it. In anything else it is the note's distance in semitones from the A above middle C, so C4 is -9. On a setting with a list of choices, Enter opens the list. An on/off switch flips as soon as you press Enter.

Ctrl+Up and Ctrl+Down nudge a parameter up or down. On a whole-number setting, they step it by one.

On a wavetable or a sample, Ctrl+Down loads the next file in its folder and Ctrl+Up loads the previous one. The controller says the file's name straight away, so you can hold a note and step through a folder to audition it. After the last file it goes round to the first. A sample's folder is the one its file is in. A wavetable's folder is the one you last opened a wavetable from.

Ctrl+Right makes the nudge step five times larger, and Ctrl+Left makes it five times smaller. The controller says the new step for the number under the cursor. The step can go from a twenty-fifth of the number's normal step up to 25 times it. Some limits apply:

* A whole number never steps by less than one.
* A list of choices always steps one choice at a time.
* The step stays the same until you close the controller.

### 2.2.2. Following connections

A number in brackets on a port or parameter means that something is connected to it. Press Right arrow to follow the connection to its other end. You can keep doing this to walk along the whole signal path.

### 2.2.3. Making a connection

To connect two modules:

1. Move to the port you want to connect from.
2. Hold Shift.
3. Move to the target, with the arrow keys or by typing its name.
4. Release Shift.

If a module has only one audio input, you can drop the connection on the module's own line.

A sound connection is made straight away, and the input's count of connections goes up by one.

A connection to a parameter is a modulation. When you make one, a dialog opens to set its depth. You set the minimum and maximum, the lowest and highest values the modulation reaches, in the parameter's own units. You also choose whether the modulation adds to the parameter or multiplies it. The last two boxes, modulator lowest and modulator highest, say where the modulator is when the minimum and the maximum are reached. They start at the ends of the modulator's range, and you can leave them alone most of the time. Change them to tie two values to two points. For example, connect the note's key to a gain's dB. The key counts semitones from the A above middle C, so E2 is -29 and C3 is -21. You can type the notes instead, as E2 and C3. With a modulator lowest of E2, a modulator highest of C3, a minimum of 12 and a maximum of 6, the gain is 12 dB at E2 and 6 dB at C3. The line carries on past both keys. To open this dialog again later, press Enter on the connection.

### 2.2.4. Feedback loops

Sometimes a connection would make a loop, with a module's sound coming back into itself. CalmSynth allows this. It delays that connection by one sample, which is what makes feedback possible, and announces it as delayed.

Loops cost more processing power. The modules in a loop have to be processed one sample at a time, while the rest of the patch is processed in blocks. Only build loops when you want them.

### 2.2.5. Deleting

Press Delete to remove a connection or a module. When you delete a module, CalmSynth joins up the connections around it. For example, take an oscillator, going into a filter, going into the voice sum. If you delete the filter, the oscillator is connected straight to the voice sum.

### 2.2.6. Moving and swapping

Shift can also move things and swap them. Three keys choose what Shift does, and the choice lasts until you change it:

* Comma: Shift connects. This is the default.
* Period: Shift moves.
* Slash: Shift swaps.

Each key says the choice aloud: "Connect drop", "Move drop" or "Swap drop". CalmSynth starts on connect every time it opens.

To move or swap, hold Shift on the first thing, move to the second, and release Shift, just as you do to connect. When it is done, CalmSynth says so.

Moving a module:

* Release on a connection to put the module into that connection.
* Release on a module, or on a sound input, to put the module just before it.
* The gap the module leaves is joined up, as it is when you delete a module.
* For example, take drive, filter, chorus and reverb in a row. Move the reverb onto the drive, and the order becomes reverb, drive, filter, chorus.

Swapping modules:

* Release one module on another, and the two trade places in the sound.
* Take drive, filter and chorus in a row. Swap the drive with the filter, and the order becomes filter, drive, chorus.

A band splitter whose bands all go to the same places moves and swaps with all of them. Once you have taken a band elsewhere, only the first band goes to the new place, and the others stay connected as they were.

When a module moves or swaps, what modulates it goes with it. An LFO on a filter's cutoff stays on that filter. If the module's sound drives a modulation, such as a follower, that goes with it too.

Connections move and swap too:

* Move a connection onto another input to change where it goes. A modulation keeps its range if the new parameter has the same unit. If the unit is different, the depth dialog opens so you can set the range again.
* Move a connection onto another output to change where it comes from. A modulation keeps its range.
* Swap two connections to trade the things they come from. For example, LFO 1 on the cutoff and LFO 2 on the pitch become LFO 2 on the cutoff and LFO 1 on the pitch. Each parameter keeps its own range.

A move or a swap that would create a feedback loop is refused, and the patch stays as it was. To make a loop, connect it yourself.

## 2.3. Inserting modules

There are four ways to insert a module. Each one is in the command palette and has a shortcut.

* Insert Before (Ctrl+B) works on an input port. Everything that was connected to the port now goes through the new module first. On an output port it goes before that output's connections: the output feeds the new module, and the new module feeds everything the output used to, modulations included. A module with no input for sound, such as an oscillator, goes in beside the output instead, in parallel.
* Insert Between (Ctrl+T) works on one connection. The port's other connections are not changed.
* A band splitter put into the sound by any of these, or by Replace, gives every band on, so the sound is whole until you take a band elsewhere. Raising its number of bands connects the new ones wherever the top band goes. Lowering it removes bands that go where the new top band goes; a band you have taken elsewhere has to be disconnected first.
* Insert Beside (Ctrl+E) works on a module. The new module is connected to the same places as the first module's outputs. Its modulations are not copied. To make a full copy, use Duplicate instead.
* Insert Free (Ctrl+F) works anywhere. The new module has no connections. It also often starts with different settings. For example, an oscillator inserted this way has a set frequency and no key tracking, so it is ready to use as a modulator rather than as a sound.

Each of these opens a list of module kinds. The list is sorted by tags. Every module has a few tags: what it does, such as filters; sometimes what kind of thing it is, such as reverb; and where it came from, such as Surge XT.

The top of the list starts with "recently used" and "favourites", once you have any, then "all modules", then a tag for each of the things modules do. Each tag says how many modules it holds, for example "filters (177)".

* Press Right or Enter on a tag to go into it.
* Inside a tag, its modules come first, in alphabetical order.
* After the modules come more tags, which narrow the list further. For example, inside filters, "Surge XT (17)" holds only the filters that came from Surge XT.
* Press Right on a module to jump to the first of those tags.
* Press Left to go back out.

Typing searches the modules and tags beside the cursor first, then the tags inside them, then outward towards the top of the list, so any module can be found by its name. A module is found in the first place that holds it, so at the top of the list, recently used comes before favourites, and favourites before all modules.

Two modules can have the same name, such as the chorus of CalmSynth and the chorus of Surge XT. Then the one that is not CalmSynth's own has where it came from after it, as in "chorus (Surge XT)".

Press Tab to reach a box that says what the module under the cursor is. Its description comes first. Below it are its details, one to a line, such as "Origin: Surge XT", its inputs and outputs, and its latency.

* Alt+Space speaks the description. Alt+Shift+Space opens it in a text box.
* Ctrl+D adds the module to your favourites, or takes it out. Your favourites are a tag of their own. So are the modules you inserted recently.
* Ctrl+F searches the modules beside the cursor by their names, descriptions and tags. What it finds becomes a tag of its own, called "search:" and what you typed.

Some items in the list are shortcuts to a kind with a setting already chosen. For example, "saw" is basic waves, the plain oscillator, with its shape set to saw. "Low pass" is the state-variable filter with its response set to low pass.

### 2.3.1. Bringing in modules from a patch or a flow

Press Tab twice in the list, past the box that says what a module is, to reach two buttons:

* From a patch. Choose a patch file, then choose which of its modules to bring in. Space checks a module. Shift+Space checks a module together with everything that feeds it. Press Enter to bring them in. They stay connected to each other as they were, and they are inserted where you were inserting.
* Flow. Choose a flow file to insert (chapter 8).

Everything you bring in from a patch is remembered at the end of the list, under From patches:

* Enter inserts the same modules again.
* Shift+Enter lets you choose its modules again.
* Delete removes it from the list.
* Clear from patches, in the command palette, empties the whole list.

Your saved and inserted flows come after these, under My flows.

### 2.3.2. Replacing, copying and renaming

Ctrl+R replaces the module under the cursor with a different kind. The module keeps its name, and it keeps every connection that the new kind has a port for. The list has the same two buttons as the insert list, so you can also replace a module with modules from another patch, or with a flow.

Ctrl+C copies a module and Ctrl+X cuts it. Ctrl+V pastes it where the cursor is: into a connection, before an input or an output's connections, or, on a module, before its sound input. On an oscillator or another source of sound, or on a module with no sound input in use, it goes beside; to paste into one of a source's inputs, such as an oscillator's copy FM, move to that input first. After a paste, CalmSynth says where the module went, such as "Pasted beside" or "Pasted before". Pasted after an output, an effect takes everything that left that output through itself. An oscillator has no sound to take, so it joins the same places, and you hear "Pasted beside". To duplicate a module, press Ctrl+C and then Ctrl+V without moving: an effect gets its copy in front of it, and an oscillator or LFO gets one with its own copies of the modulations.

A copy keeps its settings and what modulates it. In the same patch it shares the same modulators, such as an LFO; pasted into another instance, it brings them with it. Where its sound goes is decided by where you paste it.

A cut module stays where it is until you paste it. Pasting it elsewhere in the sound moves it, as a move drop does. You can also cut a connection, and paste its end onto an output or an input.

A copied or cut module is a patch file on Lightspeed's file clipboard. Paste it in an explorer tab to keep it or share it, and copy that file there to paste it into CalmSynth later.

The command palette also has Duplicate. The copy has the same settings and the same connections to and from other modules, modulations included.

An effect is duplicated differently, because two copies side by side would only play the sound twice. An effect is any module that works on sound, such as a filter or a distortion. Its copy goes before it. The sound now goes through the copy first, and then through the original. The copy still gets its own copies of the modulations.

If you want many copies of one effect in a row, use its autostack setting instead. Every effect has it, at the end of its settings. Type a number from 1 to 64, and the module is played that many times in a row. Each one works on the sound of the one before. It is still one module in the tree, with one set of inputs and settings, and its line says how many there are: "filter1 (x8)". The module's minimixer and bypass work on the whole row.

An autostack metamodule, which stacks the modules it applies to, has a line after its mode that says the chain they come to, such as "chain filter1 x3 into drive1 into gain1 x3". "x3" means three copies one after another, and a bracket means the modules inside take turns. Copies said to be "side by side" do not hear each other, and the line says whether they are added, averaged, or only the first is heard.

F2 renames a module.

## 2.4. Patch files

### 2.4.1. Saving and the author

Ctrl+S saves the patch.

Use Set author, in the command palette, to enter your full name and a short tag. After that, the patches you save are credited to you, and the suggested file name ends with your tag. If you save a patch that is credited to someone else, CalmSynth asks whether to keep their name or use yours.

### 2.4.2. Opening patches

Ctrl+O opens a patch. The same dialog imports Serum and Surge XT presets (.fxp) and DX7 sysex (.syx).

The dialog can play each file as you move onto it, so you can hear a patch before you open it. The preview starts switched off.

* Ctrl+Up makes the preview louder, and Ctrl+Down makes it quieter. The steps are off, -24 dB, -12 dB, -6 dB, and normal.
* Ctrl+Right and Ctrl+Left move the preview note up and down an octave.

The preview plays through the instance's track, so you hear nothing if that track is muted in your host. Your settings are remembered.

The preview also works in the dialog's search. Press Ctrl+F, type part of a name, and move through the results: each one plays, and the same keys change the level and the octave.

The file dialog of From a patch (section 2.3.1) previews patches in the same way, with the same keys.

The preview plays one note. To play a patch yourself before you decide, press Ctrl+T in the dialog. This switches from previewing to trying, and says "Try on".

* While try is on, each patch you move onto is loaded into the instance, so you can play it from your keyboard.
* Enter keeps the patch you are on.
* Escape puts back the patch you had before you opened the dialog, including any unsaved changes.
* Ctrl+T again says "Try off", puts your patch back, and returns to previews.

The dialog remembers whether try was on. It also remembers where you left it: the next time you press Ctrl+O, it opens in the same folder with the cursor on the same file, even if you pressed Escape.

The dialog where you choose a sample has the preview too. Press Enter on a sampler's sample, and each audio file plays as you move onto it, once, at its own pitch. Ctrl+Up and Ctrl+Down set the level, and it is the same level setting as for patches, so it also starts switched off. There are no octave keys, because the file is played as it is. Of a long file you hear the first 20 seconds. The wavetable editor's dialogs for choosing a recording work the same way.

When you open a patch, the instance keeps its own name and its velocity add. If the patch was saved by an older version of CalmSynth, it is updated as it opens.

Once a patch is open, Ctrl+Right bracket opens the next patch in the same folder, and Ctrl+Left bracket opens the previous one. At the end of the folder, they wrap around to the start. Only the patch's name is spoken, so you can hold the key down to skim through a folder quickly. After an import, these keys step through Serum presets or DX7 voices instead (section 11.3).

If you have unsaved changes, CalmSynth asks before it opens another patch. Your place in the folder is remembered between sessions.

### 2.4.3. The init patch

Ctrl+N opens the init patch. This is the patch that every new instance starts with. CalmSynth asks first if you have unsaved changes, because this cannot be undone. The instance keeps its name and its velocity add.

To make the current patch your init patch, use Set as init patch in the command palette. To go back to the default init patch, a wavetable sine, use Reset init patch. Neither of these has a shortcut, so you cannot lose your init patch by accident.

### 2.4.4. The description

A patch can have a description. You can use it to say what the patch is, how to play it, or what each macro does.

Use Set description, in the command palette, to write one. It opens a box that holds as many lines as you need. Enter starts a new line, so press Tab to reach OK when you are done.

The description is saved with the patch. Ctrl+I reads it, last of all. If you open a patch that has no description, the box is cleared. Imports write their report into the description, and the command line can set it with `calmsynth description`.
