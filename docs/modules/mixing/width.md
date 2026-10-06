# Width

## 1. What it is

Stereo width by mid and side: the side, half the difference of the two channels, is scaled by the width, 0 for mono, 1 as it was, 2 twice as wide; and below the mono-below frequency the bass is made mono by a high pass on the side.

A new width is 1 with no mono below, which leaves the sound as it is.

Code: engine/src/modules/effects.rs (`Width`).

## 2. Ports and settings

Inputs:

* audio.
* width: rests at 1, what is connected multiplies; a new modulation runs 1 to 2, a host's automation reaches 0 to 2.
* mono below: hertz, rests at 0, what is connected adds; a new modulation reaches 0 to 100, a nudge is 10 Hz. At 0 or below, the side is left whole. Held under 0.499 of the rate.

No settings. Output: audio. Voicing: follows its inputs.

## 3. How it works

```text
mid  = (left + right) / 2
side = (left - right) / 2
if mono below > 0: side = Butterworth high pass, 12 dB an octave, at mono below, of side
side = side * width
left = mid + side;  right = mid - side
```

The high pass is one two-pole section of Q 1 / sqrt 2 in Simper's form, the band splitter's (dsp/src/crossover.rs, `Section`). It is not run while mono below is 0 or below, and keeps the state it had.

## 4. Tests

testing/tests/effects.rs: a width of 0 gives two identical sides; a width of 1 gives back the sound within 1e-6; with mono below far above two saws a fifth apart, the sides differ by under 5 percent of the power they did.

## 5. Open

* A widener that survives being summed to mono (the sides a quarter cycle apart at every frequency) is a design, not built.
