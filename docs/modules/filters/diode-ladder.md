# Diode ladder

## 1. What it is

The diode ladder of the TB-303, ported from Surge XT: four one-poles coupled as diodes couple them, not buffered from one another as a Moog's are, taken after the first, second, third, or fourth for 6 to 24 dB an octave.

The player's list shows four shortcuts under filters/diode ladder: "diode ladder 24 dB", "18 dB", "12 dB", "6 dB". Its short name is "diode". A new one is 24 dB at 1000 Hz, resonance 0.3.

Code: engine/src/modules/filter.rs (`DiodeLadder`) over dsp/src/analog.rs.

## 2. Ports and settings

Inputs:

* audio.
* cutoff: hertz, two channels, rests at 1000, what is connected adds; held from 5 Hz to 0.3 of the rate. As the Korg 35's (docs/modules/filters/korg-35.md).
* resonance: 0 to 1, rests at 0.3, what is connected adds; a new modulation reaches 0 to 0.25. Surge's k is 16 times it, held from 0 to 16.

Settings:

* response: 6 dB, 12 dB, 18 dB, 24 dB (the number of poles it is taken after).
* key tracking: a number, 0 to begin with, as the core filter's.

Output: audio. Voicing: follows its inputs.

## 3. How it works

Ported from Surge XT's sst-filters DiodeLadder.h (reference/ladder-filters.md, section 1.5), adapted there from Odin 2's; one sample of one channel at a time, dividing where Surge estimates reciprocals. The four stages' gains are coupled, each depending on the next:

```text
g  = fast_tan(pi * clamp(cutoff, 5, 0.3 rate) / rate)
g4 = 0.5 g / (1 + g)
g3 = 0.5 g / (1 + g - 0.5 g g4)
g2 = 0.5 g / (1 + g - 0.5 g g3)
g1 = g / (1 + g - g g2)
gamma = g1 g2 g3 g4
km = clamp(16 resonance, 0, 16)
sigma = the stages' states and last sample's feedbacks, weighted as Surge has them
u = ((1 + 0.3 km) x - km sigma) / (1 + km gamma)
each stage: a zero-delay one-pole at alpha = g / (1 + g), fed by the stage before
            times (g_n g_(n+1) + 1), plus the coupling from the stage after
out = 0.125 r1, 0.3 r2, 0.6 r3, or 1.2 r4      (Surge's levels)
```

The input is raised by 0.3 km as the resonance takes the passband down, as Surge's is. The feedback each stage takes from the one after is the value worked out on the sample before, as in Surge.

## 4. Tests

dsp/src/analog.rs: each pole more falls 3 dB or more further between 100 Hz and 8 kHz with the cutoff at 500 Hz, more than 60 dB at four poles; resonance of 0.8 rings at the cutoff 6 dB louder than none; an impulse at the most resonance rings finite and under 10.
