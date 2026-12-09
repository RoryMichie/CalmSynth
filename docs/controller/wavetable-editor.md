# The wavetable editor

The controller's editor for a wavetable oscillator's table, controller/CalmSynth/WavetableEditor.cs. The plugin holds the table and does the work (calmsynth-editing's editing/src/tables.rs over calmsynth-wavetables, docs/files/wavetables.md); the editor asks, by the protocol's `edit_table`, `read_table`, `save_table`, and `load_wavetable`, and shows what the plugin reads back. The command line's `table` commands make the same edits (docs/cli/commands.md, section 6).

What it is for: a player who cannot see a waveform can change a wave by its harmonics, type a formula and get the wave the mathematics describes, edit frames one at a time or over a range, sort frames by a measure or a formula, resample the patch into a table as Serum does (again and again on its own result), and cut a recording into frames.

## 1. Opening

Alt+E anywhere in a module with a table (a wavetable oscillator) reads its table with the first frame's harmonics, and the editor opens when the reading comes, so it is heard once, whole: "Wavetable sine Frames list brightness 1, peak 1, 1 harmonic 1 of 1" for a new oscillator, whose table is one frame, a sine. Off such a module the command is not enabled, so its key falls through to Lightspeed, where Ctrl+Shift+W closes the task (section 6).

A filter table's or a shaper table's table opens the same way, its frames read as filter responses or as curves (section 2.1), and its title "Filter table <name>" or "Shaper table <name>".

The editor is a dialog of a title label, "Wavetable <name>", and two lists, with no buttons: its commands are on keys and in the palette, as the patch tree's are, rather than a row of a dozen buttons to tab through. Escape closes it. It also closes when its module goes or no longer has a table.

## 2. The two lists

* **Frames**: each frame said by its brightness, peak, and count of harmonics, each to three figures, "brightness 4.6, peak 1.18, 1024 harmonics", or "silent"; the list says its place, "3 of 64", after the words. Brightness is the mean harmonic number weighted by power, harmonics the count within 60 dB of the loudest (docs/files/wavetables.md, section 2.3).
* **Harmonics**: all 1024 of the frame the frames' cursor is on, each its number, its amplitude to four figures, and its phase where it has one, to a thousandth of a cycle: "3, 0.2122, phase 0.25". Each line begins with its number, so typed digits find a harmonic; the list does not count them as well. The harmonics are read again from the plugin whenever the frames' cursor moves; a reading asked for before a later one is passed over.

Enter on a frame goes to its harmonics; Enter on a harmonic opens a dialog of its amplitude and phase. Delete takes the frame away, or silences the harmonic.

Lines change in place when the table is read back, so the reader hears what changed under the cursor and not the list again. Any patch that arrives reads the table again, so a change from the command line or the host is shown.

### 2.1. Responses and curves

A filter table reads each frame as a filter's response, harmonic h the gain at h / the cutoff harmonic times the cutoff, and a shaper table as a curve from input to output (docs/files/wavetables.md, section 1.1). The lists say what those mean, as the plugin works it out (editing/src/tables.rs):

* **Frames** in words. A response: its kind, its level at the cutoff, and its peak, slope, width, or notch, "low pass, +7.1 dB at the cutoff, peak +8.1 dB at 0.88 times, falls 27 dB an octave", "band pass, peak 0.0 dB at 1 times, 0.23 octaves wide", "comb, 15 peaks, 20.0 dB from peaks to dips", "notch, -40.0 dB at 1 times", "flat, -6.0 dB", or "shaped" with its bottom, cutoff, and top. A curve: "clean, the sound as it is", "the sound turned over", or whether it is the same both ways, its slope at the middle, its peak, how often it folds back, and which harmonics a sine of full scale comes out with, "symmetric, slope 3 at the middle, peak 1, odd harmonics to the 9th within 40 dB". The words are the measures' place; sorting still sorts by the measures.
* **Harmonics**, for a response: each its number, where it is against the cutoff, and its gain in dB to a tenth, "48, 2 times the cutoff, -24.1 dB", or "nothing". Enter asks for "Gain in dB" and the phase; -120 or below is nothing.
* **Points**, for a curve, in the harmonics' place: its output at every eighth of the input from -1 to 1, "at -0.5, -0.762". They are read, not set: Enter and Delete say to change the curve with a wave formula, where u is the input.

## 3. Commands

Each is on its key and in the palette under "Wavetable", from either list.

* **Wave formula, Ctrl+F**: a box "Wave formula", its snippets list (docs/controller/dialogs.md, section 8), and "First frame" and "Last frame", starting as 1 and the table's last, so by default a formula writes the whole table (Rory, 1 November 2026). A last frame past the table's end makes the table longer, to at most 1024 frames. A snippet chosen that is over the frames (one naming `z`, `frame`, or `frames`) while the range is one frame makes the last frame 64, and says "Last frame 64, for a formula over the frames.", since over one frame z is always 0 and the snippet would make nothing of the frames.
* **Harmonic formula, Ctrl+H**: an amplitude formula, a phase formula (blank keeps the phases), the snippets list, which fills both boxes, and the first and last frame.
* In both, after the snippets, a button **"Second table: none"**, which says the second table the formulas may read (docs/files/wavetables.md, section 3.4) and chooses another (Rory, 1 November 2026: import a second wavetable into the formula dialog, as Serum masks out harmonics from another or merges two). Enter opens a list, unnamed since the button has just said what it is for (Rory, 2 November 2026), on the one chosen: None; each other module in the patch with a table, as "wavetable 2, vowels", its name and its table's; and From a file, Lightspeed's open dialog in the folder this kind of table was last opened or saved in: an oscillator's (`WavetableFolder`), a filter table's (`FilterTableFolder`), or a shaper table's (`ShaperTableFolder`), the last two the oscillators' until they have one of their own; Open and Save wavetable use the same. The button then says the choice, "Second table: wavetable 2", which is kept with the formulas (`TableMemory`). The formula edit carries it (`with`) only where a formula names `wave2`, `amp2`, `phase2`, `w2`, `a2`, or `p2`, so a module chosen and since deleted refuses only the formulas that read it.

A filter table's harmonic formula offers responses in place of waves, and a shaper table's wave formula curves, each with an F1 of its own: a response's says r is the frequency over the cutoff, and how to set the cutoff for a comb on the note (440 Hz, key tracking 1) or for a vowel (1 kHz, no key tracking); a curve's says u is the input. The factory tables are the snippets over the frames, written over as many frames as the player asks.
* **Sort frames, Ctrl+T**: a list "Sort by" of brightness, level (rms), peak, crest, number of harmonics, highest harmonic, odd share, first harmonic (amp(1)), and formula; a checkbox "Greatest first"; and a box for the formula, used only where "formula" is chosen. The editor sorts the whole table; the command line can sort a range.
* **Resample patch, Ctrl+R**, as Serum resamples (docs/files/wavetables.md, section 4.1): Length (2 at first); a checkbox "Tempo sync, length in minims" (checked at first), which makes the length minims at F0, 2 being Serum's bar, and unchecked seconds, at the key whose periods last nearest; Frames (256 each time); Pre-roll seconds: a number, or a range such as 2-8 from which a length is drawn at random and said, "Pre-roll 5.31 seconds.", at most 60; and a list "Normalize": each frame, whole table (at first), or off. Each resample draws its random phases afresh (docs/files/wavetables.md, section 4.1). The length, the checkbox, the pre-roll, and the normalizing are kept for as long as the controller runs. The key is played at velocity 0.8.
* **Hear frame, Ctrl+P**: sets the oscillator's frame input to the frame under the cursor, as Serum's editor does when a frame is chosen, and plays the note for 0.75 seconds on the instance. Moving through the frames does not change the patch; this key does.
* **Duplicate frame, Ctrl+D**: a copy after it.
* **Move frame earlier and later, Ctrl+Up and Ctrl+Down**: the cursor goes with the frame; "Already first." at the ends.
* **Frame count, Ctrl+L**: the table remade with so many frames, from 1 to 1024, read at evenly spaced places.
* **Normalize, Ctrl+N**: the table's highest peak to 1. **Normalize each frame, Ctrl+Shift+N**: each frame's own peak to 1.
* **Flatten**, palette only: Slope in dB an octave (-6, from -48 to 48), Amount (1, from 0 to 1), Width in octaves (0.5, from 0 to 4), and "This frame only"; a number out of range is refused in words. It takes out a tilt that creeps in, as when a table is resampled over and over (docs/files/wavetables.md, section 2.6).
* **Undo, Ctrl+Z**: the plugin keeps the last 32 changes of each table; "Nothing to undo." There is no redo.
* **Rename wavetable, F2**, the key that renames a module in the tree: a box holding the name; nothing is sent where it is left as it was, a name of nothing keeps the dialog open ("Name: a name has something in it."), and "Renamed." is said when the plugin has done it, since the name is in the title, where the cursor never is. A rename is a table edit, so it is undone as one.
* **Open wavetable, Ctrl+O**: a .wav or .wt file, a single cycle of any length among them (docs/files/wavetables.md, section 5.1), from the folder last used for this kind of table. **Save wavetable, Ctrl+S**: a WAV as Serum writes one, the file first named for the table; "Saved."
* **Cut a recording into frames**, palette only: a WAV file (from the folder a sample was last opened from, in a file dialog that previews the file under its cursor as a sampler's does; docs/controller/dialogs.md, section 7), then "Pitch in hertz", blank to find it, and "Most frames", 256.
* **Import audio, Ctrl+I**, a filter table's or a shaper table's (an oscillator's says to cut a recording into frames instead): the file dialog, which previews as a sampler's does, then a list "Slicing", for a filter table envelope (the vowels without the pitch, for speech and singing; first), true envelope (on the voice's peaks, its level steady as the pitch moves), by time (any sound), or by pitch (a held note), and for a shaper table the last two; "Frames", 256, from 1 to 1024; a filter table's list "Window, for envelopes", 1024 samples (sharpest on consonants; first), 2048 (for low voices), or 4096 (smoothest); "Pitch in hertz, for slicing by pitch", blank to find it; a checkbox "Line up frequencies", a filter table's, checked; and "Play through the file on each note", checked (docs/files/wavetables.md, section 4.3). Once the table is in, the editor asks for what is checked (`after_import`).
* **Paste file, Ctrl+V**: the first file on Lightspeed's file clipboard: a .wav or .wt as the table, and a .wav also as a recording, imported (a filter or shaper table's, the import's dialog) or cut into frames (an oscillator's, the pitch and most frames asked); a list "Paste ..." where it could be either (docs/controller/dialogs.md, Paste file).

F1 in a formula's box says what the formula may name, first that the snippets list is there, and what reads the second table.

Box contents are checked before anything is sent, and a bad one keeps the dialog open and says why: "Frames: a whole number from 1 to 1024.", "Note: a note and octave, such as C 3 or F sharp 2, or a MIDI number."

The formulas typed are kept from one opening to the next while the controller runs (`TableMemory`), as they are long to type again after a slip.

## 4. What is heard

* A change asked by a key alone (Delete, duplicate, normalize, undo, move) is heard as the line under the cursor, said once the table has been read back, changed or not, so that normalizing a table already at full scale is not met with silence.
* A change asked through a dialog holds the reading from the dialog's closing until the table has been read back, so the list is heard once, as it became.
* A refusal is said in the plugin's words, and then where the player is.

## 5. Tests

controller/CalmSynth.Tests/WavetableEditorTests.cs, 27, each asserting what a reader hears: Alt+E opening the table once it has been read, and not being the editor's off a wavetable oscillator; the palette, opened by the Applications key, leading with Edit wavetable; a filter table's frames as responses and its harmonics in dB, set in dB; a shaper table's frames as curves and its points, which are not set; a table that cannot be read saying why; walking the frames and the harmonics under the cursor; a change by a key heard as the line under the cursor; a frame moved taking the cursor; a formula typed in a dialog and the list heard once; snippets (three), and a filter table's responses and a shaper table's curves in their place; a formula refused, then where the player is; a range that is not one keeping the dialog open; sorting by a measure or a formula; resampling at a remembered note, with a remembered pre-roll, and the pre-roll's forms; F2 renaming; a harmonic set and silenced by Delete; undo; hearing a frame; the editor closing with its module; the commands in the palette from either list; flattening's refusals; lines to four figures. On the Rust side, testing/tests/tables.rs and the plugin's editing.rs hold the edits (docs/files/wavetables.md, section 5).

## 6. Open

* Not built: redo; choosing several frames at once; setting a wave's samples one at a time; formants given in hertz; a table for each side of a stereo sound; resampling a phrase or a MIDI file rather than one held note; lining up the phases of frames whose pitch drifted.
* `rand` is seeded by the frame, so a player who wants another draw has no way to ask for one.
