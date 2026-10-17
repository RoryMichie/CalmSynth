# 2. Getting Started
By this point, you should have installed the CalmSynth controller in Lightspeed. CalmSynth.clap should be placed wherever you store your CLAP plugins, which on Windows is here by default:

C:\Program Files\Common Files\CLAP

This chapter explains the basics of the user interface. If you are not familiar with modular synths, don't worry - the next one includes a small tutorial.

Once you open the CalmSynth controller, instances of the plugin will connect to it automatically. If you accidentally close it or open instances before the controller is active, fear not: CalmSynth instances are rather hardy, and will repeatedly try connecting until they find a controller. If their connection is severed, they will go back to retrying.

Note that you can use CalmSynth without a controller connected, but it's not usually recommended. If you need to play live or use a project and you don't have Lightspeed, then automation and such will still function properly.

## 2.1. Instances and the tree

Pressing Tab moves between instances, and pressing F3 renames an instance; the name is saved with its patch. Use Ctrl+S to save a patch, Ctrl+O to load one, Ctrl+N to initialize, Ctrl+Right bracket and Ctrl+Left bracket to step to the next or previous patch in the folder, and Ctrl+Shift+R to render the patch as a WAV file. Section 2.4 has the details.

Ctrl+I reads information about the instance: its processing load and how far behind it has fallen, its thread pool, how many voices are sounding, memory, sample rate and block size, latency, its host, who the patch is credited to, and last of all the patch's description. If an instance falls more than 10 milliseconds behind, the controller tells you once, with how far into the sound it happened and how many voices were playing, so a patch too heavy for the machine doesn't go unnoticed.

Your modules are in a tree view. Each module has a spot on the root level. The tree is sorted so that sound flows downward, in rows across the patch: your oscillators sit beside one another, then the modules they feed (their volumes, say), then whatever those feed, and so on down to the output. Each row's modulators sit just above it. Your macros are at the top, under the note.

If you hear a bracketed number after something, it means there are items inside; press right arrow to open it. On a module, this shows its parameters and ports. Some modules also have submodules, such as the operators of the FM kit or the points of an MSEG, and right arrow opens those up too.

F5 mutes the module under the cursor, F6 solos it, and F7 bypasses it, sending its sound straight past it as though it weren't there; press the same key again to undo it. Shift+F5, Shift+F6 and Shift+F7 unmute, unsolo and unbypass everything. Only a module with sound in and sound out can be bypassed, so to silence an oscillator, mute it instead. A patch that arrives with anything muted, soloed or bypassed tells you so.

Above the modules sits one line that belongs to the instance rather than the patch: MIDI velocity add, which adds a number from -127 to 127 to the velocity of every note the host plays before the patch hears it. It is for testing a sound at velocities a virtual keyboard cannot give, and is not saved with the patch. Below it come MIDI notes, the keys you hold (chapter 5), and the note, which holds the patch's polyphony, described in chapter 4.

## 2.2. Parameters and connections

Pressing Alt+Space on a module or parameter reads its description. Pressing Enter on a parameter allows you to change its value precisely. Pressing Ctrl+Up or Ctrl+Down nudges a parameter's value, or steps a whole-number setting. Ctrl+Right and Ctrl+Left make the nudge step five times larger or smaller, from a twenty-fifth of each number's own step to 25 times it, and say the step for the number you're on; whole numbers never step by less than one, and choices always step one option at a time. The step stays as you set it until the controller closes. Enter on a setting opens its choices or a box to type in; an on/off switch flips straight away.

If a port or parameter has a bracketed number, it means something is connected to it. The tree of modules is effectively endless because you can press right arrow to jump "through" a connection.

To sever a connection or delete a module, press Delete. The graph will be reconstituted automatically for you.

For example: you have osc into filter into voice sum. If you delete filter, which lies between osc and voice sum, the two remaining modules will be connected so that osc is not lonely.

To create a new connection, hold down Shift on the starting port. Then navigate, using multiletter navigation or with the arrow keys, to the target point, and release Shift. If the target module has only one audio input, you can release Shift on the module itself.

