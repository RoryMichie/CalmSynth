# Bow

## 1. What it is

A bow bows a string (engine/src/modules/filters/string.rs). It hears the string moving under it at its "string" input and gives what the bow's friction adds to the string's motion, to be put into the string. The string sticks to the bow until the difference between their speeds tears it loose, then slips, as Helmholtz found; repeated, that is a sustained note with a saw's harmonics.

It bows while the key is held, landing and lifting over 15 ms, and holds its voice while it lifts. It is per voice, in the oscillators category, and has no settings.

The player wires the cycle: bow output into the string's audio input, the string's output into the bow's "string" input; the patch delays the closing connection by a sample (docs/engine/graph.md). The bow bows the string at its end, with the string's places left at 0.

## 2. Ports

* velocity: 0 to 1, rest 0.5, connections add. The bow's speed, where 1 is the string's own motion at full scale.
* force: 0 to 1 (held there), rest 0.5. How hard the bow presses.
* string: audio, the string's motion under the bow.

## 3. How it works

engine/src/modules/wind.rs. The friction curve is the Synthesis ToolKit's BowTable.

```
down      += clamp(gate - down, -step, step)        step = 1 / (0.015 * rate)
speed      = velocity * down
slope      = 5 - 4 * clamp(force, 0, 1)             5 at no force, 1 at full
difference = speed - string                         per side
friction   = min(1, (|difference * slope| + 0.75)^-4)
out        = difference * friction * down
```

A small difference grips (friction near 1); a large one slips (friction falls away).

## 4. Measured

* With the defaults the string sustains at its pitch from 110 to 440 Hz, its harmonics falling as a saw's. 880 Hz wants a velocity of about 0.7.
* Bowed too slowly or too lightly it whistles on a harmonic; at a velocity of 1 it slips and falls silent. The sweet spot, about a half at a force of a half, is narrow.
* patches/bowed.calmsynth, a bow on a stiff string: in tune within 4 cents, a saw's harmonics, swelling over its first second.

## 5. Tests

testing/tests/wind.rs: a bow on a string sustains within 5 cents of the note at 110, 220, and 440 Hz with its second harmonic, as loud late in the second as early; at a velocity of 2 it falls silent; lifted, the string rings down and the voice is let go; the loop is the same in blocks of any size and as the reference scheduler. Random patches include bows.

## 6. Open

* A bow at a point along the string. With the string's places set, the bow fed back through their combs sustains a harmonic rather than the note; bowing at a point needs the string cut in two at the bow within one loop, which the instrument kit's bowed string does (docs/modules/kits/instrument-kit.md) and a separate module cannot.
* A friction that grips, with an attack to match, would let low notes settle faster. Friedlander's friction was tried: good in a copy of the loop, not on the kit's string, so not taken.
