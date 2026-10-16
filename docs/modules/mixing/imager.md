# Imager

## 1. What it is

A stereo widener whose mono sum is the sound. It makes a side from the mid and adds it, and a side cancels when the channels are summed, so mono is neither combed nor quieter at any width. Below the spread frequency the made side is a quarter of a cycle from the mid, so both channels stay flat and as loud as each other; above it the side is turned further, so that the highs lean left and right in turn, a few times an octave, as the ear hears level there and not phase. The corners where they lean may drift.

A new imager has a width of 0.5, mono below 100 Hz, no drift, a spread above 1 kHz, and a density of 3.

Code: engine/src/modules/stereo.rs (`Imager`), over dsp/src/imager.rs, dsp/src/hilbert.rs, dsp/src/crossover.rs, and dsp/src/drift.rs.

## 2. Ports and settings

Inputs:

* audio, stereo. A stereo sound keeps its own side, turned in phase as its mid is; the made side is added to it.
* width: rests at 0.5, what is connected adds; the made side's size against the mid. Held from 0 to 2; a host's automation reaches 0 to 2.
* mono below: hertz, rests at 100, what is connected adds; below it the whole side is cut by a Butterworth high pass, as the width module's (width.md). At 0 or below, none. A new modulation reaches 0 to 100, a nudge is 10 Hz, a host's automation 0 to 500.
* drift: octaves, rests at 0, what is connected adds; how far each corner wanders either way, held from 0 to 2. A new modulation reaches 0 to 0.5, a nudge is 0.1.
* drift rate: hertz, rests at 0.2, what is connected adds; about how often each corner's wander turns.

Settings:

* spread above: hertz, 100 to 20,000, 1000 when made; where the highs begin to lean. At 20 kHz, or above 0.45 of the rate, nothing leans and the whole side is the quarter cycle.
* density: corners an octave, 1 to 8, 3 when made.

Changing a setting rebuilds the imager. Output: audio. Voicing: follows its inputs. It offers tempo sync, by its mono below and drift rate.

## 3. How it works

### 3.1. The one side that keeps mono and both channels flat

With left = M + S and right = M - S, left + right = 2M whatever S is, so a side made from the mid leaves mono alone, exactly. What is left to choose is how each channel sounds by itself. For a mono sound X and a side S = s X at each frequency, the channels are (1 + s) X and (1 - s) X, and they are as loud as each other, and as loud at every frequency, only where

```text
|1 + s| = |1 - s| = constant   exactly when   s = +- i width
```

The side must be a quarter of a cycle from the mid, of one size; its sign at each frequency is the only freedom. That is the quarter side, and below the spread frequency it is what the imager makes: mono exact, both channels flat at sqrt(1 + width^2), the channels 2 atan(width) apart in phase, 90 degrees at a width of 1.

Below about 1.5 kHz the ear hears the phase between the ears, and that is heard as width. Above it the ear hears level and the envelope, and a quarter cycle leaves both channels with one envelope and one level, so the highs would sit in the middle. Up there the side must make one channel louder at some frequencies and the other at the next. That costs each channel's flatness, but not mono, and not the sum of the two channels' powers.

### 3.2. Leaning the highs

Above the spread frequency f0 the quarter side passes a chain of first-order allpasses, density corners an octave from f0 to 20 kHz (or 0.45 of the rate), at most 64. Each turns the side by half a cycle about its corner, so the phase psi between side and mid falls by about 180 degrees times the density an octave once the chain is long enough each side, and less near its ends. Where psi is 0 the left is 1 + width and the right 1 - width; where it is 180 degrees the other way; at 90 and 270, even. So the highs lean left and right in turn, a whole turn every 2 / density octaves in the chain's middle, spaced evenly in octaves as the ear's bands are, where a Haas delay or Lauridsen's comb spaces its teeth evenly in hertz and crowds them into the highs. At a width of 1 the quieter channel falls to nothing at the middle of each lean.

### 3.3. Joining the two

The quarter side is split at f0 by a fourth-order Linkwitz-Riley crossover, and only its high half is turned. A Linkwitz-Riley pair's halves are in phase with each other and with the allpass they add up to, and their sizes add up to 1; with the mid put through that allpass too, the low half is exactly a quarter cycle from the mid, and the chain's phase below f0 is cut off with the high half. Where the two halves overlap, about an octave either side of f0, they part in phase and the side is quieter: measured at a width of 1, f0 at 1 kHz, and a density of 3, the two channels' powers are up to 2.5 dB under the 3 dB elsewhere, at 1.1 to 1.2 kHz, and the image narrower there.

```text
mid, side   = (left + right) / 2, (left - right) / 2
i, q        = the Hilbert pair of mid             (the frequency shifter's, dsp/src/hilbert.rs)
mid'        = allpass_f0(i)
side'       = allpass_f0(the pair's first output, of side)
made        = width (lowpass_f0(q) + chain(highpass_f0(q)))
side'       = side' + made, high-passed at mono below
left, right = mid' + side', mid' - side'
```

The Hilbert pair holds its quarter cycle to within a degree from 30 Hz to 20 kHz at 48 kHz, so the quarter side's channels are within 0.15 dB of each other. The mono sum is the sound through the pair's first chain and the crossover's allpass, its level the same at every frequency and its phase turned.

### 3.4. Loudness

Every part of the made side is an allpass of the mid, so at every frequency the two channels' powers add up to (1 + width^2) times twice the mid's: in stereo the imager is louder by 10 log10(1 + width^2) dB, 0.97 dB at 0.5 and 3 dB at 1, and in mono not at all. It is not made up: turning the sides down would turn mono down with them.

### 3.5. Drift

Each corner wanders by up to the drift in octaves either way, by a wander of its own (dsp/src/drift.rs), turning about every period of the drift rate. The corners are moved every 16 samples of the imager's own count, so the sound does not depend on the host's blocks; at no drift they rest where they were set. Only the made side's corners move, so the mono sum does not move at all: which highs lean which way wanders, as on a tape machine. Each voice's wanders are seeded by its number.

## 4. Tests

dsp/src/imager.rs: the mono sum within 0.02 dB of the sound at ten frequencies from 40 Hz to 16 kHz, for spreads at 300 Hz, 1.5 kHz, and none; with no spread both channels 3 dB up within 0.15 dB at a width of 1; below the spread both channels within 0.1 dB of |1 + i / 2| and above it the two channels' powers within 0.1 dB of it while each leans more than 3 dB left and right at four semitones or more each; drift moves the channels and not their sum; a stereo sound at no width keeps its side's level within 0.02 dB. An ignored test, `print_around_the_spread`, prints each channel's level and their powers a semitone apart from 250 Hz to 8 kHz, as section 3.3 measures.

testing/tests/stereo.rs: a saw's mono sum through the imager within 0.05 dB of the saw's power, and a side there; at no width a mono sound stays the same on both sides to the bit.

## 5. Open

* The narrowing around the spread frequency (section 3.3) could be lessened by a steeper crossover, or by choosing where the chain starts so that its phase at f0 is a whole number of half cycles.
* A correlation readout beside it, for checking mono (docs/ideas.md, section 1.3).
* The spread above 1 kHz and the density of 3 are chosen, not settled by ear.
