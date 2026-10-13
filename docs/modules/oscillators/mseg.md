# MSEG

## 1. What it is

A wave drawn as points, as many as the player chooses. Each point has a start, the level its segment begins at; a length, in seconds; and a curve, how the segment gets from its start to the next point's start. Looping, the last point's segment goes back to the first point's start and the shape repeats: an LFO. As a oneshot it plays to the last point and stays at that point's start: an envelope of any number of stages. With key tracking on, one second of the drawing is one cycle of the note, so a loop whose lengths add up to 1 plays in tune as a drawn waveform, and one whose lengths add up to 0.5 an octave above.

Code: engine/src/modules/mseg.rs (the module) over dsp/src/mseg.rs (the curves and the corrections). Short name "MSEG"; it is an oscillator.

## 2. Ports and settings

### 2.1. Inputs

* **speed**, in times, rests at 1; what is connected multiplies. A host's automation reaches 0 to 4. The seconds of the drawing are played at this speed. With key tracking on it is a ratio of the note: 2 is an octave up, 1.01 a slight detune. A speed below 0 is held at 0; the MSEG never plays backwards.
* **trigger**, a gate, rests at 0, what is connected adds. Used only where the retrigger is every trigger: each time it opens, the drawing goes back to its first point at that sample (docs/engine/voices.md, section 6.3). It comes before the points, so that it keeps its number however many there are.
* For each point, in a category "point N" (N from 1), three inputs, each one channel:
  * **point N start**, a level, what is connected adds. Automation -1 to 1; a new modulation starts at 0 to 0.5; a nudge is 0.1.
  * **point N length**, in seconds of the drawing, what is connected adds. A length below 0 is heard as 0. A new modulation starts at 0 to 0.1; a nudge is 0.01. A length of 0 is a jump to the next point.
  * **point N halfway**, from 0 to 1, what is connected adds. Used, and so shown, only while the point's curve is curved. A new modulation starts at 0 to 0.25; a nudge is 0.05.

Because start, length, and halfway are inputs, a modulator can move a single point. A modulated length changes how long the loop is, and so, with key tracking, its pitch: a pulse whose width moves in tune needs two modulations, one length growing as the other shrinks.

There is no pitch input and no phase input. A detune is a speed of 1.01, an octave a speed of 2.

### 2.2. Output

* **audio**, sound, the same on both channels. It declares its lowest as the range setting says (-1 or 0) and its highest as 1, so that a modulation made from it has its minimum at the lowest (docs/engine/modulation.md).

* **ended**, one channel, a gate, 0 or 1. It opens at the sample a oneshot reaches its last point and stays open there, until a note sends the drawing back to its start; looping, it is always closed. Written only where something hears it. The Serum import stops a oneshot LFO's smoothing with it (docs/cli/import.md).

### 2.3. Settings

* **points**, 2 to 1024. Raising it adds points at the end, each starting where the last one does, a straight line as long as the last one's. Lowering it drops points from the end, and is refused while anything is connected to a point that would go. The limit of 1024 is a guard against a slip of the keyboard: every point is three inputs for every voice.
* **mode**: loop or oneshot. A oneshot ignores the last point's length and curve. A oneshot does not hold its voice; an envelope does that.
* **key tracking**, a switch. On, the speed is multiplied by the note's frequency in hertz (the voice's gliding frequency where it glides), and the module is per voice. Off, the seconds play as written, and the module is global.
* **retrigger**: free running, every note, first note (a note played after silence), or every trigger, as the VA oscillator's. A restart goes back to the first point, at its beginning.
* **range**: "-1 to 1" or "0 to 1". It changes only what the output declares, not the levels.
* **edge smoothing**: smooth or none, as the VA oscillator's. Smooth, where segments meet a jump and a corner are smoothed over the sample either side (section 3.4), so that a drawn wave played in tune does not alias; none, the output is the drawing at every sample, which a modulator wants: smoothed, the sample on a jump sits between the two levels, which a fade or a map that expects the levels hears once a cycle (va.md, section 3.1). Smooth to begin with; none for one inserted free.
* For each point: **point N curve**, one of linear, square, slow start/end, fast start, fast end, curved, steps, formula. **point N steps**, 2 to 64, offered only for steps (default 4). **point N formula**, offered only for formula. Both are kept and may be set whatever the curve, so that a saved patch loads in any order.

### 2.4. As made

