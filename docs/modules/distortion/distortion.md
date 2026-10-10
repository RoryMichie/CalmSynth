# Distortion

## 1. What it is

A waveshaper: the sound times its drive, through a shape, mixed with the sound. The shapes are soft (tanh), hard (held at 1), fold (a sine, folding back past 1), and lopsided (tanh moved by a bias, for even harmonics). Each is antialiased by its antiderivative and oversampled, 4 times to begin with, since a shape makes harmonics far above half the rate that fold back as tones that are no harmonic of anything.

The player's list shows a shortcut for each shape: "soft clipper", "hard clipper", "wavefolder", "lopsided shaper", and for Serum's, "tube shaper", "soft knee clipper", "diode clipper", "diode sine shaper", "linear wavefolder", "sine wavefolder", "zero square shaper", "asymmetric shaper", "rectifier", "sine shaper", "stomp box", "tape saturator". A new distortion is soft, drive 6 dB, bias 0.2, mix 1, oversampled 4 times.

Code: engine/src/modules/effects.rs (`Distortion`) over dsp/src/shaper.rs and dsp/src/oversample.rs.

## 2. Ports and settings

Inputs:

* audio.
* drive: dB, rests at 6, what is connected adds in dB; the module is given the gain the dB are (docs/engine/modulation.md), held at 200 dB either way. A new modulation runs 0 to 6 dB, a nudge is 1, a host's automation reaches -24 to 36.
* bias: rests at 0.2, what is connected adds; a host's automation reaches -1 to 1. Used by the lopsided shape only.
* mix: 0 to 1, rests at 1, what is connected adds.
* amount: 0 to 1, rests at 0.5, what is connected adds. Serum's shapes' own drive, inside the curve; used by them only.

Settings:

* shape: soft, hard, fold, lopsided, and Serum's, tube, soft knee, diode, diode sine, linear fold, sine fold, zero square, asymmetric, rectify, sine shaper, stomp box, tape.
* oversampling: none, 2 times, 4 times, 8 times.

Output: audio. Voicing: follows its inputs. Latency: none declared (see section 3.3).

## 3. How it works

### 3.1 The shapes

```text
soft      f(x) = tanh x                       F(x) = log cosh x
hard      f(x) = clamp(x, -1, 1)              F(x) = x^2 / 2 within 1, |x| - 1/2 beyond
fold      f(x) = sin(pi x / 2)                F(x) = -cos(pi x / 2) / (pi / 2)
lopsided  f(x) = tanh(x + b) - tanh b         F(x) = log cosh(x + b) - x tanh b
```

Serum's distortion modes, read from its code (reference/serum-distortion.md), each with the amount d as its own drive, inside the curve; shaped sample by sample, with no antiderivative, as Serum's are, and oversampled as the others:

```text
tube         g = k / (1 - k), k = 0.989 d;  x (1 + g) / (1 + g |x|), held at 1
soft knee    v = (1 + 2.949 d^3) x;  past a half, 0.5 + t / (1 + t), t = |v| - 0.5
diode        e = 100 (d^3 + 0.21);  (|x| + e) x / (1 + (e + 1.4) |x| + x^2)
diode sine   v = 21.709 d x;  sin(v + 0.0797) - 0.0796, 0.57 above 2.5, -0.68 below -2.5
linear fold  v = (1 + 2129.92 d^3) x;  folded at 1 and -1, each fold 0.925 as tall
sine fold    v = (1 + 2129.92 d^3) x;  v within 1, sin(pi v / 2) beyond
zero square  v = x + d sgn x;  sgn v 0.9 atan((1.1 |v|)^5)^(1/5)
asymmetric   v = (1 + 20 d^2) x;  v / sqrt((v + (0.0515 v + 0.03899) v)^2 + 0.6211), held at 1
rectify      -|x| (1 + 20 d^2), held at 1
sine shaper  k = d^2 + 0.05;  y = -0.9671 k sin((14.45 k + 0.5) x);  three times y = (2 |y| - 4) y;  0.5 y
stomp box    g = 1 + 7 d;  g x up to 0.8, past it sgn x + 0.2 g (x - sgn x) / (g - 0.8), not held
tape         g = 1 + 3 d;  g x up to 2/3, past it sgn x cos(0.8 pi g (x - sgn x) / (3 (g - 2/3))), not held;
             x as it is at g of 1.0001 or less
```

