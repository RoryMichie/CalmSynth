# Granular oscillator

## 1. What it is

An oscillator that plays grains of a sample: short stretches, each faded in and out by a window, overlapped. A playhead moves through the sample, and grains are read from about it. It has two modes. In the cloud, grains begin at a density, each its length long, read at the note's pitch as a sampler reads. Pitch synchronous, a grain begins once every period of the note, two periods of the recording long, about the recording's own period marks: PSOLA, which plays a voice at any note with its formants where they were, for vocal leads and sampling alike. Its short name is "granular"; it is per voice. Its sample is kept, found, and embedded as the sampler's is (sampler.md); it does not hold its voice. The granulator, an effect reading grains of live sound, shares its grain engine and is described in engine/src/modules/effects/granulator.rs.

Code: engine/src/modules/granular.rs (`GranularOscillator`), over dsp/src/grains.rs (the cloud, births, window, marks, PSOLA) and dsp/src/sample.rs (reading at any speed).

## 2. Ports and settings

Settings:

* sample: the file. A newly chosen sample sets the root key from it, the position and start point to 0, and the end point to its length; one found again keeps the patch's.
* mode: cloud or pitch synchronous. Cloud.
* grain limit: 64, 128, or 256 grains sounding at once, 64. In both modes, as pitch synchronous grains of many periods overlap as many. A grain begun when the cloud is full is not played; it is not made to take the oldest's place, which would cut a grain off mid-window, a click at every birth.
* root key (C4), key tracking (1), retrigger (every note, first note, or every trigger), embedded: as the sampler's; begun by its trigger, it does not hold its voice.

Inputs, mono but the pitch, connections adding unless shown:

* pitch: semitones, stereo, 0. The left channel is used.
* position: seconds, 0 to 60, 0. Where the playhead begins, brought within the points.
* start point, end point: seconds, 0 to 60. The playhead, each grain's beginning, and every frame a grain reads are brought round between them, so nothing outside them is heard; a grain running past the end goes on from the start at once, with no crossfade but its own window.
* scan: -4 to 4, 1. How fast the playhead moves: 1 as recorded, 0 standing still, below 0 backwards.
* formant: semitones, -24 to 24, 0. Pitch synchronous only.
* periods: periods of the recording each pitched grain lasts, 0.1 to 64, 2; connections multiply. Pitch synchronous only.
* density: grains begun a second, 0.5 to 200, 20; multiplies. Cloud only.
* length: seconds each grain lasts, 0.005 to 1, 0.1; multiplies. Cloud only.
* regularity: 0, grains begun at random, to 1, evenly; 0. Cloud only.
* taper: the window, 0 a box to 1 Hann's; 1. Cloud only; pitch synchronous is always Hann's, as its gain and its giving the recording back rest on it.
* position spread: seconds, 0. Each grain begins up to so much further on than the playhead, uniformly.
* pitch spread: semitones, 0 to 24, 0. Each grain moved up to so far either way. Cloud only.
* pan spread: 0 to 1, 0. Each grain panned up to so far either way.
* reverse: 0 to 1, 0. The chance a grain plays backwards. Cloud only.
* trigger: a gate, 0. Used only where the retrigger is every trigger (docs/engine/voices.md, section 6.3).

Output: audio, stereo.

## 3. How it works

### 3.1. The playhead

```text
frame(seconds) = clamp(seconds * sample rate, 0, frames)
end   = max(frame(end point), 1); start = min(frame(start point), end - 1)
round(x) = start + (x - start) mod (end - start)          // Euclidean, either way
playhead = round(position * sample rate + travelled)
travelled += scan * sample rate / host rate               // each sample; reset when a note begins it
```

### 3.2. The cloud

A cloud holds at most the grain limit's grains, made once. Each grain is a position and a step in frames of the sample, a length in samples, a taper, and a gain into each side; each sample every grain is read (through the sampler's octave copies and polyphase sinc, so no grain aliases), windowed, summed in the order held, moved on, and let go at its end.

The window, at t from 0 to 1 through the grain, read at the middle of each sample:

```text
Tukey's: a share `taper` is a raised cosine's rise and fall, half at each end, the rest flat
edge = min(t, 1 - t); half = taper / 2
w = edge >= half ? 1 : (1 - cos(pi * edge / half)) / 2        // tabled at 1024 points
mean square of w = 1 - 5 taper / 8
```

Births, at a density D and regularity g:

```text
when the wait runs out:
  u   = uniform in 0..1
  gap = (1 - g) * (-ln(1 - u) / D) + g * (1 / D)    // a Poisson process's times, moved toward the mean
  wait += max(gap * rate, 1) - 1                    // the remainder below a sample carries
a grain begins at the first sample of a note
```

Each grain, in the cloud:

```text
draws (all made whatever the spreads, so moving one spread from 0 changes only what it spreads):
  later = uniform * position spread;  semitones = (-1..1) * pitch spread
  pan = (-1..1) * pan spread;          backwards = uniform < reverse
speed  = |left pitch hertz * frames per hertz * 2^(semitones / 12)|
length = length input * host rate samples; it reads speed * length frames
begins at round(playhead + later * sample rate), or at the far end of that stretch going backwards
gain   = 1 / sqrt(overlap * mean square), never above 1, with overlap = min(density * length, grain limit)
pan    = equal-power balance: [cos, sin]((pan + 1) pi / 4) * sqrt 2, each held to 1
```

The gain keeps a cloud of grains from unrelated places at the sample's level whatever the density and length, their powers adding. Randomness comes from each voice's own seeded stream, so the sound is the same whatever the host's blocks.

