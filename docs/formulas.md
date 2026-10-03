# CalmSynth: Wavetable formulas

How to make and change a wavetable by typing mathematics. Every formula and every number given here was run and measured on 1 October 2026.

## 1. What a formula writes to

A wavetable is a row of frames. Each frame is one cycle of a wave. CalmSynth keeps a frame as its harmonics, up to 1024 of them, and each harmonic is two numbers:

* its amplitude, where 1 is a sine wave of full scale;
* its phase, in cycles, from 0 up to 1. A phase of 0 is a sine, which starts at nothing and rises. A phase of 0.25 is a cosine, which starts at its top. A phase of 0.5 is a sine upside down.

So a frame is this sum, with x running from 0 to 1 through the cycle:

```text
wave(x) = a1 * sin(tau * (1 * x + p1)) + a2 * sin(tau * (2 * x + p2)) + ... + a1024 * sin(tau * (1024 * x + p1024))
```

where tau is 2 pi, one whole turn. Frames and harmonics are both numbered from 1.

There are three kinds of formula, and each is worked out many times over with a different value in its hand each time:

| Kind | Worked out once for each | What it gives |
| --- | --- | --- |
| Wave formula | sample of the cycle, 2048 to a frame | the wave's value at that sample |
| Harmonic formula | harmonic, 1024 to a frame | that harmonic's amplitude; a second formula may give its phase |
| Sort formula | frame | a number; the frames are put in order of it |

## 2. Where formulas are typed

In the wavetable editor (Ctrl+W on a wavetable oscillator):

* Ctrl+F opens the wave formula.
* Ctrl+H opens the harmonic formula: an amplitude formula, and a phase formula under it. Leave the phase formula blank and the phases stay as they are.
* Ctrl+T sorts; choose "formula" at the end of the list to type one.

The wave and harmonic dialogs end with a first frame and a last frame. Both start as the frame under the cursor, so by default a formula writes one frame. Give a wider range and it writes every frame in it. A last frame beyond the end of the table makes the table longer. F1 in a formula's box reads a summary of this document.

After the formula's box, or after the phase formula's in the harmonic dialog, is a list of snippets: formulas ready made, each said by its name. Tab reaches it, and Alt+S from anywhere in the dialog. Typed letters find a snippet, and Enter puts its formula in the box, in place of what was there, and goes to the box, which reads it; there it can be changed, a pulse's 0.25 to another width, before Enter makes the frames. A harmonic snippet fills the phase box too: with the phase formula a wave needs where it makes one, and with nothing where it changes what is there, so the phases stay. Control+Z in a box brings back what it held. Nearly every snippet is a formula from sections 5 to 7. The box Enter opens on an MSEG's formula has a list of its own, of curves, and those on a resonator's two formulas a list each, of where its modes are and of how strongly each sounds (section 11).

From the command line:

```text
calmsynth table wave <module> "<formula>" --frames 1-64
calmsynth table harmonics <module> "<amplitude formula>" --phase "<phase formula>" --frames 3
calmsynth table sort <module> "<formula>" --descending
```

There, `--frames` is one frame, a range, or `all`, and all is what it means when left out.

## 3. The language

### 3.1 Numbers and arithmetic

Numbers are written as usual: `2`, `0.5`, `.5`, `1e-3`. Letters may be capitals or small.

| Sign | Meaning | Example |
| --- | --- | --- |
| `+` `-` | add, subtract | `1 - 2 * x` |
| `*` `/` | multiply, divide | `1 / h` |
| `%` | remainder | `h % 2` is 1 for odd h, 0 for even |
| `^` | power | `h ^ 2` |
| `( )` | brackets | `(1 + z) * h` |

Order is that of school mathematics: powers first, then multiplying, dividing, and remainders from left to right, then adding and subtracting from left to right. Three things are worth knowing:

* A power binds tighter than a minus sign before it. `-2 ^ 2` is minus four. Write `(-2) ^ 2` for four.
* Powers stack from the right. `2 ^ 3 ^ 2` is 2 to the 9th, 512.
* A remainder is never negative for a positive divisor. `-7 % 4` is 1.

Multiplying must be written. `2x` is refused; write `2 * x`.

### 3.2 Comparisons and logic

A comparison gives 1 where it holds and 0 where it does not: `<`, `>`, `<=`, `>=`, `==` (or a single `=`), and `!=`. Comparisons join with `and`, `or`, and `not`. Anything that is not 0 counts as true.

`if(test, then, otherwise)` gives `then` where the test is not 0, and `otherwise` where it is. Only the side it gives is worked out, so `if(x == 0, 1, sin(x) / x)` is safe though `sin(x) / x` alone would divide by nothing.

