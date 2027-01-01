# The controller's dialogs

The dialogs the patch tree opens (docs/controller/tree.md has the tree, its keys, and holding the reading). Code in controller/CalmSynth/PatchView.cs, PatchView.Fitting.cs, Fitting.cs, Recent.cs, and Snippets.cs; the edits themselves are the plugin's, made by calmsynth-editing (editing/src/lib.rs, graft.rs) over calmsynth-engine's gestures (engine/src/gestures.rs), shared with the command line.

## 1. Choosing a kind

Every insert and Replace asks for a kind in a dialog holding a tree with no name, the dialog's title saying enough (`AskKind`), built from the catalogue and the tags the plugin's hello carried (engine/src/kinds.rs, docs/engine/graph.md). The tree looks like categories, but every branch is a tag, made as it is entered (`KindBrowser`, `KindTreeView`; Rory, 9 November 2026: browse by tag and description, the categories themselves tags).

### 1.1. Tags

* At the top: "recently used" and "favourites" where there are any (section 1.4), in that order; "all modules"; then, alphabetical, letter case aside, every tag of what a kind does, its first (oscillators, kits, physical, additive, filters, distortion, effects, mixing, modulators, gates, transforms, DSP code, notes, flows, debugging, Rory's specials); then, as before, "From patches" and "My flows" (sections 5 and 4).
* A tag's line is its name and how many kinds it holds, "filters (177)". Inside it, first its kinds, alphabetical by title, as the catalogue has them ("recently used" newest first); then every tag some but not all of them have, alphabetical, except those chosen on the way there, each holding those of the kinds with it as well: inside filters, "Surge XT (17)" holds the filters from Surge XT, and inside that, "CalmSynth" is never offered. Favourites and recently used are offered so within any tag too.
* A tag is a leaf until it is entered: Right or Enter makes its lines and stands on the first. Every move forgets the lines of each tag not on the way to the cursor (`Prune`), so a tag's count is said once, in its line, never doubled by SRUI's count of children, and the tree holds only the way to the cursor.
* Right on a kind goes to the first tag after the kinds beside it, so that the tags below a long list are a key away (Rory: since tags have numbers, where they begin needs no saying); where there are none, the boundary is said. Left goes out to the tag above, as in any tree.
* A kind's title is said with its origin in brackets only where another is called alike, "chorus (Surge XT)" beside CalmSynth's "chorus"; an Airwindows effect beside its port, "Galactic" and "Galactic (port)" (engine/src/kinds.rs, `shown_title`). A shortcut (`kinds::Shortcut`: the VA's four shapes, the noise's colours, the state-variable filter's responses, the Chamberlin filter's seventeen, the ladder's, Korg 35's, diode ladder's, and digital ladder's slopes, scream's two, the resonator's kinds, breath's reed and jet, Nimbus's four modes, the EQ band's three, the distortion's shapes, the logic gates, the arithmetic) is a line of its own among the kinds, by its key, "ladder low pass 24 dB", and the kind it makes is not listed; it has its kind's tags.
* Enter on a kind takes it; on a tag, enters it.

### 1.2. Typeahead

Typeahead searches inward, then outward (SRUI's `TreeView.TypeaheadScope`; Rory, 9 November 2026): the lines beside the cursor, from it on; then, breadth first, what is inside each of their tags and branches, from the first down, level by level; then the same from the level of each branch the cursor is in, out to the top. A line is offered once, where it is first reached, a kind by its title and a tag by its name, so at the top a kind is found in "recently used" before "favourites" before "all modules", and typing a patch's name finds what was inserted from it under From patches. The tags searched are made for the search and forgotten after the landing, as every tag off the way to the cursor is.

### 1.3. What a line is

* Tab reaches a read-only box of many lines, with no name, saying what the line under the cursor is: a kind's description, from engine/src/about.rs, then a blank line, then its details, a fact to a line (`Entry::details`): "Origin:" (CalmSynth, Surge XT, Serum, or for Airwindows, Chris's own code or ported to Rust from Surge XT's), "Tags:" the others, "Shortcut to:" the kind and what it chooses, "Inputs:" and "Outputs:" (so many sound and so many parameters, or modulation), "Settings:" where it has any, "Voicing:", "Latency:" in samples at 48 kHz and milliseconds where it has any, and "Shortname:", what commands and patches call it. A tag's says what the tag means and how many kinds it holds. It follows the cursor.
* Alt+Space says the line's description in one go: a kind's, or what a tag means. Alt+Shift+Space shows it in a read-only box of many lines.
* Tab again reaches a button, "From a patch" (section 4), in the dialogs of every insert and of Replace, and "Flow" after it where flows may be inserted.

### 1.4. Favourites and recently used

Ctrl+D on a kind makes it a favourite, "Added to favourites.", or not, "Removed from favourites."; elsewhere, "Only a module can be a favourite." Inserting a kind puts it first among the recently used, the last twenty kept. Both are kept on this machine, for every instance, in `%LOCALAPPDATA%\CalmSynth\module-lists.json`, `{"favourites": [...], "recent": [...]}`, by key (controller/CalmSynth/Recent.cs, `KindLists`). A favourite added shows in tags entered after it; the top's "favourites" is made when the dialog opens.

### 1.5. Search

Ctrl+F asks for words, and searches the kinds of the tag the cursor is in, or every kind at the top, for those with every word in their title, description, or tags, letter case aside. What it finds is a tag of its own, "search: shimmer (3)", put before the other tags beside the cursor, and entered at once, so that it narrows by tag as any tag does; "Nothing found." where nothing is.

## 2. Inserting

Four commands insert a module of the kind chosen. Each says why where it cannot act, and lands the cursor on the new module when the patch comes back, the reading held until then. The new module is named by its kind's short name and the first free number, "VA1", "WT2", "korg1" (`Document::first_free_name`); a short name never ends in a digit, so "korg" and not "K35".

Into a path of sound, by Insert between or Insert before an input for sound or an output, the new module gives the sound on from its first output. A kind whose outputs are one sound in parts gives it on from every one of them (Rory, 2 December 2026; `ModuleSpec::gives_parts`): a band splitter's bands all go where the sound went, each with the side and combining the first would have had, so the sound is whole until a band is taken elsewhere. Only the band splitter is such a kind. A supertap is not, its taps being the sound of its first output again; nor the mid side split, whose mid and side do not add up to the sound. Bands added later by the bands setting are connected to nothing. Before a parameter, beside, and free are as they were.

### 2.1. Insert between, Ctrl+T

On a connection: a to b becomes a to new to b. The new module takes the connection's sound at its first input for sound, or its first input, and gives it on from its first output, with the connection's side and how it combined. A kind with no input for sound is refused by the plugin: "The LFO has no sound input; insert it before an input, beside, or free instead." A formula and a lookup table have none either, but take the signal at their x and in (`ModuleSpec::shapes`), here, before an input for sound, and before an output. On a modulation's line the new module goes between the modulator and the modulation, whose minimum and maximum stay (Viv, 31 December 2026; until then "Can't insert into a modulation."): docs/engine/modulation.md, section 3. Refused in the tree: "Can only insert into a connection."

### 2.2. Insert before, Ctrl+B

On an input, or on a module with exactly one input for sound (such as the master), which means that input, or on an output; elsewhere "Can only insert before an input or an output."

* **Before an input for sound,** everything connected there is moved to the new module's input for sound, and the new module feeds the input: threaded into the sound. A kind with no input for sound, an oscillator, is connected beside what is there, which stays: so an oscillator goes in before the voice sum or the master. A kind that is made otherwise in a path of sound is made so (`ModuleSpec::threaded`: a sample and hold holds the sound it is put in).
* **Before a parameter,** the new module is made as Insert free makes it (an oscillator free running, with no key tracking, for all voices; `ModuleSpec::freed`), though not named "free", and connected to the parameter as Shift connects: by a new modulation, or straight into a gate. What was connected there stays. When the patch shows the new modulation, its range dialog opens (section 6), the reading held from the list of kinds to it, so the tree is not read between. Escape leaves the modulation at the depth its input declares. Before a gate no modulation is made and nothing is asked.
* **Before an input that takes one kind alone** (Rory, 2 December 2026: "If you insert before a copy fm input, it should automatically make a wavetable oscillator for you rather than taking you to the menu, and route it. The new oscillator's audio output should not be linked to anything"), a wavetable oscillator's copy FM, which hears another's copies and nothing else, no list of kinds opens: the insert is sent at once with the kind the input names (an input's `takes`, `kinds::giving`). The new oscillator's copies output is connected to the input, straight, and nothing else of it to anything: it is there to move the other's phase, and is heard only once its sound is connected somewhere. It plays per voice or for all voices as the oscillator it moves does, and what was connected to the input stays. The engine refuses any kind with no copies to give, as a connection would be refused.
* **Before an output** (Rory, 25 October 2026), the new module goes before every connection leaving it: the output feeds the new module's input for sound, and everything the output fed, modulations included, is fed by the new module instead, each to the same side, adding or multiplying as it did (`Insert::Leaving`, `Place::Leaving`). A kind with no input for sound is connected beside the output, to wherever it goes, which stays: another path in parallel. An output connected to nothing is connected to the new module alone.

### 2.3. Insert beside, Ctrl+E

On a module or anything in it: the new module is connected to wherever that module's outputs go, each output by its number (or the new module's last), but a band splitter from every band to all of them, with the same sides and combining; no modulation of its own is made, and none of the module's modulations is copied, so beside is always predictable: a copy with its modulations is `duplicate`'s, then replaced. Refused on a connection, "Can only insert beside a module.", and beside a core module, "Can't insert beside the master."

### 2.4. Insert free, Ctrl+F

Connected to nothing, named "free" and its short name, "free VA1", and made ready to modulate (`ModuleSpec::freed`): an oscillator with no key tracking, at 2 Hz, free running, for all voices. There is no LFO in the catalogue; Insert free makes any oscillator one.

### 2.5. Voicing of a new oscillator

An oscillator inserted beside another, or between or before where another feeds, plays per voice or for all voices as that one does (`ModuleSpec::is_oscillator`); one made to take up the sound it is put in, as a sample and hold is (`ModuleSpec::threaded`), plays as whatever feeds it does. Every other kind takes its own voicing.

## 3. Replace, Ctrl+R

On a module: asks for a kind and puts a new module in its place (`gestures::replace`). It keeps:

* each connection to an input or from an output where the new module has a port of the same name, pitch to pitch; failing a name, the old module's first port for sound goes to the new one's; but a band splitter in its place gives every band where that went, a band splitter replaced gives everywhere any band went to the new module's sound, and one splitter for another matches bands by number, those more or fewer going with the last;
* the rest of every input of the same name, and the side of each connection kept where the new input has two channels (both where it has one);
* the voicing, where the new kind's is not fixed by its nature;
* its name where the player gave it; a name made for its kind is made again for the new kind, "VA1" becoming "WT1", "free VA1" "free WT1".

A modulation left feeding nothing or fed by nothing is deleted. Refused: "Can only replace a module.", "The master can't be replaced." The dialog also offers "From a patch" (section 4), which replaces the module with modules of another patch.

## 4. From a patch

The button "From a patch" in the kind dialog opens Lightspeed's file browser in the patch folder, then a dialog "Reading <patch>." with a Cancel button while the plugin reads the file (`read_patch`), then `ChooseModules`: a tree, "Modules of <patch>", of every module of that patch but the core ones (note, voice sum, master) and modulations, in the patch's order, each "<name>, <kind>", with lines inside for what reaches it ("cutoff from lfo1") and where it goes ("to filter1 audio").

* Space checks one module.
* Shift+Space checks it and everything that feeds it, back to the note, through modulations, or unchecks them, and says "gain 1 and 2 more checked" once (`ChoiceTree` swallows the space Shift+Space would also type).
* Enter inserts what is checked, or the module under the cursor where nothing is; "Nothing chosen." otherwise. The names are sent in the patch's order, so the same choice is always named the same.

The insert is one edit, all or nothing (editing/src/graft.rs, `graft`, shared by the plugin and the command line's `insert-from`):

* The chosen modules come with their settings, rests, and voicing, and the connections among them. A modulation comes where every module it joins comes (chosen, core, or another that comes) and at least one is chosen.
* Connections to the note, voice sum, and master are made to this patch's own, keeping their side, combining, and delay.
* An **end** is a chosen module that feeds nothing chosen (through modulations that come, and not by a delayed connection, so that a cycle chosen whole has one end, the module that leads out of it). A **start** is a chosen module whose first input for sound nothing that comes feeds.
* Every end is joined where the insert is, as `gestures::insert` joins one module, a band splitter by every band. Between: every start takes the connection's sound and every end gives it on. Before a sound input: what arrived there goes to every start, and every end to the input. Before a parameter: every end modulates it, and each modulation made is asked about in turn, as one inserted alone is. Beside: every end gets the module's connections out. Free: nothing.
* Where the insert is in a path, the ends' connections into the voice sum's or master's sound are not made, the place standing for them; and between, before a sound input, or replacing, neither are those from the note or voice sum into a start's sound.
* Replacing: what came into the module's sound goes to every start, where it went from every end, and the module is removed.
* Names: a name made for its kind, "VA1", is numbered afresh; another is kept where free, and numbered where not.
* What is said, before the new module is read: every rename; what fed a chosen module from one not chosen (by connection, or by modulation through to its source), which is lost, except a start's sound where the place stands for it; a macro whose number this patch already uses (a macro keeps its number).
* Refused: a core module or a modulation chosen, nothing chosen, between with no start.

So two filters and the oscillator feeding them, inserted before the voice sum, become the oscillator into both filters and both into the voice sum; two modulating oscillators inserted before a parameter give the range dialog for the first and then the second.

The patch's own settings (polyphony, glide, release hold) are untouched. Samples and wavetables come with the modules.

### 4.1. Copy, cut, and paste

**Copy, Ctrl+C, and Cut, Ctrl+X** (Rory, 6 December 2026: save the module as it is to a file put on the clipboard, so that it pastes between instances and may be shared): the plugin writes the module under the cursor to a patch file (`copy_module`; editing/src/clipboard.rs, `copied`) in a folder of its own under `%LOCALAPPDATA%\CalmSynth\clipboard`, named for the module, which goes onto Lightspeed's file clipboard; "Copy" and "Cut": the verb alone (Rory, 6 December 2026); a paste of a module says where it went (Rory, 6 December 2026, so that the rules are learnt), in the plugin's words, the first line of the reply's `said`: "Pasted between" a connection; "Pasted before" an input for sound, or "Pasted into" it where the new module takes none from there and is only added to it; "Pasted after" an output whose sound now goes through it, or else "Pasted beside"; "Pasted beside" a module, a duplicate included; and "Pasted as modulator" into a parameter or copy FM; a cut connection's end moved is "Pasted". Folders older than seven days are deleted at the next copy. The file holds the module (a flow with everything within it), what moves it (through modulations, straight into an input that is not for sound, or as a metamodule) and what moves those, the core modules, and the connections among them, and names the module in `copied`. Where its sound came from and where it went are not in it.

**Pasting it, Ctrl+V** (`paste`): into a connection; before an input; on an output, before the connections leaving it; on a module or its settings, before its first input for sound in use, or else beside it, and always beside one that makes sound (an oscillator, a kit, or an exciter, whose inputs for sound, such as copy FM, are pasted into from their own lines; Rory, 6 December 2026), but a copied one so pasted on itself, or on a duplicate so made, is duplicated (`duplicate`), with modulations of its own where beside itself the two would be summed into one. The new module is joined as one inserted there is. What moved the copied one moves the new one: the same module in this patch where one is alike in name, kind, settings, rests, and voicing, and otherwise brought from the file. Pasted before a parameter, the modulation's range is asked. A copied module's file pasted on a core module is a module too, and does not replace the patch.

A **cut** module stays until it is pasted, so one abandoned costs nothing. Pasted into the sound of its own instance it is moved (`move_module`), keeping all that is its own; elsewhere in it, pasted and removed in one edit; in another instance, pasted there and then removed from its own. Refused, it is still cut; pasted, the file stays on the clipboard and pastes as a copy. Ctrl+X on a connection holds it in the controller alone, and Ctrl+V moves its end as a move drop does, in the same tree. Putting anything else on the file clipboard ends a cut.

## 5. From patches

What was inserted from a patch is kept as a library (controller/CalmSynth/Recent.cs, `RecentFromPatches`), in `%LOCALAPPDATA%\CalmSynth\recent-from-patches.json`, `{"recent": [{"path": ..., "modules": [...]}]}`, newest first, every one kept, the same file and modules kept once (moved to the top). It is a file of its own beside the controller's socket, and not in the controller's settings, so that the command line's `recent` reads the same list; the command line never writes it, so Claude's inserts do not become the player's.

An entry is the file and the names, not a copy: the file is read again on each insert, so an improved chain comes as it is now.

In the kind dialog, the last category is "From patches", an entry for each, titled the patch's file name and then the modules, "lead VA1, filter1", so typing the patch's name finds it (typeahead reaches into the closed category where nothing open matches).

* Enter inserts it at once, as "From a patch" with those modules would.
* Shift+Enter reads the patch and opens `ChooseModules` with its modules checked, to choose again.
* Alt+Space says the path.
* Delete takes the entry out, "Removed."; the category goes with its last entry.
* The palette's "Clear from patches" asks, "Clear all 40 entries in From patches? This cannot be undone.", then empties the list, "Cleared.", or says "From patches is empty."

An insert is kept only when its reply has no error. An entry whose file has gone, or whose reply is "that patch has no module called ...", is forgotten, and "Entry removed." follows the refusal.

## 6. The modulation dialog

On Enter on a modulation's line, and whenever a new modulation appears from a Shift connection or an insert before a parameter (`AskRange`): boxes "minimum" and "maximum", in the units of the input it moves, a list "operator", adds or multiplies, and boxes "modulator lowest" and "modulator highest", where the modulator is when the minimum and the maximum are heard, in the modulator's own units: the note's key from E2 to C3 is -29 and -21, or typed as "E2" and "C3" (docs/controller/tree.md, section 8, under Enter; a note in the minimum or maximum is in the input's units where the modulation adds, and semitones where it multiplies). OK sends only what changed: the minimum and maximum are the rests of the modulation module's second and third inputs, the operator is the connection's combining, and the lowest and highest are the modulation module's settings (`set_setting`), shown nowhere else. "Not a number." keeps the dialog open.

A new modulation starts at the depth its input declares (audible but modest, in the input's own units), so Escape leaves something that does something. A new modulation of a modulation's minimum or maximum starts at a tenth either way, in the units of what the first modulation moves, which for a cutoff is too little to hear until set here.

## 7. Saving and opening

**Save patch, Ctrl+S.** With an author set in the controller's settings, a patch that credits no one, or the player already, is credited to the player. One credited to someone else (compared in full, case and all) asks, in a list named "Author", "Keep StaticMaster" (first and selected) or "Change to Rory A. Michie (CalmComputers)"; Escape saves nothing. With no author set the patch keeps what it has, and a tag set with no author credits only a patch that credits no one. Then Lightspeed's save dialog, in the folder last used for patches, suggesting the instance's name, a space, and the author's tag, "Brutal Drops SM.calmsynth". A patch with no name takes its file's name, without the tag where the file name ends with a space and the tag in any case (`NameOfFile`). The plugin writes the file; "Saved." is said, as nothing on screen shows it. Saving brings no patch and holds no reading.

**Set author**, palette only: one dialog of two boxes, Author and Tag, each holding what is set; an empty box clears it. The author belongs to the patch: a patch file loaded brings its author, while the instance keeps its own name.

**Set description**, palette only: a box of many lines holding the patch's description, Enter making a new line and OK tabbed to; an empty box clears it (`set_description`). The description belongs to the patch as the author does, saved with it and brought by a patch file loaded, or cleared by one without; an import's report is the description of the patch it makes. Instance information shows it (docs/controller/tree.md, section 9).

**Open patch, Ctrl+O**: one dialog for everything that replaces the patch (Rory, 1 December 2026): a patch file is opened, a .fxp imported as a Serum, Surge XT, or Electra X preset, and a .syx as DX7 sysex, told by the file's extension, each as its paragraph below says. The file dialog opens where it was last left: in the folder it was in as it closed, its cursor on what it was on, a file or a folder, whether a file was chosen or Escape pressed (`OpenFolder`, `OpenCursor`; Lightspeed's `RevealPath`). A patch stepped to or pasted since is where it opens in place of that, its cursor on the file; with neither, the folder last used for patches. For a patch file, the plugin reads the file (`load_patch`), and the patch replaces the instance's, keeping the instance's name, its velocity add, and nothing of the old patch's module state. The tree starts afresh on the note. A patch from an older format is brought to this one as it loads (docs/files/patchfile.md, section 4). A patch opened soloed or muted says so.

**The preview** (`FilePreview` in PatchView.cs; docs/plugin/clap.md, section 9.1). As the cursor in Open patch's dialog comes onto a patch file, a .fxp, or a .syx, the instance plays a C of it beside its own sound (`preview`), at once and with no wait, each file in place of the last; on a folder or any other file, what was sounding stops (`stop_preview`), as it does when the dialog closes or a file is chosen. A .syx plays its first voice. Nothing is said of a preview, the file's name being read, and a file that cannot be read is silence.

* Ctrl+Up and Ctrl+Down make the preview louder and quieter: off, -24 dB, -12 dB, -6 dB, and normal, which is as loud as the patch is. "Preview -12 dB" is said. It starts at off, so that no dialog makes a sound until the player asks. A change while a preview sounds is heard at once (`set_preview_gain`); from off, the file under the cursor is played.
* Ctrl+Right and Ctrl+Left move the C an octave up and down, from octave 0 to 8, C 3 at first. "Octave 4" is said, and the file is played again.
* Both are kept in the settings (`PreviewLevel`, `PreviewOctave`). The four keys are commands of the dialog's pane, in the category Preview, added through `configure` on Lightspeed's `PushOpenFile`.

The preview comes through the instance's track, so a track muted in the host previews nothing.

The dialog's Find, Ctrl+F, previews the file under its own cursor while it is open, with the same keys, and the pane's again once it has closed (Rory, 3 December 2026; Lightspeed's `DirectoryPane.FindCursorMoved`, `Finding`, and `FindCommands`). A result picked is then under the pane's cursor, and is not begun again.

The file dialog of From a patch, in every insert's dialog and Replace's, previews the same way, with the same keys and settings (Rory, 3 December 2026: "autopreview doesn't work in control+f, which I think it should"; `PickPatch`). A flow file is not previewed: the plugin's `preview` plays patches, presets, and sysex.

**Trying** (4 December 2026; `Try` and `EndTry` in PatchView.cs). Ctrl+T in Open patch's dialog, Try patches in the category Preview, switches between previewing the file under the cursor and trying it; "Try on" or "Try off" is said, and which it is is kept in the settings (`TryPatches`), off at first. Tried, a file is loaded in place of the instance's patch as the cursor comes onto it, for the player to play from their own keys, as Microtonic's and Synplant's browsers do:

* Before the first file is loaded the plugin is asked to keep the patch as it stands (`hold_patch`), with whether it is unsaved, where its macros are, and what could be undone in it.
* Each file is loaded as the next and previous patch load one (`load_patch`, `import_serum`, `import_dx7` with the first voice): nothing is said but the file's name, which the dialog reads, and the tree under the dialog is not read. While one loads, the newest the cursor has come onto waits, and those between are never loaded. On a folder or a file that does not open, what was tried last stays to be played. No preview's C sounds while trying.
* Enter keeps the file: the patch held is let go of (`release_patch`, `restore` false) and the file opened as Open patch opens any.
* Escape puts the patch back (`release_patch`, `restore` true), unsaved if it was, and the tree is read once it is back, starting afresh on the note. Nothing is asked over unsaved changes, as none are lost.
* Ctrl+T again, turning try off, puts the patch back at once, after a tried file that is still loading, and the file under the cursor is previewed again where the preview is not off.

A controller that goes while a patch is held has it put back by the plugin. The file dialog of From a patch does not try, as it replaces nothing.

**A sample's preview** (Rory, 10 December 2026: "when previewing samples (like in a sampler), we should have a similar preview feature"; `FilePreview` with `samples`). The file dialog a sample is chosen in, Enter on a sampler's sample, previews the audio file under its cursor, a .wav, .flac, .mp3, .ogg, or .opus, and so do the wavetable editor's two that choose a recording, Cut a recording into frames and Import audio (docs/controller/wavetable-editor.md).

* What is heard is the file itself, once, at its own pitch, so there is no octave: Ctrl+Up and Ctrl+Down are the only keys, with the same levels and the same setting (`PreviewLevel`) as a patch's preview. Ctrl+Left and Ctrl+Right stay the dialog's own.
* The plugin reads only WAV, so the controller decodes the file, on another thread, and sends its audio (`preview_sample`, as `supply_sample` carries a sample). One file decodes at a time: where the cursor has moved on by the time it is done, the file it is on now is decoded next, and those passed over never are. What was sounding stops as the cursor leaves it (`stop_preview`), not when the next file has decoded.
* The first 20 seconds of a file are sent (`Samples.MostPreviewed`): a one-shot whole, and a loop for long enough to know it, without a long recording crossing the socket at every move of the cursor.
* A file that cannot be decoded is silence, and nothing is said. The dialog's Find previews as the pane does.

**Initialize, Ctrl+N**: the init patch replaces the instance's as Open patch's file does (`initialize`), keeping the instance's name and velocity add; with no init patch set, the default wavetable sine. Where the patch is unsaved (the patch message's `unsaved`), it asks first, "Initialize? Unsaved changes are lost.", Yes and No, as nothing undoes it. Where the init patch cannot be read, the sine is loaded and "Error while loading init patch; using default wavetable sine instead." is said.

**Set as init patch** and **Reset init patch**, in the palette's Patch category, unbound as they are seldom wanted and one pressed by mistake loses the init patch: the patch as it stands becomes the one new instances start with and Initialize loads, "Set as init patch." said; or the init patch is forgotten, "Init patch reset to the default wavetable sine." said (docs/plugin/clap.md, section 1.1).

**A Serum, Surge XT, or Electra X preset**, a .fxp chosen in Open patch's dialog or pasted: the plugin makes a patch of the preset by the import (`import_serum`, docs/cli/import.md, or for a Surge XT or Electra X preset, told by its plugin id, docs/cli/import-surge.md or import-electra.md) and plays it as Open patch plays a file's. The import's report, what was stood in for and what was left out, is not said: it is the patch's description, in Instance information. The patch is kept in %TEMP%\calmsynth-import, with the batch that made it, until it is saved where the player wants it. A preset that cannot be read is refused and nothing changes.

**Import MIDI clip**, in the palette's Patch category, on a polyphonic sequencer or anything in it: the file dialog in the folder last used for a MIDI clip, and the file's notes made the sequencer's by the plugin (`import_midi_clip`; editing/src/clip.rs), which says how many notes, over how many beats, on how many channels. Elsewhere it says "Only a polyphonic sequencer takes a MIDI clip." Split point and Remove point (Ctrl+L) take a step sequencer's steps and a polyphonic sequencer's notes as an MSEG's points.

**Paste, Ctrl+V**, of anything but a copied module (section 4.1): the first file on Lightspeed's file clipboard, copied in an explorer tab, put where the cursor is, so that Lightspeed's tabs and search stand in for a sampler's file browser (Rory, 19 October 2026). On a module with a table, a .wav or .wt as its wavetable (`load_wavetable`, or `load_table_into` for a flow's table control); on a filter or shaper table, a .wav also as a recording to import, the wavetable editor opening on the import's dialog; on a module with a sample, a WAV, FLAC, MP3, Ogg Vorbis, or Opus file as its sample, or a convolver's impulse response; on a polyphonic sequencer, a MIDI file as its clip; on a code module, a .ccm file as its code (`load_code`), its folder made the code folder, where the next is opened; anywhere, a .calmflow inserted as a flow; and on a core module alone, the voice sum, the note, or the master, what replaces the whole patch: a .calmsynth opened, a .fxp imported as a Serum, Surge XT, or Electra X preset, a .syx as DX7 sysex. One thing it can be is done at once; more are a list, "Paste vowels.wav", the module's own first. Elsewhere: "Nothing on the file clipboard. Copy a file in an explorer tab."; "bass.calmsynth replaces the patch: paste it on the voice sum or another core module."; "Nothing here takes ...". A cut on the clipboard is pasted as a copy: the file stays where it is. A wavetable or a sample, slow to load, leaves the cursor on its line, the table's or the sample's, and the reading is held until it is in, as when it is chosen there with Enter: nothing is said until the plugin has it, and then the line as it has become.

**DX7 sysex**, a .syx chosen in Open patch's dialog or pasted: the first voice of the file, a bank's 32 or a single voice's one, its name said ("BRASS 1", runs of spaces one), made into the patch by the plugin as the command line's import makes it (`import_dx7`, docs/cli/import-dx7.md) and played as Open patch plays a file's, the import's report its description, not said. The patch is kept in %TEMP%\calmsynth-import as "<file> <number> <name>.calmsynth". The controller reads the file's voices' names itself (Dx7Sysex.cs, by the import's rules), so that a name is said as the key is pressed; a file with no voice goes to the plugin all the same, which refuses it and says why.

**Next patch, Ctrl+Right bracket, and Previous patch, Ctrl+Left bracket**: the next or previous file of the kind last opened, imported, or stepped to, a patch, a Serum preset, or DX7 sysex, in that file's folder, round from the last to the first. The kind is the file's extension, so after an import the keys step through Serum presets or DX7 sysex, and after Open patch through patches. In DX7 sysex the keys step through the file's voices first, saying each voice's name, and from its last voice on to the next file's first, or from its first back to the previous file's last, saying the file's name and then the voice's, "ROM1B, PIANO 1"; a folder of one file of one voice says "Only one voice in the folder." The folder is in reading order, letters without regard to case and a run of digits by its number, "Bass 2" before "Bass 10" (`InReadingOrder`). The file's name, without its extension, is said as the key is pressed, and the file loads as Open patch loads a patch or the import a preset, nothing said after the name; the tree is not read after it (SRUI's `Quiet`), as the name has told the change. While one loads, further presses move on and say their names, and only the newest is loaded after it. The file last browsed is kept in the settings, so the keys carry on in the next session. A browsed file since deleted or renamed steps from where it stood. Where the patch is unsaved it asks first, "Load Bass 2? Unsaved changes are lost.", as Initialize does, unless a step is already loading over the changes. With no file browsed, or its folder gone, "No folder to browse."; with it alone in its folder, "Only one preset in the folder." or "Only one patch in the folder."

## 8. Formula boxes and snippets

A formula setting (an MSEG segment's curve, a resonator's ratio or level formula, a function's formula) opens a box holding the formula, with a list named "Snippets" after it (Snippets.cs). The wavetable editor's wave and harmonic formula dialogs have the same list (docs/controller/wavetable-editor.md, section 3).

* Tab from the box reaches the list; Alt+S goes to it from anywhere in the dialog.
* Each line is a snippet's name, found by typed letters; the formula is not heard until chosen.
* Where a list is in groups (all but the curves', the ratios', and the levels'), it is SRUI's grouped list: Up and Down go a snippet at a time across the groups, Right goes to the next group's first snippet and Left to the previous group's, and the group's name is said on arriving in the list and on crossing into another group ("Filtering dull by 6 dB an octave"), not on every line. The groups go from what makes a new wave to what changes the one there: for harmonics, Shapes, Shapes over the frames, Filtering, Moving harmonics, Phases, Changing over the frames, and With the second table.
* Enter replaces what the box holds with the snippet's formula (and, in the harmonics dialog, the phase box with its phase formula, blank where the snippet leaves phases as they are) and goes to the box, which reads the formula, selected; Enter there is OK. The replacement is an edit of the box, so Ctrl+Z brings back what it held.

Enter replaces rather than inserting at the cursor because every snippet is a whole formula, and one put into a box with something typed in it would run the two together into a formula that is refused.

The snippets are in controller/CalmSynth/snippets.json, built into the controller's assembly, with eight lists, each of groups (a `group`, its name, and its `snippets`): `harmonics` (50 in seven groups, each a name, a formula, and where it has one a phase), `wave` (44 in six), `response` (56 in seven) and `shaper` (33 in seven), which a filter table's and a shaper table's editor offer in place of the harmonics and the wave, `curve` (8), `ratios` (11), and `levels` (9), each one group, and `function` (19 in three). They are in the controller and not the plugin because a snippet is text for a box, and sending lists over the protocol would bump it for nothing the plugin does. testing/tests/snippets.rs reads the same file and runs every snippet through the formula language, so one the language refuses cannot ship; a snippet is added by adding it to the file. Which formulas the wavetable lists hold is in docs/files/wavetables.md, section 3.9; a snippet good for both an oscillator's table and a filter's, such as scattering the amplitudes, is in both lists rather than shared, so that each list is read in one place; the curve, ratio, level, and function lists belong to their modules (engine/src/modules/oscillators/mseg.rs, engine/src/modules/filters/resonator.rs, engine/src/modules/logic/function.rs).

## 9. Render patch, Ctrl+Shift+R

A dialog of "Note" (a note and octave or a MIDI number; it starts as the one last rendered, C 3 at first) and "Seconds" (starting at 1 each time), whose key help says the file goes on after the key until the patch is silent, 30 seconds at most. A note or seconds that are not ones keep the dialog open and say why ("Seconds: a number above 0, 600 at most."). Then Lightspeed's save dialog in the folder the last rendering went to, the file named for the instance and the note, "Bass A 2.wav". Nothing is asked of the plugin until the file is chosen. The note and folder are in the controller's settings (`RenderNote`, `RenderFolder`), apart from the patches', samples', and wavetables'.

The command is `render`: a key, seconds, a velocity (the controller sends 0.8), and a path. The plugin (link.rs, `rendered`) plays a copy of the patch with its lock let go, at the host's rate with the macros where the host has them, and writes the file itself; nothing in the patch changes, no plan reaches the audio thread, and the instance plays on. An edit made meanwhile is not in the file. "Rendered." is said when the file is written, or why it could not be.

The playing is calmsynth-render's `notes::held` (render/src/notes.rs), the same code the command line's `render` uses, so the two give the same file: one key pressed and held for the seconds (more than 0, at most 600), let go, then played on until half a second below -100 dB with a tenth of a second of it kept, or 30 seconds after the release where it never falls silent; the latency is taken off the start, as a host would. So the starting patch held for 1 second gives a file of 1.1 seconds. The file is two channels of 32-bit floats at the instance's rate, not normalised. The plugin answers nothing else while it renders.

## 10. The fitter

The fitter in the controller runs the command line's fit (docs/cli/analysis.md, section 9) on the instance and shows it. Code in PatchView.Fitting.cs and Fitting.cs.

### 10.1. Choosing, Ctrl+Space

On a node, opens its options; OK is "Fit it", and the tree then says the node checked. Ctrl+Space on one already chosen opens the same with a "Leave out" button.

* **An input's rest, or a number setting**: lowest, highest, expected (starting where it stands), and confidence, a list of low, middle, high (middle at first). The range starts a quarter to four times the value for hertz, seconds, and milliseconds above 0, and otherwise the value plus or minus max(|value|, 1). "The lowest is under the highest."
* **A modulation's line**: its minimum's lowest and highest, its maximum's lowest and highest, and one confidence; the two go to the fit as numbers of their own. Each range starts at its value plus or minus twice the larger of |minimum|, |maximum|, and 1.
* **A setting of options, a switch, or a whole number of fewer than 16 values**: a list, "options to try", every one checked at first; at least two.
* **A wavetable oscillator's table**: frames (8), smoothing (0.1), "Frames' levels may differ", and seconds to solve from, empty for all. One table at a time: choosing another drops the first.

Anywhere else: "This can't be fitted." A patch loaded clears what is chosen, then chooses what each flow's maker chose for fitting (docs/engine/flows.md, section 8), each a number by its rest in the range and at the confidence the maker gave, as if Ctrl+Space had chosen it; a flow inserted later does the same, once, so that one left out stays out. Only the flows shown are taken: the patch's own, or, in a flow opened, those it holds.

### 10.2. Setting up, Ctrl+A

A dialog: the list "to fit", what is chosen; the list "targets", with buttons Add target (a recording from the file browser, then its note as `--notes` writes a step, "C4" or "C4:0.95" held for 0.95 seconds, starting at the render note) and Remove target; "minutes", 3 at first; a volume slider, 25 percent at first; "Fit the worst note"; "Match loudness", on; and Start, where the dialog lands once a target is added. "Nothing is chosen to fit.", "Add a target first.", "Not a number of minutes."

Start writes the setup as JSON (`Fitting.Setup`) to a folder in the temporary folder, `CalmSynth fit\<instance>`, and runs `calmsynth --instance <its name> fit --setup <file>`, the command line found where Set command line says, then on the path, then at C:\CalmComputersCentral\repos\CalmSynth\target\release\calmsynth.exe, at below-normal priority on all but two of the processor's threads, so the host's audio comes first. The mathematics stays in one place, in Rust; the fit does not run in the plugin, which shares the host's audio threads.

### 10.3. Running

A dialog with a list: its first line how far the fit has come and the heard distance, then a line for each number chosen, "cutoff: settled near 2210 Hz", "makes little difference", or "searching, best ...". The lines change in place and are kept out of the reading, so they are read only as the player moves in the list; the announcements stand for them. Then the volume slider, Stop and keep, and Stop and discard.

It speaks at each quarter of its evaluations, "50 percent; 3.2 dB apart.", and as it comes nearer, playing the best it has found through the controller's own audio (never touching the instance) and saying "Nearer: 2.9 dB apart.", no oftener than every ten seconds. Stop and keep stops it at the end of its generation and keeps what it found; Stop and discard, or Escape, stops it and sends nothing. Done, it says each note's heard distance, lists every value found, names its buttons Keep and Discard, and lands on Keep.

### 10.4. Keeping

Keeping sends each number, each choice, and the table, loaded from the file the fit wrote. Where the player changed a number chosen while the fit ran, it asks first. A macro's value is said for the host to set, a macro not being the patch's. The fit is played on a copy the instance saves and the command line reads back, so the player may go on playing and editing while it runs. The controller has no undo, so a fit kept is undone by hand.

What the fit refuses names no key or command: a hint belongs in the command palette, not an error.

## 11. The measures

The command line's measures (docs/cli/analysis.md) run from the controller, in the palette's category "Analysis", palette only until keys are chosen. Each runs calmsynth.exe in the background, found as the fitter finds it (section 10.2), with `--tree`, and shows what it said as a tree: a dialog of a tree view named for the report, "Analysis of Bass at C 3", each line of the report a node, with the lines under it inside it, so that a list of checkpoints or harmonics is opened or passed over as the player chooses; and a button, Save report. The player goes on playing and editing while it runs; the instance is not touched, as the command line plays a copy. Code in PatchView.Analysis.cs and Report.cs.

* **Analyze**, **Partials**, and **Movement** ask the note and the seconds as Render patch does (section 9), then run `--instance <name> analyze --notes <key>:<seconds> --tree`, or `partials` or `movement`.
* **Tap**, enabled on an input or an output, asks the same and runs `analyze --tap "<module> <port> in"` (or `out`): what the port heard, note by note, comes first in the report, then the sound's measures.
* **Compare with a recording** asks the recording from the file browser, from where the fit's targets were last chosen, then the note and seconds with two check boxes, "Line up the starts" and "Match loudness", both on at first and kept for the next; runs `compare --against <file>`, with `--no-align` or `--no-level` where a box is cleared. The report is "Bass against target.wav at C 3".
* **Differ two recordings** asks one recording and then another and runs `differ`, with no instance; the first is called the patch in what is said.
* **Show report** opens the last report again; "No report yet.", or "Still measuring." while one runs.
* **Open report** reads a saved report and shows it; a file that is not one: "x.json is not a report."

Starting one says "Analysing.", "Tapping.", or "Comparing.", and a second asked for before it ends: "Still measuring; wait for it." When it ends, the report opens, unless a dialog is open, when "Measured; the report is ready." is said and Show report opens it. A refusal is said from the command line's own words, its first line: "Not measured: no instance is called "Bass"". "calmsynth.exe is not found." where there is none to run.

Save report writes the report as JSON, `{"title": ..., "nodes": [...]}`, each node its `text` and its `children`, named for its title, in the folder a report was last saved to or opened from (`ReportFolder`); "Saved.". Open report reads the same, so a report kept beside a patch is read again as it was, and one the command line wrote with `--tree` is opened too, titled by its file name.

## 12. Guided tutorials, Ctrl+G

A factory tutorial played along with (Rory, 29 October 2026): its lines read one at a time, and the player's patch checked against the tutorial's at each step by the command line (docs/cli/tutorial.md), in the palette's category "Tutorial". The tutorials are not shipped yet; one is opened from its file, in the factory's tutorials folder.

* **Open tutorial**, Ctrl+G: a tutorial's .md file from the file browser, from where one was last opened (`TutorialFolder`); `tutorial steps --json` reads it, "Opening.", and its first line is said, the title.
* **Next in tutorial**, Ctrl+Enter: on a line that is no step's, the next line is said. On a step, `--instance <name> tutorial check <file> <step> --json`: where the patch is the tutorial's, the next line is said; otherwise the hints box opens, as Ctrl+/ opens it. Past the last line, "End of Acid Bass."
* **Skip tutorial step**, Ctrl+Shift+Enter: `tutorial end`, the tutorial's patch at the end of the step put in place of the player's, and the next line said; on a line that is no step's, the next line, as Ctrl+Enter.
* **Tutorial hints**, Ctrl+/: the hints box, the status dialog of a read-only box of many lines (SRUI's ShowStatus), titled "Acid Bass, step 1 of 9": the line the player is on, a blank line, and every hint, a line to each, the first the next thing to do, its number last on the line for copying out; where nothing is left, "Nothing left to do; Ctrl+Enter goes on." On a line that is no step's, the line alone, titled by the tutorial.
* **Close tutorial**, palette only: "Closed Acid Bass."

Arriving at a step that starts afresh or from a shipped patch, its first command `new` or `load`, runs `tutorial begin` first, its patch put in place: "Patch replaced. An envelope on the amplitude." Where a check finds modules of the right kinds under other names, the controller gives them the tutorial's names and checks again, once, so a new envelope becomes "amp env" when the tutorial's envelope is found in it. One command line runs for the tutorial at a time, "Still checking; wait for it." for another; a refusal is said in its first line, "Tutorial: ...". With no tutorial open, each key says "No tutorial is open; Ctrl+G opens one."

Code: controller/CalmSynth/PatchView.Tutorial.cs.

## 13. The safety dialog, Alt+Shift+L

The engine's safety, for every instance at once (Rory, 9 November 2026, from a friend's ask to silence the limiter's warnings and to turn it off): Alt+Shift+L from any tree (Alt+L until 10 December 2026, which Music Editor's timeline has), "Safety" in the palette; docs/engine/safety.md has what each does. Each box takes effect as it is changed, and is kept between runs (`CalmSynthSettings`): an instance that connects is sent them where they are not the plugin's own defaults.

* **Silence warnings**: "Pad: 22 dB over full scale, limited" goes unsaid. It is still kept below.
* **Turn off the limiter**: the limiter limits nowhere; a warning then ends "not limited".
* **Level tone**: the tone, mixed into each instance's main output.
* **Level tone on its own output**: with the one above, the tone on the plugin's second output port instead, for routing to a hardware output.
* **Caught**: what the limiter caught, in every instance, newest first, "15:05:46, Pad: 22 dB over full scale, limited", the last 500 since the controller started; "Nothing caught" before anything is. It follows as lines come, silently.
* **Reset**: clears the history, "History cleared.", and nothing else.

Code: controller/CalmSynth/Safety.cs.

## 14. Import sample to model

A recording of one note made into a patch by the command line's `imitate` (docs/cli/imitate.md), in place of the patch: "Import sample to model" in the palette's category "Patch", palette only. It asks the recording from the file browser, from where one was last chosen for it (`ImitateFolder`), or from where a sample was last opened; a file that is not a recording it reads is refused by name, "notes.txt is not a recording CalmSynth reads: WAV, AIFF, FLAC, MP3, Ogg, Opus, M4A, or CAF."

Its file dialog previews the recording under the cursor as a sample's dialog does (A sample's preview, above): off at first, Ctrl+Up and Ctrl+Down louder and quieter, any recording it reads, M4A and AIFF among them, where the controller can decode it. It opens where it was last left, in the same folder and on the same file, whether one was chosen or Escape pressed (`ImitateFolder`, `ImitateCursor`).

Then it asks what plays it, a list named "Model with", at the one chosen last (`ImitateEngine`): "Best of all: each tried, the nearest kept", "Additive: its own partials, each following its level and pitch through time", "Physical models: mallet, bow, breath", "FM: the classic FM kit", "Analog: basic waves through a filter", "Wavetable: a wavetable of its harmonics, for a sound of one pitch", "Noise: white noise shaped by its spectrum, for wind, fire, whooshes, and blasts", "Sound script kit: the nearest blueprint, a rough sketch of a sound effect", and "Layers: an oscillator to each tone that moves and another engine for the rest, for blasters, zaps, and chirps", and "Sequence: each note of a jingle on a key of its own, and all of them in a sequencer"; Enter chooses, Escape leaves it.

Tab goes on from the list to the modelling settings, each kept between runs (`ImitateKind`, `ImitateDetail`, `ImitateEffort`, `ImitateLengthFollowsPitch`, `ImitateToneMatch`, `ImitateFixedFormants`, `ImitateLoopPastEnd`, `ImitateRoom`, `ImitatePickPart`, `ImitateRegister`) and kept as they are when the dialog is left by Escape: Sound type (Guess, Struck or plucked, Bowed, Blown, Pure tone; `--kind`), Detail (Light 32, Normal 64, Fine 128, Finest 256 modes; `--modes`), Fitting effort (Quick 100, Normal 300, Thorough 800 tries; `--budget`), the slider Length follows pitch, additive (0 to 100 percent in fives; `--length-follows-pitch`), and the boxes Match its tone through time, all but additive (`--no-tone-match` unchecked), Keep its tone colour in place at other keys (`--formants-move` unchecked), Loop or fade on past the recording's end (`--no-loop` unchecked), and Room reverb on the synth engines (`--no-room` unchecked); then Reset settings, which puts them back, and Model. Enter models from anywhere in it. Only what is not the command line's own default is passed on, and Remodel again uses the settings as they are.

It runs `imitate <recording> --out <patch> --force --engine <engine> --seed 1 --threads <n>` in the background, the threads two thirds of the processors, and says "Modelling Marimba C4.flac."; a second asked for before it ends, "Still modelling; wait for it." The player goes on playing and editing while it runs. The patch is written to %LOCALAPPDATA%\CalmSynth\Imitations, named for the recording and the engine, "Marimba C4 FM.calmsynth", best's with the recording's name alone, where a later import of the same file by the same engine writes over it.

**Remodel again**, in the same category, models the last recording again by the same engine as another version: `--seed` one more than the last, "Modelling Marimba C4.flac again, version 2.", its patch beside the last with the version after its name, "Marimba C4 FM 2.calmsynth", so that every version is kept. With nothing modelled since the controller started, "Nothing modelled yet; Import sample to model first."

When it ends well, its patch replaces the instance's patch, as Open patch's does, and "Modelled Marimba C4.flac. It is very close: 1.5 dB apart on average, band by band and moment by moment." is said; by best, which it kept first, "Modelled Marimba C4.flac. Kept the classic FM kit, the nearest. It is close: ...". What it found, without its steps as it went, is the report, "Model of Marimba C4.flac", which Show report opens (section 11). By sequence, how many notes it found and their keys are said before how close it is, "11 notes were found in it, one on each key from C4 to Bb4; C3 plays them all." A refusal is said in its first line, "Not modelled: no modes could be found in it: it is noise, or too quiet", and the patch is left as it was. "calmsynth.exe is not found." where there is none to run.

Where the patch has unsaved changes as it ends, the patch is left, as nothing undoes one opened over it, and what is said ends "Your patch has unsaved changes, so it is still open; Open model opens the model." No dialog asks then, as it would open under whatever the player was typing. **Open model**, in the same category, opens the last model made, now or later, asking first over unsaved changes, "Open the model of Marimba C4.flac? Unsaved changes are lost."; with nothing modelled, it says so as Remodel again does.

**Audition models**, in the same category, Ctrl+Shift+A, lists what every engine made of the last recording modelled by best, whose run has `--auditions <ImitateFolder>\Auditions`, and what is said as it ends goes on "8 models to audition, Ctrl+Shift+A." The list is "Auditions of" and the recording's name: "Recording, the original", then each model, the nearest first, "Layers, 2.9 dB apart, plays as recorded at C4", opening on the nearest. Each is played as the cursor comes onto it, from the file the command line kept, through the instance as a sample's preview is, so that nothing is rendered or loaded; Space plays it again; Ctrl+Up and Ctrl+Down are the preview's level, heard at full here where it is off. Enter opens the model, as Open model does, and makes its findings the report; Escape stops the sound and leaves the patch. With nothing to hear, "Nothing to audition yet; Import sample to model with Best of all first." Code: controller/CalmSynth/PatchView.Audition.cs.

**Make an instrument from a note**, in the same category, Ctrl+Shift+I, lists the notes of the last recording modelled in which the sequence engine found them, by itself or among best's: "Notes of Quiz Wrong.ogg", each "Note 5, about B2, on E4 in the sequence", heard by itself as the cursor comes onto it, with the auditions' keys. Tab goes to the box Sustain while a key is held (`ImitateNoteSustain`, checked at first). Enter on a note models it by additive with `--tuned` and, checked, `--sustain`, as an import of its own, "Modelling Quiz Wrong note 5.wav."; Remodel again and Open model work on it, and the notes are still there to choose another. With none, "No notes to choose from yet; Import sample to model a jingle with Sequence first."

**Pick one instrument from it first**, after the room in the modelling settings (`ImitatePickPart`, unchecked at first), takes the recording apart before it is modelled: Model runs `separate <recording> --out <ImitateFolder>\Parts\<recording's name> --threads <n>` (docs/cli/separate.md) and says "Finding the instruments in Quiz Wrong.ogg." When it ends, a list opens, "3 instruments in Quiz Wrong.ogg": "Whole recording", then each part the command line found, "Bass, C2 to G2, 14 notes, 44 percent of the sound", and last "Everything else" where it found some, opening on the first instrument. Each is heard as the cursor comes onto it, as auditions are; Enter models the one chosen by the engine chosen, with the same settings, as a recording of its own, "Modelling Quiz Wrong bass.wav."; Escape leaves it. Remodel again works on the part. Where nothing was found, "No instruments were found in Quiz Wrong.ogg." Code: controller/CalmSynth/PatchView.Separate.cs.

**Use NSynth table for timbre accuracy**, the last of the modelling settings (`ImitateRegister`, checked at first), passes `--no-register` unchecked: a struck sound's harmonics are kept as recorded at every key, with no register (docs/cli/imitate.md, section 5).

Code: controller/CalmSynth/PatchView.Imitate.cs. ImitateTests.cs also holds a model waiting for Open model where the patch is unsaved.

## 15. Tests

TutorialTests.cs: a tutorial read a line at a time, a step starting afresh putting its patch in place; a step not done showing the step and its hints in the box, a line to each, and a done one going on; skipping; modules given the tutorial's names and the step checked again; the box on a line that is no step's; the keys with no tutorial open.

In controller/CalmSynth.Tests: CalmSynthTests.cs holds the list of kinds by tag (four: the tags at the top and within, each saying its count once, in and out; Right on a kind to the tags, and typeahead kept to what is beside the cursor, at the top reaching every kind; Tab to the box saying a line with its details; favourites a tag, a search a tag entered at once, and what was inserted recently used), the inserts and their refusals, insert before a parameter opening the range dialog, the modulation dialog, From a patch (three) and From patches (four: an entry named, found by typing, inserted at once and not doubled, the file in the form the command line reads; a refused insert not kept; Shift+Enter with the modules checked; an entry whose module has gone forgotten and said; Delete to the last and the category; forty kept and cleared after asking), and the snippets (four: chosen by typed letters filling both boxes, with undo and redo in the box; one that changes what is there blanking the phase, reached by Alt+S; the wave formula's own list; an MSEG's). SaveTests.cs, eight, with five cases of the name from the file: the author credited, asked about, or kept. RenderTests.cs, four: the dialogs and what is sent, the note and folder kept, a refusal said, a note or seconds refused, and no files to browse. FitTests.cs, six: Ctrl+Space opens options and the tree says checked, Leave out; Ctrl+A with nothing chosen; a fit set up, started, said by its quarter and done, and kept; a flow's number and exposed input chosen by its maker, checked in the tree and set up with their ranges and confidences; a fit discarded sending nothing; the command line itself refusing an instance not there, coming back as the fit's error. ImitateTests.cs, five, with the command line played by the test: Import sample to model running `imitate` with its arguments, loading the patch it made, saying its verdict and the engine best kept, keeping what it found as the report, and Remodel again running the next seed to a patch of its own; the engine chosen passed on, named in the patch's file, and remembered; Remodel again with nothing modelled; a refusal said and the patch kept; a file that is not a recording refused with nothing run. AnalysisTests.cs, five, with the command line played by the test: Analyze asking the note, running with the arguments the command line takes, and showing the report as a tree that Show report opens again; Tap on the port under the cursor; a refusal said and no report kept; Compare asking the recording and the note with its boxes; Differ taking two recordings and no instance; and a report saved and read back. The tests' recent list is a file of their own (CalmSynth.Tests/Initialise.cs), never the player's. CalmSynthTests.cs: Import sample to model's file dialog previews the recording under the cursor, an M4A among them, and stops as the dialog goes.

On the Rust side: testing/tests/grafting.rs (eight: two filters between, two modulators before a parameter, free with the note, a cycle keeping its delay, replacing, refusals), testing/tests/rendering.rs (`held`: the starting patch stops within a chunk of its release and keeps a tenth of a second; a release of 0.2 s played out; a patch that never falls silent ends 30 s after its key; bad seconds, keys, and rates refused in words), plugin/src/editing.rs (a `render` request writes a WAV at the planner's rate, builds no plan, and leaves the revision; a refusal writes nothing), and testing/tests/snippets.rs.

## 16. Open

* Cancelling a modulation dialog after an insert before a parameter does not take the insert back; there is no undo.
* A fit's setup is kept only while the controller runs, not with the patch, so after changing the patch's structure the same fit is not one keystroke away.
* After a fit, Compare with the fit's own target could be offered at once, and a report could be kept beside the patch.
* The measures have no keys yet, and a measure running cannot be stopped.
* Rendering cannot be cancelled, and the plugin answers nothing else while it renders.
