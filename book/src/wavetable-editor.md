# 6. The wavetable editor

Press Ctrl+Shift+W anywhere in a wavetable oscillator. The editor is a dialog of two lists.

* Frames: one line per frame, each said by its brightness, peak and number of harmonics. A new oscillator's table is one frame, a sine.
* Harmonics: all 1024 harmonics of the frame the cursor is on, each with its number, amplitude and phase. Typed digits find a harmonic by its number.

Enter on a frame goes to its harmonics. Enter on a harmonic opens its amplitude and phase to type. Delete removes a frame, or silences a harmonic.

The commands, on keys and in the palette:

* Wave formula (Ctrl+F): type a formula of x, from 0 to 1 through the cycle, and the frames you choose are written sample by sample. `sin(tau * x)` is a sine.
* Harmonic formula (Ctrl+H): an amplitude formula of h, the harmonic's number, and a phase formula under it; leave the phase blank to keep the phases as they are. `1 / h` is a saw, `if(h % 2 == 1, 1 / h, 0)` a square.
* Both dialogs end with a first and last frame, which start at the frame under the cursor, and have a list of snippets beside the box: ready-made formulas, found by typed letters, which Enter puts in the box. Alt+S jumps to the snippets. A last frame past the end of the table makes it longer, up to 1024 frames.
* Sort frames (Ctrl+T): by brightness, level, peak, crest, number of harmonics, highest harmonic, odd share, first harmonic, or a formula, least first or, with Greatest first checked, greatest.
* Resample patch (Ctrl+R): plays the whole patch, effects included, holding one key, and cuts the result into frames, a cycle to each, as Serum does. Length is in minims with Tempo sync checked, 2 being Serum's bar, or in seconds without it. Frames starts at 256. Pre-roll seconds lets the patch run in silence before the key goes down, so a chorus or anything else running freely is met partway; type a range such as 2-8 and a length is drawn at random from it, and said. Normalize brings the whole table to full scale by one gain, keeping its frames' levels against one another as Serum's own resampled tables do; you can choose each frame instead, bringing every frame to its own peak as Au5 does, or off. Each resample draws its unison's random phases afresh, as Serum does, so doing it again on its own result is fair game: every pass adds something new. The dialog remembers your choices while the controller is open.
* Hear frame (Ctrl+P): moves the oscillator to the frame under the cursor and plays C 3 for a moment, so you can hear it.
* Duplicate frame (Ctrl+D), move frame earlier and later (Ctrl+Up and Ctrl+Down), frame count (Ctrl+L), normalize (Ctrl+N) and normalize each frame (Ctrl+Shift+N), undo (Ctrl+Z, the last 32 changes), rename (F2).
* Flatten, from the palette: takes out a tilt in the spectrum, such as one that creeps in when a table is resampled over and over. It asks a slope in dB an octave (-6 to begin with), an amount from 0 to 1, a width in octaves, and whether to change this frame only.
* Open and save (Ctrl+O and Ctrl+S): wavetables are WAV files that other synthesizers read. Open also takes Surge's .wt files.
* Cut a recording into frames, from the palette: a file and then its pitch, left blank to find it, and the most frames to make. Whatever repeats at a steady rate becomes a table played at that rate with key tracking off.

Formulas may use `+ - * / % ^`, comparisons, `and`, `or`, `not`, `if(test, then, otherwise)`, and the usual functions: sin, cos, tanh, exp, ln, log2, sqrt, abs, floor, min, max, clamp, lerp, db and more. `frame`, `frames` and `z` (0 at the first frame made, 1 at the last) let one formula write a range of frames that change along the way. `a`, `p`, `w`, `amp(h)`, `phase(h)` and `wave(x)` read the table as it is, so a formula can change what is there rather than replace it. F1 in a formula's box reads a summary. The formulas you type are remembered while the controller is open, so a slip doesn't cost you a long one.
