# Pan

## 1. What it is

Moves sound to the left or the right by turning the other side down: a balance, not an equal-power pan. At 0 both sides are as they are; at -1 the left alone is heard; at 1 the right alone. Its parameter has two channels: the left of the sound is turned down by the left of the pan, and the right by the right, so a stereo modulation may move the sides apart.

A new pan is at 0. To place a sound by time and tone, as a head hears it, there is the binaural pan (binaural-pan.md).

Code: engine/src/modules.rs (`Pan`).

## 2. Ports and settings

Inputs:

* audio.
* pan: -1 to 1, two channels, rests at 0, what is connected adds; a new modulation runs -0.1 to 0.1, a nudge is 0.1, a host's automation reaches -1 to 1.

No settings. Output: audio. Voicing: follows its inputs.

## 3. How it works

```text
left  = sound_left  * (1 - clamp(pan_left, 0, 1))
right = sound_right * (1 + clamp(pan_right, -1, 0))
```

So moving right only turns the left down, and moving left only turns the right down; the centre is 0 dB on both sides, and a sound panned fully is as loud on its side as at the centre.

## 4. Tests

testing/tests/signals.rs: pan turns the other side down; each side of a pan follows its own channel of the parameter.
