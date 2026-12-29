# Wavetables

The crate calmsynth-wavetables, in wavetables/: making and changing wavetables, knowing nothing of patches, modules, or the engine. A `Table` is made from dsp's `Wavetable` (its spectra), changed, and made back into one. It serves the controller's wavetable editor (docs/controller/wavetable-editor.md) and the command line's `table` commands (docs/cli/commands.md, section 6), both through calmsynth-editing's editing/src/tables.rs, which carries out the protocol's table edits on a module's table. The crate also holds the formula language, which the MSEG's curves, the resonator's modes, and the function module use too (section 3.10).

Files: formula.rs (the language), table.rs (the table and its edits), sound.rs (sound cut into frames), wav.rs (a table as a WAV), curve.rs (formulas that are not about a wavetable).

## 1. A table

A wavetable is a row of frames, at most 1024 (dsp's `MOST_FRAMES`). Each frame is one cycle of a wave, 2048 samples (`FRAME`), kept as its spectrum: 1025 bins (`BINS`) as an unscaled forward transform gives them. So a frame is up to 1024 harmonics, each an amplitude and a phase:

    wave(x) = sum over h from 1 to 1024 of a[h] * sin(tau * (h * x + p[h]))
    x from 0 up to 1 through the cycle; tau = 2 pi

* An amplitude of 1 is a sine of full scale. Amplitudes may be anything; a frame's peak may pass 1, and nothing clips inside a table.
* A phase is in cycles, from 0 up to 1: 0 a sine (starting at nothing and rising), 0.25 a cosine, 0.5 a sine upside down. A phase is taken round, 1.25 being 0.25.
* The bin of harmonic h is `-i (N / 2) a e^(2 pi i p)`, N = 2048 (table.rs, `bin_of`, `harmonic_of`).
* The 1024th harmonic, at half the frame, has only its cosine: as a sine it is nothing at every one of the 2048 samples. It reads back with a phase of 0.25 or 0.75, and a phase of 0 gives silence there.
* A harmonic quieter than a millionth of full scale (`SILENT`, 120 dB down) has no phase. A wave formula's arithmetic leaves about a ten-millionth in harmonics a wave does not have; without this rule, a harmonic formula that leaves phases as they were would give such a harmonic the phase of that dust (a saw written over a sine peaked at 1.22 where Gibbs' 1.18 is right).
* What sits under the harmonics, the frame's DC, is bin 0.

Frames and harmonics are numbered from 1 in formulas, the protocol, and everything a player sees; from 0 inside table.rs.

### 1.1. Read as filters and curves