log cosh is worked as |x| + log(1 + e^(-2|x|)) - log 2, which does not overflow. The pickup's shape is the same shaper's fifth (docs/modules/distortion/pickup.md).

### 3.2 Antiderivative antialiasing

The first-order antiderivative antialiasing of Parker, Esqueda, and Bilbao (2016): rather than the shape of each sample, the mean of the shape over the straight line from the sample before,

```text
y[n] = (F(x[n]) - F(x[n-1])) / (x[n] - x[n-1])
y[n] = f((x[n] + x[n-1]) / 2)          where the two differ by 1e-6 or less
```

which is a low pass of the shaped signal taken before it is sampled. It is worked in double precision, since the difference of two antiderivatives loses the rest, and is half a sample late. Where the bias moves, the antiderivative before is taken again at the new bias.

### 3.3 Oversampling

The sound is raised to 2, 4, or 8 times the rate by halfband filters, shaped there, and brought back down (dsp/src/oversample.rs). Each halfband is Laurent de Soras's polyphase IIR as Surge XT's HalfRateFilter has it (reference/ladder-filters.md, section 2.1), with Surge's steep coefficients of order 12: 104 dB of rejection, a transition band of 0.01 of the higher rate. Each path is a chain of first-order allpasses, y[n] = c (x[n] - y[n-1]) + x[n-1], the even coefficients one path and the odd the other; going up both paths take the sample and give the two in turn, going down each takes one of a pair and the output is half their sum. Cascaded for 4 and 8 times; written a sample at a time rather than in Surge's SSE.

Being IIR the halfbands are late by a few samples, by a delay that differs with frequency, so it is not declared. That is why the dry sound is mixed in at the higher rate: dry and wet pass the same filters and do not comb when mixed.

Oversampling belongs to the module because its algorithm leans on it; the engine itself runs at the host's rate.

## 4. Measured

* Antialiasing alone, a 3013 Hz sine driven four times over: folds back 6.0 dB less soft, 7.0 hard, 6.2 folded, and 5.6 lopsided, by Parseval. A sweep of whole-hertz bins had missed the aliases, being blind to other whole-hertz tones over a second.
* A 3700 Hz sine driven four times over (12.04 dB), antialiased throughout, oversampled 4 times against none: 87.4 dB less folded back soft, 48.9 hard (68.8 at 8 times: hard clipping's harmonics fall only as 1 / k^2), 86.3 folded, 87.1 lopsided. At 3013 Hz the lopsided shape had looked 60 dB worse: its 8th harmonic, 24104 Hz, falls in the halfbands' transition band and folds to just below 24 kHz, unheard.
* The halfbands up and down again are level within 0.01 dB to 18 kHz at every factor, with an image or a fold 100 dB down.
* A saw through it at 8 voices: 1.48 percent of real time with no oversampling, 4.17 at 2 times, 7.91 at 4, 14.5 at 8; about 0.8 percent a voice at 4 times, most of it the antiderivatives' exponentials and logarithms at the higher rate.

## 5. Tests

* dsp/src/shaper.rs: antialiasing folds back at least 5 dB less for every shape; a quiet signal through soft is tanh of the mean of the last two samples.
* dsp/src/oversample.rs: up and down again is the sound in level below 20 kHz; going up leaves no image worth hearing; going down keeps out what would fold back.
* testing/tests/effects.rs: oversampled 4 times, a 3700 Hz sine folds back at least 80 dB less (45 for hard) than with none; mixed to nothing with no oversampling, it is the sound to the bit.

## 6. Open

* The lopsided shape leaves an offset, as any curve that is not odd does: driven 17 dB with a bias of 0.5, an FM bass came out with a mean of -0.36, which wastes headroom and thumps where a note starts and stops. A patch puts a DC blocker after it (the CalmSynth-Factory patch Punchy FM Bass does). Whether the distortion should take the offset out itself with the lopsided shape, as most hardware does with a capacitor, is open; it would change saved patches by their offset alone.
