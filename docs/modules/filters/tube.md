# Tube

## 1. What it is

A tube's bore as a waveguide: what is put in at the mouth travels to the bell and back, turned over, duller by the bell and weaker by the decay, and is given back at the mouth on the "back" output for whatever blows the tube; what the bell lets out is its sound. It is made to sit in a loop with a breath (docs/modules/oscillators/breath.md): the tube's back into the breath's back input, and the breath's output into the tube's audio. The patch closes that cycle with one connection a sample late (docs/engine/graph.md), and the pair runs a sample at a time. Blown harder, the tube overblows of itself.

Closed at the mouth, as a reed closes it, it plays a clarinet's pitch, c / 4L, with the odd harmonics; open, as a flute's embouchure is, a flute's, c / 2L, with every harmonic.

A new tube is closed, following the note, decay 0.3 seconds, bell 1500 Hz.

Code: engine/src/modules/wind.rs (`Tube`) over dsp/src/tube.rs (`Bore`). The instrument kit's bore part is the same dsp arithmetic (docs/modules/kits/instrument-kit.md).

## 2. Ports and settings

Inputs:

* audio: the wave in at the mouth.
* pitch: semitones from the note, two channels, rests at 0, what is connected adds.
* decay: seconds the tube rings for 60 dB left alone, rests at 0.3, what is connected adds; a new modulation reaches 0 to 0.2, a nudge is 0.05. Held from 0.001 to 1000.
* bell: hertz, the cutoff of the low pass that reflects; below it the bell reflects, above it lets out. Rests at 1500, what is connected adds; a new modulation reaches 0 to 500, a nudge is 100. Held from 20 Hz to 0.45 of the rate.

Settings:

* mouth: closed, open.
* lowest: hertz, 20 to begin with, from 5 to 1000. It sets how long a line the bore keeps.

Outputs:

* audio: the sound at the bell, bright and with no offset.
* back: what returns to the mouth.

Voicing: per voice.

## 3. How it works

The bore is a delay line as long as the trip there and back. Closed at the mouth, the wave turns over at the bell and not at the reed, so two trips make a cycle and the trip is half the period; open, it turns over at both ends and the trip is the whole period.

```text
period = rate / f
trip   = period / 2 (closed) or period (open), held from 3 samples to the line's longest
b      = exp(-2 pi bell / rate);  c = 1 - b           (the bell's one-pole low pass)
loss   = min(10^(-3 trip / (rate decay)), 0.99999)
d      = max(trip - 1 - (the low pass's phase delay at the note), 2)

each sample:
  arrived   = line read at d           (before x is pushed; Catmull-Rom between samples)
  filtered  = c arrived + b filtered
  reflected = loss * filtered
  push x
  back  = -reflected
  audio = arrived - reflected          (the highs the bell lets out)
```

The line is a sample shorter than the trip for the loop's delayed connection, and shorter again by the bell's delay at the note, so that in a loop with a breath it plays at its pitch. A tube with nothing in a loop with it is therefore a sample sharp; a tube in tune alone and flat in a loop was the worse choice, a tube being made to be blown. A breath's reed pulls the pitch a little flat.

The tube's pitch is that of its mouth setting; a jet on a closed tube or a reed on an open one plays what it plays.

The two sides are run once and copied while what goes in and the pitch are alike on both to the bit. It holds its voice after its key as the string does: while it has been 90 dB under full scale for less than two periods of its lowest note, and for no longer than one and a half of its decay. A voice let go is stilled.

## 4. Measured

* A reed into a closed tube at A3 speaks from a pressure of about 0.4, plays from 0.5, and overblows and chokes beyond 1.5. A jet into an open tube speaks from 0.6 and chokes at 0.9 (docs/modules/oscillators/breath.md has the breath's side).
* render/benches/instrument.rs: a reed into a closed tube and back is 120 ns a sample a voice, a jet into an open tube 145, as two modules run a sample at a time. Sixteen voices are about 5 percent of a core.

## 5. Tests

* dsp/src/tube.rs: a reed on a closed bore, with a sample of delayed connection between, speaks at 110, 220, and 440 Hz within 15 cents with its third harmonic four times its second; a jet speaks at the note whatever its travel; a bore left alone rings down in its decay; blown too softly it is silent, and what comes in as no number is nothing.
* testing/tests/wind.rs: a reed on a closed tube speaks at the note within 15 cents with the odd harmonics; a jet on an open tube speaks at the note within 20 cents and overblows to the octave; the tube rings down after the breath, 10 dB quieter within a tenth of a second and let go within half; each loop is the same in blocks of any size and as the reference.

## 6. Open

* Tone holes and a brass player's lips are not built.
