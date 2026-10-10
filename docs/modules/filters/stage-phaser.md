# Stage phaser

## 1. What it is

Serum's filter phasers, Phs 12 to Phs 48HL6-, as its code builds them (reference/serum-filter.md, section 4): the sound through Serum's soft clip and a filter, plus the last stage fed back a step late and held to five sixths either way, through 2 to 8 first-order allpass stages on one coefficient; mixed with the sound, each pair of stages carves a notch. It runs at twice the rate, as Serum's voices do. The Serum import makes Serum's Phs types with it. Its short name is "stages".

Code: engine/src/modules/filter.rs (`StagePhaserFilter`) over dsp/src/stage_phaser.rs (`StagePhaser`).

## 2. Ports and settings

Inputs, each one channel, what is connected adding:

* audio.
* frequency: hertz, rests at 1,000, held to half the rate.
* feedback: -1 to 1, rests at 0.5.
* filter: octaves, rests at 0: the input filter's place, as the feedback comb's loop filter's (docs/modules/filters/feedback-comb.md, section 2). Hidden with no input filter.
* drive: dB, rests at 0, into the soft clip.
* dry, wet: plain multipliers, rest at 0.5.

Settings: stages, 2, 4, 6, or 8; input filter, none (a 1 Hz blocker), low pass, high pass, or both, the feedback comb's one-poles. Output: audio. Voicing: follows its inputs.

## 3. How it works

Twice a sample, x the sound through Serum's soft clip:

```text
u = clamp(pre(x) + feedback y_last, -5/6, 5/6)
each stage, its input v and v' a step before, its output y and y' a step before:
  y = a (v - y') + v'
a = tan(2 pi frequency / (4 rate)) - 1
out = wet y_last + dry x;  the two steps averaged
```

Each stage is the allpass (a + z^-1) / (1 + a z^-1); Serum's coefficient is tan(w) - 1, not the bilinear (tan(w/2) - 1) / (tan(w/2) + 1), and it is kept as Serum has it.

## 4. Tests

* dsp/src/stage_phaser.rs: with no feedback, eight stages pass 200 Hz, 2 kHz, and 8 kHz at their level; dry and wet alike cut a notch keeping under a tenth; finite with every input at its most and each input filter.
* testing/tests/kinds.rs: the same bits in blocks of any size, and every part described; testing/tests/allocation.rs: nothing allocated while it plays.
* Against Serum on one saw voice, Phs 12+, 24+, 48+, 48L6+, 48H6+, and 48HL6+: within 0.1 to 1.0 dB heard and 0.6 LU; Phs 12- 0.6 to 3.9.

## 5. Open

* Phs 12- is further from Serum than the rest, 2.4 dB at a resonance of 0.9 and 3.9 driven: not understood.
