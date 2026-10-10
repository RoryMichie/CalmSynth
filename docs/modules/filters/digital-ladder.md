# Digital ladder

## 1. What it is

Serum's MG filters as its code builds them (reference/serum-filter.md, section 4): the early digital copy of the Moog ladder, four one-poles in a loop fed back from the last to the first a step late, with a ceiling on the loop's input where the analogue ladder has its saturation. The sound meets Serum's soft clip first, as the Chamberlin filter's does, and the ladder runs at four steps a sample. As the feedback rises the passband falls by one more than the feedback and a peak grows at the cutoff; at 4 it rings on by itself and the ceiling holds it. The Serum import makes Serum's MG Low 6, 12, 18, and 24 with it. Its short name is "dladder".

Code: engine/src/modules/filter.rs (`DigitalLadderFilter`) over dsp/src/digital_ladder.rs (`DigitalLadder`).

## 2. Ports and settings

Inputs:

* audio.
* cutoff: stereo, hertz, rests at 1,000, what is connected adds.
* feedback: a plain multiplier, rests at 0, held to 0 to 5; 4 rings on. Serum's resonance knob is a quarter of it.
* drive: dB, rests at 0: the gain into the soft clip. Serum's drive knob d is (1 + d)^4.
* level: dB, rests at 0: the gain after the clip, into the ladder.

Settings: response (low pass 6 dB, 12 dB, 18 dB, or 24 dB: the first to fourth stage's output; the feedback goes round all four); key tracking, as the core filter's.

Output: audio. Voicing: follows its inputs.

## 3. How it works

Each sample x:

```text
x = clip(x drive) level           Serum's soft clip (dsp/src/chamberlin.rs)
c = e^(-2 pi cutoff / (4 rate)),  cutoff held to half the rate;  a = (1 - c) / 1.29
four steps of:
  u = clamp(x - k y4, -5/3, 5/3)            y4 the fourth stage's output from the step before
  each stage i, its input v (u, then the stage before's new output), v' its input a step before:
    y_i = a (v + 0.29 v') + c y_i
  out = y1, y2, y3, or y4 by the response
each pair of steps: 0.25 the out before them + 0.5 the first + 0.25 the second; the two averaged
```

Each stage is a one-pole with a zero at -0.29, whole at no frequency (a + 0.29 a + c = 1). The feedback's step of delay is what makes it a digital ladder rather than a solved one, as CalmSynth's ladder is (docs/modules/filters/ladder.md); its peak sits a little below the cutoff and its feedback for ringing on is 4.

## 4. Tests

* dsp/src/digital_ladder.rs: with no feedback, a low sine passes whole within 1 percent and two octaves above the cutoff each stage takes about 12 dB; a feedback of 3 takes the passband to a quarter within 2 percent; at a feedback of 4.5 a click rings on, held under 2.
* testing/tests/kinds.rs: the same bits in blocks of any size, and every part described; testing/tests/allocation.rs: nothing allocated while it plays.
* Against Serum on one saw voice, MG Low 6, 12, and 24: within 0.1 to 0.6 dB heard at cutoffs, resonances to full, Var, and drives to 0.6; 1.0 to 1.6 at full drive and a resonance of 0.9.

## 5. Open

* Serum's way from its doubled rate back to the host's is not read; the averaging is the Chamberlin filter's stand-in.
