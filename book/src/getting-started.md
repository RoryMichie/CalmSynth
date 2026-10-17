# 2. Getting Started

The CalmSynth controller is installed through Lightspeed. Place CalmSynth.clap with your other CLAP plugins; on Windows the default folder is:

C:\Program Files\Common Files\CLAP

This chapter covers the basics of the user interface. Chapter 3 builds a first patch.

Instances of the plugin connect to the controller automatically. An instance opened before the controller, or one whose connection is lost, keeps retrying until it finds one.

CalmSynth plays without a controller connected. Automation and playback work as normal, so a project opens and plays on a machine without Lightspeed. Editing the patch needs the controller.

## 2.1. Instances and the tree

Tab moves between instances, and F3 renames one; the name is saved with its patch. Ctrl+S saves the patch, Ctrl+O loads one, and Ctrl+N initializes. Ctrl+Right bracket and Ctrl+Left bracket step to the next or previous patch in the folder, and Ctrl+Shift+R renders the patch to a WAV file. Section 2.4 has the details.

Ctrl+I reads the instance's information: processing load and how far it has fallen behind, the thread pool, voices sounding, memory, sample rate and block size, latency, the host, who the patch is credited to, and finally the patch's description. If an instance falls more than 10 milliseconds behind, the controller reports it once, with how far into the sound it happened and how many voices were playing.

Modules are shown in a tree view, each with its own place on the root level. The tree is sorted so that sound flows downward, in rows across the patch: the oscillators beside one another, then the modules they feed (their volumes, for instance), then whatever those feed, down to the output. Each row's modulators sit just above it. Macros are at the top, under the note.

A bracketed number after an item means it has items inside; right arrow opens it. On a module this shows its parameters and ports. Some modules also have submodules, such as the operators of the FM kit or the points of an MSEG, and right arrow opens those as well.

F5 mutes the module under the cursor, F6 solos it, and F7 bypasses it, sending its sound straight past; the same key again undoes it. Shift+F5, Shift+F6 and Shift+F7 unmute, unsolo and unbypass everything. Only a module with sound in and sound out can be bypassed, so an oscillator is muted instead. A patch that loads with anything muted, soloed or bypassed says so.

Above the modules is one line that belongs to the instance rather than the patch: MIDI velocity add. It adds a number from -127 to 127 to the velocity of every note the host plays, for testing a sound at velocities a virtual keyboard cannot reach, and is not saved with the patch. Below it are MIDI notes, the keys you hold (chapter 5), and the note, which holds the patch's polyphony (chapter 4).

## 2.2. Parameters and connections

Alt+Space on a module or parameter reads its description. Enter on a parameter sets its value precisely. Ctrl+Up and Ctrl+Down nudge a parameter, or step a whole-number setting. Ctrl+Right and Ctrl+Left make the nudge step five times larger or smaller, from a twenty-fifth of each number's own step to 25 times it, and say the step for the number under the cursor; whole numbers never step by less than one, and choices always step one option at a time. The step holds until the controller closes. Enter on a setting opens its choices or a box to type in, and an on/off switch flips immediately.

A bracketed number on a port or parameter means something is connected to it. Right arrow follows the connection through to the other end, so the tree can be walked indefinitely along the signal path.

Delete removes a connection or a module, and the graph is joined up again around it. With an oscillator into a filter into the voice sum, deleting the filter connects the oscillator straight to the voice sum.

To make a connection, hold Shift on the starting port, move to the target with typeahead or the arrow keys, and release Shift. A module with only one audio input accepts the connection on its own line.

A sound connection is made at once, and the input's count of connections goes up by one. A connection to a parameter opens the modulation's depth dialog instead. Enter on a connection opens the same dialog later: the minimum and maximum the modulation reaches, in the parameter's own units, and whether it adds to the parameter or multiplies it.

A connection that would close a loop is made delayed, with one sample of latency, which is what makes feedback possible; it is announced as delayed. Modules in a loop are processed one sample at a time, which costs more than the rest of the patch, so build loops deliberately.

## 2.3. Inserting modules

There are four ways to insert a module, each in the command palette and on a shortcut:

* Insert Before (Ctrl+B), on an input port. Connections to the port are routed through the new module.
* Insert Between (Ctrl+T), on a single connection. The port's other connections are untouched.
* Insert Beside (Ctrl+E), on a module. The new module is connected to wherever the first module's outputs go. Its modulations are not copied; for a full copy, use Duplicate.
* Insert Free (Ctrl+F), anywhere. The new module has no connections, and often different starting settings: oscillators arrive with a frequency and key tracking off, ready to modulate rather than sound.

Each opens a list of module kinds, grouped by category and searched by typing; Alt+Space describes the kind under the cursor. Some entries are shortcuts to a kind with a setting already chosen: "saw" is the VA oscillator with its shape set to saw, and "low pass" is the state-variable filter with that response.

Tab in the list reaches two buttons:

* From a patch: choose a patch file, then the modules to take from it. Space checks a module, and Shift+Space checks it with everything that feeds it. Enter brings them in, connected to one another as they were, wherever you were inserting.
* Flow: choose a flow file and insert it (chapter 8).

Whatever has been brought in from a patch is remembered at the end of the list, under From patches. Enter inserts the same chain again, and Shift+Enter chooses its modules afresh. Delete removes an entry, and Clear from patches, in the palette, empties the list. Saved and inserted flows follow, under My flows.

Ctrl+R replaces the module under the cursor with another kind, keeping its name and whatever connections the new kind has ports for. Its list has the same two buttons, so a module can be replaced by modules from another patch, or by a flow. Ctrl+C duplicates a module with its settings and every connection to and from it, modulations included. F2 renames a module.

## 2.4. Patch files

Ctrl+S saves the patch. Set author, in the palette, takes your full name and a short tag; patches you save are then credited to you, and the suggested file name ends with your tag. Saving a patch credited to someone else asks whether to keep their name or replace it with yours.

Ctrl+O opens a patch. The instance keeps its name and velocity add, and a patch saved by an older CalmSynth is brought up to date as it loads.

Once a patch is open, Ctrl+Right bracket and Ctrl+Left bracket step to the next and previous patch in the same folder, wrapping at the ends. Only the patch's name is spoken, so holding the key skims a folder quickly. After an import they step through Serum presets or DX7 voices instead (section 11.3). Unsaved changes are confirmed first. The position is remembered between sessions.

Ctrl+N initializes, loading the init patch that every new instance starts with. Set as init patch, in the palette, makes the current patch the init patch, and Reset init patch returns to the default, a wavetable sine. Neither has a shortcut, so the init patch cannot be lost by accident. Initializing keeps the instance's name and velocity add, and confirms unsaved changes first, as it cannot be undone.

A patch can carry a description: what it is, how to play it, which macro does what. Set description, in the palette, opens a box of as many lines as you need; Enter starts a new line, so Tab to OK when done. The description is saved with the patch and read last in Instance information (Ctrl+I). Opening a patch without one clears it. Imports write their report here, and the command line sets it with `calmsynth description`.
