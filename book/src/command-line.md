# 11. Rendering, measuring and the command line

Ctrl+Shift+R renders the patch to a WAV file: it asks a note (the last one you rendered, C 3 the first time) and how many seconds it is held, then where the file goes, and plays the patch away from the host until it is silent, or for 30 seconds after the key comes up if it never is. You can keep playing while it works.

## 11.1. Measuring

The Analysis category of the command palette measures the patch and tells you about it in words. Each opens its report as a tree you can explore, and you can save reports and open them again later. You can keep playing and editing while one runs.

* Analyze: level, envelope, pitch, harmonics and spectrum of a note you choose.
* Partials: each sinusoid in the sound, followed through time.
* Movement: how the level, brightness, pitch and each part of the spectrum move, how far and how fast.
* Tap: on an input or an output, what that port hears, note by note, without touching the patch.
* Compare with a recording: where and when your patch and a recording would be heard to differ. Differ two recordings does the same for two files.
* Show report opens the last report again, and Open report reads one you saved.

Measuring and fitting use the command line, which the controller finds by itself; if it can't, point it there with Set command line.

## 11.2. Fitting

The fitter turns the numbers you choose until the patch sounds as close as it can to a recording. Ctrl+Space on a parameter, a modulation, a setting or a wavetable chooses it for fitting, with its range and how sure you are of where it should be. Ctrl+A sets the fit up: add one or more recordings as targets, each with its note, and how many minutes to search. While it runs it tells you how close it has got, and plays you the best so far. When it finishes, you can keep what it found or discard it.

## 11.3. Importing

All of these are in the palette's Patch category.

Import Serum preset makes a CalmSynth patch from a Serum 1 preset and loads it. Many come out close. What the import had to stand in for or leave out, including which features aren't made yet, isn't read out after it loads: it becomes the patch's description, so it's waiting at the end of Instance information (Ctrl+I) whenever you want it. Parts the preset's designer set up and then switched off come in muted or bypassed, ready for you to turn on in the tree. Save the result wherever you like.

Import DX7 sysex reads a .syx file, a single voice or a whole bank of 32, and loads its first voice onto the DX7 flow (chapter 8), saying the voice's name. Every number of the voice is set on the flow's controls, so it plays by the DX7's own rules, with nothing stood in for. Ctrl+Right bracket and Ctrl+Left bracket then step through the bank's voices, saying each name, and on into the next file in the folder, where you'll hear the file's name before the voice's. The report becomes the description here too; it mentions that the mod wheel's and aftertouch's ranges are the flow's own, since a DX7 keeps those outside its voices.

Import MIDI clip, on a polyphonic sequencer, fills it with a MIDI file's notes (section 5.3).

## 11.4. The command line

The command line, `calmsynth.exe`, does everything the controller does on a patch file or on a live instance through the controller, and more: it renders notes or MIDI files offline, plays notes on a live instance, and measures a WAV (level, envelope, pitch, harmonics, spectrum) or compares the patch against a target recording. It is written so that an AI assistant can build and voice sounds with you; `calmsynth help` lists its commands.

A few of the more recent tricks:

* MIDI files bring every controller along with the notes and the sustain pedal: the mod wheel, the pitch wheel, aftertouch and poly aftertouch, so a render hears them all.
* `import` takes Serum presets and DX7 sysex, a whole bank at once, a patch for each voice.
* `clip` fills a polyphonic sequencer from a MIDI file, and `description` sets the patch's description.
* `randomize`, `pin` and `unpin` do what Randomize does in the controller (chapter 9).
* `table history` reads what a wavetable remembers of how it was made: the detune of a unison it was resampled through, how many passes it has been through, and how its harmonics wobble from frame to frame. Give it another table with `--against` and it says how far apart their wobbles are, which helps when matching a resampled growl.
