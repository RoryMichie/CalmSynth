# Lush reverb

## 1. What it is

Surge XT's Reverb 2: the sound diffused by allpasses, then a loop of four blocks, each allpasses, damping, and a slowly swinging delay. Its controls are in natural units, resting where Surge's defaults sound, and its decay is the true time to fall 60 dB.

Code: engine/src/modules/surge_reverbs.rs (Reverb2), over dsp/src/reverb2.rs, ported from sst-effects' Reverb2.h and sst-basic-blocks' quadrature oscillator (GPL-3.0-or-later; CREDITS.md).

## 2. Ports and settings

* **audio** in, stereo.
* **pre-delay**, seconds, adds. Default 0.0625. Held from 0 to 2, and at least a sample.
* **size**, multiplies, 0.5 to 2. Default 1. A multiplier of every length (Surge's room size of -100 to 100 percent is 2^-1 to 2^1); it moves as it plays.
* **decay**, seconds to fall 60 dB, adds. Default 2.8 (Surge's default of 2^0.75 s, counted truly). Held from 0.01 to 1000.
* **diffusion**, adds, 0 to 1. Default 1. The input allpasses' strength, 0.7 times it their coefficient.
* **buildup**, adds, 0 to 1. Default 1. The loop allpasses' strength, likewise.
* **modulation**, seconds of swing, adds, 0 to 0.005. Default 0.0025 (Surge's 50 percent).
* **damping**, Hz, multiplies. Default 14000 (Surge's 20 percent). The loop's one-pole low pass.
* **low damping**, Hz, multiplies. Default 300. The loop's one-pole high pass.
* **width**, multiplies. Default 1. What the side is multiplied by.
* **mix**, adds, 0 to 1. Default 0.33.
* **audio** out, stereo.

No settings. Global when made. Latency 0.

## 3. How it works

Control values are worked out every 32 samples of its own count and moved in a line over the 32, as Surge's are once a block. Lengths in milliseconds at a size of 1, Surge's own, scaled by the size and truncated to samples:

* input allpasses 4.76, 6.81, 10.13, 16.72;
* the four blocks' allpasses 38.2 and 53.4, 44.0 and 41.0, 48.3 and 60.5, 38.9 and 42.2;
* the delays 178.8, 126.5, 106.1, 139.4; their taps left 80.3, 59.3, 97.7, 122.6 and right 35.5, 101.6, 73.9, 80.3, with gains 1.5/4, 1.2/4, 1/4, 0.8/4.

Per sample:

```
input  = pre-delayed (L + R) / 2, through the four input allpasses (coefficient 0.7 diffusion)
lfos   = [sin, -cos, -sin, cos] of a 0.25 Hz phase                  a quadrature sine
x      = what the loop left last sample
for block b:
    x += input
    x  = through the block's two allpasses (coefficient 0.7 buildup)
    hi = c hi + (1 - c) x;   x = hi                                  c = exp(-2 pi damping / rate)
    lo = (1 - d) lo + d x;   x -= lo                                 d = 1 - exp(-2 pi low damping / rate)
    read the delay at its length less swing * lfos[b], in Surge's whole 256ths of a sample,
        between the two samples either side in a line
    wet_left  += tap_left[b]  * gain[b];   wet_right += tap_right[b] * gain[b]
    push x into the delay
    x = delay output * g,   g = 0.001 ^ (loop seconds * size / (4 decay))
mid, side = (L + R) / 2, (L - R) / 2 * width
```

A trip round all four blocks falls by 0.001 ^ (loop / decay). The loop's length counts its eight allpasses beside its delays, 0.5508 + 0.3665 seconds at a size of 1, an allpass's group delay being its length on average over frequency. The allpasses have Surge's form, w = x - c d, out = d + c w.

### 3.1. Where it differs from Surge

* Surge's decay counts only the loop's delays, so it rings about 1.67 times as long as it says; here the decay is the time to fall 60 dB.
* Surge never moves its low damping's smoothed value from the first it was given, an oversight; here it follows its input.
* Its allpasses read their lengths' samples ago exactly as the size moves, where Surge's circular buffers jump.
* Not ported: tempo sync of the pre-delay, and the two-block mix fade.

## 4. Measured

Falling within 6 percent of its decay at 2 and 4 seconds, whatever the diffusion and buildup from a quarter up. On a saw note with every default, the tail fell 60 dB in 2.25 s at a decay of 2.8: its damping, high and low, shortens a broad tail.

## 5. Tests

* dsp/src/reverb2.rs: `it_falls_60_db_in_its_decay`, within 15 percent at 2 and 4 s; `its_sides_differ_and_a_width_of_nothing_is_mono`.
* testing/tests/surge_reverbs.rs: `the_lush_reverb_is_the_same_whatever_the_blocks`, the size, decay, modulation, and low damping moved as it plays, to the bit in blocks of 1, 31, 32, 33, and 500; finite, heard, and quieter in its second second than its first.
