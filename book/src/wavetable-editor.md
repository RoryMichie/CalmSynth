# 6. The wavetable editor

A wavetable is a list of frames. Each frame is one cycle of a wave. The wavetable oscillator plays one frame at a time, and can move between them.

To open the editor, press Alt+E anywhere in a wavetable oscillator. The editor is a dialog with two lists:

* Frames. There is one line for each frame. Each line tells you the frame's brightness, its peak, and how many harmonics it has. A new oscillator's table has one frame, a sine.
* Harmonics. This list has all 1024 harmonics of the frame under the cursor. Each line tells you the harmonic's number, amplitude and phase. Type a number to jump to that harmonic.

Press Enter on a frame to move to its harmonics. Press Enter on a harmonic to edit its amplitude and phase.

Press Delete on a frame to remove it. Press Delete on a harmonic to silence it.

Every command below has a shortcut, and is also in the command palette.

## 6.1. Writing frames with formulas

There are two kinds of formula.

* Wave formula (Ctrl+F) draws the wave itself. You write a formula of x, which goes from 0 to 1 through the cycle. The formula is worked out for every sample of the chosen frames. For example, `sin(tau * x)` is a sine.
* Harmonic formula (Ctrl+H) sets the harmonics. You write a formula of h, the harmonic's number, for the amplitude. Below it is a second box for the phase. If you leave the phase blank, the phases stay as they are. For example, `1 / h` is a saw, and `if(h % 2 == 1, 1 / h, 0)` is a square.

Both dialogs end with a first frame and a last frame. These start at the first frame and the last, so by default a formula writes the whole table. If you set the last frame past the end of the table, the table gets longer, up to 1024 frames. If you choose a snippet that changes over the frames while both are the same frame, the last frame becomes 64, so that there are frames for it to change over.

### 6.1.1. Snippets

Beside each formula box is a list of snippets. These are ready-made formulas. You can search the list by typing, and Enter puts the snippet in the box. Press Alt+S to jump to the snippets.

The snippets are in groups, from formulas that make a new wave to ones that change the wave that is there: for harmonics, shapes, shapes over the frames, filtering, moving harmonics, phases, and changing over the frames. Up and Down move one snippet at a time. Right jumps to the first snippet of the next group, and Left to the first of the one before. You hear a group's name when you move into it.

A filter table and a shaper table have snippets of their own. A filter table's are responses: low passes, high passes, band passes, combs that ring on the note, vowels and more, written with `r`, the frequency over the cutoff. A shaper table's are curves: clippers, folders, rectifiers and more, written with `u`, the input from -1 to 1. Each one that ends "over the frames" makes a whole table: set the first and last frame, and it fills the frames between, changing along the way.

### 6.1.2. What a formula can use

A formula can use:

* the operators `+ - * / % ^`
* comparisons
* `and`, `or` and `not`
* `if(test, then, otherwise)`
* the usual functions, such as sin, cos, tanh, exp, ln, log2, sqrt, abs, floor, min, max, clamp, lerp, db and more.

To write a range of frames that change along the way, use `frame`, `frames` and `z`. `z` is 0 at the first frame written and 1 at the last.

A formula can also read the table as it is now, with `a`, `p`, `w`, `amp(h)`, `phase(h)` and `wave(x)`. This means a formula can change what is already there, instead of replacing it.

### 6.1.3. A second table

After the snippets is a button called Second table. Press Enter on it to choose another table for your formulas to read: another module's table in the patch, or a wavetable file. The button then says which table you chose.

A formula reads the second table with `a2`, `p2`, `w2`, `amp2(h)`, `phase2(h)` and `wave2(x)`, the same way `a`, `p`, `w`, `amp`, `phase` and `wave` read this one. For example:

* `if(a2 > 0.001, a, 0)` keeps only the harmonics the second table has, like Serum's mask.
* `sqrt(a * a2)` puts each harmonic halfway between the two tables, in decibels.
* `wave2(x + 0.2 * w)` is the second table, phase modulated by this one, like Serum's FM from B.

If you write more frames than the second table has, each frame reads the second table's frame at the same place: halfway through your frames reads halfway through its frames. To read one particular frame, give its number, as in `amp2(h, 3)`.

The last group of snippets, With the second table, has more of these.

Press F1 in a formula box to hear a summary. Formulas you type are remembered until you close the controller.

## 6.2. Arranging frames

* Sort frames (Ctrl+T) puts the frames in order. You can sort by brightness, level, peak, crest, number of harmonics, highest harmonic, odd share, first harmonic, or by a formula. The smallest comes first, unless you check the box for greatest first.
* Duplicate frame (Ctrl+D) copies the frame under the cursor.
* Ctrl+Up and Ctrl+Down move a frame earlier or later.
* Frame count (Ctrl+L) sets how many frames the table has.
* Hear frame (Ctrl+P) moves the oscillator to the frame under the cursor and plays a short C 3.
* Undo (Ctrl+Z) undoes the last change. The editor keeps the last 32 changes.
* Rename (F2) renames the table.

## 6.3. Levels and tone

* Normalize (Ctrl+N) brings the whole table up to full level.
* Normalize each frame (Ctrl+Shift+N) brings every frame up to full level on its own.
* Flatten, in the command palette, removes a tilt in the spectrum. A tilt like this can build up when you resample a table again and again. Flatten asks for:
  * a slope, in dB per octave (-6 by default)
  * an amount, from 0 to 1
  * a width, in octaves
  * whether to change this frame only.

## 6.4. Resampling the patch

Resample patch (Ctrl+R) makes a table from the patch itself. It plays the whole patch on one held key, effects included. Then it cuts the sound into frames, one cycle each, as Serum does.

The dialog has these settings:

* Length. With Tempo sync checked, this is in minims; 2 is one bar, as in Serum. With Tempo sync unchecked, it is in seconds.
* Frames. This is 256 by default.
* Pre-roll seconds. The patch runs in silence for this long before the key goes down. This means a chorus, or anything else that runs freely, is caught partway through. You can type a range, such as 2-8. Then a length is picked at random from that range, and the controller says what it picked.
* Normalize. By default, this brings the whole table to full level with one gain. The frames keep their levels compared with one another, as in Serum's own resampled tables. It can instead bring every frame to its own peak, as Au5 does. It can also be turned off.

Every resample picks new random phases for the patch's unison, as Serum does. So if you resample a table that was already resampled, each pass adds something new.

The dialog remembers your choices until you close the controller.

## 6.5. Files

* Open (Ctrl+O) and Save (Ctrl+S) work with WAV files that other synthesizers can read. Open also reads Surge's .wt files, and a WAV that is one cycle of a wave, of any length, which becomes a table of one frame.
* Cut a recording into frames, in the command palette, makes a table from a recording. Choose a file, then type its pitch, or leave the pitch blank to detect it. Then type the most frames to make. Whatever repeats at a steady rate in the recording becomes a table. It is played at that rate, with key tracking off.
