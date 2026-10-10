# Ring modulator

## 1. What it is

The sound multiplied by a sine, Serum's Ring Mod and Ring Modx2 as its code builds them (reference/serum-filter.md, section 4): the sine is the Chamberlin filter's stage at a damping of -0.1 with nothing coming in, ringing up of itself until its saturation holds it, so it is steady and smooth; with two rings, the sound is multiplied by a second as well, an interval away. The sound comes through Serum's drive and soft clip first. The Serum import makes Ring Mod and Ring Modx2 with it. A new one rings once at 440 Hz. Its short name is "ring".

Code: engine/src/modules/filter.rs (`RingModulator`) over dsp/src/chamberlin.rs (`Ringing`).

## 2. Ports

Inputs, each one channel but the frequency's two, what is connected adding:

* audio.
* frequency: hertz, rests at 440: the first ring's. Held to 0.48 of the rate.
* interval: octaves, rests at 0, held to -12 to 12: the second ring's frequency above the first. Hidden with one ring. Serum's Var is 10.666 (2 Var - 1).
* drive: dB into the soft clip, rests at 0. Serum's knob is (1 + d)^4.
* dry, wet: plain multipliers, rest at 0 and 1: the clipped sound, and it times the rings. Serum's wet is twice its mix.

Settings: rings, one or two; key tracking, as the core filter's. Output: audio. Voicing: follows its inputs.

## 3. How it works

```text
x = clip(input drive)
r1 = the Chamberlin stage's low at the frequency, damping -0.1, input 0, four steps a sample
r2 = likewise at the frequency times 2^interval, with two rings
out = dry x + wet x r1 (r2)
```

A ring starts struck, its band at 1, so that it is ringing at its own level within a few cycles, as Serum's has rung since its voice was first played. Each ring runs on from note to note in its voice, as Serum's does, so where it is in its cycle when a note begins is wherever it was.

## 4. Tests

* dsp/src/chamberlin.rs: a ring at 440 Hz holds one level within 1 percent from a quarter of a second on, and crosses zero rising 440 times a second.
* testing/tests/kinds.rs: the same bits in any blocks, every part described; testing/tests/allocation.rs: nothing allocated while it plays.

## 5. Open

* Serum's stage runs to half its doubled rate, the host's whole rate; here it is held to 0.48 of the host's, so a second ring pushed past that is lower than Serum's.
