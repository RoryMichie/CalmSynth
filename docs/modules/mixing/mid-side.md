# Mid side split and join

## 1. What they are

Mid and side as routing. The split turns a stereo sound into its mid and its side, each a sound of one channel; the join turns a mid and a side back into left and right. Whatever is connected between the two works on the mid or the side alone: an EQ on the side, a compressor on the mid, a reverb on the side only. A mono sound has no side.

They are two kinds and not one with a switch, so that each has the ports it means: a switch that swapped a module's ports would leave its connections on ports of another meaning, or cut them.

Code: engine/src/modules/effects.rs (`MidSideSplit`, `MidSideJoin`).

## 2. Ports and settings

Mid side split. Input: audio. Outputs: mid and side, each one channel, given out as sound, from -1 to 1.

Mid side join. Inputs: mid and side, each a sound of one channel; a sound of two channels connected to either is heard as the average of its sides. Output: audio.

No settings. Voicing: both follow their inputs.

## 3. How they work

```text
split:  mid = (left + right) / 2,  side = (left - right) / 2
join:   left = mid + side,         right = mid - side
```

The split's mid is exactly the sound for a mono sound, and its side exactly nothing. Split and joined again, a stereo sound comes back within a rounding of a float, not to the bit.

## 4. Tests

testing/tests/effects.rs: two saws a fifth apart, one each side, split and joined, are the sound again within 1e-6; the mid alone joined is the same on both sides and is half the sum; the side alone joined is one side the negative of the other and half the difference; one saw into the split has a side of exactly nothing and a mid that is the saw to the bit.

## 5. Open

* The width module (width.md) does its own mid and side inside; it does not use these.