A new MSEG is a triangle a second long that follows the keyboard: point 1 at -1, point 2 at 1, each 0.5 s, linear, looping, key tracking on, retrigger every note, speed 1, range -1 to 1. Inserted free (ModuleSpec::freed) it has key tracking off and never retriggers: an LFO for all voices.

## 3. How it works

### 3.1. Playing

A voice keeps the point whose segment it is in and how far into it it is, `within`, in seconds of the drawing. Each sample:

```
rate   = max(speed, 0) * (key tracking ? note hertz : 1) / sample rate
a, b   = start of this point, start of the next (the first, after the last)
length = max(length of this point, 0)
t      = length > 0 ? min(within / length, 1) : 0
value  = a + curve(t) * (b - a)
if within < rate or (length - within) < rate:
    value += corrections from the points either side (3.3)
within += rate
while within >= length of this segment (at most once round every point):
    within -= length; move to the next point
```

Where no segment has any length the voice stays where it is. A oneshot that reaches its last point stays at that point's start; for the first sample after arriving, the meeting with the segment before is corrected as any point is.

The inputs of a segment (start, next start, length, halfway) are fetched once for as long as the voice is in it, not every sample, and a halfway is turned into its bend only when its bits change. The next point is found by a comparison rather than a remainder. Each of these was benchmarked (section 4.2).

### 3.2. Curves

A curve gives the share of the way to the next point for each share t of the segment's time, 0 at the start and 1 at the end. The names are REAPER's for its envelope point shapes where it has them.

```
linear          t
square          0                         (the level held, and a jump at the end)
slow start/end  t^2 (3 - 2t)              (no corner where it meets its neighbours)
fast start      1 - (1 - t)^3
fast end        t^3
curved          (e^(k t) - 1) / (e^k - 1),  k = 2 ln((1 - h) / h)
steps           floor(t * n) / n, at most (n - 1) / n,  n treads from 2 to 64
formula         a table of the formula of t, read by straight lines
```

For the curved segment, h is the halfway, held to 0.001..0.999 (a NaN is 0.5); at t = 1/2 the curve is exactly h, since 1 / (e^(k/2) + 1) = h. Where |k| < 1e-6 it is a straight line. This is the envelope's timed-stage curve, except that the MSEG's halfway is always the share of the way gone, whichever way the segment goes, where an envelope's falling stage takes it as the level left. k, e^k - 1, and its reciprocal are worked out once per halfway. The e^x - 1 taken every sample is a quick one: below |x| = 0.5 its own series to the 12th power (computing e^x and taking 1 would lose what matters near 0), elsewhere dsp's exp2; within 2e-9 relative of libm's, and the same on every machine.

A staircase's treads are equally long; the first is at the segment's own level, and the last jump to the next point is the meeting at the segment's end.

### 3.3. Formula curves

A formula is of t, from 0 to 1, in the wavetable editor's language with `t` as its one name of its own (docs/files/wavetables.md has the language; wavetables/src/curve.rs makes the table). 0 is this point's level and 1 the next point's; it may go outside them. Examples: `t ^ 2` starts slowly; `sin(t * pi)` rises to the next level and comes back.

The formula is worked out once, when it is set, into a table of 1025 values (dsp::mseg::TABLE + 1), evenly from t = 0 to 1, read by straight lines. The audio thread meets no formula and allocates nothing. The engine knows no formulas: it is handed the table with the text (SettingChange::Formula), by the editing crate for a request and by the patch file's loader, which saves the text. A formula that cannot be read, or is not a number somewhere along the segment, is refused in words ("the formula is not a number at t = ..."). A formula point with none typed yet is a straight line, the formula `t`. `rand` in a formula is drawn once, when the table is made.

### 3.4. Where segments meet

At a point the wave may jump, and its slope may change. With edge smoothing, both are corrected over the one sample either side, as the VA oscillator's edges are: a jump by polyBLEP and a corner by its integral, polyBLAMP; with none, nothing is added, and the loop below is skipped. Each segment's curve reports its ends (Curve::ends): the share it starts and ends at and its slope there. For two segments meeting:

```
jump   = right.first - left.last                     (levels)
corner = (right.slope_first - left.slope_last) * rate (slope change per sample)
near   = 1 - apart                                   (apart: distance in samples, < 1)
step   = jump * near^2 / 2
bend   = corner * near^3 / 6
before the point: add bend + step
after the point:  add bend - step
```

A point with no length is a jump of its own: the meeting is then of the segments either side of it that have length (Drawing::before and after skip the zero-length ones). Where a loop is so short at the pitch that several points fall within one sample, only the nearest behind and ahead are corrected; what is drawn is then past what the sample rate can show. A jump inside a formula's table is a steep line and is not corrected.