### 3.3 Functions

A function is written with its values in brackets after it, separated by commas.

| Function | Gives |
| --- | --- |
| `sin(v)` `cos(v)` `tan(v)` | the usual, with v in radians. One cycle is tau radians, so a sine through the cycle is `sin(tau * x)` |
| `asin(v)` `acos(v)` `atan(v)` `atan2(y, x)` | the inverses, in radians |
| `sinh(v)` `cosh(v)` `tanh(v)` | the hyperbolic ones; `tanh` is a soft clipper |
| `exp(v)` `ln(v)` `log2(v)` `log10(v)` | e to the v, and the three logarithms |
| `sqrt(v)` `pow(a, b)` | the root, and a to the b, as `a ^ b` |
| `abs(v)` `sign(v)` | v without its sign; and -1, 0, or 1 |
| `floor(v)` `ceil(v)` `round(v)` `frac(v)` | down, up, and to the nearest whole number; and what is left after the whole number below is taken off |
| `mod(a, b)` | the remainder, as `a % b` |
| `min(a, b, ...)` `max(a, b, ...)` | the least and the greatest, of two or more |
| `clamp(v, low, high)` | v, kept between low and high |
| `lerp(a, b, t)` | from a at t = 0 to b at t = 1, in a straight line |
| `if(test, then, otherwise)` | one or the other |
| `db(v)` | the gain of v decibels: `db(-6)` is 0.501, `db(-20)` is 0.1 |

There is no `log`. Mathematicians and engineers mean different things by it, so ask for `ln`, `log2`, or `log10`.

### 3.4 Names

These may be used in every formula:

| Name | Is |
| --- | --- |
| `pi`, `tau`, `e` | 3.14159..., 6.28318..., and 2.71828... |
| `frame` | the number of the frame being worked on, from 1 |
| `frames` | how many frames the table will have |
| `z` | how far through the frames being made this one is: 0 at the first, 1 at the last, and 0 where there is only one |
| `amp(h)`, `phase(h)` | the amplitude and phase of any harmonic of this frame, as it is before the formula changes anything |
| `amp(h, f)`, `phase(h, f)` | the same, of frame f |
| `rand` | a number drawn afresh each time it is met, from -1 to 1 |

A wave formula also has:

| Name | Is |
| --- | --- |
| `x` | the sample's place in the cycle, from 0 up to, but not reaching, 1 |
| `w` | the wave's value there now |
| `wave(x)`, `wave(x, f)` | the wave's value at any other place in the cycle, of this frame or of frame f. A place beyond 1 or below 0 goes round |

A harmonic formula also has:

| Name | Is |
| --- | --- |
| `h` | the harmonic's number, from 1 to 1024 |
| `a` | its amplitude now |
| `p` | its phase now, in cycles |

A sort formula also has the frame's measures:

| Name | Is |
| --- | --- |
| `peak` | the furthest the wave goes from nothing |
| `rms` | its level: the root of the mean of its square |
| `crest` | peak divided by rms: 1.41 for a sine, more for a wave that mostly keeps to its middle |
| `brightness` | the average of its harmonics' numbers, each counted by its power: 1 for a sine, 3.3 for a square, 4.6 for a saw |
| `harmonics` | how many harmonics are within 60 dB of its loudest |
| `highest` | the highest of those |
| `odd` | the share of its power in odd harmonics, from 0 to 1 |
| `dc` | how far the wave sits above or below nothing on the whole |

## 4. Four rules that explain most surprises

1. **A formula reads the table as it was.** `w`, `a`, `p`, `amp`, `phase`, and `wave` all give what was there before the formula started, for every frame. So `amp(h - 1)` moves every harmonic up one place cleanly; no harmonic picks up one that has already been moved.
2. **A formula must give a number everywhere.** If it gives infinity or nothing at all anywhere, as `1 / x` does at x = 0, it is refused, the place is said ("the formula is not a number at x 0, in frame 1"), and the table is left untouched.
3. **`rand` is the same every time.** The draws are fixed by the frame's number, so a formula with `rand` gives the same table each time it is run, though each frame and each harmonic gets its own draw.
4. **A harmonic formula does not touch what is under the harmonics.** If a wave formula left the wave sitting above nothing (`dc`), a harmonic formula leaves it sitting there. `w - 0.25`, or whatever the frame's dc is, as a wave formula takes it away.

## 5. Harmonic formulas

This is the kind to reach for first. Every classic wave is a short rule about its harmonics, and written this way a wave has exactly the harmonics asked for and no others.

