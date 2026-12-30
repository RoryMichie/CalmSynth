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

### 11.3.4. Import sample to model

Import sample to model asks you for a recording of one note and builds a patch that sounds like it. The recording itself isn't in the patch: it is measured, and the patch is synthesized from the measurements. It reads WAV, AIFF, FLAC, MP3, Ogg, Opus, M4A and CAF files, at any sample rate, in mono or stereo.

It works in the background, so you can keep playing and editing. When it finishes, the new patch replaces the one you had, and it tells you how close it came. If your patch has unsaved changes by then, it is left alone, and Open model, in the same category, opens the new one when you are ready. Show report reads out everything it found: the pitch, whether the sound was struck, bowed or blown, how many modes it rings with, and how long they last.

The patch is still an instrument. It plays at every key and velocity, and has macros to change it, which depend on what plays it.

After you choose the file, it asks what should play it. Additive, wavetable and noise follow the recording's own spectrum from moment to moment, so they come closest. The others fit a model's controls to it, which leaves you more to turn, and then play through a filter that follows the recording's tone; the tone match macro sets how much of that filter you hear. Each suits different sounds:

* Additive rebuilds the sound from its own harmonics, each with its own level, tuning, and envelope. It is the most accurate on most sounds.
* Physical models are the instruments of chapter 7: a mallet striking resonators, a bow on a string, or a breath in a tube. They suit acoustic sounds: bells, bars, plucked and bowed strings, pianos, blown pipes. A nearly pure tone, such as a whistle or a sine, becomes resonators that ring for as long as you hold the key. The macros are damping, ring, hardness and strike noise for a struck sound, and body level for a bowed or blown one.
* FM, the classic FM kit, suits synth shots made by FM: electric pianos, bells, FM basses, metallic hits.
* Analog, basic waves through a filter, suits saw and square stabs, plucks, and acid basses.
* Wavetable builds a wavetable of the sound's harmonics as they change, for anything with one clear pitch: synth basses, plucks, organs, guitars, pianos. It comes very close on those and costs little CPU. It can't play bells, drums or noise, and says so.
* Noise shapes white noise by the sound's spectrum as it changes, for wind, rain, fire, steam, whooshes, gunshots and engines.
* Sound script kit picks the nearest of the sound script kit's blueprints and pitches it. It is only a rough sketch of the recording, but it is the thing itself, so it plays like one at every key.
* Layers splits the sound into parts. An oscillator follows each tone that moves, such as the dive in a blaster, and another engine plays what is left, such as the blast. It suits blasters, lasers, zaps and chirps. It plays through once however long you hold the key, and has macros to turn the glides and the rest up or down.
* Sequence is for a recording of several notes, such as a jingle or a chime. Each note gets a key of its own, from C4 up, and rings to its end when you tap it. The keys below C4 play the whole sequence while you hold them: C3 plays it as recorded, and the others play it higher or lower. The notes are in a polyphonic sequencer, so you can change their order and timing: a note's semitones say which note it plays, 0 for the one on C4. The sequence matches the recording's speed at 120 beats a minute, and follows your host's tempo. Notes struck together count as one, and a recording of a single note is refused.
* Best of all tries every engine at once and keeps the nearest.

The FM and analog versions also get a reverb, because most shots you find have one, and macros for attack, release, and the index or brightness.

Best of all isn't always the one you would pick, so you can hear them all. Audition models, Control+Shift+A, lists the original recording and every engine's version, the nearest first. Each plays as you arrow to it. Space plays it again, Control+Up and Control+Down change the volume, Enter opens that version as your patch, and Escape leaves things as they are.

If you like the sound of one note in a sequence, you can play it as a normal instrument. After importing with Sequence or Best of all, press Control+Shift+I for Make an instrument from a note. It lists the notes, and each plays as you arrow to it. Enter makes a new patch from that note, in tune across the whole keyboard, with chords. It sustains while you hold a key; Tab to the check box and uncheck it if you would rather the note fade as it did in the recording. If the note was struck together with others, you get them all.

Remodel again, in the same category, makes another version of the last sample with the same engine. Each press gives a different take, and each is saved as its own patch, so you can go back to one you liked: they are in the Imitations folder under CalmSynth in your local application data.

Struck and plucked sounds come out closest: marimbas, bells, bars, plucked strings and pianos are usually within a few dB. With the physical models, bowed and blown sounds get their pitch, harmonics, body, vibrato and release, but not the scrape of the bow or the breath noise.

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