If it is a direct audio connection (voltage), you will immediately hear the number of connections to the input port increase by 1. Or, if the input port is a parameter, you will be placed in a dialog box where you can set the depth of the modulation.

If you want to modify the depth of modulations later, you can press Enter on a connection. The dialog has the minimum and maximum the modulation reaches, in the parameter's own units, and whether it adds to the parameter or multiplies it.

A connection that would close a loop is made "delayed": one sample of latency, which is what makes feedback possible. You will hear the word delayed after it. Modules in a loop are worked one sample at a time, which costs more than the rest of the patch, so a loop is a thing to build on purpose.

## 2.3. Inserting modules

There are a few ways to insert new modules, each serving slightly different functions. They are accessible from the command palette or with shortcuts:
* Insert Before (Ctrl+B) is used when the cursor is on an input port i. Connections to i are rerouted through the new module.
* Insert Between (Ctrl+T) is similar, but is used on a connection rather than a whole input port. The sister connections will be unaffected.
* Insert Beside (Ctrl+E) is used to create sister modules. Place your cursor on a module m; the new module is connected to wherever m's outputs go. None of m's modulations are copied, so you always know what you're getting; for a full copy, use Duplicate.
* Insert Free (Ctrl+F) creates a module with no connections at all. It often initializes them with different starting settings, like giving oscillators frequencies and turning off their key tracking - preparing them to be used to modulate other things, rather than output as sound.

Each of these opens a list of module kinds, grouped by category, which typed letters search, and Alt+Space describes the kind under the cursor. Some entries are shortcuts to a kind with a setting already chosen: "saw" is the VA oscillator with its shape set to saw, "low pass" the state-variable filter with that response.

Tab in that list reaches two buttons:
* From a patch: choose a patch file, then the modules you want from it. Space checks a module, and Shift+Space checks it along with everything that feeds it. Enter brings them in, connected to each other as they were, and slotted in wherever you were inserting.
* Flow: choose a flow file and insert it, as chapter 8 describes.

Anything you've brought in from a patch is remembered at the end of the list, under From patches, so you can insert the same chain again with Enter, or Shift+Enter to choose its modules afresh. Delete removes an entry, and Clear from patches, in the palette, empties the lot. Flows you've saved or inserted are listed after that, under My flows.

Ctrl+R replaces the module under the cursor with another kind, keeping its name and whatever connections the new kind has ports for; its list has the same buttons, so you can replace a module with modules from another patch, or with a flow. Ctrl+C duplicates a module, with its settings and every connection to and from it, modulations included. Finally, F2 renames a module.

## 2.4. Patch files

Ctrl+S saves the patch. If you've told the controller who you are with Set author, in the palette (your name in full, and a short tag), the patches you save are credited to you, and the file name it suggests ends with your tag. Saving a patch credited to someone else asks whether to keep their name or change it to yours.

Ctrl+O opens a patch. The instance keeps its name and velocity add, and a patch saved by an older CalmSynth is brought up to date as it loads.

Once you've opened a patch, Ctrl+Right bracket and Ctrl+Left bracket step to the next and previous patch in the same folder, wrapping round at the end. Each patch's name is said as you press the key, and nothing else, so you can hold the key to skim through a folder and stop on what you like. They work the same way after an import, stepping through Serum presets or DX7 voices instead (section 11.3). If you have unsaved changes, you'll be asked first. The keys remember where you were, so they carry on in your next session.

Ctrl+N initializes, loading your init patch: the one every new instance starts with. To make your current patch the init patch, choose Set as init patch from the command palette; Reset init patch goes back to the default, a wavetable sine. Neither has a key, so you can't lose your init patch by accident. Initializing keeps the instance's name and velocity add, and asks first if you have changes you haven't saved, as there is no undo.

Every patch can carry a description: what it is, how to play it, which macro does what. Choose Set description from the palette to write one. Its box takes as many lines as you like, Enter starting a new line, so Tab to OK when you're done. The description is saved with the patch and read last in Instance information (Ctrl+I); opening a patch without one clears it. Imports write their report here, and the command line sets it with `calmsynth description`.