### 3.5. Splitting and removing points

The points' ports, settings, and splitting are made by `PointSet`, under a prefix: "point" here, and "remap point" for a wavetable oscillator's remap curve (docs/modules/oscillators/wavetable.md, section 3.11), which is edited and split the same way.


ModuleSpec::reshaped, through gestures::reshape and Document::replace_moving; the protocol's `split_point` and `remove_point`, and the command line's `split-point` and `remove-point`, name a point from 1.

* **Split** point N puts a new point after it, halfway along its segment at the level the curve has at t = 1/2; each half is half as long, by the same curve. A straight line or a held level split sounds as it did. A oneshot's last point has no segment, and its new half starts where it does. Refused at 1024 points.
* **Remove** point N gives its length to the segment before it, so that everything after keeps its time; for the first point of a loop, that is the last point. A oneshot's first point has nothing before it and its length is dropped; removing a oneshot's last adds nothing to the one before, whose length is then not played. An MSEG keeps two points.

The inputs of the points after move with them: each connection moves to the input its point now has, a connection to a removed point is removed (a modulation left moving nothing goes with it), and the new module rests where the patch had every input. A host's automation lane follows the number, not the point: after a split, the lane on "point 3 start" moves whatever is point 3 now.

In the controller each point is a category, as a kit's operator is; Ctrl+L splits, Delete on a point's own line removes (docs/controller/tree.md).

## 4. Measured

### 4.1. Against the VA oscillator

Drawn as a loop a second long with key tracking, a triangle, a square, and a saw (the saw's way back a point of no length) are the VA oscillator's waves of those shapes to within 0.0002.

### 4.2. Cost

render/benches/mseg.rs: one MSEG for each of 32 voices on keys from 36 up, into the summed voices, blocks of 64 at 48 kHz, one thread; nanoseconds per sample per voice, empty voice taken off.

* Drawing a triangle, square, saw: 4.2, 4.1, 4.0 (the VA oscillator's: 6.8, 6.2, 5.0). It costs no more than the VA oscillator.
* It costs by the points it passes, not the points it has: 2, 8, 64, 1024 linear points a second long with key tracking, 4.2, 4.9, 11.2, 46.4; 1024 points free of the keyboard, 4.5. A point passed costs about 20 ns, for the corrected sample on each side.
* By curve, 8 points: linear, square, slow start/end, fast start, fast end about 5.0 to 5.3; curved 11.0 (an exponential each sample); steps 7.4; formula 8.1.
* Pitch: 8 points on keys from 24, 60, 96: 4.4, 7.9, 22.3; 64 points: 8.0, 23.3, 37.7.
* A point moved by a modulator costs what any modulation does, about 1.3 ns, and nothing in the MSEG.
* Memory: three inputs a point, 128 bytes each per voice; 1.4 KB a voice more than the empty voice with 2 points, 3.9 with 8, 27.5 with 64, 432.5 with 1024.

## 5. Tests

* dsp/src/mseg.rs: every curve starts and ends where its ends say, with the slopes they say; the quick e^x - 1 within 2e-9 of libm's from -14 to 14; a curved segment at its halfway halfway through; the shapes as named; a staircase's treads; a formula's table read by straight lines; a jump met halfway from both sides.
* testing/tests/mseg.rs: free of the keyboard it plays its seconds as written, and the speed multiplies them; with no edge smoothing a square drawing is on one level or the other at every sample, and smoothed has a sample between; with key tracking a second-long loop is the VA oscillator's triangle, square, and saw within 0.0002, and a half-second loop the octave above; a oneshot stays at its last point, and its ended opens there and never while it loops; a note restarts it as its retrigger says; a start, length, halfway, and speed each moved by a modulator give the same bits in blocks of any size and as the reference scheduler; splits sound as before, and a point removed again gives the first sound back to the bit; connections move and go with their points; an MSEG keeps two points; requests name points from 1; the points setting adds at the end and drops only what nothing uses; formulas play, are refused in words, and save and load to the same bits; every part of a point saves; a halfway is used only while curved; the range is the output's lowest.
* As a kind it is held to everything every kind is (testing/tests/kinds.rs).

## 6. Open

* No sustain point: a oneshot does not wait at a point while its key is held.
* Only the nearest point behind and ahead is corrected where several fall in one sample; jumps inside a formula are not corrected.
* The output is mono; there is no stereo phase offset, as Vital's LFO has.
