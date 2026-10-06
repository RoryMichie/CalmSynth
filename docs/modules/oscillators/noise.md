# Noise

## 1. What it is

A noise generator in three colours, white, pink, and brown, all equally loud. For breath in a pad, the snap of a snare, wind and surf, or something to excite a string or resonator with.

Code: engine/src/modules/noise.rs (Noise), its random numbers from engine/src/modules/random.rs. The list's shortcuts "white noise", "pink noise", and "brown noise" each make it with that colour.

## 2. Ports and settings

* No inputs.
* **audio**, the noise, stereo.
* **colour**: white, pink, or brown. Default white.
* **stereo**, a switch. On, each channel has noise of its own; off, both channels are the same. Default on.

It is per voice when made.

## 3. How it works

### 3.1. Random numbers

Each voice draws from streams of its own, so the noise is the same whatever the host's blocks. Voice number v (from 1) seeds its left stream with 2v and its right with 2v + 1:

```
seed(n):                    SplitMix64's step on n + 1, spreading neighbouring numbers apart
draw(s):                    s ^= s << 13; s ^= s >> 7; s ^= s << 17      (xorshift64)
                            return (s >> 11) / 2^52 - 1                   in [-1, 1)
```

With stereo off only the left stream is drawn and copied to the right.

### 3.2. Colours

Every colour is scaled to the loudness of white noise, whose samples lie evenly in [-1, 1): an RMS of 1 / sqrt(3), 4.8 dB below full scale. Pink and brown pass 1 now and then.

* **White**: the draws themselves.
* **Pink**, -3 dB an octave: Paul Kellet's refined filter of white noise (the seven-term version from the music-dsp archive), scaled by 0.332, which was measured over ten seconds.

```
b0 = 0.99886 b0 + 0.0555179 w
b1 = 0.99332 b1 + 0.0750759 w
b2 = 0.96900 b2 + 0.1538520 w
b3 = 0.86650 b3 + 0.3104856 w
b4 = 0.55000 b4 + 0.5329522 w
b5 = -0.7616 b5 - 0.0168980 w
pink = b0 + b1 + b2 + b3 + b4 + b5 + b6 + 0.5362 w
b6 = 0.115926 w
out = 0.332 pink
```

* **Brown**, -6 dB an octave: a leaky integrator, b = (b + a w) / (1 + a) with a = 0.02, scaled by 10.05. The scale is worked out, not measured: the mean square of b is (a / (1 + a))^2 / (1 - 1 / (1 + a)^2) times white's, and the reciprocal of its square root is 10.05. The integrator's leak flattens it below fs ln(1.02) / (2 pi): about 140 Hz at 44.1 kHz, 151 Hz at 48 kHz.

## 4. Measured

Cost (render/benches/instrument.rs, 32 voices, blocks of 64 at 48 kHz): 1.6 ns a sample a voice with both channels the same, 2.6 with each its own.

## 5. Tests

testing/tests/noise.rs: every colour's RMS within 5 percent of white's, and white's within 0.01 of 1 / sqrt(3), over ten seconds; the colours darken from white to pink to brown, by the RMS of the first difference against the RMS; stereo noise differs between channels and mono does not.

## 6. Open

* Kellet's coefficients are for 44.1 kHz; at other rates the pink bends a little from a true -3 dB an octave, and brown's corner moves with the rate. Not corrected.
