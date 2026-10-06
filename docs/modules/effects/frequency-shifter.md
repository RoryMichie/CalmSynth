# Frequency shifter

## 1. What it is

Moves every frequency in the sound up by the shift, in hertz, or down where the shift is below 0. Unlike a pitch shift, the harmonics all move by the same hertz and cease to be harmonic: small shifts beat and swirl, large ones clang. The two channels may be shifted apart, for a slow swirl across the stereo field. Short name "shifter".

Code: engine/src/modules/tone.rs (FrequencyShifter), over dsp/src/hilbert.rs (Shifter).

## 2. Ports and settings

* **audio** in, stereo.
* **shift**, Hz, stereo, adds. Default 5. Each channel may have its own.
* **mix**, adds, 0 to 1. Default 0.5.
* **audio** out, stereo.

No settings. It follows what feeds it. Latency 0.

## 3. How it works

Olli Niemitalo's Hilbert transformer: two chains of four second-order allpasses in z^2, each stage

```
y[n] = a^2 (x[n] + y[n-2]) - x[n-2]
A = 0.6923878, 0.9360654322959, 0.9882295226860, 0.9987488452737     (the i chain)
B = 0.4021921162426, 0.8561710882420, 0.9722909545651, 0.9952884791278 (the q chain)
```

whose outputs are a quarter of a cycle apart across the band; the first chain's output is taken a sample later (the other way round, the two drift to 75 degrees apart by 1 kHz, measured). In double precision. Then, with a phase turning at the shift,

```
out = i cos(2 pi phase) + q sin(2 pi phase),   phase += shift / rate
```

moves every component up by the shift (single-sideband modulation), and the mix mixes it with the sound.

The same quadrature pair reads each band's amplitude in the multiband compressor.

## 4. Tests

dsp/src/hilbert.rs: `the_two_are_a_quarter_of_a_cycle_apart_across_the_band`, within a degree at 30 Hz, 200 Hz, 1, 5, 15, and 20 kHz at 48 kHz; `a_sine_moves_by_the_shift_and_its_mirror_is_gone`, a 1 kHz sine moved up 100 Hz and down 250 within 0.1 dB, its mirror 40 dB down or more.

## 5. Open

* A widener that survives mono, by the same Hilbert pair: one side cos(theta) x + sin(theta) H(x), so that the sides are a quarter cycle apart at every frequency and the mono sum's size, |1 + e^(-i pi/2)| = sqrt(2), is the same at every frequency, where a Haas delay combs, |1 + e^(-i w tau)|.
