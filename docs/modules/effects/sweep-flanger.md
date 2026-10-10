# Sweep flanger

## 1. What it is

A flanger, Serum's as its code builds it (reference/serum-chorus.md, section 3): each channel through a gentle clip and a low pass at 8 kHz into a short delay line whose length sweeps in straight lines, with feedback, mixed back in. The right channel's sweep runs ahead of the left's by the stereo input. The Serum import makes Serum's flanger with it. A new one is Serum's as it starts, half wet. Its short name is "sweep".

Code: engine/src/modules/delays.rs (`SweepFlangerEffect`) over dsp/src/sweep_flanger.rs (`SweepFlanger`).

## 2. Ports

Inputs, each one channel, what is connected adding but the rate's multiplying:

* audio.
* rate: hertz, rests at 0.078, held to 20. Serum's knob is 20 k^4.
* depth: milliseconds, rests at 7, held to 7. Serum's knob is 7 k. The delay reaches half of it at the sweep's top.
* feedback: rests at 0.5, held to 1 either way; 0.99 of it goes back in. Serum's knob as it is.
* stereo: cycles, rests at 0.5: how far the right's sweep runs ahead of the left's. Serum's knob as it is.
* dry, wet: plain multipliers, rest at 0.75 and 0.5.

No settings. Output: audio. Voicing: follows its inputs.

## 3. How it works

```text
p += rate / sample rate, wrapped to 0..1
channel c: t = frac(p + (stereo if c is the right)), 1 - t past a half (a triangle from 0 to a half)
           t glides to that by 50 / sample rate of the way a sample, and the delay glides to
           (0.1 + depth t) ms likewise; the first sample jumps there
into = lowpass(clip(x))    (Chamberlin, two steps a sample, 8 kHz, damping 0.8753, band bent by 0.15 b^3)
read the line at its delay (Catmull-Rom), then write clamp(into + 0.99 feedback read, -1, 1)
out = dry x + wet read
```

clip is Serum's soft clip (dsp/src/chamberlin.rs).

Serum's mix knob is its mix law of half the knob (docs/cli/import.md, section 2): at full the dry is 0.75 and the wet 0.5, the two alike, never the sweep alone. The import maps the knob through that law to the dry and wet.

## 4. Tests

* dsp/src/sweep_flanger.rs: a click with no rate comes back at the base of 0.1 ms; finite with every input at its most.
* testing/tests/kinds.rs: the same bits in any blocks, every part described; testing/tests/allocation.rs: nothing allocated while it plays.

## 5. Open

* Serum's LFO phase runs free between notes; the comparisons at slow rates differ by where the sweep happens to be.
