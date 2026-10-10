# Looped low pass

## 1. What it is

A low pass whose output comes back round to its input through two short delays, Serum's French LP as its code builds it (reference/serum-filter.md, section 4): Serum's saturating state-variable stage, 12 dB an octave, its low held by the soft clip and fed back through two lines a little under half and a third of the cutoff's period long, each softened by a one-pole on the stage's frequency, times the feedback. The returning sound thickens the resonance and adds a hollow colour that follows the cutoff. The Serum import makes French LP with it. A new one is at 1000 Hz, Q 0.7071, feedback a half. Its short name is "looped".

Code: engine/src/modules/filter.rs (`LoopedLowPassFilter`) over dsp/src/chamberlin.rs (`LoopedLowPass`).

## 2. Ports

Inputs, each one channel but the cutoff's two, what is connected adding:

* audio.
* cutoff: hertz, rests at 1000, as the Chamberlin filter's. The lines' lengths follow it.
* Q: the stage's, as the Chamberlin filter's, rests at 0.7071.
* feedback: rests at 0.5, held to 0.2 or more, as Serum holds Var.
* drive: dB into both soft clips, rests at 0. Serum's knob is (1 + d)^4.
* dry, wet: plain multipliers, rest at 0 and 1; the dry is the clipped sound.

Settings: key tracking, as the core filter's. Output: audio. Voicing: follows its inputs.

## 3. How it works

Twice a sample, as Serum runs it once a voice sample at twice the rate, the two averaged; with x = clip(input drive):

```text
u = clip((max(0.2, feedback) back + x) drive)
s = the stage's low, two steps of u brought back to the rate (0.25 before + 0.5 + 0.25)
v = clip(s), then through each line in turn:
    read = line[n - length];  low += (read - low) f;  offset += (low - offset) 0.01
    line[n] = v;  v = low - offset
back = v
out = clamp(0.25 wet s, -1, 1) + dry x
lengths: 0.403483 and 0.320029 of 2 rate / cutoff + 1, rounded; lines of 8192
```

Serum's loop also runs a second stage and adds it to the sum, but its setter leaves that stage's frequency and damping at nothing, so it holds still and adds next to nothing; it is left out here.

## 4. Tests

* dsp/src/chamberlin.rs: a low sine passes ten times louder than a high one cut, and at full feedback and drive it stays finite and held within 2.
* testing/tests/kinds.rs: the same bits in any blocks, every part described; testing/tests/allocation.rs: nothing allocated while it plays.
* Measured against Serum: on the init patch's saw at C3, cutoffs 0.3 to 0.7, resonances 0 and 0.6, and Vars 0 to 1, within 0.0 to 0.4 dB heard.

## 5. Open

* Serum's way from its doubled rate back to the host's is not read; the averaging here is the Chamberlin filter's stand-in.
