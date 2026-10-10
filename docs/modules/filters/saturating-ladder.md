# Saturating ladder

## 1. What it is

A four-pole low pass in the Moog manner, Serum's German LP as its code builds it (reference/serum-filter.md, section 4): Teemu Voipio's cheap nonlinear zero-delay ladder, each stage's gain bent by tanh of its own state, the loop solved at once. The sound comes through Serum's drive and soft clip first. The Serum import makes German LP with it. A new one is at 1000 Hz with no feedback. Its short name is "sladder".

Code: engine/src/modules/filter.rs (`SaturatingLadderFilter`) over dsp/src/saturating_ladder.rs (`SaturatingLadder`).

## 2. Ports

Inputs, each one channel but the cutoff's two, what is connected adding:

* audio.
* cutoff: hertz, rests at 1000, as the core filter's. Held to a quarter of the rate, where its coefficient is 1, as Serum holds it at half its doubled rate.
* feedback: rests at 0, held to 0 to 5. Serum's resonance is 4.4444 times its knob.
* drive: dB into the soft clip, rests at 0. Serum's knob is (1 + d)^4.
* dry, wet: plain multipliers, rest at 0 and 1; the dry is the sound as it came, before the clip.

Settings: key tracking, as the core filter's. Output: audio. Voicing: follows its inputs.

## 3. How it works

With t(v) = tanh(v) / v by its Pade approximant (v^4 + 105 v^2 + 945) / (15 v^4 + 420 v^2 + 945), f = tan(pi cutoff / (2 rate)) held to 1, and k the feedback, each step of an input x:

```text
t0 = t((x + x') / 2 - k s4),  t1..t4 = t(s1..s4)
g_i = 1 / (1 + f t_(i+1))
f3 = f t3 g3,  f2 = f t2 g2 f3,  f1 = f t1 g1 f2,  f0 = f t0 g0 f1
y4 = (g3 s4 + f3 g2 s3 + f2 g1 s2 + f1 g0 s1 + f0 x) / (1 + k f0)
u = t0 (x - k y4);  y1 = t1 g0 (s1 + f u);  y2 = t2 g1 (s2 + f y1);  y3 = t3 g2 (s3 + f y2)
s1 += 2 f (u - y1);  s2 += 2 f (y1 - y2);  s3 += 2 f (y2 - y3);  s4 += 2 f (y3 - t4 y4)
```

The bent gains are held for the step, so the feedback solves as a linear ladder's does: no step of delay in the loop, and the filter stays in tune with its resonance. Serum runs it once a voice sample at twice the rate; here two steps a sample on the same input, brought back to the rate as the Chamberlin filter brings its pairs, a quarter of the output before, half the first, a quarter the second.

## 4. Tests

* dsp/src/saturating_ladder.rs: the approximant is tanh(x) / x within 2e-3 to 2; a quiet sine well below the cutoff passes whole within 2 percent, and an octave further above it falls 20 to 28 dB; at full feedback a click rings on, and a loud sine is held finite by the saturation; finite under a cutoff swept at audio rate with the feedback and drive at their most.
* testing/tests/kinds.rs: the same bits in any blocks, every part described; testing/tests/allocation.rs: nothing allocated while it plays.

## 5. Open

* Serum's way from its doubled rate back to the host's is not read; the averaging here is the Chamberlin filter's stand-in.
