# Binaural pan

## 1. What it is

Places a sound at an angle around a head as each ear hears it, by time and tone rather than by level: the far ear hears it later, by the time round the head, and duller, in the head's shadow, and the near ear brighter. Brown and Duda's structural model in the horizontal plane. Each ear's delay may drift slowly, by a wander of its own, so the placing meanders a little as it would through analog gear.

A new binaural pan is in front, with an average head, the full shadow, and no drift; a drift set wanders at 0.3 Hz until its rate is changed.

Code: engine/src/modules/stereo.rs (`BinauralPan`), over dsp/src/binaural.rs and dsp/src/drift.rs.

## 2. Ports and settings

Inputs:

* audio, stereo. Each side is heard by its own ear: the left by the left, the right by the right, so a mono sound is placed whole and a stereo one keeps its sides.
* angle: degrees, two channels, rests at 0, what is connected adds; -90 fully left, 0 in front, 90 fully right, held within those. Each ear follows its own channel. A new modulation runs -30 to 30, a nudge is 5.
* head: the head's radius in centimetres, rests at 8.75, what is connected multiplies; held from 1 to 50.
* shadow: a multiplier of the model's shadow, rests at 1, what is connected multiplies; 0 for none, the placing by time alone. Held from 0 to 1.
* drift: milliseconds, rests at 0, what is connected adds; how far each ear's delay wanders, held from 0 to 1. A new modulation reaches 0 to 0.2, a nudge is 0.05.
* drift rate: hertz, rests at 0.3, what is connected adds; about how often the wander turns. A new modulation reaches 0 to 1, a nudge is 0.1.

No settings. Output: audio. Voicing: follows its inputs. It offers tempo sync, by its drift and drift rate.

## 3. How it works

An ear's incidence is the angle between the sound and that ear: for an azimuth phi, the right's is |phi - 90| and the left's |phi + 90|, in degrees. Each ear, a head of radius a and sound at c = 343 m/s:

```text
delay(theta) = (a / c) (1 - cos theta)          theta below 90 degrees
             = (a / c) (1 + theta - pi / 2)     from 90 to 180
shadow(s)    = (alpha s + beta) / (s + beta),   beta = 2 c / a
alpha(theta) = 1.05 + 0.95 cos(pi theta / 150 degrees)
alpha'       = 1 + shadow (alpha - 1)
ear          = shadow(sound delayed by delay(theta) + drift (1 + wander) / 2)
```

The ears differ by (a / c)(phi + sin phi), Woodworth's time: 0.656 ms at the side for a head of 8.75 cm, 31.5 samples at 48 kHz. The delay is measured from the ear nearest a sound at the side, so the nearer ear at 90 degrees is not delayed and a sound in front is 0.255 ms late on both. The shelf's corner, beta, is 1.25 kHz for an average head: the ear facing the sound hears its highs 6 dB up, the ear behind the head 20 dB down at 150 degrees and 11 dB down at 180, where the waves round both sides meet. It is made digital by the bilinear transform warped at beta, within 0.3 dB of the analog shelf to 3 kHz and 0.6 dB at 8 kHz at 48 kHz; the highs are squeezed towards half the rate, as the bilinear transform squeezes them. The shelf and the delay are worked out again only when the angle, head, or shadow changes.

The delay is read from a line by the Catmull-Rom cubic (dsp/src/line.rs), a sample later than the delay as the cubic reads one ahead. The line keeps the longest: the far ear round a 50 cm head, 3.75 ms, and 1 ms of drift.

The drift is a wander from -1 to 1 (dsp/src/drift.rs): smoothstep from one random point to the next, each stretch from half to one and a half periods of the drift rate, so it has no beat; its slope is never broken, so the pitch it bends never jumps. Each ear wanders from 0 to the drift, apart from the other, so a sound in front moves about the middle by up to the drift in time between the ears. Its pitch bends by at most 3 times the drift times the rate: 0.16 cents at 0.1 ms and 0.3 Hz, too little to hear as pitch; what is heard is the place swimming. Each voice wanders apart, from its number (engine/src/modules/random.rs).

Without the pinna, a sound in front and its mirror behind reach the ears alike, so the angle stops at the sides.

Summed to mono, the two ears' delays comb as any delay between the sides does: the binaural pan is for placing, and the imager (imager.md) for widening that keeps mono.

## 4. Tests

dsp/src/binaural.rs: the ears differ by Woodworth's time at 0 to 90 degrees, 0.656 ms at the side with the nearer ear not delayed; the shelf within 0.3 dB of the analog one to 3 kHz and 1.5 dB above, facing and at 150 degrees, 6 dB up and 20 dB down at the top, and 3 dB at its corner. dsp/src/drift.rs: the wander stays within -1 and 1, reaches past 0.8 either way, and moves at most 6 times the rate a second; one seed gives the same wander and two seeds different ones; its stretches last a period on average.

testing/tests/stereo.rs: in front and with no drift, the two sides are the same to the bit; at 90 degrees with no shadow, the left is 31 or 32 samples behind the right; the far ear's highs under 0.3 of what they are with no shadow and the near ear's above 1.5 times; with no shadow each ear is the saw only late; a drift of 0.5 ms moves the time between the ears within 25 samples.

## 5. Open

* Elevation, by Brown and Duda's pinna echoes, and front from back with them.
* Distance: level, air's absorption, and the nearness of a sound close to the head.
* Two binaural pans on one voice wander alike, as their wanders are seeded by the voice's number alone.
* The drift rests at 0. A small drift (0.1 ms, or 0.4 ms at 0.6 Hz) keeps a still source from sounding fixed inside the head; whether to rest it there is a matter of taste not yet settled.
