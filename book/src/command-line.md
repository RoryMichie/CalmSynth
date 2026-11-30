# 11. Rendering, measuring and the command line

Ctrl+Shift+R renders the patch to a WAV file. It asks you three things:

1. Which note to play. This starts as the last note you rendered, or C 3 the first time.
2. How many seconds to hold the note.
3. Where to save the file.

The patch is then played separately from the host. It plays until the sound falls silent. If the sound never falls silent, it stops 30 seconds after the key comes up. You can keep playing while it works.

## 11.1. Measuring

The Analysis category of the command palette measures the patch and reports what it finds in words. Each report opens as a tree. You can save a report and open it again later. You can keep playing and editing while a measurement runs.

* Analyze measures the level, envelope, pitch, harmonics and spectrum of a note you choose.
* Partials finds each sine wave in the sound and follows it through time.
* Movement tells you how the level, brightness, pitch and each part of the spectrum move: how far, and how fast.
* Tap works on an input or an output. It tells you what that port hears, note by note, without changing the patch.
* Compare with a recording tells you where and when the patch and a recording would sound different. Differ two recordings does the same for two files.
* Show report opens the last report again, and Open report opens one you saved.

Measuring and fitting use the command line (section 11.4). The controller finds the command line by itself. If it cannot, use Set command line to show it where it is.

## 11.2. Fitting

The fitter adjusts the numbers you choose until the patch sounds as close as it can to a recording.

1. Press Ctrl+Space on a parameter, modulation, setting or wavetable to choose it for fitting. You give it a range, and say how sure you are of where it should be.
2. Press Ctrl+A to set up the fit. Choose one or more recordings as targets, each with its note, and choose how many minutes to search for.
3. While the fit runs, it tells you how close it has come, and plays the best result so far.
4. When it finishes, you can keep what it found or throw it away.

## 11.3. Importing

All of these commands are in the Patch category of the command palette.

### 11.3.1. Serum presets

Open patch (Ctrl+O) on a .fxp file makes a CalmSynth patch from a Serum 1 or Surge XT preset and opens it. Many presets come out close to the original.

Sometimes the import has to substitute something or leave it out, for example a feature CalmSynth does not have yet. This is not read out when the patch opens. Instead, it becomes the patch's description, which you can read at the end of Instance information (Ctrl+I).

If the preset's designer set something up and then switched it off, it arrives muted or bypassed. You can turn it on in the tree. Save the result wherever you like.

### 11.3.2. DX7 sysex

Open patch (Ctrl+O) on a .syx file reads DX7 sysex. The file can hold a single voice or a bank of 32. The first voice is loaded onto the DX7 flow (chapter 8), and its name is spoken.

Every number in the voice is set on the flow's controls. This means the voice plays by the DX7's own rules, and nothing is substituted.

After the import, Ctrl+Right bracket and Ctrl+Left bracket step through the bank's voices, speaking each name. At the end of the bank, they go on into the next file in the folder. The file's name is spoken before the voice's name.

Here, too, the report becomes the patch's description. It notes that the ranges of the mod wheel and aftertouch come from the flow, because a DX7 stores those outside its voices.

### 11.3.3. MIDI clips

Import MIDI clip works on a polyphonic sequencer. It fills the sequencer with the notes of a MIDI file (section 5.3).

## 11.4. The command line

The command line is a program called `calmsynth.exe`. It does everything the controller does, and more. It can work on a patch file, or on a live instance through the controller. It can:

* render notes or MIDI files offline
* play notes on a live instance
* measure a WAV file: its level, envelope, pitch, harmonics and spectrum
* compare the patch with a target recording.

It is designed so that an AI assistant can build and voice sounds with you. Type `calmsynth help` to list its commands. You can also follow the tutorials of chapter 13 with it.

Some more of the things it can do:

* MIDI files bring every controller with them, as well as the notes and the sustain pedal. The mod wheel, pitch wheel, aftertouch and poly aftertouch are all heard in a render.
* `import` reads Serum presets and DX7 sysex. It can import a whole bank at once, making one patch for each voice.
* `clip` fills a polyphonic sequencer from a MIDI file.
* `description` sets the patch's description.
* `randomize`, `pin` and `unpin` do what Randomize does in the controller (chapter 9).
* `table history` reads what a wavetable records about how it was made. It tells you the detune of any unison it was resampled through, how many times it has been resampled, and how its harmonics wobble from frame to frame. Give it another table with `--against`, and it says how far apart the two tables' wobbles are. This helps when you are trying to match a resampled growl.
