# Flip-flop

## 1. What it is

A flip-flop: its output goes from low to high, or high to low, every time its trigger opens. Its output is sound, from -1 to 1, smoothed at each jump so that it does not alias. It halves a clock, and halves a square wave into one an octave down, as the sub-oscillators of old synthesizers were made; into a gate, it opens it every other time. Code: `FlipFlop` in engine/src/modules/logic.rs. Short name "flip".

## 2. Ports and settings

* trigger: a gate (docs/engine/graph.md), two channels, adding, rest 0. Each channel flips on its own.
* audio: two channels, -1 or 1 with smoothed steps. It starts low.
* retrigger: free running, every note, or first note; default every note. Where it says, a note sends the output low at once (unsmoothed). The gate as heard is kept, so a trigger held open through the note does not count as opening again.

Voicing follow by default. It declares a latency of one sample.

## 3. How it works

It is one sample late, which lets each step be smoothed by polyBLEP, as the VA oscillator's steps are, at the moment between samples where the trigger crossed 0.5. That moment is found by a straight line between the samples either side:

```text
on an opening at this sample, with the trigger at `was` before and `now` here:
  at = clamp((0.5 - was) / (now - was), 0, 1)       0 at the sample before, 1 at this one
                                                     (0 when was >= 0.5 or now <= was)
  half = (new level - old level) / 2
  sample before += half * (1 - at)^2                 the residual before the step
  this sample   -= half * at^2                       the residual after it
give out the sample before; keep this one
```

Because the crossing is found by a straight line between two samples of a smoothed square, the flip-flop's step lands a fraction of a sample after the square's own, by an amount that moves a little with where between samples the square's edge fell.

## 4. Tests

testing/tests/logic.rs: a square into it gives one at half the frequency; it is one sample late.

## 5. Open

* How much the fractional-sample wander of the step (section 3) is heard on a sub-oscillator has not been measured.
