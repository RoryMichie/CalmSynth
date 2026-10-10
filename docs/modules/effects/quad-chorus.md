# Quad chorus

## 1. What it is

A chorus of four taps, Serum's as its code builds it (reference/serum-chorus.md): each channel into two delay lines whose lengths sweep in straight lines, the four a quarter of a sweep apart, with feedback, low-passed, and mixed back in. The Serum import makes Serum's chorus with it. Its short name is "quad".

Code: engine/src/modules/delays.rs (`QuadChorusEffect`) over dsp/src/quad_chorus.rs (`QuadChorus`).

## 2. Ports

Inputs, each one channel, what is connected adding but the rate's multiplying:

* audio.
* rate: hertz, rests at 0.078. Serum's knob is 20 k^4.
* first delay, second delay: milliseconds, rest at 5.1 and 0.1, held to 20.1. Serum's knobs are 20 k^2 + 0.1.
* depth: milliseconds, rests at 31.25, held to 125. Serum's knob is 125 k^2.
* feedback: rests at 0.095, held to 0.95 either way. Serum's knob is 0.95 k.
* filter: hertz, the low pass's cutoff, rests at 866. Serum's knob is 50 * 300^k (its display says 400^k).
* dry, wet: plain multipliers, rest at 0.75 and 0.5.

No settings. Output: audio. Voicing: follows its inputs.

## 3. How it works

```text
p += rate / sample rate, wrapped to 0..1
tap i (0..3): t = frac(p + i/4), 1 - t past a half (a triangle from 0 to a half)
             its delay glides to (base + depth t) ms by 50 / sample rate of the way a sample
             (base: first delay for taps 0 and 1, second for 2 and 3); the first sample jumps there
left: taps 0 and 2; right: taps 1 and 3
each line: read at its delay (Catmull-Rom), then written clamp(clip(x / 64) + feedback read, -1, 1)
wet = 32 lowpass(the channel's two reads)    (Chamberlin, two steps a sample, damping 0.7064, band bent by 0.15 b^3)
out = dry x + wet wet
```

clip is Serum's soft clip (dsp/src/chamberlin.rs), which at a sixty-fourth of the sound does nothing to hear; 32 after it gives each tap half the sound's level.

## 4. Tests

* dsp/src/quad_chorus.rs: a click into taps at 5 ms with no depth comes back once, 5 ms later, at its level; finite with every input at its most.
* testing/tests/kinds.rs: the same bits in any blocks, every part described; testing/tests/allocation.rs: nothing allocated while it plays.
