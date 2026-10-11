# Constant

## 1. What it is

A number given out. Its value is an input, so it can be modulated, which makes it an offset and a summing point as well as a constant: connect two modulators to its value and the output is the value plus both. It sits with the modulators, as a source. Code: `Constant` in engine/src/modules/mapping.rs. Short name "const".

## 2. Ports

* value: two channels, adding, rest 1. A host's automation of the rest reaches -1 to 1; a new modulation runs 0 to 1; a nudge is 0.1. It is two channels so that a stereo modulator connected to it stays stereo.
* spread: one channel, adding, rest 0, -1 to 1 by automation, a nudge 0.1. Taken from the left and added to the right.
* out: two channels, sound, the value less the spread on the left and plus it on the right. Declared -1 to 1, whatever the value; a modulation made from it maps -1 to 1 onto its minimum and maximum.

No settings. Voicing follow by default.

## 3. How it works

Each channel of the output is a copy of that channel of the value input, less the spread on the left and plus it on the right; where the spread is 0 for the whole span, a copy. With the value at 0 and the spread at 1 it gives -1 on the left and 1 on the right, so that a modulation made from it reaches its minimum on one side and its maximum on the other: the Serum import parts a filter's cutoffs so. With nothing connected it is the rest; what is connected adds to it, by the engine's rules for inputs (docs/engine/modulation.md). Nothing is clamped: it gives any number it is given, so it needs no "any" range as the function does.

## 4. Tests

testing/tests/modulators.rs, `a_constant_gives_its_value_and_what_is_added_to_it`: 1 at rest; a rest of 0.25 with two constants of 1 connected gives 2.25; the output declares -1 to 1. `a_constants_spread_parts_its_sides`: a value of 0 and a spread of 1 give -1 on the left and 1 on the right.
