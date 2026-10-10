# Hall reverb

## 1. What it is

A reverb, Serum's Hall as its code builds it (reference/serum-reverb.md, section 2): both sides summed into a pre-delay and an allpass, a high cut and a low cut, then five combs for each side with a low pass in each loop, each side's sum through six allpasses in a row, and the two sides crossed by the width. The Serum import makes Serum's reverb in its Hall mode with it. A new one is a large, slightly damped room at a quarter wet. Its short name is "hall".

Code: engine/src/modules/reverb.rs (`HallReverb`) over dsp/src/hall.rs (`Hall`).

## 2. Ports

Inputs, each one channel, what is connected adding:

* audio.
* size: rests at 0.8, held to 0 to 1. The combs feed back 0.97 times it and read 0.395 plus 0.582 times it of their lines. Serum's knob is 1 - (1 - k)^6.
* pre-delay: seconds, rests at 0, held to 0 to 0.25. Serum's Decay knob is 0.25 k^2.
* damping: rests at 0.2, held to 0 to 1: how much of its last value each comb's low pass keeps. Serum's Spin Rate knob is 0.95 k^2.
* low cut: hertz, rests at 60, two one-poles taking the low end out of what goes into the room; at half the rate it hears nothing.
* high cut: hertz, rests at 8,000, two one-poles darkening what goes in; at half the rate it hears everything.
* width: rests at 1, held to 0 to 1: 0 gives both sides the same, 1 each its own combs. Serum's Spin Depth knob as it is.
* dry, wet: plain multipliers, rest at 1 and 0.25.

No settings. Output: audio. Voicing: global.

## 3. How it works

As reference/serum-reverb.md, section 2, has it, with the lengths scaled from 44.1 kHz by the rate, so the room is the same at any rate (Serum's lengths are samples whatever the rate). Each one-pole is the bilinear y = (1 - p)/2 (x + x') + p y' with p = tan(pi/4 - pi f / rate), its input held to -1 and 1 as Serum's is; the import turns Serum's knob into the hertz whose pole at 44.1 kHz is Serum's 1 + 1.6 x^2 - 3.6 x of x = c^2. The comb lengths come from the size each sample, floored, so moving the size steps the lines a sample at a time, as Serum's do.

```text
x = pre-delay(l + r);  a = allpass 661 (x);  u = 0.2 x + 0.04 a
u = high cut(u);  u = u - low cut'(u)
each side: sum of five combs of u, through six allpasses of 0.68
out = dry (l, r) + wet ((1 + w)/2 own + (1 - w)/2 other)
```

## 4. Tests

* dsp/src/hall.rs: a click comes back after the shortest comb (747 samples at size 0 and 44.1 kHz) and not before; the tail at a size of 0.95 outlasts one at 0.6 by over 20 dB; at no width both sides are the same to the bit; a low cut at half the rate is silence and a high cut there lets a sound through whole; finite at every extreme.
* testing/tests/kinds.rs: the same bits in any blocks, every part described; testing/tests/allocation.rs: nothing allocated while it plays.
* Measured against Serum: a model of the code as read, run over Serum's own dry sound, gives Serum's wet 31 to 75 dB under it (reference/serum-reverb.md, section 2). Imported, PLUCK - Afterlife came from 13.2 to 2.8 dB heard from Serum, and 80 presets with the Hall from a median of 8.6 to 5.2 (64 better, 4 worse).

## 5. Open

* Whether Serum makes its lengths and its filters' scale at the host's rate is not known, as serum-host plays at 44.1 kHz; if it does not, its room shrinks at a higher rate, where this module keeps the room's sound in time and hertz.
