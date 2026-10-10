# Spread phaser

## 1. What it is

A phaser, Serum's as its code builds it (reference/serum-chorus.md, section 4): eight first-order allpass stages in four pairs, each pair at its own multiple of the frequency, their frequencies swept up and back by a triangle, with feedback from the last stage to the first, mixed with the sound. The right channel's sweep runs ahead of the left's by the stereo input. The Serum import makes Serum's phaser with it. A new one is Serum's as it starts, half wet. Its short name is "spread".

Code: engine/src/modules/delays.rs (`SpreadPhaserEffect`) over dsp/src/spread_phaser.rs (`SpreadPhaser`).

## 2. Ports

Inputs, each one channel, what is connected adding but the rate's multiplying:

* audio.
* rate: hertz, rests at 0.078, held to 20. Serum's knob is 20 k^4.
* frequency: hertz, rests at 565.69, held to 20 to 10,000. The pairs sit at 2.5, 1.5, 0.75, and 0.625 times it. Serum's knob is 20 * 800^k, held to 10 kHz (its display says 900^k).
* depth: octaves, rests at 2.05, held to 5: how far the stages sweep up at the triangle's top, nearly, where they are well below half the sample rate. Serum's knob is log2(1 + 8 pi' k^3), pi' as below.
* feedback: rests at 0.792, held to 0.99 either way. Serum's knob is 0.99 k.
* stereo: cycles, rests at 0.5: how far the right's sweep runs ahead of the left's. Serum's knob as it is.
* dry, wet: plain multipliers, rest at 0.75 and 0.5.

No settings. Output: audio. Voicing: follows its inputs.

## 3. How it works

```text
p += rate / sample rate, wrapped to 0..1
channel c: t = frac(p + (stereo if c is the right)), 1 - t past a half (a triangle from 0 to a half)
c_i = 2 sin(pi' RATIOS_i frequency / sample rate), RATIOS = 2.5, 1.5, 0.75, 0.625, pi' = 3.1419528
m = 1 + 2 (2^depth - 1) t
a_i = (1 - c_i m) / (1 + c_i m)
u = x + feedback y_previous
eight stages, two at each a_i in turn: o = s - a u;  s = u + a o;  u = o
y = u;  out = dry x + wet y
```

Each stage is the allpass (z^-1 - a) / (1 - a z^-1). pi' is Serum's constant, a little over pi, kept as Serum has it. c is about twice the usual bilinear tan(pi f / rate), so a stage's quarter turn sits near twice its pair's frequency. The four multiples are Serum's spread of a half, which no knob of Serum's changes.

## 4. Tests

* dsp/src/spread_phaser.rs: with no feedback and only the wet, sines at 100 Hz, 1 kHz, and 8 kHz come out at their level; dry and wet alike cut a notch keeping under 1 percent of the power; finite with every input at its most.
* testing/tests/kinds.rs: the same bits in any blocks, every part described; testing/tests/allocation.rs: nothing allocated while it plays.
* Measured against Serum on one saw voice: held still, the harmonics' levels through it match a model of Serum's code to 0.01 dB, and Serum's to within 1 dB; moving at 2.6 Hz, the model run over Serum's own dry sound gives Serum's phased sound 35 dB under it, once its sweep is started where Serum's was.

## 5. Open

* Serum's sweep runs free while its effects are awake, and stops while they sleep after a silence; here it starts at the bottom when the module is made. A comparison with serum-host finds Serum's sweep where the first note's length and release left it (frac(rate * 1.58 s) for PLUCK - Percussive held 1.5 s).
