# The soft clipper rings past 1 at 4 times oversampling

At 4 times oversampling, the soft clipper's output passes 1 on bright noise: the downsampling filter rings after the clip. Found by the factory agents. A clipper meant as a ceiling should hold it, by clipping again after the filter or by a filter that does not overshoot.

## 1. What it is

The halfbands (dsp/src/oversample.rs) are IIR, so their phase is not linear, and going up and down again disperses what passes through them. White noise of samples within 1 comes back with its peaks spread to those of Gaussian noise of the same power. Measured, the loudest sample of a second of white noise, fully wet through the soft shape:

| Drive | None | 2 times | 4 times | 8 times |
| --- | --- | --- | --- | --- |
| 0 dB | 0.76 | 1.57 | 1.74 | 1.81 |
| 6 dB | 0.96 | 2.13 | 2.44 | 2.45 |
| 24 dB | 1.00 | 2.67 | 3.14 | 3.25 |

So it is not a little ringing after the clip: at 0 dB, where the shape barely bends, the halfbands alone more than double the peaks of noise.

## 2. Why it is not fixed

Holding the output within 1 again after the halfbands, for the shapes held within 1 (soft, hard, fold, tube, diode, the folds, zero square, asymmetric, rectify), when fully wet and oversampled, holds the ceiling; but a clip at the host's rate is what the oversampling is there to avoid. testing/tests/effects.rs's oversampling_a_distortion_folds_back_far_less then fails: a 3700 Hz sine driven four times into the soft shape at 4 times folds back 3.4 dB more than with no oversampling, where it folded back 87 dB less. That changes every hard-driven patch, beyond the bug.

The choices, each changing how patches sound, so the player's to make:

* Linear-phase halfbands (FIR): no dispersion, so noise keeps its peaks, with only the filter's own overshoot left (a few percent on a clipped edge); but declared latency, and more work a sample.
* A soft ceiling after the halfbands that leaves anything below about 0.9 alone: aliasing only from the peaks it bends, and only on material that passes 1 now.
* None: say the ceiling holds within the oversampled shape, and put a limiter after it where a ceiling is wanted.
