# Comb

## 1. What it is

A comb filter: the sound fed back through a delay of one period of its pitch, so that it rings at the pitch and every harmonic. Negative, the feedback turned over, it rings at the odd harmonics of half the pitch: an octave down and hollow. Its form is either "rings", the line alone heard, or "flange", the sound and the line heard together, which is Serum's comb and flange (they are one filter). It follows the keyboard, or plays a frequency in hertz with key tracking off.

A new comb follows the note, rings, decay 0.5 seconds, mix 0.5.

Code: engine/src/modules/delays.rs (`Comb`) over dsp/src/line.rs.

## 2. Ports and settings

Inputs:

* audio.
* pitch: semitones from the note, two channels, rests at 0, what is connected adds. Used with key tracking on.
* frequency: hertz, two channels, rests at 220, what is connected adds. Used with key tracking off.
* decay: seconds for the ringing to fall 60 dB (T60), rests at 0.5, what is connected adds; a new modulation reaches 0 to 0.5, a nudge is 0.05. Held from 0.001 to 1000.
* mix: 0 to 1, rests at 0.5, what is connected adds.

Settings:

* form: rings, flange.
* negative: a switch, off.
* key tracking: a switch, on.
* lowest: hertz, 20 to begin with, from 5 to 1000. It sets how long a line each voice keeps, so a lower lowest costs memory.

Output: audio. Voicing: follows its inputs.

## 3. How it works

With s the sign (1, or -1 when negative) and D the period in samples:

```text
D    = clamp(rate / max(f, 1), 2, the line's longest)
g    = 10^(-3 D / (rate * decay))          (the gain a trip that falls 60 dB in the decay)
w    = the line read D samples back         (between samples by the Catmull-Rom cubic)
fed  = x + s g w;  push fed into the line
rings:  made = w                            z^-D / (1 - s g z^-D)
flange: made = 0.5 / (1 + g) * (fed + s w)  0.5 / (1 + g) * (1 + s z^-D) / (1 - s g z^-D)
out  = x (1 - m) + made m,  m = clamp(mix, 0, 1)
```

The flange's zeros lie on the unit circle under its poles, so between its peaks it cuts to nothing; the dry scale 0.5 / (1 + g) keeps those notches infinitely deep, and its peaks are at 1 / (1 - g^2), about 9 dB at g = 0.8. With the shortest decay it is the plain feed-forward comb of half the sound and half its echo, so no third form is needed.

Feedback is a decay time and not a gain, as for everything that resonates in CalmSynth.

## 4. Measured

The flange form is Serum's comb and flange, measured from renders in Serum (reference/serum-static-filters.md, section 2): a feed-forward and a feedback comb together at one period of the cutoff, signs as above, dry level 0.5 / (1 + g). Serum's resonance knob at 80 percent is a g of about 0.80; its law between 0 and 80 percent was not measured.

## 5. Tests

testing/tests/effects.rs:

* An impulse at A 440, rings, all wet: repeats a period apart, the first the impulse within 1e-3, each after it g times the last within 0.01, and turned over each time when negative.
* The same as a flange: the sound at 0.5 / (1 + g), the first echo at plus or minus a half, each after it s g times the last.
* Without key tracking at 300 Hz, the loudest sample after the impulse is the first echo, 160 samples on.

## 6. Open

* A comb used per voice keeps what rang in its line when its voice ends; the next note on that voice starts with it.
