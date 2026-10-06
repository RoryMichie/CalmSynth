# Formant filter

## 1. What it is

Five band passes in parallel at a vowel's formants, so that a bright sound through it, a saw for one, speaks. The vowel is an input that glides from a through e, i, and o to u; the shift moves every formant, for a smaller or larger throat.

Its short name is "formant". A new one is the vowel a, unshifted.

Code: engine/src/modules/tone.rs (`Formant`).

## 2. Ports and settings

Inputs:

* audio.
* vowel: 0 (a), 1 (e), 2 (i), 3 (o), 4 (u), and between; rests at 0, what is connected adds; a new modulation reaches 0 to 1, a nudge is 0.25. Held from 0 to 4.
* shift: semitones, rests at 0, what is connected adds; a new modulation runs -1 to 1, a nudge is 1. Held within 48 either way.

No settings. Output: audio. Voicing: follows its inputs.

## 3. How it works

A tenor's formants, from the tables commonly given for formant synthesis: for each vowel, five of (hertz, bandwidth in hertz, level in dB).

```text
a  (650, 80, 0)  (1080, 90, -6)   (2650, 120, -7)  (2900, 130, -8)   (3250, 140, -22)
e  (400, 70, 0)  (1700, 80, -14)  (2600, 100, -12) (3200, 120, -14)  (3580, 120, -20)
i  (290, 40, 0)  (1870, 90, -15)  (2800, 100, -18) (3250, 120, -20)  (3540, 120, -30)
o  (400, 40, 0)  (800, 80, -10)   (2600, 100, -12) (2800, 120, -12)  (3000, 120, -26)
u  (350, 40, 0)  (600, 60, -20)   (2700, 100, -17) (2900, 120, -14)  (3300, 120, -26)
```

Between two vowels, at t of the way, each formant's frequency moves in octaves, its bandwidth and its level in dB in straight lines; the shift scales frequency and bandwidth alike:

```text
scale = 2^(shift / 12)
f     = f0 (f1 / f0)^t * scale
width = (b0 + (b1 - b0) t) * scale
level = 10^((l0 + (l1 - l0) t) / 20)
out   = sum over the five of level * k * v1,  k = clamp(width / f, 0.002, 10)
```

Each band is a state-variable filter's band pass, 0 dB at its centre (docs/modules/filters/filter.md), its coefficients worked out every sample.

## 4. Tests

testing/tests/effects.rs: through the vowel a, a sine at 650 Hz comes out at full level within 0.05, and one at 1800 Hz under a tenth of that.
