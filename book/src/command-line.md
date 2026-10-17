# 11. Rendering, measuring and the command line

Ctrl+Shift+R renders the patch to a WAV file. It asks for a note (the last one rendered, C 3 the first time) and how many seconds to hold it, then where to save, and plays the patch away from the host until it falls silent, or for 30 seconds after the key comes up if it never does. Playing continues while it works.

## 11.1. Measuring

The Analysis category of the command palette measures the patch and reports in words. Each report opens as a tree, and can be saved and reopened later. Playing and editing continue while one runs.

* Analyze: level, envelope, pitch, harmonics and spectrum of a chosen note.
* Partials: each sinusoid in the sound, followed through time.
* Movement: how the level, brightness, pitch and each part of the spectrum move, how far and how fast.
* Tap: on an input or output, what that port hears, note by note, without touching the patch.
* Compare with a recording: where and when the patch and a recording would be heard to differ. Differ two recordings does the same for two files.
* Show report reopens the last report, and Open report reads a saved one.

Measuring and fitting use the command line, which the controller locates on its own; if it cannot, Set command line points it there.

## 11.2. Fitting

The fitter adjusts chosen numbers until the patch sounds as close as it can to a recording. Ctrl+Space on a parameter, modulation, setting or wavetable chooses it for fitting, with its range and how certain you are of where it should be. Ctrl+A sets up the fit: one or more recordings as targets, each with its note, and how many minutes to search. While it runs it reports how close it has come, and plays the best result so far. When it finishes, keep what it found or discard it.

## 11.3. Importing

All of these are in the palette's Patch category.

Import Serum preset makes a CalmSynth patch from a Serum 1 preset and loads it. Many come out close. What the import had to substitute or leave out, including features not yet made, is not read out on load; it becomes the patch's description, at the end of Instance information (Ctrl+I). Parts the preset's designer set up and switched off arrive muted or bypassed, ready to be turned on in the tree. Save the result wherever you like.

Import DX7 sysex reads a .syx file, a single voice or a bank of 32, and loads its first voice onto the DX7 flow (chapter 8), speaking the voice's name. Every number of the voice is set on the flow's controls, so it plays by the DX7's own rules, with nothing substituted. Ctrl+Right bracket and Ctrl+Left bracket then step through the bank's voices, speaking each name, and on into the next file in the folder, whose name is spoken before the voice's. The report becomes the description here too, noting that the mod wheel's and aftertouch's ranges are the flow's own, since a DX7 keeps those outside its voices.

Import MIDI clip, on a polyphonic sequencer, fills it with a MIDI file's notes (section 5.3).

## 11.4. The command line

The command line, `calmsynth.exe`, does everything the controller does, on a patch file or on a live instance through the controller, and more. It renders notes or MIDI files offline, plays notes on a live instance, measures a WAV (level, envelope, pitch, harmonics, spectrum), and compares the patch against a target recording. It is designed so that an AI assistant can build and voice sounds alongside you; `calmsynth help` lists its commands. The tutorials of chapter 13 can be run with it.

Some of its abilities:

* MIDI files bring every controller along with the notes and the sustain pedal: mod wheel, pitch wheel, aftertouch and poly aftertouch, all heard in a render.
* `import` takes Serum presets and DX7 sysex, a whole bank at once, a patch per voice.
* `clip` fills a polyphonic sequencer from a MIDI file, and `description` sets the patch's description.
* `randomize`, `pin` and `unpin` do what Randomize does in the controller (chapter 9).
* `table history` reads what a wavetable records of how it was made: the detune of a unison it was resampled through, how many passes it has been through, and how its harmonics wobble from frame to frame. Given another table with `--against`, it says how far apart their wobbles are, which helps in matching a resampled growl.
