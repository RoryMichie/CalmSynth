# Breath

## 1. What it is

A breath blows a tube (engine/src/modules/filters/tube.rs). It hears the wave that comes back from the tube at its "back" input and gives the wave that goes in. What blows is a reed, as a clarinet's, or a jet of air across an edge, as a flute's: one nonlinear function in a loop with a linear tube, after McIntyre, Schumacher, and Woodhouse (1983), as the Synthesis ToolKit has it. Blown harder, the tube overblows of itself.

It blows while the key is held, starting and stopping over 15 ms as a tongue does, so a breath and a tube sound with no envelope; an envelope through a modulation into the pressure shapes it further. It holds its voice while the breath is still stopping. It is per voice, in the oscillators category.

The player wires the cycle: breath output into the tube's audio input, the tube's "back" output into the breath's "back" input. The patch delays the closing connection by a sample, as every cycle is closed (docs/engine/graph.md), and the tube is made a sample shorter for it.

## 2. Ports and settings

Settings:

* kind: reed (default) or jet.
* lowest: Hz, 5 to 1000, default 20. The lowest note the jet is made for; it sets the length of the lines the breath keeps (allocated when the module is made).

Inputs:

* pressure: 0 to 2, rest 0.7, connections add. 1 is what shuts a reed. The same number blows either kind: a reed speaks from about 0.4, a jet from about 0.6.
* back: audio, what returns from the tube.
* noise: rest 0.05. Turbulence, as a share of the pressure, held from 0 to 1.
* pitch (jet only): semitones from the note, rest 0. The pitch the jet's travel time is a share of; leave it at the tube's.
* jet (jet only): 0.05 to 1, rest 0.55. The jet's travel time as a share of the note's period, exact at a pressure of 0.625 (a jet pressure of 1) and shorter as the pressure rises (section 3.2). 0.55 lands within 15 cents of the note at a pressure of 0.7; 0.3 plays the octave.

## 3. How it works

engine/src/modules/wind.rs; the reed and jet curves in dsp/src/tube.rs.

Each sample:

```
blow    += clamp(gate - blow, -step, step)      step = 1 / (0.015 * rate); gate 1 while held
r        = uniform draw in -1..1, one a sample, shared by both sides
blown    = clamp(pressure * blow, 0, 4) * (1 + clamp(noise, 0, 1) * r)
```

### 3.1. Reed

```
difference = back - blown
reflection = clamp(0.7 - 0.3 * difference, -1, 1)
out        = blown + difference * reflection
```

The reflection is the ToolKit's ReedTable: the share of the returning wave the reed reflects, all of it when nearly shut, a little when wide open. The curve is fixed.

### 3.2. Jet

The ToolKit's flute, per side:

```
temp      = high pass at 10 Hz of (-back)                   offset taken out
blown_j   = blown * 1.6
bent      = blown_j - 0.5 * temp + 0.001 * blow * r          the 0.001 is a stir, 60 dB down
period    = rate / pitch_hz
travel    = clamp(jet, 0.05, 1) * period * sqrt(1 / max(blown_j, 0.1))
arrived   = bent, delayed by travel samples
steady    = clamp(pressure * blow, 0, 4) * 1.6, delayed by travel samples
out       = jetcurve(arrived) - jetcurve(steady) + 0.5 * temp

jetcurve(x) = clamp(x^3 - x, -1, 1)
```

* The jet's pressure is 1.6 times the input's, so the one pressure input serves both kinds: the ToolKit blows its flute at about 1.1 to 1.3 where its reed shuts at 1, and the jet curve is flat near 0.58 and clipped past 1.4.
* The travel shortens with the square root of the pressure, as a jet's speed goes with the root of the pressure behind it, so the pitch rises with the pressure as a flute's does, about 40 cents over its playing range. Shortening in proportion gave 160 cents, too much to play; a fixed travel gave none.
* Half of what returns bends the jet and half is reflected at the open mouth, so the wave turns over at both ends and one trip is a cycle.
* A steady jet makes no sound: where the jet rests on its curve at the breath's pressure, without turbulence, is subtracted, taken through a second line as long ago as the jet's own, so a breath beginning gives no step. Without it each voice gave a constant up to full scale, which a chord added past full scale. The 0.001 stir of turbulence while blowing is what a tube starts from.

## 4. Measured

On a tube at A3 (220 Hz):

* Reed on a closed tube: speaks from a pressure of about 0.4, plays from 0.5, overblows and chokes beyond 1.5. patches/clarinet.calmsynth is in tune within a cent, third harmonic 6 dB under the first, second 35 dB under.
* Jet on an open tube: speaks from 0.6, 13 cents flat at 0.7 and 27 sharp at 0.85, chokes from about 0.9; a jet of 0.3 plays the octave. The second harmonic is about 37 dB under the first, as the ToolKit's flute gives. patches/flute.calmsynth (bell 3000 Hz) is 10 cents flat, breathy, and odd in its harmonics.
* Taking out the jet's rest left the flute patch's odd harmonics within 0.1 dB, its pitch within 0.3 cents, its envelope within 0.5 dB from 0.1 s on.

## 5. Tests

testing/tests/wind.rs:

* a jet with no tube gives no constant however many notes are held;
* a reed on a closed tube speaks within 15 cents of the note with the third harmonic over the second, is silent at 0.2, and does not play the note at 1.8;
* a jet on an open tube speaks within 20 cents with every harmonic, plays the octave with a jet of 0.3, and chokes at 1.6;
* the tube rings down after the breath and the voice is let go;
* the loop is the same in blocks of any size and as the reference scheduler.

Two ignored surveys print the jet and the bow across their settings for voicing. Random patches include tubes and breaths, so the cycles are held to the reference.

## 6. Open

* The jet gives little of the even harmonics, where a real flute's are strong. Verge's jet, or a jet with its own offset, would be fuller.
* A reed's stiffness as an input.
* A brass player's lips.
