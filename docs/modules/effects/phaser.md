# Phaser

## 1. What it is

The sound through a chain of first-order allpasses whose frequency sweeps from low to high and back, fed back, and mixed with the sound; at a mix of a half the notches are deepest. For a phaser that stands still at a pitch, keytracked, the static phaser in the filters.

Code: engine/src/modules/effects.rs (Phaser).

## 2. Ports and settings

* **audio** in, stereo.
* **rate**, Hz, multiplies. Default 0.3.
* **low**, Hz, multiplies. Default 200. At least 1 Hz.
* **high**, Hz, multiplies. Default 3000. At least 1 Hz.
* **feedback**, adds, held from -0.95 to 0.95. Default 0.4.
* **mix**, adds, 0 to 1. Default 0.5.
* **audio** out, stereo.
* **stages**, a setting, 2 to 12, default 4.

It follows what feeds it. Latency 0.

## 3. How it works

The sweep is even in octaves: the stages' frequency is low times (high / low) to the power of a sine from 0 to 1. Each stage is a first-order allpass in trapezoidal (zero-delay feedback) form, twice its one-pole low pass less what went in. Per sample and channel c:

```
swing  = 0.5 + 0.5 sin(2 pi (phase - c / 4))           the right a quarter cycle behind
f      = low * (high / low) ^ swing
a      = g / (1 + g),  g = tan(pi f / rate)             f held under half the rate
s      = x[c] + feedback * back[c]
for each stage:
    v     = (s - z) a
    lp    = v + z
    z     = lp + v
    s     = 2 lp - s
back[c] = s
out[c]  = x[c] (1 - m) + s m
phase  += rate / sample rate   (wrapped)
```

## 4. Tests

testing/tests/effects.rs, `a_phaser_fed_back_hard_stays_finite_and_moves`.
