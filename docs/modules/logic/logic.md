# Logic

## 1. What it is

A logic gate on two gates: and, or, xor, or a alone, with a switch that inverts the output, giving nand, nor, xnor, and not. Its output is 1 or 0. Uses: building rhythms from simpler ones, or opening something only when two conditions hold. Code: `Logic` in engine/src/modules/logic.rs.

The player's list has no "logic" entry; it has seven shortcuts under logic/gates (engine/src/kinds.rs), each a logic module with its settings chosen:

* and, or, xor: the operator, invert off.
* nand, nor, xnor: and, or, xor, invert on.
* not: operator a, invert on.

## 2. Ports and settings

* a, b: gates (opening at 0.5, closing below 0.45, each with its own state; docs/engine/graph.md), mono, adding, rest 0. b is not used by the operator a.
* out: mono, sound, 1 or 0, declared 0 to 1.
* operator: and, or, xor, or a. Default and.
* invert: a switch, default off.

Voicing follow by default.

## 3. How it works

Each sample, both gates are heard, then:

```text
result = (a and b) | (a or b) | (a != b) | a      by the operator
out = 1 if (result != invert) else 0
```

## 4. Tests

testing/tests/modulators.rs, `logic_gives_every_operator_its_truth_table`: squares of 100 and 200 Hz give each quarter of the four combinations, and and, or, xor, a, nand, and not each give their truth table.
