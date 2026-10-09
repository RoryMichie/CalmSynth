# Ladder filter

## 1. What it is

Four one-pole stages in a loop fed back from the last to the first, with one tanh where the loop begins, so that it saturates as a transistor ladder does. Its responses are mixes of the stages, as the Oberheim Xpander's are.

The player's list shows it as four shortcuts under filters/ladder: "ladder low pass 24 dB", "ladder low pass 12 dB", "ladder band pass", "ladder high pass". A new one is a 24 dB low pass at 1000 Hz, Q 0.7071, drive 0 dB. Its short name is "ladder".

Code: engine/src/modules/filter.rs (`Ladder`) over dsp/src/ladder.rs.

## 2. Ports and settings

Inputs:

* audio.
* cutoff: hertz, two channels, rests at 1000, what is connected adds; as the core filter's (docs/modules/filters/filter.md). Held from 0 to 0.499 of the rate.
* Q: the gain at the cutoff over the passband, rests at 0.7071, what is connected adds. Held from 0.25 (no feedback, no resonance) to 400 (feedback 3.9875, short of self-oscillation at 4; a struck ladder at 1 kHz rings 60 dB down in about 1.2 s there, as Serum's MG filters at full resonance do). A host's automation reaches 0 to 30.
* drive: dB, rests at 0, what is connected adds in dB; the module is given the gain the dB are (an input in dB, docs/engine/modulation.md). A new modulation runs 0 to 6 dB, a nudge is 1 dB, a host's automation reaches -24 to 24. The gain is held at no less than 0.01.

Settings:

* response: low pass 24 dB, low pass 12 dB, band pass, high pass, low pass 6 dB, low pass 18 dB. The 6 and 18 dB low passes are the first and third stages' outputs, the loop still round all four; Serum's MG Low 6 and 18 are these (docs/cli/import.md).
* key tracking: a number, 0 to begin with, as the core filter's.

Output: audio. Voicing: follows its inputs.

## 3. How it works

Each stage is a trapezoidal one-pole, y = G in + (1 - G) s with G = g / (1 + g) and g = tan(pi cutoff / rate). The loop is solved as though linear in one division, and the solved input to the first stage is then put through a tanh, as Surge XT's OB-Xd four-pole and K35 and Vital's Sallen-Key do (reference/ladder-filters.md, section 7.2, item 3). Nobody iterates.

```text
G = n / (n + d)        (Surge's rational tan, n / d, without a second division)
k = (4 Q - 1) / (Q + 1)
known = (1 - G)(G^3 s1 + G^2 s2 + G s3 + s4)
u = fast_tanh((drive x - k known) / (1 + k G^4))
each stage: v = G (in - s), y = v + s, s = y + v      (y1 from u, y2 from y1, ...)
low pass 24 dB  y4
low pass 12 dB  y2
low pass 6 dB   y1
low pass 18 dB  y3
band pass       2 (y2 - 2 y3 + y4)
high pass       u - 4 y1 + 6 y2 - 4 y3 + y4
out = mixed * (1 + k) / drive
```

With P = 1 / (1 + s) and the loop linear, each response is (1 + k) times

```text
low pass 24 dB  P^4 / (1 + k P^4)
low pass 12 dB  P^2 / (1 + k P^4)
low pass 6 dB   P / (1 + k P^4)
low pass 18 dB  P^3 / (1 + k P^4)
band pass       2 (P^2 - 2 P^3 + P^4) / (1 + k P^4)
high pass       (1 - P)^4 / (1 + k P^4)
```

Why the numbers are as they are:

* The 1 + k puts the passband back at 0 dB, which the feedback takes away. The low pass's gain at the cutoff over the passband is then (1 + k) / (4 - k), which is the Q; k is solved from the Q asked for.
* The drive multiplies the input before the tanh and divides the output after it, so it changes how hard the filter saturates and not how loud a quiet signal is.

`fast_tanh` is Surge's continued fraction with x held within 5 either way: within 1.01e-4 of tanh.

## 4. Measured

* A quiet signal through any response is its linear formula within 0.05 dB (dsp test).
* The ladder stack stress patch, 64 voices of a saw through four ladders at Q 20 and drive 4, each cutoff swept at audio rate and fed back from the ladder's own output: about 100 to 120 percent of one core (docs/engine/performance.md).

## 5. Tests

* dsp/src/ladder.rs: `fast_tanh` within 1.01e-4; every response's linear behaviour at the warped frequency within 0.05 dB at four cutoff and Q pairs; the low pass's gain at the cutoff is the Q; a loud square at the most Q with a swept cutoff and drive stays bounded.
* testing/tests/filter.rs: a quiet sine is as loud at 0 and 12 dB of drive within 0.01 dB; a loud one is pressed 3 dB or more at 12 dB.

## 6. Open

* One tanh only. Saturating each stage, as Vital's and Huovilainen's ladders do, is not built.
* Key tracking takes any number, though described as 0 to 1.
