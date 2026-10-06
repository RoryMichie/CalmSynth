# DC blocker

## 1. What it is

A one-pole high pass that takes out a constant offset, which is no sound but takes headroom, makes steps at a note's ends, and moves what a compressor or a shaper does. It is first order, 6 dB an octave, so an offset or a step dies away with no overshoot, in 1 / (2 pi f) seconds: 32 ms at 5 Hz, where 30 Hz loses 0.15 dB. A steeper high pass would ring.

A new one is at 5 Hz.

Code: engine/src/modules/effects.rs (`DcBlocker`).

## 2. Ports and settings

Inputs:

* audio.
* frequency: hertz, the -3 dB point, rests at 5, what is connected multiplies; a nudge is 1 Hz, a host's automation reaches 0.5 to 40 (40 being enough to clear rumble too). Held at no less than 0; a frequency that is not a number is 0, which passes the sound as it is.

No settings. Output: audio. Voicing: follows its inputs.

## 3. How it works

```text
R = exp(-2 pi f / rate)
y[n] = x[n] - x[n-1] + R y[n-1]
```

on each side, its state in double precision, R being within a thousandth of 1. A sample that is not a number goes in as 0. Its frequency is the digital filter's pole, which is 3 dB down within a few hundredths of a dB of the analog filter's at these frequencies. The state is cleared when its voice ends.

## 4. Tests

testing/tests/effects.rs: a sine at middle C over an offset of 0.5, at 5 Hz, after half a second, is within 1e-5 of the same sine with no offset; at 5 and 100 Hz the sine's peak is within a hundredth of a dB of the filter's own response, 0.0016 and 0.6 dB down.
