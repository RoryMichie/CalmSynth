# Band splitter

## 1. What it is

Sound in, so many bands out, lowest first, each up to its top and the last up to half the sample rate, which added together are the sound again. How they add up is a setting:

* exact: one-pole bands, 6 dB an octave, each 3 dB down at its crossover, adding up to the sound exactly;
* Linkwitz-Riley: 24 dB an octave, each 6 dB down at its crossover, adding up to the sound in level with its phase turned;
* linear phase: steep, in phase, adding up to the sound exactly a latency late.

No filter without latency can be both steep and exact: the exact complement of anything steeper than one pole falls only 6 dB an octave on one side and rises above 0 dB near the crossover. Hence three sums.

The player's list shows the one kind as three shortcuts under filters/band splitter, "exact splitter", "Linkwitz-Riley splitter", and "linear-phase splitter", each the band splitter with its sum chosen; the kind itself is not listed. Its short name is "split". A new one is three exact bands. The multiband compressor (docs/modules/effects/) splits by the same code.

Code: engine/src/modules/splitter.rs (`Splitter`, `Splitting`) over dsp/src/crossover.rs.

## 2. Ports and settings

Inputs:

* audio.
* band 1 up to, band 2 up to, and so on, one for each band but the last: hertz, two channels, what is connected adds; a new modulation reaches 1000 Hz above, a nudge is 50 Hz. Held from 0 to 0.499 of the rate. A new splitter's tops are spread evenly in octaves from 200 Hz to 5 kHz; two bands split at 1 kHz. A top added by raising the bands starts two octaves above the one below it (at most 20 kHz). Tops need not be in order: out of order the bands are odd and still add up.

Outputs: band 1, band 2, and so on.

Settings:

* bands: 2 or more, 3 to begin with. The splitter has no most of its own; the setting refuses more than 1024 as a guard against a slip of the keyboard, which the Linkwitz-Riley allpasses (one for each band under each crossover) would turn into terabytes. At 1024 they are 8 MB a voice. Fewer bands may be set only while no connection uses a band that would go; a top that goes is forgotten with its band.
* sum: exact, Linkwitz-Riley, linear phase.
* latency: seconds, 0.02 to begin with, held from 0.001 to 0.1, and at least a sample. Offered only while the sum is linear phase; kept, and settable, whatever the sum, so that a saved patch loads its settings in any order.

The port names are made at run time ("band 100", "band 99 up to") and kept once each for good (`module::lasting`).

Voicing: follows its inputs. Latency: none for exact and Linkwitz-Riley; for linear phase, the latency in samples, which the plan pads the rest of the patch by (docs/engine/planning.md).

## 3. How it works

Exact, each band a trapezoidal one-pole low pass of what the bands below it left:

```text
r = x
for each crossover f, lowest first:
    band = lowpass1(f, r)
    r = r - band
last band = r
```

so the bands add up to x by construction, and each pair either side of a crossover is a one-pole low pass and its exact complement.

Linkwitz-Riley: each crossover is two Butterworth sections (Q 1 / sqrt 2, in Simper's form) in series each way, 24 dB an octave. The pair adds up to a second-order allpass at the crossover,

```text
(1 + s^4) / (s^2 + sqrt(2) s + 1)^2 = (s^2 - sqrt(2) s + 1) / (s^2 + sqrt(2) s + 1)
```

so every band below a crossover is put through that allpass too (x - 2 sqrt(2) v1 of a third section), and the bands add up to the sound through every crossover's allpass in turn: flat in level, turned in phase. Both are bilinear transforms at the same warped frequency, so the identity holds digitally.

Linear phase: each crossover a low pass with no phase but a fixed delay, a sinc of 2m + 1 taps under a Blackman window, every crossover's the same length so every low pass is exactly m samples late:

```text
low[j]     = windowed sinc at f[j], convolved with x     (all m samples late)
band[0]    = low[0]
band[j]    = low[j] - low[j - 1]
band[last] = x delayed m - low[last - 1]
```

so the bands add up to the sound m late by construction, each 6 dB down at its crossover and in phase with its neighbour there. The steepness is a width in hertz, not a slope: a Blackman window changes over about 5.5 / (2m) of the rate, 2.75 / latency hertz, 140 Hz at 0.02 s, whatever the crossover, to 74 dB down; so a low crossover needs a long latency, and the latency setting is also the sharpness. Blackman is used for having no parameter.

Storage is one box a channel: the window over pi k, the last 2m + 1 samples twice over so that the dot product is one contiguous run (in eight lanes), a kernel a crossover, and the top each kernel was built for. A kernel is rebuilt when its top differs from the one it was built for, looked at every 32 samples of the channel's own count so the sound does not depend on how spans are cut; a rebuild turns a sine by m rotations in double precision, with no trigonometry in the loop.

The exact and Linkwitz-Riley filter state is in storage handed to dsp's `crossover::Splitter` when the module is built, the Linkwitz-Riley allpasses laid out as a triangle; a voice's scratch (the warped tops, a sample of every band, a chunk of every band and channel) is built with it and declared in its memory.

## 4. Measured

The linear-phase splitter's cost, a saw through four bands, by the ignored test `cost` in testing/tests/splitter.rs, release build: at 0.02 s (1921 taps a crossover), 3.3 percent of real time for one voice and 25 percent for eight voices following the saw per voice; at 0.1 s and eight voices, 195 percent, as eight voices' kernels and history, 300 KB each, no longer fit a core's cache. At 0.02 s and one voice the dot product runs at about 17 G multiply-adds a second. A long linear-phase splitter belongs after the summed voices, where it costs as one voice.

## 5. Tests

* dsp/src/crossover.rs: exact bands add up to the sound within 1e-6, are 3 dB down at the crossover and about 24 dB down four octaves away; Linkwitz-Riley bands add up to 0 dB within 0.01 at seven frequencies, are 6 dB down at the crossover and 46 dB or more down two octaves beyond it; linear-phase bands add up to the sound m late within 1e-6, a 200 Hz sine's low band at a 1 kHz crossover is the sine m late within 5e-4, both bands are 6 dB down at the crossover, flat within 0.1 dB and 60 dB down 80 Hz either side at 0.02 s; a top moved mid-stream rebuilds its kernel with the sum kept.
* testing/tests/splitter.rs: a saw split into 2 to 8 and 40 exact bands, added at the output, within 1e-5 of the saw; 4 and 24 Linkwitz-Riley bands as loud as the saw within 0.05 dB; 2, 4, and 8 linear-phase bands within 1e-5 of the saw 960 samples late, with the render's latency 960; the latency setting in samples, clamped, offered by linear phase alone and kept through the other sums; a linear-phase splitter saved and loaded with its latency to the same file and bits; one with moving tops the same in any blocks and as the reference; the bands changed and refused while in use, set to 100, and 1025 refused.
* testing/tests/allocation.rs: a linear-phase and a Linkwitz-Riley splitter of 12 bands allocate what they declare.

## 6. Open

* A partitioned FFT convolution would cut the long linear-phase kernels several times over. Not built.
* A Kaiser window would trade the 74 dB of stopband for a narrower transition.
