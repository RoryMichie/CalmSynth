# EQ band

## 1. What it is

One band of an equalizer: a bell (the gain at its frequency, 0 dB far from it, as wide as its Q says), a low shelf (the gain below its frequency, half of it there), or a high shelf (the gain above). It is a module of its own, not a response of the core filter, so that the filter's ports stay as they are.

The player's list shows three shortcuts under filters/EQ: "bell", "low shelf", "high shelf". Its short name is "EQ". A new one is a bell at 1000 Hz, 0 dB, Q 1.

Code: engine/src/modules/tone.rs (`EqBand`) over dsp/src/eq.rs.

## 2. Ports and settings

Inputs:

* audio.
* frequency: hertz, two channels, rests at 1000, what is connected adds; a new modulation reaches 1000 Hz above, a nudge is 50 Hz. Held from 0 to 0.499 of the rate.
* gain: dB, two channels, rests at 0, what is connected adds; a new modulation runs -6 to 6 dB, a nudge is 1 dB. Held within 36 dB either way. It is a plain number in dB, worked into the filter's coefficients, not an input mapped to a gain.
* Q: rests at 1, what is connected adds, held from 0.1 to 25; a host's automation reaches 0 to 30.

Setting: band, one of bell, low shelf, high shelf.

Output: audio. Voicing: follows its inputs.

## 3. How it works

Andrew Simper's "Linear trap SVF" equalizer forms, as Surge's CytomicSVF has them: the state-variable filter (docs/modules/filters/filter.md) with its input, its band pass before damping v1, and its low pass v2 mixed. With A = 10^(dB / 40):

```text
bell        g = tan(pi f / rate),           k = 1 / (Q A)   y = x + k (A^2 - 1) v1
low shelf   g = tan(pi f / rate) / sqrt A,  k = 1 / Q       y = x + k (A - 1) v1 + (A^2 - 1) v2
high shelf  g = tan(pi f / rate) * sqrt A,  k = 1 / Q       y = A^2 x + k (1 - A) A v1 + (1 - A^2) v2
```

The coefficients are worked out every sample, with Surge's fast tan.

## 4. Tests

* dsp/src/eq.rs: a bell at -12 and +6 dB is its gain at its frequency within 0.1 dB and within 0.2 dB of flat a long way off; each shelf is its gain at its end within 0.1 to 0.2 dB, flat at the other, and half its gain at its frequency within 0.1 dB.
* testing/tests/effects.rs: each band at 0 dB gives back the sound within 1e-5.
