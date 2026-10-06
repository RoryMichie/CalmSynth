# Math

## 1. What it is

Arithmetic on signals, channel by channel: the lower or higher of two, their difference, one without its sign, or a crossfade from one to the other. Its inputs take what is connected as it is and its output is sound, so it works as well on sound as on modulators. Code: `Math` in engine/src/modules/logic.rs.

The player's list has five shortcuts under logic/math, one for each operator: min, max, difference, absolute value, and crossfade.

## 2. Ports and settings

Inputs, two channels each, taken straight (connections never become modulations; docs/engine/graph.md), adding:

* a: rest 0.
* b: rest 0. Not used by absolute value.
* mix: rest 0.5. Used only by crossfade.

Output: out, two channels, sound. Its declared range is where it lies for a and b swinging from -1 to 1: difference -2 to 2, absolute value 0 to 1, the others -1 to 1.

Setting: operator, default min.

Voicing follow by default.

## 3. How it works

Each sample, each channel:

```text
min:            min(a, b)            on signals from 0 to 1, a fuzzy and
max:            max(a, b)            on signals from 0 to 1, a fuzzy or
difference:     a - b
absolute value: |a|                  on sound, a full-wave rectifier, which puts it up an octave
crossfade:      a + (b - a) * mix    mix is not clamped
```

## 4. Tests

testing/tests/modulators.rs, `math_does_what_its_operator_says`: each operator on fixed values, exactly.
