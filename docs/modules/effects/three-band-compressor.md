# Three-band compressor

## 1. What it is

A multiband compressor, Serum's as its code builds it (reference/serum-compressor.md): the sound split at 128.3 Hz and 2.5 kHz, each band turned down above its threshold and brought up 4:1 below a second threshold a fixed distance under it, both sides heard together, and the bands summed with the low and high 4.6 dB up. The Serum import makes Serum's compressor in its multiband mode with it. A new one has every threshold at -30 dB, a ratio of 4, 10 ms attack and 100 ms release, all wet. Its short name is "3band". The multiband compressor (multiband-compressor.md) is CalmSynth's own, OTT's way; this one is Serum's.

Code: engine/src/modules/three_band.rs (`ThreeBandCompressor`) over dsp/src/three_band.rs (`ThreeBand`).

## 2. Ports

Inputs, each one channel, what is connected adding:

* audio.
* low threshold, mid threshold, high threshold: dB, rest at -30, held to -300 to 24. Each band is brought up below its threshold less 7, 11.6, and 5.3 dB.
* ratio: rests at 4, held to 1 to 100,000. A band is never turned down by more than 40 dB.
* attack: seconds, rests at 0.01. The low band's is 2.13392 times as long and the high's 0.6026785.
* release: seconds, rests at 0.1. The high band's is 0.468 times as long.
* gain: dB, rests at 0, gliding to a change by a hundredth a sample.
* dry, wet: plain multipliers, rest at 0 and 1.

No settings. Output: audio, the bands held to -2 and 2 before the mix. Voicing: global.

## 3. How it works

As reference/serum-compressor.md, sections 2 to 4, has it. Each band's level is kept linear rather than in dB as Serum keeps it, the same to rounding. The crossover is single precision and the bands double, as Serum's. The DC blocker, level, and smoothed mix after Serum's are not part of the module: the import makes the level a gain after it and sets the mix directly.

## 4. Tests

* dsp/src/three_band.rs: silence stays silent; a loud mid sine is brought down and a quiet one up; far below every threshold a low and a high sine come out 4.6 dB over a mid one, which is lifted 36 dB; finite and held to 2 at every extreme.
* testing/tests/kinds.rs: the same bits in any blocks, every part described; testing/tests/allocation.rs: nothing allocated while it plays.
* Measured against Serum through the import: 60 presets with Serum's multiband on came from a median of 5.6 dB heard (the stand-in, CalmSynth's multiband fitted on a pluck) to 5.1, 25 better and 5 worse; BS Donk - Glossy from 11.1 to 7.6 at C2 and 14.2 to 7.4 at C3.

## 5. Open

* Whether Serum's crossover and times follow the host's rate is checked only at 44.1 kHz; this module follows the rate.
