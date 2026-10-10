# Chamberlin filter

## 1. What it is

Hal Chamberlin's state-variable filter, as Serum runs its own (reference/serum-filter.md): the sound through a cubic soft clip, then the filter at four steps a sample, its band's integrator saturating, so that a resonance ringing loud is held back and at the most resonance it sings at a level of its own. It gives low pass, band pass, high pass, notch, or peak, 12 dB an octave. The Serum import makes Serum's state-variable filters with it.

It is the core filter's sibling, not a setting of it: the core filter is linear and solved as it runs, so that any input may move at audio rate cleanly; this one is the older explicit form, run fast enough to stay in tune, and bent on purpose. A new one is a low pass at 1000 Hz, Q 0.7071. Its short name is "chamberlin".

Code: engine/src/modules/filter.rs (`ChamberlinFilter`) over dsp/src/chamberlin.rs (`Chamberlin`).

## 2. Ports and settings

Inputs:

* audio.
* cutoff: hertz, two channels, rests at 1000, what is connected adds; as the core filter's (docs/modules/filters/filter.md). Held to 0.48 of the rate.
* Q: one over the damping, one channel, rests at 0.7071, what is connected adds. Held half or more from nothing either way. 0 is no damping at all; a negative Q is a damping below nothing, a filter that rings up of itself until its saturation holds it, as Serum's at full resonance (a damping of -0.00002, a Q of -49,200). A host's automation reaches 0 to 30.
* drive: dB, the gain into the soft clip, rests at 0.
* level: dB, the gain after the clip, into the filter, rests at 0.

Settings: response (low pass, band pass, high pass, notch, peak, low pass 6 dB, high pass 6 dB); key tracking, as the core filter's.

Output: audio. Voicing: follows its inputs.

## 3. How it works

Each sample x, with q = 1 / Q and f = 2 sin(pi cutoff / (4 rate)):

```text
x = clip(x drive) level,   clip(s) = s - (4/27) s^3 with s held to -1.5..1.5
four steps of:
  before = x - q b
  l = l + f b
  h = before - l
  b = b + clamp(f h, -5/6, 5/6)
  b = b - (f / 2) b^3
  out = l (low pass), b (band pass), h (high pass), before (notch), b + before (peak)
each pair of steps: 0.25 the out before them + 0.5 the first + 0.25 the second; the two averaged
```

The 6 dB responses are Serum's one-pole on the same f, which no Q touches: of each pair of steps, the first driven by the input before and the second by the input now, each giving the low or the input now less it:

```text
l = l + f (x_before - l);  out = l (low pass 6 dB), x - l (high pass 6 dB)
l = l + f (x - l);         out likewise
```

The band and the peak are not brought to 0 dB: at the centre the band is the input times the Q, and the peak the input plus (1 - q) times it, a gain of the Q. The soft clip leaves small sounds alone (0.01 in, 0.01 out) and meets 1 at 1.5. The band's step held to 5/6 and its cubic, half f deep, are what keep a loud resonance in check: small sounds see the textbook filter.

Four steps a sample keep Chamberlin's form, whose tuning drifts and whose stability fails as f nears 1, in tune to 0.48 of the rate: there f is at most 0.75. Serum runs its voices at twice the rate and its filter twice a sample there; its own way back to the rate is not read, so each pair here is brought down as Serum brings its pair, and the two averaged.

## 4. Tests

* dsp/src/chamberlin.rs: the soft clip; the one-pole falls 6 dB an octave well above its cutoff, and its high pass and low pass add to the sound; a quiet sine at the cutoff comes out times the Q within 3 percent for the low and band passes at Q 0.707, 2, and 8, and two octaves up the low pass is 24 dB down within 1 dB; at no damping a click rings for seconds, falling only as the saturation takes it; at Q -50 a quiet click and a loud one both settle to one level within 5 percent; finite and bounded with every response under a cutoff swept at audio rate and Q jumping between its extremes.
* testing/tests/kinds.rs: the same bits in blocks of any size, and every part described.

## 5. Open

* Serum's way from its doubled rate back to the host's is not read; the averaging here is a stand-in.
* The tables behind Serum's frequency coefficient are read only as measured, the cutoff law the import's.
* At full resonance, where the filter rings up of itself, PP 12 and a driven Low 12 come within 1.4 to 5.6 dB heard of Serum where lower resonances come within 0.2 to 0.4: how a ring starts from nothing, and Serum's 1e-18 against denormals, are not matched.
