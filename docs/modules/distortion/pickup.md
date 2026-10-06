# Pickup

## 1. What it is

An electric piano's pickup: what a magnet and coil make of a tine swinging past them. The flux through the coil is greatest with the tine right before the pickup and falls away either side, so the shape bends the sound by where it swings. Resting to one side, the note itself comes through, and nearer, more of its harmonics; swinging across the middle, each way alike, the note comes out an octave up, as a Rhodes's bell tone does. It is a shaper, so it is among the distortion modules; a resonator's tine (docs/modules/filters/resonator.md) struck by a mallet is what it is made for.

A new pickup is at a distance of 0.25 with an offset of 0.1, oversampled 4 times.

Code: engine/src/modules/instrument.rs (`Pickup`) over dsp/src/shaper.rs (`Shape::Pickup`) and dsp/src/oversample.rs.

## 2. Ports and settings

Inputs:

* audio.
* distance: how far off the pickup is, in the measure the sound is in, where a sound of full scale swings 1. Rests at 0.25, what is connected adds; a new modulation reaches 0 to 0.1, a nudge is 0.01, a host's automation reaches 0.01 to 2. Held at no less than 0.001.
* offset: how far to one side of the pickup the sound rests, in the same measure. Rests at 0.1, what is connected adds; a host's automation reaches -1 to 1.

Setting: oversampling, none, 2 times, 4 times, 8 times; as the distortion's (docs/modules/distortion/distortion.md).

Output: audio. Voicing: follows its inputs.

## 3. How it works

```text
flux(x) = 1 / (1 + ((x + offset) / distance)^2)
```

With u = x / distance and b = offset / distance, the shaper gives

```text
f(u) = K (1 / (1 + b^2) - 1 / (1 + (u + b)^2)),      K = 8 / (3 sqrt 3)
F(u) = K (u / (1 + b^2) - atan(u + b))               (its antiderivative)
out  = distance * f(u)
```

the flux less what it is at rest, with K making the steepest slope 1 (the slope of 1 / (1 + u^2) is steepest at u = 1 / sqrt 3, where it is 3 sqrt 3 / 8). So a quiet sound resting where the slope is steepest, the distance over sqrt 3 to the side, comes out as it went in, whatever the distance: the distance sets how much the sound is bent and not how loud it is. A loud sound close to is quieter for it, squeezed under the distance.

It is antialiased by its antiderivative and oversampled exactly as the distortion is, whose shaper it is.

## 4. Tests

* dsp/src/shaper.rs: antialiased it folds back at least 5 dB less, as the other shapes; a tine across its middle comes out an octave up with under a thousandth at its own pitch; one to the side comes out at its own pitch; a small swing where the slope is steepest comes out as it is within 1 percent.
* testing/tests/instrument.rs: a quiet sine resting the distance over sqrt 3 to the side comes out as loud as it went in within 3 percent at distances of 1, a quarter, and a twentieth; one swinging across its middle comes out an octave up with under a ten-thousandth at its own pitch; a quarter the distance gives two and a half times the octave in a sound to the side; a distance of nothing with an offset that is no number gives numbers.

## 5. Open

* It gives the flux and not its rate of change, which a real coil gives and which is brighter by 6 dB an octave.
* A real pickup is louder the nearer it is; this one is not, by design.
* It has no mix.