The same tables serve two modules that read a frame otherwise than as a wave (Rory and Claude, 19 October 2026, after Kilohearts' Filter Table and Shaper Table). The editor says their frames in their terms (docs/controller/wavetable-editor.md, section 2.1).

* **The filter table** (engine/src/modules/filters/filter_table.rs, dsp/src/filter_table.rs) reads a frame's amplitudes as a response: harmonic h the gain at h / H times the cutoff, H the cutoff harmonic, 24 by default; amplitude 1 is 0 dB, and phases matter only in its original and raw modes. Harmonics 1 to 1023 are read: the 1024th can only be a cosine (section 1), so a table drawn in sines has nothing there. A 24 dB Butterworth low pass at the cutoff is the harmonic formula `1 / (1 + r ^ 8) ^ 0.5`. Its scan input moves it through its frames by itself, from the note's start, taking that many seconds to reach the last, where it stays; the position adds to where the scan has reached. A per-voice filter table at a scan of 0, as it rests, does not move.
* **The shaper table** (engine/src/modules/distortion/shaper_table.rs, dsp/src/shaper_table.rs) reads a frame's samples as a curve, sample j the output at the input -1 + 2 j / 2048, in a straight line between them and on past the last. A rising line is the sound as it is: the wave formula `u`. A saw made by a harmonic formula falls, so read as a curve it turns the sound over, and has Gibbs' ripple at its ends; a curve is best made by a wave formula of `u`.

## 2. What a table can be made to do

table.rs. Every change reads the table as it was before the change, and changes nothing where it is refused, saying why in words to be spoken (`TableError`).

### 2.1. Formulas

* **Wave formula** (`wave_formula`), frames first to last: each sample of each frame from the formula at its `x`, then transformed. Frames past the table's end are made (any between the end and `first` silent), to at most 1024.
* **Harmonic formula** (`harmonic_formula`): each harmonic's amplitude from one formula, and its phase from a second or as it was; DC is kept.
* Both read the table as it was, make frames past the end, and change nothing where the formula is infinite or not a number anywhere, saying where (section 3.8).
* Both may read a **second table** (`wave_formula_with`, `harmonic_formula_with`; the protocol's `with`, another module's table as it is now or a WAV file's, read as the oscillator reads one), by the names of section 3.4. A formula that reads one with none given is refused: "the formula reads a second table, and none was chosen". This is how Serum's mask (keeping only the harmonics another table has), its merges, and its FM from B are made here (Rory, 1 November 2026).
* `rand` is seeded by the frame (a SplitMix-style mix of the frame's number), then drawn by xorshift, so the same formula makes the same table every time and on every machine.

### 2.2. Frames

* **Sort** (`sort`) by a formula about each frame, least first or greatest first, frames that tie keeping their order (a stable sort), over a range or the whole.
* **Duplicate** a frame (the copy after it), **remove** frames first to last (never the last one left), **move** a frame.
* **Resize** to so many frames, read from the table at as many places evenly spaced, bin for bin in a straight line, as the oscillator reads between frames.
* **Set one harmonic** of one frame.

### 2.3. Measures

`measure` of a frame, for sorting, the editor's lines, and the protocol's `read_table`:

    peak       the furthest the wave goes from nothing, from its samples
    dc         bin 0 over N
    power      sum over h of a[h]^2 / 2 (the 1024th harmonic: a^2)
    rms        sqrt(dc^2 + power)
    crest      peak / rms: 1.41 for a sine
    brightness sum of h * a[h]^2 / 2, over power: 1 for a sine, 3.3 a square,
               4.6 a saw, 0 for silence
    harmonics  how many have amplitude within 60 dB of the loudest
    highest    the highest of those
    odd        the share of power in odd harmonics, 0 to 1

### 2.4. Normalize

`normalize`: the table's highest peak to 1 by one gain, keeping the frames' levels against one another; or each frame's own peak to 1. A silent table is refused.

### 2.5. Undo

The plugin keeps each table as it was before its last 32 changes (plugin/src/editing.rs, `MOST_UNDONE`), a table loaded from a file among them; `undo` puts the latest back. They go with a module that goes and with a patch loaded, cross an activation, and are not saved. There is no redo, and the command line on a file has no undo.

### 2.6. Flatten

`flatten(first, last, slope, amount, width)` brings frames toward a slope in dB an octave, -48 to 48 (-6.02 a saw's, 0 every harmonic alike), taking out a tilt that crept in, as by resampling over and over, and keeping what is finer than the width:

    k = slope / (20 log10 2)                  the slope as a power of h
    for each frame:
        for each harmonic h with a[h] above SILENT:
            r[h] = a[h] / h^k                     its level against the slope
        for each such h:
            level[h] = RMS of r over the harmonics above SILENT from
                       h / 2^(width/2) to h * 2^(width/2)   (width 0: itself)
            gain[h]  = level[h] ^ -amount        amount of the way to the slope, in dB
        scale every gain by sqrt(power before / power after), keeping the frame's power
        a[h] = a[h] * gain[h]

Measured against the slope, not flattened and then tilted, so a table already on the slope is left. Phases and DC stay. A harmonic at `SILENT` or below is rounding and is neither measured nor moved; a silent frame is left. Amount 0 to 1 (0 does nothing), width 0 to 4 octaves; the rests are -6 dB, all the way, half an octave. A frame keeps its power, so flattening leaves it about as loud.

What it is for, by the command line: a saw of 1024 harmonics, brightness 4.57, in 7 unison voices resampled eight times over at 2 minims drifts in mean brightness each pass (5.25, 3.64, 3.15, 2.90, 2.77, 2.68, 2.61, 2.55); flattened after each pass at the rests, it holds at 4.63 to 4.67.

### 2.7. Renaming

`rename` is a table edit, so it is undone as one and counts among the 32. `made_table` gives back the module's own table under the name with the spaces about it taken off; a name of nothing is refused. Tables are not found by name, so two modules' tables may share one. A changed table keeps its name; resampling names it "resampled", slicing names it for the file, and loading a file for the file.

### 2.8. History

wavetables/src/history.rs, `history`; the command line's `table history <module>` or `table history --file <table.wav>` (docs/cli/commands.md, section 6). What a table records of how it was made, read from how each harmonic moves across the frames: a resampled table is a period of a sound to a frame (section 4.1), so the frames are the sound's own time. Made to read a resampled growl's table and match it with a unison and a count of passes, without numpy (CalmSynth-Factory's studies/growl-and-acid.md, section 3). By default the first 8 frames of a table of 64 or more are left out, as a resample's onset is in them; `--frames` says otherwise. Each measure, with c_h(k) the complex value of harmonic h in frame k:

* **Equivalent detune**, cents: a unison of copies at pitch ratios 1 + d_i turns harmonic h by h d_i cycles a frame, so the transform of c_h over the frames, its frequency f in cycles a frame read as cents by 1200 log2(1 + f / h), is the copies' offsets whichever h it is read at. For each h from 12 to 95: c_h under a Hann window, transformed at a quarter of a bin's spacing, its power brought to a sum of 1, and the window's own spread (its variance, 0.58 of a bin squared, in cents at h) taken from its variance. The root mean square over the harmonics, each counted alike, is the equivalent detune; the mean, the centre (a pitch offset of the whole, as a lone copy off pitch). For n copies spaced evenly at one level, the outermost is rms sqrt(3 (n - 1) / (n + 1)) out, which is said for 8.
* **Coherence by band**, for harmonics 8 to 15, 16 to 31, 32 to 63, 64 to 127, 128 to 255: |sum over k and h of c_h(k) conj(c_h(k + 1))| / sum of |c_h(k)| |c_h(k + 1)|. 1 where neighbouring frames are alike, 0 where unrelated.
* **Brightness**, the mean harmonic by power; **odd share**, the odd harmonics' share of the power; **fundamental**, its power against the frame's in dB; each frame by frame and averaged.
* **Lumpiness**, dB: P_h the mean power of harmonic h over the frames; for h from 2 to 128, 10 log10 P_h less the mean of 10 log10 P_j over the j within a quarter octave either side (at least two, and only harmonics within 80 dB of the loudest); the root mean square. Each pass of a resample multiplies each harmonic by the unison's sum there, a random factor fixed by where the copies' phases began, which the upper harmonics average away over the frames and the lower do not, so lumpiness grows with the passes while the detune stays (under a falling 2-bar ramp it converges at 1.155 times a pass's). A saw resampled with fresh phases under a falling 2-bar ramp, eight copies 4 cents out, measured at passes 1 to 6 a mean over three sets of seeds of 0.2, 1.1, 1.5, 2.0, 2.6, and 3.3 dB (each set within 0.4 dB), and the pass nearest is said: "as a saw resampled about 4 times with fresh phases". It is rough: another unison, frame count, or chain lumps otherwise. The same tables' equivalent detune was 2.7 at pass 1 (eight copies evenly within 4 cents at one level would be 2.6) and 3.0 to 3.2 after.
* **Octave bands**: the mean power a harmonic in harmonics 1, 2 to 3, 4 to 7, and on to 512 to 1023, in dB against the fundamental, and the slope fitted through all but the first, dB an octave (-6 a saw's).
* **Steps**: the change from frame k to k + 1, summed over the harmonics; for each period m from 2 to 8, the largest of its m phases' means against the mean. A table whose frames were held for m, as when a pass read the table before it at 1 / m of a frame a period, puts all its change at one phase, m times the mean; so the period said is the one whose largest phase is the most times the mean (and twice the rest), the shortest where two are within a tenth.
* **Wobble**, for harmonics 2 to 3, 4 to 7, and on to 64 to 127, from each harmonic's level L_h(k) in dB (held to 120 dB under the table's loudest) and phase; each band's harmonics within 80 dB of the loudest, each counted by its share of the band's mean power. The **depth** is L_h's standard deviation over the frames; the **step**, the mean of |L_h(k + 1) - L_h(k)|; the **phase step**, the mean of |t_k - t| in radians, t_k the phase's turn from frame k to k + 1 the shortest way round and t its mean, the steady drift; the **rate**, the centroid of the power spectrum of L_h less its mean under a Hann window, transformed over the frames, in cycles per 256 frames (a still harmonic left out); and the **neighbours**, the mean correlation of each heard harmonic's L_h with the next heard one's in the band (so an odd-only table pairs its odd harmonics), a harmonic that does not move left out. A unison sums copies whose phases at harmonic h are h times their starting phases, unrelated from one harmonic to the next, so its harmonics flicker alone, near 0; a chorus sums copies delayed by milliseconds, a comb whose notches are spaced several harmonics apart at a resample's F0, so a notch sliding as the delays swing takes neighbours down together, 0.6 to 0.8. The low harmonics of a chorus-made table stay nearly still, a delay moving their phase little; a unison's wobble there with where the copies' phases began. The steps and rate follow the chorus's rate. Four resampled growls of one pack (CalmSynth-Factory's studies/growl-and-acid.md, section 3.5) correlated 0.63 to 0.81 at harmonics 32 to 63, a table made by a unison of 8 with fresh phases 0.09.
* **Wobble distance** (`--against`), between two tables: over the bands from harmonic 4 to 127, the squares of the natural log of the ratio of each of the depth, step, phase step, and rate (each held to at least 0.001), and four times the square of the difference of the neighbours, summed in a band; the root of their mean over the bands. The growls' tables stood 0.37 to 0.93 from each other, the unison-made table 1.4 to 1.8 from them, and the unison effect at 0.09 Hz, 19.7 ms, and 7 copies, resampled four times, 0.39 from preset A's. In the tests, a model of Hyper's seven copies resampled (0.43 periods deep, about a cycle a table) stands over 1.2 from eight unison copies 4 cents out at random phases, and two such unisons under 0.5 apart.

## 3. The formula language

formula.rs: arithmetic read by recursive descent into a small tree, worked out against a scope that table.rs or curve.rs provides. Every function is libm's, so a formula gives the same table on every machine.

### 3.1. Numbers and arithmetic

Numbers as usual, `2`, `0.5`, `.5`, `1e-3`. Letters may be of either case. `+ - * / % ^` and brackets. Powers first, then `* / %` left to right, then `+ -` left to right, with three things to know:

* A power binds tighter than a minus before it: `-2 ^ 2` is -4; `(-2) ^ 2` is 4.
* Powers stack from the right: `2 ^ 3 ^ 2` is 2^9, 512.
* A remainder is the floor's, never negative for a positive divisor: `-7 % 4` is 1.

Multiplying must be written: `2x` is refused, "the formula makes sense as far as "x"".

### 3.2. Comparisons and logic

`< > <= >= == !=`, with `=` the same as `==`, each 1 where it holds and 0 where it does not; `and`, `or`, `not`; anything not 0 is true. `if(test, then, otherwise)` works out only the side it gives, so `if(x == 0, 1, sin(x) / x)` is safe.

### 3.3. Functions

Values in brackets after the name, separated by commas:

    sin cos tan (v)            radians: a sine through the cycle is sin(tau * x)
    asin acos atan (v), atan2(y, x)
    sinh cosh tanh (v)         tanh is a soft clipper
    exp ln log2 log10 (v)      there is no log: ask for ln, log2, or log10
    sqrt(v), pow(a, b)         pow as a ^ b
    abs sign floor ceil round frac (v)
    mod(a, b)                  as a % b
    min max (a, b, ...)        two or more
    clamp(v, low, high), lerp(a, b, t)
    if(test, then, otherwise)
    db(v)                      the gain of v decibels: db(-6) is 0.501, db(-20) 0.1

There is no `log`, because mathematicians and engineers mean different things by it.

### 3.4. Names

What a formula may name depends on what it is about (`About`):

* **Wave formula**: `x`, the sample's place in the cycle, from 0 up to but not reaching 1; `u`, the same as a shaper table reads it, the input from -1 to 1, 2 x - 1, so a curve is `tanh(3 * u)`; `w`, the wave there now; `wave(x)` and `wave(x, f)`, the wave anywhere in the cycle of this frame or frame f, read between samples as the oscillator reads, a place beyond 1 or below 0 going round.
* **Harmonic formula**: `h`, the harmonic's number, 1 to 1024; `r`, the harmonic over the cutoff as a filter table reads it at its usual cutoff harmonic, h / 24, so a 24 dB low pass is `1 / (1 + r ^ 8) ^ 0.5`; `a`, its amplitude now; `p`, its phase now, in cycles.
* **Sort formula**, about a frame: `peak rms crest brightness harmonics highest dc odd` (section 2.3).
* **Wave and harmonic formulas** also: `frame`, the frame being made, from 1; `frames`, how many the table will have; `z`, how far through the frames being made this one is, 0 at the first to 1 at the last, and 0 where there is one.
* **Sort formulas** also have `frame` and `frames`, but not `z`.
* **Every wavetable formula**: `amp(h)`, `phase(h)`, `amp(h, f)`, `phase(h, f)`, any harmonic of this frame or frame f as it was before the formula changed anything (a harmonic below 1 or above 1024 is nothing); `rand`, a number from -1 to 1 drawn afresh each time it is met; `pi`, `tau`, `e`.
* **Wave and harmonic formulas, with a second table**: `wave2(x)`, `amp2(h)`, `phase2(h)`, and `w2`, `a2`, `p2`, the second table as `wave`, `amp`, `phase`, `w`, `a`, and `p` read this one. Its frame is the one as far through its frames as this one is through those being made, round(z (frames2 - 1)), so that a second table of 64 frames spreads across 256 being made, and one of a single frame is that frame throughout; or the frame numbered, `amp2(h, f)`. `wave2` is a wave formula's alone; none of them is a sort's or anything not about a table. Without a second table they are refused when the table is made, not when the formula is read, so a formula can be typed before one is chosen.

### 3.5. Four rules that explain most surprises

1. **A formula reads the table as it was.** `w a p amp phase wave` give what was there before the formula began, for every frame, so `amp(h - 1)` moves every harmonic up one place cleanly, and none picks up one already moved.
2. **A formula must give a number everywhere.** Infinity or no number anywhere, as `1 / x` at x 0, is refused with the place said, and the table is left untouched.
3. **`rand` is the same every time,** drawn from the frame's number, though each frame and each harmonic gets its own draw.
4. **A harmonic formula does not touch DC.** What a wave formula left the wave sitting on stays; take it away with a wave formula, `w - 0.3183` for a half-rectified sine.

### 3.6. Harmonic formulas

The kind to reach for first: written this way a wave has exactly the harmonics asked for. With a phase formula of `0`, at full scale:

    sine         h == 1
    saw          2 / (pi * h)                         falls from 1 to -1; -2 / (pi * h) rises
    square       if(h % 2 == 1, 4 / (pi * h), 0)
    triangle     if(h % 2 == 1, 8 / (pi * h) ^ 2 * (-1) ^ ((h - 1) / 2), 0)
    pulse        4 / (pi * h) * sin(pi * h * 0.25), phase 0.25, for a quarter width

The band-limited saw and square overshoot their jumps to a peak of 1.18: Gibbs' ripple, what a jump of 1024 harmonics is. `h % 2 == 1` alone is the square's harmonics at full level, which is two spikes a cycle, not a square.

Changing what is there, with the phase formula blank:

    halve the level                         a / 2
    keep the first 32 harmonics             if(h <= 32, a, 0)
    take out the even harmonics             if(h % 2 == 1, a, 0)
    take out the fundamental                if(h == 1, 0, a)
    every fourth from the third             if(h % 4 == 3, a, 0)
    dull by 6 dB an octave                  a * db(-6 * log2(h))
    a formant at 650 Hz, 150 Hz wide,
        for a note at 110 Hz                a * (1 + 4 * exp(-((h * 110 - 650) / 150) ^ 2))
    scatter the amplitudes by half          a * (1 + 0.5 * rand)
    every harmonic three places up          amp(h - 3), phase phase(h - 3)
    everything an octave up                 if(h % 2 == 0, amp(h / 2), 0), phase phase(h / 2)

Moving every harmonic up by the same number of places is a frequency shift: the spacing stays and the ratios go. A table has no pitch, so a formant in hertz needs the pitch said, as `h * 110`.

**Phases** change the shape and so the peak, not which harmonics or how loud: the same harmonics can stack into a spike or spread through the cycle, which matters when the wave meets a distortion, a compressor, or full scale. 64 harmonics at an eighth each (rms 0.707 every time), measured:

    phase 0                           peak 5.84, crest 18.3 dB, a click
    phase rand                        peak 2.18, crest 9.8 dB, noise-like
    phase -h * (h - 1) / (2 * 64)     peak 1.34, crest 5.6 dB, a sweep (Schroeder's rule)

To change phases and keep the amplitudes, give `a` as the amplitude formula.

### 3.7. Wave formulas

The natural kind where the shape is easier to say than its harmonics: `sin(tau * x)`; `max(sin(tau * x), 0)`; `abs(sin(tau * x))`; `tanh(4 * sin(tau * x))`; FM, `sin(tau * x + 2 * sin(tau * 3 * x))`; noise, `rand`. Changing the wave there: `-w`, `tanh(3 * w)`, `clamp(w, -0.5, 0.5)`, a fold `sin(pi / 2 * 3 * w)`, backwards `wave(1 - x)`, an octave up `wave(2 * x)`, phase distortion `wave(x ^ 2)`, sync `wave(2.5 * x)`.

The caution: a frame holds 1024 harmonics. A wave with a jump, `1 - 2 * x` or `if(x < 0.5, 1, -1)`, has harmonics without end, and those past the 1024th fold back onto lower ones, slightly out of place. Measured, `1 - 2 * x` gives the saw's amplitudes to four figures (0.6366, 0.3183, 0.2122), with the third and later harmonics a thousandth of a cycle off their phase. For shapes with jumps or corners the harmonic formula is exact and the wave formula an approximation; distortions such as `tanh(40 * w)` make harder corners and fold more.

### 3.8. Formulas over many frames

Over a range, the formula is worked out for each frame with `frame` and `z` saying which; `z` makes the same formula serve 8 frames or 256:

    a saw dulling toward a sine        harmonic  1 / h ^ (1 + 2 * z)
    a pulse opening 5 percent to square harmonic 4 / (pi * h) * sin(pi * h * (0.05 + 0.45 * z)), phase 0.25
    one harmonic a frame, climbing     harmonic  h == frame
    a low pass closing                 harmonic  if(h <= 1 + 63 * (1 - z), a, 0)
    FM growing                         wave      sin(tau * x + 4 * z * sin(tau * 2 * x))
    first frame to last, evenly        harmonic  lerp(amp(h, 1), amp(h, frames), z), phase phase(h, 1)
    a sync sweep of the first frame    wave      wave(x * (1 + 3 * z), 1)

The oscillator already slides between neighbouring frames harmonic by harmonic in a straight line, so two frames are a plain morph; the last two rows matter only when the frames between are to be edited.

Sort formulas: `brightness` (dull to bright), `rms`, `amp(1)`, `amp(2) / max(amp(1), 0.000001)` (the `max` keeps it a number for a frame with no first harmonic), `-odd` (hollow to full), `-frame` (back to front), `rand` (a shuffle, the same each time).

### 3.9. Refusals

Every refusal is in words to be spoken, and changes nothing:

    there is no q in a wave formula; it has x, u, w, frame, frames, z, w2, and the numbers pi, tau, and e
    there is no function called log
    sin wants its values in brackets after it
    max takes 2 values or more, and 1 was given
    the formula makes sense as far as "x"           everything before was understood
    the formula ends where a value is wanted        as 1 +
    a value is wanted at "* 3"                      two signs in a row
    a bracket is not closed
    the formula is not a number at x 0, in frame 1
    the formula is not a number at harmonic 3, in frame 1
    in the phase formula, ...
    a table has at most 1024 frames

The snippets beside the editor's boxes (docs/controller/dialogs.md, section 8) are the wave and harmonic formulas of sections 3.6 to 3.8 and more, in groups that go from new waves to changes of what is there, each list ending with what reads the second table. For harmonics, 50: the shapes (the classic waves, the saw falling with phases 0 and rising with phases 0.5, a pulse, an impulse, a saw with its even harmonics a third as loud, a buzz of 16 equal harmonics in cosine phase, the organ's 888 registration of drawbars, whose 16, 5 1/3, and 8 foot are harmonics 1, 3, and 2, the octaves alone, and a formant); shapes over the frames (a saw dulling, a pulse opening, one harmonic to a frame, a saw built a harmonic a frame, a formant sweeping, a square to a saw, a random spectrum to each frame); filtering (the changes above, odd harmonics louder, notches every sixth harmonic, smoothing over neighbours); moving harmonics (up three, an octave up, an octave down, which keeps the even ones, the first 64 turned upside down); three that set phases alone, zero, random, and Schroeder's; changes over the frames; and with the second table, its mask and its opposite, the two met halfway in decibels (`sqrt(a * a2)`, the geometric mean, which lies halfway in dB where `lerp(a, a2, 0.5)` lies within 6 dB of the louder), its amplitudes or its phases or both, and morphs to it in amplitude and in decibels. For waves, 44: shapes drawn as formulas (the naive saws, square, pulse, and triangle, whose jumps, sampled, fold the harmonics past the table's back onto those below: the low harmonics are within a percent of the true saw's 2 / (pi h), and the highest, near half the frame's 2048 samples, far from it; a crushed sine; FM; the CZ resonance and phase-distortion saw), shapes over the frames (a narrowing pulse, a sine squaring up, a hard-sync sweep, FM growing or at the frame's ratio, sine to triangle), shaping what is there, moving through the cycle (among them two that teach symmetry: a wave whose second half is its first upside down has odd harmonics alone, and one the same backwards as forwards has only cosines), changes over the frames, and with the second table: mixed, ring modulated, each phase-modulating the other (`wave2(x + 0.2 * w)` is Serum's FM from B), the louder at each sample, and a morph. Each snippet that makes a wave gives the phase formula it needs (`0`, `0.5` for the rising saw, or `0.25` for the pulse, impulse, and buzz); one that changes what is there leaves the phase blank; one that moves harmonics moves their phases.

A filter table's harmonics dialog offers 56 responses of `r` in place of the harmonics' list (Rory and Claude, 19 October 2026), and a shaper table's wave dialog 33 curves of `u` in place of the waves'; the factory tables are those among them over the frames, so a table is any number of frames. None gives a phase: a response's phase is heard only in original phase, and a curve has none.

* **Responses**: Butterworth low and high passes (`1 / sqrt(1 + r ^ 2n)`); 2-pole ones with a peak of Q 4, 12 dB; band passes of Q 8 and 1, `(r / Q) / sqrt((1 - r ^ 2) ^ 2 + (r / Q) ^ 2)`; a notch; bells, shelves, and tilts in dB; brickwalls; a telephone band. Combs are a feedback comb's magnitude brought to 0 dB at its teeth, `(1 - g) / sqrt(1 + g ^ 2 - 2 g cos(tau s))`, g 0.8 (0.97 for the glassy one), the teeth at every whole s: s is r for teeth on the harmonics, r / 2 with the sign turned for the odd ones alone, log2(r) for octaves, and for inharmonic teeth r warped so that the modes fall on whole numbers: a stiff string's `n sqrt(1 + B n ^ 2)` solved for n, a free bar's `((2 n + 1) / 3) ^ 2` as `(3 sqrt(r) - 1) / 2`, a bell's `n ^ 1.5` as `r ^ (2 / 3)`, the last two under a high pass at 0.6 so their tooth at s = 0 is not heard. A comb times a low or band pass is the combination. The vowels are three formants, each `L / sqrt(1 + ((r - F) / B) ^ 2)`, F in kilohertz with the cutoff at 1 kHz (ah 730, 1090, 2440 Hz; ee 270, 2290, 3010; oo 300, 870, 2240; Peterson and Barney's men's); over the frames they move ah, eh, ee, oh, oo, each formant's frequency the sum of `clamp(4 z - i, 0, 1)` steps, which is the straight line through the five with no `if`. The changes of what is there: mirroring about the cutoff, `amp(576 / h)`, r becoming 1 / r, which turns a low pass to the high pass of the same shape (amp rounds, so the top of the mirror is in steps); every slope doubled, `a ^ 2`, or halved; a comb or a peak added. Over the frames: a peak growing, a slope steepening, a low pass through band pass to high pass (`r ^ 2z` over the 2-pole's denominator), a brickwall closing, a tilt, a band pass sweeping four octaves, a phaser's notches (eight first-order all-passes beside the dry sound, `abs(cos(8 atan(r / c)))`, four notches), a comb's feedback rising, its teeth sliding half a harmonic, stretching from harmonic to bell-like, and a band pass with a comb in it sweeping. With the second table: times its gains, its gains alone, halfway in decibels, and a morph to it in decibels.
* **Curves**: clippers, each reaching full scale at full input (`tanh(k u) / tanh(k)`, the cubic `1.5 u - 0.5 u ^ 3`, the arctangent, `3 u / (1 + 2 abs(u))`, a hard clip); a tube's asymmetry, `tanh(2 u + 0.5 u ^ 2) / tanh(2.5)`, whose square term gives the even harmonics; rectifiers, full-wave an octave up; sine and triangle folds; crushing; powers that squash or expand; a class B amplifier's dead zone; Chebyshev's polynomials, `cos(n acos(u))`, which turn a sine at full scale into its nth harmonic alone, and mixed, into any spectrum, duller as the sine is quieter; and two for a saw put in, which being a ramp plays the curve as a wave: Casio's phase distortion, `-cos(pi x')` with x' bent at a knee, and their resonance, a sine at five times windowed by the falling saw. Over the frames: Chebyshev's first to the frames'th, soft to hard, folding more, crushing to fewer levels, asymmetry growing, rectifying, a dead zone opening, and a sine bending to the CZ saw. With the second table: one curve after the other either way, `wave2((w + 1) / 2)` being this curve and then the second's, the two averaged, and a morph.

### 3.10. Formulas not about a wavetable

The same language, with `pi tau e`, `rand`, and every function but `wave`, `amp`, and `phase`, there being no table, and one name or two of its own (curve.rs):

* an MSEG segment's curve, of `t` from 0 to 1, worked out at 1025 places (engine/src/modules/oscillators/mseg.rs);
* a resonator's ratio and level formulas, of `n`, the mode's number from 1, worked out for all 1024 modes there could be (engine/src/modules/filters/resonator.rs);
* a function module's formula, of `x` and of `m`, its own value a sample before, as a table over -1 to 1 or as a program run a sample at a time (`calmsynth_dsp::program`), a formula with `rand` being always a table (engine/src/modules/logic/function.rs).

Their `rand` draws are seeded, so a patch sounds the same on every machine and every load.

## 4. Sound into frames

sound.rs. A frame is one period of a sound, read at 2048 places evenly spaced through it (`frames_from_sound`). A period is seldom a whole number of samples, so each place falls between samples and is read by a windowed sinc:

    sinc of 32 crossings either side, under a Kaiser window of beta 12, tabulated
    (what the window passes of anything else is 118 dB down; the top eighth of
     the band, above 21 kHz at 48 kHz, is read a little wrong for it)
    where a period is longer than a frame, the sinc is stretched to match,
    so what the frame cannot hold is left out and does not fold back

A frame need not start where a period does: each sample of the frame is read where the sound's phase, counted in periods from its start, is that sample's place in the cycle. So every frame of a steady sound is the same wave in the same phase wherever it was cut, and the frames of a moving sound line up as closely as the sound does. Past its two ends the sound is carried on turned about its last sample, since silence there is a step whose ring put every harmonic into the first frame 70 dB down. Harmonics above half the sound's rate are left out. A period is found by YIN on the middle of the sound (`find_period`).

### 4.1. Resampling the patch

editing/src/tables.rs, `resampled`, as Serum resamples (serum-notes/serum-resample.md): one key held, played at a rate where its period is exactly a frame, so that frame n is period n of the sound, nothing read between samples. The length asked says the key and the tempo (`resample_at`):

    in minims (tempo sync):  key F0, MIDI 17, 21.83 Hz
                             rate = 2048 * f(F0) = 44701 Hz
                             seconds = frames / f(F0)        11.73 for 256 frames
                             tempo = 60 * 2 * minims / seconds   20.46 for 2 minims of 256
    in seconds:              key = round(69 + 12 log2((frames / seconds) / 440))
                             rate = 2048 * f(key)
                             tempo = the host's

So 2 minims is Serum's bar, and what is synced to the tempo (docs/engine/tempo.md) goes through that bar whatever the host's tempo; in seconds, the length is the key's, within 3 percent of what is asked (256 frames last 11.73 s at F0, 7.83 at C1, 3.91 at C2, 1.96 at C3), and the host's tempo is kept. A length in seconds is refused past the keys there are or past a rate of 768 kHz, beyond which a reverb's or delay's memory, made for the rate, grows past reason: "a resample of 256 frames lasts from 0.692 to 31.3 seconds". However many seconds, the patch is played for frames * 2048 samples, so the cost is the same.

Then, on an engine of its own at that rate, with the instance's macros (`Surroundings`: its rate, macros, and tempo, or 48 kHz, none, and 120 for a patch in a file), in blocks of 512:

1. The tempo, and optionally a pre-roll, 0 to 60 seconds of the patch running in silence before the key goes down, so that what runs freely, such as a chorus after the voice sum, is met where it has got to (for resampling through a chorus as Serum resamples through Hyper).
2. The key pressed at the start and held, at the velocity given (0.8 from the controller), for frames * 2048 samples. The latency is played and left out, as a host leaves it.
3. The left channel, as Serum takes it.
4. Frame n is samples 2048 n to 2048 n + 2047, as they are (`frames_in_order`): the sound as it was, period by period, every harmonic to the 1024th.
5. Brought to full scale as asked: the whole table to a peak of 1 by one gain, which a resample starts with, the frames' levels against one another kept, as the tables of Serum's resampled presets keep them (their frames' peaks run 0.5 to 1 with the highest at exactly 1), so a resample of a resample neither fades nor grows; each frame to its own peak of 1, as Au5's hypergrowl normalizes each frame after resampling, which also takes out one pass's swells of level; or not at all, at the patch's own level, as Serum leaves it. Named "resampled".

The engine is given a time seed, as a plugin's is from the clock as it starts (engine/src/modules/core/note.rs): the one asked, or one drawn from the clock. So what draws by time (a wavetable oscillator's random phases, by time to begin with; the note's random values) draws afresh each resample, as Serum's unison does; a resample given the same seed again plays the same.

A patch that plays nothing leaves the table as it was, "the patch played nothing, so the table is as it was". The patch is played at a rate that is not the instance's, so what leans on the rate, a one-sample cycle, sounds as at that rate; Serum's does the same.

### 4.2. Slicing a recording

`sliced`. Reads a WAV and takes the mean of all its channels; takes its period from a pitch said in hertz or found between 15 and 2000 Hz; and makes a frame of every whole period, or as many evenly spaced as asked (256 by default) where there are more. The table is named for the file and is not brought to full scale (normalize is one more command). Refused: a frequency above half the file's rate, a sound shorter than a period, no period found ("say its frequency in hertz").

### 4.3. Importing for a filter or shaper table

`imported` (editing/src/tables.rs), the table edit `Import`, a filter table's or a shaper table's alone (Rory and Claude, 19 October 2026). The file's channels are taken together, as slicing takes them, and cut one of three ways into at most so many frames, 256 from the controller:

* **By time**: a frame to every 2048 samples, or so many evenly spaced, as `frames_from_sound` reads a period of exactly 2048. Harmonic h of a frame is h rate / 2048 of the file's rate, 23.4 Hz at 48 kHz, whatever the sound: a snapshot of its spectrum, the voice's pitch and all.
* **By pitch**: as slicing (section 4.2), harmonic h the sound's h-th: cleanest for a held note.
* **Envelope**, a filter table's alone: `sound::envelopes`, as many slices as asked (256 from the controller), centred evenly from half a window after the start to half one before the end (`slice_centres`) so that no window hangs over the file's edge, overlapping where the file is short: the window, 1024, 2048, or 4096 samples (1024 from the controller and the command line, 4096 where a request leaves it out), under a Hann window in the middle of a transform of 4096, its log spectrum smoothed by keeping the cepstrum below 2 ms (`LIFTER_SECONDS`) under a half-cosine taper, read at harmonic h's frequency, h rate / 2048, with no phase. The voice's harmonics, a pitch up to 500 Hz, are smoothed into the formants they sit on, so speech and a moving melody give the vowels alone. Tested in sound.rs: a formant stands 12 dB over 4 kHz, the envelope between two harmonics is within 3 dB of on one, and two pitches over one formant give envelopes within 3 dB.

* **True envelope**, a filter table's alone: as the envelope, but each slice's true envelope (Röbel and Rodet, DAFx 2005), which rests on the harmonics' peaks rather than averaging the gaps between them in. Each slice's pitch is found (YIN, 60 to 1000 Hz); the lifter is half its period and the start its spectrum with each valley filled from the greatest within half a harmonic's gap, smoothed (2 ms and 150 Hz where there is no pitch); then, until the curve is within 2 dB of every peak, at most 80 passes, the spectrum is lifted to the curve wherever it is below, aimed 16 times its shortfall past each peak it is under, and smoothed again. At 16 a voice converges in a pass or two and lies within half a dB of its peaks and of the dips between its formants (a voice at "ee": 300 Hz, 1 kHz, 2.25, 3, and 5 kHz); lifted plainly, 1 times, it climbed 0.03 dB a pass, stopped 4 dB short after 80, and filled the dips 13 dB. The plain envelope, by contrast, put that voice's first formant 6 dB under its second where it is 7 dB over. Its level moves 2.5 dB between a voice at 120 Hz and one at 180 over one formant, against the plain envelope's 8.4. On Rory's carrier of combed noise and a saw, with the gliding voice, the movement of the ee band over the ah band was followed within 2.9 dB by either, and of the first formant over the second within 3.2 dB by the true envelope against 4.5 by the plain.

The window, not the count of frames, sets how quickly the envelopes follow the sound: a slice hears all of its window, so a consonant is smeared across it however close the slices, and more than about four slices to a window add nothing to hear (a 2.5-second file at 2048 samples wants about 200). On Rory's chopped vocal (spectralmorph.wav, 2.47 s at 44.1 kHz) through his patch, 256 frames of the true envelope, a triad: the output's level followed the vocal's at a correlation of 0.90 with no lead at 1024 samples, 0.87 leading 5 ms at 2048, and 0.79 leading 10 ms at 4096; its noisiness from 2 to 10 kHz followed the vocal's at 0.92, 0.83, and 0.63.

A filter table's frames also carry their voicing (`sound::voicing`, 1 less twice the depth of YIN's best dip, held from 0 to 1, read over the window or 2048 samples, whichever is longer), each in its DC, which a response does not use: the filter table gives it out at its position as its voiced output (dsp/src/filter_table.rs, `Responses::voiced_at`), and its raw kernels leave the DC out. Connected to a crossfade from noise to a pitched carrier, the carrier sings on vowels and hisses on consonants, as a classic vocoder's does: on Rory's vocal at 1024 samples, the level followed at 0.93 and the noisiness at 0.93, against 0.90 and 0.92 without.

A filter table's is then brought so its loudest harmonic is 1, 0 dB; a shaper table's so its highest peak is 1. The command `after_import` follows it from the controller and the command line's `--line-up` and `--play-through`: the cutoff harmonic set to 1 and the cutoff to harmonic 1's frequency, rate / 2048 or the pitch, so each gain falls where it was recorded; and an MSEG, one point at 0 lasting the file and one at 1, a oneshot with no key tracking, modulating the position from 0 to 1, per voice where the module is per voice and for all voices where it is for all. Measured on a voice gliding from "ah" through "ee" to "oo" over 2 seconds, its pitch from 110 to 160 Hz, as envelopes on a C major triad of saws: the energy at 2 to 2.6 kHz over that at 0.8 to 1.3 kHz went -4, +4, +11, +15, +10, +2, and -2 dB through it, against the voice's own -1 to +19 and back, and the triad's alone between -4 and -8 throughout.

### 4.4. Slow edits

An edit that plays the patch or reads a file (resample, slice, import, load; `is_slow`) is made in the plugin from a copy of the patch with the plugin's lock let go, so the host's main thread never waits on it, and only the table is put in, whatever else changed meanwhile (docs/plugin/clap.md, section 8).

## 5. A table as a file

wav.rs, `to_wav`: one channel of 32-bit floats, frame after frame, each 2048 samples, at a nominal 44.1 kHz, with the `clm ` chunk Serum writes, "<!>2048 10000000 wavetable (calmsynth)". dsp's reader (dsp/src/files.rs) reads it back, as it reads Serum's and Surge's .wav and .wt files (engine/src/modules/oscillators/wavetable.rs).

### 5.1. Single cycles

A WAV that cannot be cut into frames is read as one cycle of a wave, a table of one frame (`Wavetable::from_cycle`; Rory, 8 December 2026, for the Adventure Kid cycles of 600 samples). That is where the frame length the file's metadata gives, or 2048 with none, is not a power of two from 2 to 4096 or is more than the file holds. The cycle is the `smpl` chunk's first loop where there is one inside the file, and the whole file otherwise; the first channel, as for any table. It may be 2 to 65536 samples.

    for h from 0 to min(n / 2, 1024), n the cycle's length:
        bin[h] = (2048 / n) * sum over j of x[j] * e^(-i tau h j / n)
    a harmonic at exactly n / 2 is halved, and the 1024th of a longer cycle doubled,
    each being a cosine alone (section 1)

This is the one wave through the samples with no harmonic above half their number, so nothing is lost or added: a cycle of 600 samples has 300 harmonics and keeps them all. A cycle has no pitch, and the file's rate and root key are not read. A cycle longer than 2048 loses its harmonics past the 1024th. Of 4,614 files in Rory's collection (4,561 of 600 samples, the rest 161 to 1,350), all read but a noise sample of 226,800. The protocol's `save_table` writes it.

## 6. Tests

* wavetables, the crate's own: a formula's arithmetic in the order of mathematics, its names by what it is about, comparisons and an `if` that works out one side, and every refusal in its words; a sine written as a wave is one harmonic at no phase, a square written as harmonics is pi / 4 where it is high; a harmonic set reads back and plays; a harmonic that is only rounding has no phase to keep; a range made with the frame in the formula, the table growing; a formula reading the table as it was; what is not a number refused with nothing changed; `rand` the same table every time; frames measured, sorted stably, copied, moved, removed, resized as the oscillator reads, normalized; the highest harmonic's cosine alone; every frame of a steady sound cut from anywhere is its period in the same phase to 2e-5, the frames at the sound's ends as clean as the rest, a period longer than a frame, a period found between samples and none in noise; a table written as a WAV reading back; flattening (`flattening_brings_a_tilted_saw_to_the_slope_and_keeps_its_power_and_phases`, to a thousandth of a dB at width 0 and half a dB at half an octave, its power to a millionth; `flattening_keeps_what_is_finer_than_its_width_and_does_nothing_at_no_amount`, a comb's holes kept to 2 percent; `flattening_refuses_what_it_cannot_do`); a table's history (`a_still_saw_has_no_detune_full_coherence_and_falls_six_db_an_octave`; `two_copies_apart_read_as_their_detune_and_one_off_pitch_as_a_centre`, 5 cents either way read within 0.25, eight copies evenly within 4 cents within 0.3 of their root mean square; `an_odd_table_is_all_odd_and_steps_are_found`, frames held for four found as steps of four; `lumps_in_the_mean_spectrum_are_measured`; `a_chorus_slides_broad_shapes_where_a_unison_flickers_harmonics_alone`, a model of Hyper's seven copies resampled correlating over 0.6 between neighbours at harmonics 16 to 127 and eight unison copies at random phases within 0.2 of 0, the chorus twice as fast stepping further in level and phase and wobbling faster at harmonics 64 to 127, and the distance 0 from itself, under 0.5 between two unisons, and over 1.2 from chorus to unison; `a_still_table_does_not_wobble`). cli/src/table.rs: the neighbours worded by their correlation, and a still table's wobble said as nothing moving.
* testing/tests/tables.rs, through the protocol: a formula's frames read back as far as the last harmonic that sounds; every refusal changing nothing; a patch that is only its table resamples to its table, in minims and in seconds and left at its own level, whatever the host's rate, every frame the table's three harmonics in their phases with nothing else within 100 dB; a synced sine of a bar on the voices' level is one cycle across a resample of 2 minims, and unsynced is not; a length past the keys there are refused in words; a table saved to a file and cut back into its frames, with its pitch said and found; a table renamed is the very table under its new name, kept by a patch saved, a name of nothing refused; each resample draws its own random phases by time, the same again for the same seed and the same whatever the seed by note (`each_resample_draws_its_own_random_phases`); a resample asked without a normalizing brings the whole table to its peak; a resample of two copies 5 cents either way reads as 5 cents within 0.3 by `table history`, and a second pass lumps it more than the first (`a_tables_history_reads_its_unison_and_passes`).
* plugin/src/editing.rs: each change kept and undone in turn; a refusal keeping nothing; a module gone taking its undo with it; a rename shown and undone.
* testing/tests/snippets.rs: every snippet taken by the language on one frame, on frames that are there, and past the table's end, the responses on a filter table and the curves on a shaper table, every gain and point a number; the responses where their names put them (the Butterworth at -3 dB at the cutoff and 48 dB two octaves past, Q 4's 12 dB, the narrow band pass, the notch, the bell's 6 dB half an octave off, the comb's teeth at 0 dB and troughs at -19.1, the odd comb, the bar's three modes, the mirror, ah's first formant) and moving as named over the frames (a steepening slope, the band pass's loudest harmonic 6, 12, 24, 48, 96, the vowels' first formants, the comb's troughs deepening as its teeth stay); the clippers through nothing to full scale and above the straight line, the rectifier, the triangle fold, Chebyshev's third at a half and the frames' first to sixth, the crushing on its grid; the classic waves are what they are named (the saw and square at Gibbs' 1.18 with brightness 4.6 and 3.3 and odd shares of three quarters and all; the triangle at full scale with no ripple; the quarter pulse at the level of sqrt(3/4); the impulse one sample at full scale with its highest harmonic the 1024th); the climbing harmonic, the sync sweep (once in the cycle at the first frame, four times at the last), and the dulling saw. A triangle written with a comparison as a factor in place of its `if` was refused there ("the formula is not a number at harmonic 2", -1 to a power that is not whole being no number), which is why it uses `if`.

## 7. Open

* Not built: taking out what sits under the harmonics as a command; setting a wave's samples one at a time; formants given in hertz; a table for each side of a stereo sound; resampling a phrase or a MIDI file rather than one held note; lining up the phases of frames whose pitch drifted.
* A frame played very low, with nearly all 1024 harmonics in use, loses some of its top in the oscillator, which reads its wave by a cubic through four samples, a low pass near half the frame: about 3.5 dB at the 512th harmonic and 10 dB at the 820th. At ordinary pitches a wave keeps far fewer harmonics and nothing is lost. A higher-order read for such frames is not built. Found on a growl cut into 32 frames and played at 19.44 Hz: the top fell 3.5 dB at 10 kHz and 10.6 at 16 kHz.
* Tables made by resampling have slanted streaks where Serum-made tables such as Au5's have round blobs; Serum's resampling internals are not known.