### 5.1 The classic waves

Each is given with the factor that brings it to full scale. Without the factor the shape is the same and only the level differs; Normalize (Ctrl+N) brings any table to full scale afterwards. With a phase formula of `0`, or with the phases left on a table that had none:

| Wave | Amplitude formula | In words |
| --- | --- | --- |
| Sine | `h == 1` | the first harmonic alone |
| Saw | `2 / (pi * h)` | every harmonic, each at one over its number |
| Square | `if(h % 2 == 1, 4 / (pi * h), 0)` | the odd harmonics only, each at one over its number |
| Triangle | `if(h % 2 == 1, 8 / (pi * h) ^ 2 * (-1) ^ ((h - 1) / 2), 0)` | the odd harmonics, each at one over its number squared, every other one upside down |
| Pulse, a quarter wide | `4 / (pi * h) * sin(pi * h * 0.25)` with a phase formula of `0.25` | change 0.25 in the amplitude to the width wanted, from 0 to 1 |

The saw made this way falls from 1 to -1; a negative amplitude turns a harmonic upside down, so `-2 / (pi * h)` rises. The band-limited saw and square overshoot at their jumps, to a peak of 1.18: that is Gibbs' ripple, and is what a jump made of 1024 harmonics looks like.

### 5.2 Changing what is there

`a` is the amplitude a harmonic has now, so a formula with `a` in it changes a frame without replacing it. Leave the phase formula blank for all of these but the two that move harmonics.

| To | Amplitude formula | Phase formula |
| --- | --- | --- |
| Halve the level | `a / 2` | |
| Keep only the first 32 harmonics | `if(h <= 32, a, 0)` | |
| Take out the even harmonics | `if(h % 2 == 1, a, 0)` | |
| Keep every fourth harmonic, starting from the third | `if(h % 4 == 3, a, 0)` | |
| Dull it by 6 dB an octave | `a * db(-6 * log2(h))` | |
| Brighten it by 3 dB an octave | `a * db(3 * log2(h))` | |
| Raise a formant at 650 Hz, 150 Hz wide, for a note at 110 Hz | `a * (1 + 4 * exp(-((h * 110 - 650) / 150) ^ 2))` | |
| Move every harmonic three places up | `amp(h - 3)` | `phase(h - 3)` |
| Move everything an octave up | `if(h % 2 == 0, amp(h / 2), 0)` | `phase(h / 2)` |
| Scatter the amplitudes by up to a half | `a * (1 + 0.5 * rand)` | |

`amp` of a harmonic below 1 or above 1024 is nothing, so harmonics moved up come in from silence at the bottom. Moving every harmonic up by the same number of places is a frequency shift: the spacing stays and the ratios go, which is how a sound comes to have partials at 3, 7, 11, and 15 times something.

In the formant, `h * 110` is the harmonic's frequency in hertz when the frame is played at 110 Hz; a table has no pitch of its own, so the pitch must be said.

### 5.3 Phases

Phase does not change which harmonics a frame has or how loud each is, and a steady note with other phases sounds very nearly the same. What phase changes is the shape of the wave, and so its peak: the same harmonics can stack up into one tall spike or spread evenly through the cycle. This matters when a wave meets a distortion, a compressor, or full scale.

Sixty-four harmonics, all at an amplitude of an eighth (`if(h <= 64, 1 / 8, 0)`), measured:

| Phase formula | Peak | Crest | The wave |
| --- | --- | --- | --- |
| `0` | 5.84 | 18.3 dB | one spike a cycle, a click |
| `rand` | 2.18 | 9.8 dB | noise-like |
| `-h * (h - 1) / (2 * 64)` | 1.34 | 5.6 dB | a sweep from low to high through the cycle |

The last is Schroeder's rule, with 64 the number of harmonics in use; it keeps the peak about as low as it can go for that loudness. All three have the same level, an rms of 0.707.

To change phases and keep the amplitudes, give `a` as the amplitude formula. A phase is taken round: 1.25 is the same as 0.25, and -0.25 the same as 0.75.

## 6. Wave formulas

A wave formula gives the wave's value at each of the 2048 samples of a cycle. It is the natural kind where the shape is easier to say than its harmonics.

| Wave | Formula |
| --- | --- |
| Sine | `sin(tau * x)` |
| A sine and its third harmonic at half the level | `sin(tau * x) + 0.5 * sin(tau * 3 * x)` |
| Half of a sine, the lower half flat | `max(sin(tau * x), 0)` |
| A sine folded up | `abs(sin(tau * x))` |
| A sine pushed into a soft clipper | `tanh(4 * sin(tau * x))` |
| A sine whose phase is bent by another, which is FM | `sin(tau * x + 2 * sin(tau * 3 * x))` |
| Noise | `rand` |

