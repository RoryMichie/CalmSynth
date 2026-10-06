# Korg 35

## 1. What it is

The Korg 35 filter of the MS-20, ported from Surge XT: low pass at 12 dB an octave, or high pass, with resonance that sings near the top and a saturation inside the loop.

The player's list shows two shortcuts under filters/Korg 35: "Korg 35 low pass" and "Korg 35 high pass". Its short name is "korg", so that its first module is "korg1"; "K35" would make it "K351", heard as a number. A new one is a low pass at 1000 Hz, resonance 0.3, saturation 1.

Code: engine/src/modules/filter.rs (`Korg35`) over dsp/src/analog.rs.

## 2. Ports and settings

Inputs:

* audio.
* cutoff: hertz, two channels, rests at 1000, what is connected adds; a new modulation reaches 1000 Hz above, a nudge is 50 Hz. Held from 5 Hz to 0.3 of the rate, as Surge holds it.
* resonance: 0 to 1, rests at 0.3, what is connected adds; a new modulation reaches 0 to 0.25, a nudge is 0.05. Surge's k is 1.96 times it, held from 0.01 to 1.96.
* saturation: rests at 1, what is connected adds; a new modulation reaches 0 to 1, a nudge is 0.5. Held from 0 to 4, Surge's none to extreme; below 1 the saturated loop is blended in with the clean one. A host's automation reaches 0 to 10, past the hold.

Settings:

* response: low pass, high pass.
* key tracking: a number, 0 to begin with, as the core filter's (docs/modules/filters/filter.md).

Output: audio. Voicing: follows its inputs.

## 3. How it works

Ported from Surge XT's sst-filters K35Filter.h (reference/ladder-filters.md, section 1.7), which adapted it from Odin 2's. Surge runs four voices at a time in SSE and takes reciprocals by the processor's 12-bit estimate; here it is one sample of one channel at a time and divides. The cutoff is worked out every sample, so it may move at audio rate.

```text
g = fast_tan(pi * clamp(cutoff, 5, 0.3 rate) / rate);  G = g / (1 + g)
k = clamp(1.96 resonance, 0.01, 1.96)
alpha = 1 / (1 - k G + k G^2)
soft_clip(x) = x (27 + x^2) / (27 + 9 x^2), x held within 3   (Surge's Pade tanh)
saturate(x) = x (1 - b) + soft_clip(x * sat) * b,   b = min(sat, 1), sat held 0 to 4
LP1(x, z): v = (x - z) G, y = v + z, z = v + y          (a zero-delay one-pole)

low pass:
  y1  = LP1(x, low)
  s35 = (k - k G) / (1 + g) * second  -  1 / (1 + g) * high
  u   = saturate(alpha (y1 + s35))
  y   = k LP1(u, second)
  high is advanced by y through a one-pole high pass
  out = y / k
high pass:
  y1  = x - LP1(x, high)
  s35 = -G / (1 + g) * second  +  1 / (1 + g) * low
  u   = alpha (y1 + s35)
  y   = saturate(k u)
  second and low are advanced by y
  out = y / k
```

## 4. Measured

Without resonance the high pass falls only 6 dB an octave: 20 dB down a decade below its cutoff.

## 5. Tests

dsp/src/analog.rs: the low pass flat within 1 dB a decade below the cutoff and 30 dB down three octaves above; the high pass the other way, within 1.5 dB above and 20 dB down a decade below; resonance of 0.9 rings at the cutoff 6 dB louder than 0.1.

## 6. Open

* The saturation input's automation range, 0 to 10, reaches past the 4 the filter holds it to.
