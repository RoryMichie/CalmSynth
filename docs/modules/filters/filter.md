# Filter

## 1. What it is

The core filter: a two-pole state-variable filter, 12 dB an octave, giving low pass, band pass, high pass, notch, or peak; or a one-pole, 6 dB an octave, giving low pass or high pass. It is clean (no saturation) and stays well behaved however fast its cutoff moves, so any input may be swept at audio rate.

The player's list does not show "filter" itself; it shows seven shortcuts under filters/state variable, each this module with its response chosen: "low pass", "band pass", "high pass", "notch", "peak", "low pass 6 dB", "high pass 6 dB" (engine/src/kinds.rs, `shortcuts`). A new filter is a low pass at 1000 Hz, Q 0.7071.

Code: engine/src/modules/filter.rs (`Filter`) over dsp/src/svf.rs (`Svf`).

## 2. Ports and settings

Inputs:

* audio.
* cutoff: hertz, two channels, rests at 1000. What is connected adds. A new modulation reaches 0 to 1000 Hz above the rest; a nudge is 50 Hz. Held from 0 to 0.499 of the sample rate; at or below 0 the filter holds still.
* Q: 1 over the damping, one channel, rests at 0.7071 (the flattest low pass that does not rise before it falls). What is connected adds. Held from 0.1 (all but flat) to a million (`LOSSLESS_Q`): a struck filter rings 60 dB down in T60 = 6.91 Q / (pi f), so at 25 and 200 Hz in 0.27 s, and at a million and 20 Hz in about a day, which is ringing until the note ends. Serum's filters at full resonance are lossless so (docs/cli/import.md). A host's automation reaches 0 to 30.

Settings:

* response: low pass, band pass, high pass, notch, peak, low pass 6 dB, high pass 6 dB. The 6 dB ones are one pole and have no Q, which is offered only for the others. The one-pole low pass is a lag for a modulation, its time constant 1 / (2 pi cutoff) seconds: the Serum import smooths an LFO with it.
* key tracking: a number, 0 to begin with. The cutoff is where it is for the A at 440 Hz and is multiplied by (note / 440) ^ tracking, so at 1 an octave up doubles it.

Output: audio. Voicing: follows its inputs.

## 3. How it works

Andrew Simper's state-variable filter: trapezoidal integration with the loop solved as it runs ("zero delay feedback"), as Surge XT's CytomicSVF (reference/ladder-filters.md, section 6). It is the bilinear transform of the analog filter

```text
D(s) = s^2 + k s + 1,   k = 1 / Q,   s in units of the cutoff
low pass   1 / D
band pass  k s / D          (0 dB at its centre whatever the Q)
high pass  s^2 / D
notch      (s^2 + 1) / D
peak       (1 - s^2) / D    (the low pass less the high pass)
allpass    (s^2 - k s + 1) / D   (the sound less twice the band pass; used by the disperser)
```

so it has that response exactly at the frequency tan(pi f / rate) / tan(pi cutoff / rate) of the cutoff.

Each sample, with coefficients worked out afresh so the cutoff and Q may move at audio rate:

```text
g  = fast_tan(pi * clamp(cutoff * scale / rate, 0, 0.499))
k  = 1 / clamp(Q, 0.1, 1e6)
a1 = 1 / (1 + g (g + k));  a2 = g a1;  a3 = g^2 a1
v3 = x - ic2
v1 = a1 ic1 + a2 v3          (band pass before damping)
v2 = ic2 + a2 ic1 + a3 v3    (low pass)
ic1 = 2 v1 - ic1;  ic2 = 2 v2 - ic2
low pass  v2
band pass k v1
high pass x - k v1 - v2
notch     x - k v1
peak      x - k v1 - 2 v2
```

The 6 dB responses are the one-pole in the same trapezoidal form, the bilinear transform of 1 / (1 + s), with the first integrator's state alone:

```text
v = (x - s) g / (1 + g)
low pass  v + s
high pass x - (v + s)
s = (v + s) + v
```

`fast_tan` is Surge's (sst-basic-blocks) Lambert continued fraction to seven terms, `x (-135135 + x^2 (17325 + x^2 (-378 + x^2))) / (-135135 + x^2 (62370 + x^2 (-3150 + 28 x^2)))`: within 1e-5 of tan up to 0.49 of the rate and 5e-5 up to 0.499, in single precision.

Each channel has its own two integrators; the right channel's cutoff may differ from the left's.

## 4. Tests

* dsp/src/svf.rs: `fast_tan` against tan; every response held to the analog formula at the warped frequency within 0.05 dB, at three cutoffs and Qs and five frequencies; finite under a cutoff swept at audio rate with Q alternating between 25 and 0 every sample, and lossless; at the most Q a click into a band pass at 1 kHz rings a second later within 0.1 dB of its start, and at Q 200 falls 60 dB in 0.44 s within 1 dB (`at_the_lossless_q_a_struck_filter_rings_on_without_falling`).
* testing/tests/filter.rs: full key tracking an octave up is, to the bit, the cutoff doubled; a low pass darkens and a high pass brightens white noise.

## 5. Open

* Key tracking is documented as 0 to 1 but the setting takes any number; negative or greater than 1 is accepted and works as the formula says.
