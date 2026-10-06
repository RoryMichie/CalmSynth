# Classic reverb

## 1. What it is

Surge XT's Reverb 1, which Surge calls its classic: sixteen delay lines fed back through a Householder matrix, four room shapes, a size, an EQ on what comes out, and a width. Its controls are in natural units, resting where Surge's defaults sound. The name is "classic reverb" because a kind's name may not end in a digit (modules are numbered after it).

Code: engine/src/modules/surge_reverbs.rs (Reverb1), over dsp/src/reverb1.rs, ported from sst-effects' Reverb1.h and sst-filters' BiquadFilter.h (GPL-3.0-or-later; CREDITS.md).

## 2. Ports and settings

* **audio** in, stereo.
* **pre-delay**, seconds, adds. Default 0.0625 (Surge's 2^-4). Held from 0 to 1.
* **decay**, seconds to fall 60 dB, adds. Default 2. Held from 0.01 to 1000.
* **damping**, Hz, multiplies. Default 12000 (Surge's 20 percent). Where each line's one-pole low pass is.
* **low cut**, Hz, multiplies. Default 110. At 0 or below, none.
* **peak frequency**, Hz, multiplies. Default 440.
* **peak gain**, dB, adds. Default 0.
* **high cut**, Hz, multiplies. Default 28000 (Surge's 72 semitones over 440 Hz). Past half the rate, none.
* **width**, multiplies. Default 1. What the wet sound's side is multiplied by; 0 is mono.
* **mix**, adds, 0 to 1. Default 0.5.
* **audio** out, stereo.
* **shape**, a setting: type 1, 2, 3, or 4, Surge's room shapes. Default type 1.
* **size**, a setting, 0.05 to 2, default 1 (Surge's 50 percent): a multiplier of the shape's lengths.

Shape and size are settings, where Surge's size moves as it plays, because they set the lines kept. Global when made. Latency 0.

## 3. How it works

Control values are worked out once every 32 samples of the module's own count, as Surge does once a block, so it is the same whatever the host's blocks; the filters' coefficients move in a line over each 32.

Each shape is sixteen lengths, Surge's own, in 256ths of a sample at 44.1 kHz, scaled by the size and by rate / 44100; the lines are read at whole samples. Per sample:

```
tap_t   = p tap_t + (1 - p) line_t[length_t]          one-pole damping, p = exp(-2 pi damping / rate) held 0.01 to 0.99
fb      = -(2 / 16) sum_t tap_t + pre-delayed mono input      the Householder matrix I - (2/16) 1 1^T
line_t <- g_t (fb + tap_t),   g_t = 0.001 ^ (length_t seconds / decay)
wet     = taps panned evenly left to right, gains sqrt(0.5 -+ 0.495 (2t/15 - 1)), summed
wet     = high pass (RBJ, Q 0.5) at the low cut       where it is above 0
        -> Orfanidis peaking band, two octaves wide, at the peak frequency and gain (Surge's peakEQ)
        -> Surge's LP2B low pass, Q 0.5, at the high cut      where it is under half the rate
mid, side = (L + R) / 2, (L - R) / 2 * width
out     = x (1 - mix) + [mid + side, mid - side] mix
```

The input is made mono, (L + R) / 2, before the pre-delay. The biquads are in transposed direct form II in double precision. LP2B is a low pass that keeps a little more of the top than RBJ's, its gain at half the rate matched to the analog filter's.

### 3.1. Where it differs from Surge

* Surge's lengths are samples at whatever the rate is, so its rooms grow smaller at higher rates; here they are taken as samples at 44.1 kHz and scaled to the rate.
* Every control is in natural units: decays and pre-delays in seconds, not Surge's powers of two; the damping's coefficient c as the frequency f with c = exp(-2 pi f / rate); filters in hertz, not semitones from 440; the width a multiplier of the side, Surge's 0 dB being 1.
* Not ported: tempo sync of the pre-delay, and Surge's two-block mix fade; a mix moved in a step here moves in a sample.

## 4. Measured

On a saw note with every default, the tail fell 60 dB in 2.15 s at a decay of 2.

## 5. Tests

* dsp/src/reverb1.rs: `it_falls_60_db_in_its_decay_in_every_shape`, within 12 percent at 0.5 and 2 s; `a_flat_band_passes_and_a_boost_boosts_at_its_frequency`, 12 dB at its centre within 0.1, and no filter at 0 dB.
* testing/tests/surge_reverbs.rs: `the_classic_reverb_is_the_same_whatever_the_blocks`, an impulse at the key, wholly wet, the decay, band gain, damping, and width moved as it plays, to the bit in blocks of 1, 31, 32, 33, and 500; finite, heard, and quieter in its second second than its first.