And to change the wave that is there, with `w`:

| To | Formula |
| --- | --- |
| Turn it upside down | `-w` |
| Clip it softly | `tanh(3 * w)` |
| Clip it hard at a half | `clamp(w, -0.5, 0.5)` |
| Fold it back from full scale | `sin(pi / 2 * 3 * w)` |
| Play it backwards | `wave(1 - x)` |
| Play it twice in the cycle, an octave up | `wave(2 * x)` |
| Fade it in through the cycle | `w * x` |
| Take away what it sits on | `w - 0.3183`, where 0.3183 is the frame's dc |

### 6.1 The caution with wave formulas

A frame holds 1024 harmonics and no more. A wave with a jump in it, such as `1 - 2 * x` or `if(x < 0.5, 1, -1)`, has harmonics without end, and the ones past the 1024th do not vanish: they fold back onto lower harmonics, slightly out of place. Measured, `1 - 2 * x` gives the saw's amplitudes to four figures, 0.6366, 0.3183, 0.2122, with the third and later harmonics a thousandth of a cycle off their phase. That is small, and nothing to worry about at low and middle pitches. But for a shape with jumps or corners, the harmonic formula gives the exact wave and the wave formula an approximation of it; and distortions such as `tanh(40 * w)` make harder corners and fold more.

A wave formula also sets what the wave sits on. `max(sin(tau * x), 0)` sits 0.318 above nothing, since its lower half is gone, and a harmonic formula afterwards will not take that away (section 4, rule 4).

## 7. Formulas over many frames

Give a range of frames and the formula is worked out for each frame in turn, with `frame` and `z` saying which. `z` is the one to use most: it runs from 0 at the first frame of the range to 1 at the last, whatever the range is, so the same formula makes 8 frames or 256.

| Table | Formula, over the frames wanted |
| --- | --- |
| A saw that dulls to nearly a sine | harmonic: `1 / h ^ (1 + 2 * z)` |
| A pulse whose width opens from 5 percent to a square | harmonic: `4 / (pi * h) * sin(pi * h * (0.05 + 0.45 * z))`, phase `0.25` |
| One harmonic to a frame, climbing | harmonic: `h == frame` |
| A low pass closing | harmonic: `if(h <= 1 + 63 * (1 - z), a, 0)`, phases left |
| FM growing | wave: `sin(tau * x + 4 * z * sin(tau * 2 * x))` |
| From the first frame to the last, evenly | harmonic: `lerp(amp(h, 1), amp(h, frames), z)`, phase `phase(h, 1)` |

A wavetable oscillator already slides between neighbouring frames as its frame input moves, harmonic by harmonic in a straight line. So two frames are enough for a plain morph, and the last row is only wanted when the frames between are to be edited afterwards. Frame count (Ctrl+L) does the same for a whole table: it remakes the table with as many frames as asked, read from the old one at evenly spaced places.

## 8. Sort formulas

A sort formula is worked out once for each frame and the frames are put in order of the answers, least first, or greatest first if asked. Frames with the same answer stay in the order they had.

| To put the frames | Formula |
| --- | --- |
| From dull to bright | `brightness` |
| From quiet to loud | `rms` |
| By how much of each is its first harmonic | `amp(1)` |
| By how strong the second harmonic is against the first | `amp(2) / max(amp(1), 0.000001)` |
| From hollow to full | `-odd` |
| Back to front | `-frame` |
| In a shuffled order, the same each time | `rand` |

The `max` in the fourth keeps the formula a number for a frame with no first harmonic (section 4, rule 2).

## 9. What a refusal means

| It says | It means |
| --- | --- |
| there is no q in a wave formula; it has x, w, frame, frames, z, and the numbers pi, tau, and e | a name was used that this kind of formula has not. `h` belongs to harmonic formulas and `x` to wave formulas |
| there is no function called log | the function's name is not one of section 3.3 |
| sin wants its values in brackets after it | a function was written without brackets, as `sin x` |
| max takes 2 values or more, and 1 was given | the wrong number of values between a function's brackets |
| the formula makes sense as far as "x" | everything before the quoted part was understood, and the quoted part does not follow from it. `2x` says this: a `*` is missing |
| the formula ends where a value is wanted | it stops after a sign, as `1 +` |
| a value is wanted at "* 3" | two signs in a row, as `2 * * 3` |
| a bracket is not closed | count them |
| the formula is not a number at x 0, in frame 1 | at that place it divides by nothing, or takes the root or logarithm of something it cannot. Guard it with `if` or `max` |
| the formula is not a number at harmonic 3, in frame 1 | the same, in a harmonic formula |
| in the phase formula, ... | the fault is in the phase formula and not the amplitude's |
| a table has at most 1024 frames | the last frame asked for is beyond that |