### 3.3. Pitch synchronous: PSOLA

When the sample is prepared, its marks are found in the channels' mean, in two passes.

The pitch, every 5 ms, by YIN (de Cheveigne and Kawahara), from 50 to 1500 Hz:

```text
d(tau) = e(0) + e(tau) - 2 r(tau)      // energies by running sums, r by a Fourier transform
d'(tau) = d(tau) * tau / sum of d over 1..tau
period = the first dip of d' below 0.15 (followed down to its bottom),
         or failing that the deepest dip below 0.3, or none; refined by a parabola
a frame 60 dB under the loudest has none
a period more than a fifth from both its neighbours, which agree within 5 percent, takes their mean
```

The marks, walking the recording: where a pitch begins, at its first period's highest sample; then each a period on from the one before, moved within a fifth of a period either way to where a period about it correlates best with the period about the one before, refined by a parabola, the fraction of the one before carried so the marks do not drift; never less than half a period after the one before. So every mark falls at the same place in its period, which is what lets grains about them overlap without cancelling. Where there is no pitch, a mark every 5 ms.

Each period of the note (a phase advancing by the left pitch's hertz over the host rate, a pulse at each wrap), a grain:

```text
hop  = host rate / note hertz                              // samples between pulses
step = sample rate / host rate * 2^(formant / 12)          // the recording's own speed, moved by the formant
mark = the mark nearest round(playhead + later * sample rate)
pitched mark:   length = periods * mark period / step; centred on the mark;
                gain = min(sqrt(2 hop / length), 4)
unpitched mark: length = 2 hop, centred on the place moved by (-1..1) * 5 ms of jitter
                so a pulse does not repeat it and buzz; gain 1; noise grains overlapping by half
window Hann's; panned by the pan spread
```

The gain sqrt(2 hop / length) keeps the power of a pulse train whatever its rate: a train at rate f has harmonics f |H(k f)|, so twice the rate is twice each harmonic's amplitude over half as many harmonics, twice the power, which the gain takes back. At the recording's own pitch and formants, two-period grains every period, it is 1, the Hann windows add to 1, and the recording comes back as it was. It is held at 4, 12 dB, two octaves and more below the recording.

A grain is one hump of the recording's spectrum, as wide as one over its length, which the pulses sample at the note's harmonics. Longer grains narrow each hump about the recording's own harmonics, so the note's harmonics near one of them sound and the rest fall away; shorter ones widen it until the formants blur into a pulse's even spread. So the periods input runs from a buzzy pulse (under one period) through PSOLA (2) to a sieve (many).

## 4. Measured

* PSOLA's loudness holds a smooth spectrum's power; a narrow formant met by fewer harmonics at a higher note is quieter, as from a voice: a buzz with a formant at 880 Hz was within a dB from A1 to E3 and 4 dB down at A3 and A4.
* Long grains: a 110 Hz buzz played at E3, a fifth up, from 4 periods keeps only the harmonics the two share, 330, 660, 990 Hz, so it sounds an octave up, and grows 3 dB louder at each doubling of the periods, 7.4 dB over PSOLA at 32; at D#3, a tritone up, almost nothing is shared, and at 32 periods it is 20 dB quieter than PSOLA. Past about 8 periods the loudness follows the interval to the recording; a compressor after evens it. At 0.5 periods the seventh harmonic is 23 dB louder against the whole.
* Frozen and even (scan 0, regularity 1), every grain is the same stretch begun a fixed time after the last, so the cloud repeats at the density whatever the key: a pitch of its own. A sub at a density of 640 becomes a constant offset of about -0.56 with lines at 640 Hz. Grains dropped past the limit make a pattern that pulls the pitch. A constant offset from the cloud is not taken out; a DC blocker after it does.

## 5. Tests

testing/tests/granular.rs, the oscillator's: the cloud plays a 1 kHz sine within 3 dB of its level and an octave up at twice the speed; nothing outside the points is heard (each half of a 500 Hz then 2000 Hz sample alone by the points, the other over 20 dB under, with a position spread of 0.2 s); an empty one is silent; the grain limit drops grains past it and more can be allowed (1000 grains a second of 0.1 s, frozen and even: at 64 more than 1 percent from repeating every millisecond, at 128 within a hundredth of a percent), and is saved and loaded; pitch synchronous moves the pitch and keeps the formant and loudness (a 110 Hz buzz with a formant from 770 to 990 Hz at A1, A2, E3, A3, and E4: the fundamental there, the loudest harmonic in the formant, at its own key within half a dB and every key within 2); the formant moves the formant alone (12 semitones putting the loudest harmonic near 1760 Hz); long grains keep the note's harmonics near the recording's (at E3, at 2 periods the first harmonic within 10 dB of the second, at 16 more than 60 dB under it, and at 0.5 the seventh more than 10 dB louder against the whole than at 2); the same whatever the blocks, both modes, every spread, rests moved, to the bit; an embedded sample saved and loaded whole.

dsp/src/grains.rs: the window Hann's at 1 and a box at 0; its mean square; Hann grains at half overlap giving back a steady sound; a full cloud taking no more, and one made to hold 256 taking 256; births at the density evenly and at random; a buzz marked a period apart at one place in its period at 98, 220, and 440 Hz; noise and silence unpitched; the nearest mark; PSOLA moving the pitch at the same loudness and keeping a formant; and the gains.

## 6. Open

* Marks are looked for from 50 to 1500 Hz; a sub below 50 Hz is unpitched and plays as noise grains.
* Not built: a grain output for logic to follow; the formant following the keys by a share, as a voice's does a little.
