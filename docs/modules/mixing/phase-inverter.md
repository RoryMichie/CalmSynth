# Phase inverter

## 1. What it is

The sound times -1, on both sides, the left, or the right. Added to the sound it came from it cancels; on one side alone it makes a stereo sound whose middle is gone. Strictly it turns the polarity, which is not a phase shift, but "phase invert" is what players and DAWs call it.

A new one turns both sides over.

Code: engine/src/modules/effects.rs (`PhaseInverter`).

## 2. Ports and settings

Input: audio. Output: audio.

Setting: sides, one of both, left, right.

The sides are a setting and not an input: turning over is a switch, and an input would want a crossfade through silence.

Voicing: follows its inputs.

## 3. How it works

```text
left  = sign_left  * sound_left
right = sign_right * sound_right      (each sign -1 if that side is turned over, else 1)
```

## 4. Tests

testing/tests/effects.rs: a saw with both, the left, and the right turned over is, side by side, exactly the saw or its negative.
