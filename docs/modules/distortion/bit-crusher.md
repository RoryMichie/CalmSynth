# Bit crusher

## 1. What it is

Fewer bits: each sample rounded to the nearest step of a grid that has 2^bits steps from -1 to 1, mixed with the sound. The bits need not be whole, so they may sweep. For a lower sample rate, use a sample and hold.

Its short name is "crush". A new one is 8 bits, mix 1.

Code: engine/src/modules/effects.rs (`Crusher`).

## 2. Ports and settings

Inputs:

* audio.
* bits: rests at 8, what is connected adds; a new modulation runs -2 to 2, a nudge is 1, a host's automation reaches 1 to 16. Held from 1 to 24.
* mix: 0 to 1, rests at 1, what is connected adds.

No settings. Output: audio. Voicing: follows its inputs.

## 3. How it works

```text
half    = 2^(clamp(bits, 1, 24) - 1)
crushed = round(x * half) / half
out     = x (1 - m) + crushed m
```

A step is 1 / half = 2^(1 - bits), so the levels from -1 to 1 are 2^bits + 1 in all, counting both ends: one bit gives -1, 0, and 1. Nothing is clipped, so a sound beyond full scale keeps being rounded to the same grid. There is no oversampling and no antialiasing.

## 4. Tests

testing/tests/effects.rs: one bit gives only -1, 0, and 1; mixed to nothing it is the sound to the bit.
