# Vocoder

## 1. What it is

A channel vocoder. The modulator, a voice or a drum, is split into bands spread evenly in octaves from low to high, and how loud each band is is followed; the carrier, a saw or a chord, is split into the same bands, and each is turned up and down by the modulator's. Each band is as wide as the spacing, so neighbours meet at their -3 dB points; many bands are therefore narrow and ring.

Code: engine/src/modules/tone.rs (Vocoder), over dsp/src/svf.rs.

## 2. Ports and settings

* **carrier**, audio in, stereo.
* **modulator**, audio in, heard as one channel, the mean of its two.
* **low**, Hz, multiplies. Default 100. At least 10 Hz. The lowest band's centre.
* **high**, Hz, multiplies. Default 8000. At least 20 Hz. The highest band's centre.
* **attack**, seconds to go 60 dB of the way, adds. Default 0.01.
* **release**, seconds to go 60 dB of the way, adds. Default 0.1.
* **audio** out, stereo.
* **bands**, a setting, 4 to 1024, default 16. The most is a guard against a slip of the keyboard, as the band splitter's is. Each band's filters and level are a box built with the voice and declared in its memory.

It follows what feeds it. Latency 0.

## 3. How it works

Per sample, with N bands:

```
step = (high / low) ^ (1 / (N - 1))                    the bands' spacing, as a ratio
k    = sqrt(step) - 1 / sqrt(step)                     1 / Q: the -3 dB edges half a step either side
for band b, centre f = low * step^b:
    g      = tan(pi f / rate)                          f held under half the rate
    m      = k * bandpass(modulator)                   Simper's state-variable filter, unity at its centre
    level  = |m| + (level - |m|) * c                   c = 10^(-3 / (seconds * rate)), attack rising, release falling
    out[c] += k * bandpass(carrier[c]) * level
out *= pi / 2                                          a level followed is a mean size, about 2 / pi of the peak
```

A band's Q is about 1.44 over its width in octaves, and it rings for about Q / (pi f) seconds. At 1024 bands from 100 Hz to 8 kHz each is about 0.006 of an octave wide, a Q near 230, ringing for most of a second at the bottom.

## 4. Tests

testing/tests/effects.rs, `a_vocoder_is_silent_where_its_modulator_is`: a saw carrier is silent to the bit with no modulator and heard under a square, at 16 bands and at 1024; at 1024 still finite and sounding.

## 5. Open

* A width of its own, so that many bands could stay broad, could be added.
