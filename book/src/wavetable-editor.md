# 6. The wavetable editor

Ctrl+Shift+W anywhere in a wavetable oscillator opens the editor, a dialog of two lists.

* Frames: one line per frame, each described by its brightness, peak and number of harmonics. A new oscillator's table is one frame, a sine.
* Harmonics: all 1024 harmonics of the frame under the cursor, each with its number, amplitude and phase. Typed digits find a harmonic by number.

Enter on a frame moves to its harmonics. Enter on a harmonic opens its amplitude and phase for editing. Delete removes a frame, or silences a harmonic.

The commands, on keys and in the palette:

* Wave formula (Ctrl+F): a formula of x, from 0 to 1 through the cycle, which writes the chosen frames sample by sample. `sin(tau * x)` is a sine.
* Harmonic formula (Ctrl+H): an amplitude formula of h, the harmonic's number, and a phase formula beneath it; a blank phase keeps the phases as they are. `1 / h` is a saw, and `if(h % 2 == 1, 1 / h, 0)` a square.
* Both dialogs end with a first and last frame, starting at the frame under the cursor, and have a list of snippets beside the box: ready-made formulas, found by typing, which Enter places in the box. Alt+S jumps to the snippets. A last frame past the end of the table extends it, up to 1024 frames.
* Sort frames (Ctrl+T): by brightness, level, peak, crest, number of harmonics, highest harmonic, odd share, first harmonic, or a formula; least first, or greatest first with that box checked.
* Resample patch (Ctrl+R): plays the whole patch, effects included, on one held key, and cuts the result into frames, one cycle each, as Serum does. Length is in minims with Tempo sync checked (2 being Serum's bar), or in seconds without it. Frames defaults to 256. Pre-roll seconds runs the patch in silence before the key goes down, so a chorus or anything else free-running is met partway; a range such as 2-8 draws a length at random from it, and announces it. Normalize brings the whole table to full scale by one gain, keeping its frames' levels relative to one another as Serum's own resampled tables do; it can instead bring every frame to its own peak, as Au5 does, or be off. Each resample draws its unison's random phases afresh, as Serum does, so resampling a resampled table adds something new on every pass. The dialog remembers its choices while the controller is open.
* Hear frame (Ctrl+P): moves the oscillator to the frame under the cursor and plays C 3 briefly.
* Duplicate frame (Ctrl+D), move frame earlier and later (Ctrl+Up and Ctrl+Down), frame count (Ctrl+L), normalize (Ctrl+N), normalize each frame (Ctrl+Shift+N), undo (Ctrl+Z, the last 32 changes), and rename (F2).
* Flatten, from the palette: removes a tilt in the spectrum, such as one that accumulates when a table is resampled repeatedly. It asks for a slope in dB per octave (-6 by default), an amount from 0 to 1, a width in octaves, and whether to change this frame only.
* Open and save (Ctrl+O and Ctrl+S): wavetables are WAV files that other synthesizers read. Open also accepts Surge's .wt files.
* Cut a recording into frames, from the palette: a file, then its pitch (left blank to detect it), and the most frames to make. Whatever repeats at a steady rate becomes a table, played at that rate with key tracking off.

Formulas may use `+ - * / % ^`, comparisons, `and`, `or`, `not`, `if(test, then, otherwise)`, and the usual functions: sin, cos, tanh, exp, ln, log2, sqrt, abs, floor, min, max, clamp, lerp, db and more. `frame`, `frames` and `z` (0 at the first frame written, 1 at the last) let one formula write a range of frames that change along the way. `a`, `p`, `w`, `amp(h)`, `phase(h)` and `wave(x)` read the table as it stands, so a formula can transform what is there rather than replace it. F1 in a formula's box reads a summary. Typed formulas are remembered while the controller is open.