## 10. Limits and oddities

* The 1024th harmonic can only be a cosine: as a sine it would be nothing at every one of the 2048 samples. A formula that gives it a phase of 0 gives silence there.
* A harmonic quieter than a millionth of full scale, 120 dB down, is treated as having no phase. A wave formula's arithmetic leaves about a ten-millionth in harmonics the wave has not, and without this rule a harmonic formula that left the phases as they were would inherit the phases of that dust.
* Amplitudes may be anything, and a frame's peak may pass 1. Nothing clips inside a table; Normalize brings it back.
* A frame played very low, where nearly all 1024 harmonics are in use, loses some of its top in the oscillator: about 3.5 dB at the 512th harmonic and 10 dB at the 820th. At ordinary pitches a wave keeps far fewer harmonics than that and nothing is lost.

## 11. Formulas that are not about a wavetable

The same language is used in two other places, each with one name of its own in place of a wavetable's, and with the numbers `pi`, `tau`, and `e`, `rand`, and every function of section 3.3 but `wave`, `amp`, and `phase`, there being no table to read.

* **The curve of an MSEG's segment** names `t`, how far through the segment's time, from 0 to 1. It gives how far of the way to the next point the level has gone: 0 at the segment's start and 1 at the next point's. `t ^ 2` starts slowly.
* **A resonator's modes** name `n`, the mode's number, from 1. A resonator has two such formulas (3 October 2026).
  * The ratio formula, which only the formula kind has, gives where mode n is, as a multiple of the resonator's pitch. `n` is the whole multiples, as a string has; `2 * n - 1` the odd ones, as a closed tube has; `(3 * n ^ 2 - 3 * n + 2) / 2` gives 1, 4, 10, and on, as a marimba's bar is tuned; `n ^ 1.5` spreads the modes wider than multiples, like a bell. The first mode is at the pitch when the formula gives 1 for it. A mode whose ratio is 0 or below is not played.
  * The level formula, which every kind has, gives how strongly mode n sounds, as a multiplier of what it would be. `1` leaves every mode as it is; `1 / n` makes the higher ones quieter by 6 dB an octave; `n % 2` keeps the odd-numbered modes only; `n != 3` takes out the third.

Both are worked out for every mode a resonator could have, 1024 of them, however many it has, so that the number of modes can be changed without typing the formula again. A formula that is not a number for some mode, as `sqrt(3 - n)` is not from the fourth, is refused, saying at which n. One that grows past any number, as `2 ^ n` does by the 128th mode, is taken, and the modes it cannot place are not played.

Each has a list of snippets beside its box, as a wavetable's formulas have: Enter on the formula in the tree opens the box, Tab reaches the list, and Enter on a snippet puts it in the box.

### 11.1 A function's memory, and any range

A function's formula is of `x`, and of `m`. Its table is the formula from -1 to 1, read as the function plays. Two things a table cannot be, and for those the formula is run as it is typed, a sample at a time, as a short program:

* **Range any.** `x` is whatever comes in: `440 * 2 ^ (x / 12)` of a key in semitones is its frequency, and `x ^ 2` of 5 is 25. With the range at -1 to 1 or 0 to 1 the ends are held, as before.
* **Memory formula.** `m` is what the formula gave at the sample before, so a formula can lean on its own past: `max(x, m)` is the highest so far; `max(abs(x), m * 0.9995)` is a peak that falls away, which follows how loud a sound is; `m + (x - m) * 0.01` moves a hundredth of the way to x each sample, which smooths it; `m + x` counts up. With the memory at max or min the function gives the highest or lowest its formula has come to, with no `m` to write. With the memory off, `m` is 0.

The memory is forgotten as the reset setting says: at each note, at a note played with every key up, or when the reset input rises. Then `m` is 0, and max and min take the next value they are given.

`rand` cannot be in a formula that is run as it is typed: it would be drawn afresh at every sample. Such a formula plays from its table.

## 12. For whoever maintains this

The language is wavetables/src/formula.rs, a recursive-descent reader into a small tree, worked out against a scope that table.rs provides, or curve.rs for a curve and for modes; its functions are libm's, so a formula gives the same table on every machine. The tests beside each hold everything section 3 and section 4 claim. Choices in the language that Rory has not yet confirmed are in open.md, under the wavetable editor.
