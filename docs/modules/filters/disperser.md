# Disperser

## 1. What it is

The sound through so many second-order allpasses, all at one frequency and Q: an allpass of twice that order. Its level is the sound's at every frequency; what it changes is when each frequency arrives. Many stages draw a transient out into a chirp that falls toward the frequency from either side, and a higher Q narrows the chirp. Phase Plant calls the Q "pinch"; here it is Q, as on the filter. Mixed back with the sound at a half, it is a still phaser: each frequency the stages turn by an odd number of half cycles is cancelled.

A new one is 8 stages at 500 Hz, Q 1, mix 1.

Code: engine/src/modules/filter.rs (`Disperser`) over dsp/src/svf.rs (`Svf::allpass`, `Coefficients`).

## 2. Ports and settings

Inputs:

* audio.
* frequency: hertz, one channel, rests at 500, what is connected multiplies; a nudge is 50 Hz. Held from 0 to 0.499 of the rate.
* Q: rests at 1, what is connected adds, held from 0.1 to 25; a host's automation reaches 0 to 30.
* mix: 0 to 1, rests at 1, what is connected adds.

Setting: stages, 1 to 1024, 8 to begin with.

Output: audio. Voicing: follows its inputs.

## 3. How it works

Each stage is the state-variable filter's allpass, (s^2 - k s + 1) / (s^2 + k s + 1), worked as the sound less twice its band pass (docs/modules/filters/filter.md):

```text
c  = coefficients for g = tan(pi f / rate) and Q, once a sample, shared by every stage and both channels
for each stage: y = allpass(y, c)       (x - 2 k v1)
out = x (1 - m) + y m,  m = clamp(mix, 0, 1)
```

Each stage turns the phase by a whole cycle from the bass to the top, half of it at the frequency, and delays the frequency most:

```text
delay at f = 4 Q / sin(2 pi f / rate) samples,  about 4 Q / (2 pi f) = 0.64 Q / f seconds
```

over a band about f / Q wide. The two channels go through each stage together, so that neither chain waits on the other. The stages' state is a box built with the voice, 16 bytes a stage a voice, declared in its memory.

The setting refuses more than 1024 stages as a guard against a slip of the keyboard; each stage costs its time every sample.

## 4. Measured

3.6 ns a stage a stereo sample on the workstation (64 stages, coefficients every sample, a release build). So 8 stages at 48 kHz take 1.4 ms of each second of a voice; 1024 are about a fifth of a core for each voice that sounds.

## 5. Tests

* dsp/src/svf.rs: one allpass at three cutoffs and Qs is level to 1e-4 from 50 Hz to 20 kHz, and its group delay at the cutoff is 4 Q / sin(w0) samples to a thousandth.
* testing/tests/effects.rs: the module's impulse response with 1, 8, and 64 stages is level to 1e-3 from 40 Hz to 18 kHz and delays its frequency by so many stages' delay, to 2e-3; mixed to nothing it is the sound to the bit.

## 6. Open

* The stages' frequencies spread about the frequency, in octaves, would smear more evenly. Not built.
* Each stage waits on the one before within a sample; running a chunk through two stages at once, the second a sample behind, would let them overlap. Not tried.
