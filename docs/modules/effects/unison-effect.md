# Unison effect

## 1. What it is

Copies of the sound laid over it, each held a steady way sharp and then flat in turn, and a stereo spread after them: Serum's Hyper and Dimension, as its code builds them (reference/serum-hyper.md). A copy's pitch does not wobble as a chorus's does; it is steady while sharp or flat and turns over at once, so the copies beat against the sound as detuned unison voices do. The Serum import makes Serum's Hyper and Dimension with it. A new one is Serum's as it starts: four copies, half wet, the Dimension at half size and not mixed in. Its short name is "unison".

Code: engine/src/modules/delays.rs (`UnisonEffect`) over dsp/src/hyper.rs (`Hyper`).

## 2. Ports and settings

Inputs:

* audio.
* rate: hertz, rests at 0.16, what is connected multiplies. Each copy runs at its own multiple of it (section 3). Serum's rate knob is its square.
* depth: milliseconds, D, rests at 10.4, held to 40.4. Serum's detune knob is 0.4 + 40 times it.
* dry, wet: plain multipliers, rest at 0.7222 and 0.5.
* dimension: milliseconds, the first of the Dimension's delays, rests at 65, held to 115. Serum's size knob is 15 + 100 times it.
* dimension mix: plain, rests at 0.

Settings: copies, 0 to 7, 4 to begin with; retrigger, off: on, a note beginning (the gate opening) puts every copy's phase back where it began.

Output: audio. Voicing: follows its inputs.

## 3. How it works

Each sample, for each channel c:

```text
h = the sound through a high pass at 240 Hz, damping 1.36754 (Q 0.731): Chamberlin's filter at
    two steps a sample, l += f b, h = x - q b - l, b += f h - 0.15 b^3, f = 2 sin(pi 240 / (2 rate))
for each copy i < copies:
    p[c][i] += RATES[c][i] rate / sample rate, wrapped to 0..1
    copy = the line of h read 1 + |p - 1/2| D samples back, between samples in a straight line
push h onto the line
y[c] = dry x[c] + wet (the sum of the copies)
```

A copy's delay changes by D times its rate every second, steadily, so its pitch is off by that share: at D 10.4 ms (459 samples at 44.1 kHz) and 0.98 Hz, 450 samples a second, about 1 percent. Its rates at a rate of 1 Hz, and where its phase begins:

```text
channel 1 rates   0.980476 1.062165 0.889977 1.296840 0.707107 1.542211 0.594604 1.834008
channel 2 rates   1.019912 0.937116 1.107452 0.773782 1.414214 0.648420 1.681793 0.545254
channel 1 phases  0.995 0.942 0.827 0.436 0.391 0.604 0.902 0.153
channel 2 phases  0.292 0.382 0.421 0.716 0.718 0.895 0.447 0.726
```

The copies are not divided among themselves: each plays at the wet gain, so seven are louder than one.

Then the Dimension: the two channels' sum into a line read at 1 + d, 1 + 1.18 d, 1 + 1.18^2 d, and 1 + 1.18^3 d samples (d the dimension), the four weighted s, -c, -s, c, where s and c are half the sine and cosine of a phase turning at 5/11 Hz; half the dimension mix of that is added to the left and taken from the right, leaving the middle untouched.

## 4. Tests

* dsp/src/hyper.rs: one copy of a 1 kHz sine, its delay falling, is sharp by D times its rate within 0.2 percent; no copies leave the dry sound exactly; the Dimension adds to the left what it takes from the right; finite with every input at its most.
* testing/tests/kinds.rs: the same bits in blocks of any size, and every part described; testing/tests/allocation.rs: nothing allocated while it plays.

## 5. Open

* Serum smooths the Dimension's delay times as they change; here they move at once.
* Serum's line is read at the sample rate it runs at; at other rates the copies' tables are taken in hertz, as above.
