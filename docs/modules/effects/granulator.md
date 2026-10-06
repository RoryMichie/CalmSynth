# Granulator

## 1. What it is

Grains of the sound going through it, read from a buffer of its last seconds. Each grain begins the position back in the buffer, and further by the position spread, its pitch moved in semitones; while the freeze is open nothing more is taken in, so the grains play what the buffer held. Mixed with the sound. It shares its grain engine and its grain inputs with the granular oscillator, which reads a sample instead (docs/modules/oscillators/).

Code: engine/src/modules/granular.rs (Granulator), over dsp/src/grains.rs (Cloud, Births, the window and gains) and dsp/src/line.rs.

## 2. Ports and settings

* **audio** in, stereo.
* **position**, seconds back from now, adds. Default 0.1. Where a grain begins, held to where it can be read whole (section 3).
* **pitch**, semitones, adds. Default 0.
* **freeze**, a gate. While open the buffer takes nothing in.
* **mix**, adds. Default 0.5. 0 is the sound, 1 the grains alone.
* **density**, grains begun a second, Hz, multiplies. Default 20. At least 0.01.
* **length**, seconds, multiplies. Default 0.1. At most half the buffer.
* **regularity**, adds, 0 to 1. Default 0: grains begun at random; 1, evenly.
* **taper**, adds, 0 to 1. Default 1. The window's taper: 0 a box, 1 Hann's.
* **position spread**, seconds, adds. Default 0. Each grain begins up to so much further back, at random: one way, so a spread is a stretch behind the position.
* **pitch spread**, semitones, adds. Default 0. Each grain's pitch moved up to so much either way, at random.
* **pan spread**, adds, 0 to 1. Default 0. Each grain panned up to so far either way, at random.
* **reverse**, adds, 0 to 1. Default 0. The chance a grain plays backwards.
* **audio** out, stereo.
* **memory**, a setting: seconds the buffer keeps, 1 to 30. Default 8.
* **grain limit**, a setting: 64, 128, or 256 grains sounding at once. Default 64.

Global when made, as the reverb is, so a patch does not quietly keep a buffer for every voice. Latency 0. Its random draws are each voice's own seeded stream, so it is the same whatever the host's blocks.

## 3. How it works

### 3.1. The buffer

A Line a side, keeping the memory. Unless frozen, each sample is pushed (a non-finite one as 0). Grains read it by the Catmull-Rom cubic at a delay in double precision (Line::read_far), as single precision keeps only an eighth of a sample at a delay of seconds, which a grain moving through a long buffer would hear as noise. The cubic is not band-limited, so a grain pitched up aliases, as the pitch shifter does.

### 3.2. Births

A grain begins when the wait runs out. The time to the next is drawn at each birth:

```
mean   = 1 / density
random = -ln(1 - u) * mean                 a Poisson process's, u uniform in [0, 1)
gap    = (1 - regularity) random + regularity mean
wait  += max(gap * rate, 1) - 1            what is left below a sample carries
```

At each birth, every draw is made whatever the spreads, so that a spread moved from 0 changes only what it spreads:

```
later     = u1 * position spread
semitones = d2 * pitch spread              d uniform in [-1, 1)
pan       = d3 * pan spread
backwards = u4 < reverse
speed     = 2 ^ ((pitch + semitones) / 12)
samples   = length * rate, at most half the buffer
span      = speed * samples                how far through the buffer it reads
```

### 3.3. Where it may begin

A grain reads from `back` behind the newest sample as it begins, moving `span` over its length while the buffer moves on a sample each sample (unless frozen). It must neither reach what has not come yet nor what the buffer has let go:

```
forwards, not frozen:   nearest = max(span - samples, 0)         furthest = kept - max(samples - span, 0)
backwards, or frozen:   nearest = span                            furthest = kept - samples, or kept if frozen
nearest += 3, furthest -= 3                                       the cubic's reach and one more
furthest = min(furthest, samples ever taken - span)
back     = clamp((position + later) * rate, nearest, furthest)
```

A backward grain starts at the far end of the same stretch and steps by -speed.

### 3.4. The cloud

Each grain is a position and a step in samples of the buffer, a length, a taper, and a gain into each side. At most the grain limit sound at once; a grain begun when the cloud is full is not played (not stealing the oldest, which would cut a grain off mid-window, a click at every birth). Each sample, every grain is read, windowed at the middle of its sample, (age + 0.5) / length, and summed in the order held, so the sum is the same whatever the host's blocks.

The window is Tukey's: a share `taper` of the grain is a raised cosine's rise and fall, half at each end, the rest flat. Its mean square is 1 - 5 taper / 8. The rise is tabled at 1024 points and read in a line.

The cloud is kept at the sound's level: grains from unrelated places add in power, so

```
overlap = min(density * length, grain limit)
gain    = 1 / sqrt(overlap * (1 - 5 taper / 8)),  never above 1
```

The pan is an equal-power balance, [cos, sin] of (pan + 1) pi / 4, times sqrt 2 and held to 1, so both sides are 1 at the middle.

Then

```
out = x + mix (grains - x)
```

## 4. Measured

The granular oscillator's cloud, by the same engine, cost about 26 ns a grain a sample, nearly all of it its sinc reading; the granulator's cubic is cheaper, and has not been measured alone.

A frozen, even cloud is a pitch of its own: with the regularity at 1, every grain is the same stretch begun a fixed time after the last, so the sound repeats at the density whatever the key, and may carry a constant offset. A DC blocker after it takes the offset out.

## 5. Tests

testing/tests/granular.rs: `the_granulator_at_no_mix_is_the_sound`; `the_granulator_moves_the_pitch`, an octave; `frozen_it_plays_on_over_what_it_held`, within 3 dB of the sine's level two seconds after the sound has gone, and silent unfrozen; `the_granulator_is_the_same_whatever_the_blocks`, with freeze and pitch moved. dsp/src/grains.rs holds the window, its mean square, Hann grains at half overlap giving back a steady sound, the grain limit, and births at the density evenly and at random.

## 6. Open

* The mix is not held to 0 to 1: past either end it extrapolates.
* Not built: a grain output for logic to follow; feedback into the buffer; pitch-synchronous grains, which would need marks found in live sound.
