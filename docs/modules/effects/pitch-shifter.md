# Pitch shifter

## 1. What it is

Moves the sound's pitch by so many semitones, by two taps reading the sound from a delay line faster or slower than it goes in, each faded in and out so that together they keep the sound's level. A longer window smears less and echoes more. Mixed with the sound.

Code: engine/src/modules/delays.rs (PitchShifter), over dsp/src/line.rs.

## 2. Ports and settings

* **audio** in, stereo.
* **shift**, semitones, stereo, adds. Default 12. Held from -36 to 36.
* **window**, milliseconds, adds. Default 40. Held from 5 to 195.
* **mix**, adds, 0 to 1. Default 0.5.
* **audio** out, stereo.

No settings. It follows what feeds it. Latency 0.

## 3. How it works

A line a channel keeping 200 ms. Each channel keeps a place p in the window, from 0 to 1; the second tap is half a window on. Read at a ratio r, a tap's delay grows by 1 - r a sample:

```
push(x)
W      = window in samples
r      = 2 ^ (shift / 12)
p      = (p + (1 - r) / W) mod 1
q      = (p + 0.5) mod 1
tap(u) = read(1 + u W)                   the Catmull-Rom cubic
fade(u) = sin^2(pi u)
wet    = tap(p) fade(p) + tap(q) fade(q)        fade(p) + fade(q) = sin^2 + cos^2 = 1
out    = x (1 - m) + wet m
```

Each tap fades out as it wraps from one end of the window to the other, where the other is at its loudest. The cubic is not band-limited, so a large shift up aliases. The ratio and the window's width are worked out once a span where the shift and the window stand still through it, and the places wrapped by adding or taking away a whole turn, exactly what the remainder gives for a place within a turn of the window: the same bits, 2 to the power of a twelfth worked out every sample having been most of what a shifter cost.

## 4. Tests

testing/tests/effects.rs, `a_pitch_shifter_an_octave_up_is_mostly_the_octave`: a 440 Hz sine an octave up has a hundred times the energy within 80 Hz of 880 Hz that it has about 440, measured over bands of 160 Hz as the crossfade spreads a steady tone into sidebands.
