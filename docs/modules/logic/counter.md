# Counter

## 1. What it is

A clock divider. It counts the times its trigger opens and lets through the first after a reset, then one in every count. What it lets through is the trigger's own gate, open for as long as the trigger stays open, so a gated envelope after it plays notes of the trigger's length. A step output says where in the count the latest opening fell. Code: `Counter` in engine/src/modules/logic.rs.

## 2. Ports and settings

Inputs, each a gate (opens at 0.5, closes below 0.45; docs/engine/graph.md), mono, rest 0:

* trigger: the openings counted.
* reset: an opening starts the count again, so the next opening of the trigger passes.

Outputs, mono, sound:

* out: 1 while a let-through opening of the trigger is still open, else 0.
* step: where the latest opening fell, `position / (count - 1)`, 0 at the first to 1 at the last (always 0 at a count of 1).

Setting: count, 1 to 128, default 2. At 1 every opening passes.

Voicing follow by default.

## 3. How it works

Each sample:

```text
if reset opens:   started = false; passing = false
if trigger opens: position = (position + 1) mod count if started, else 0
                  started = true; passing = (position == 0)
out  = 1 if passing and trigger is open, else 0
step = position / max(count - 1, 1)
```

A reset closes a passing output at once. The step output keeps its last value until the next opening after a reset.

## 4. Tests

testing/tests/modulators.rs: with a count of 3, openings 0, 3, 6, and 9 of a 100 Hz trigger pass, each for as long as the trigger is open, and the step runs 0, 0.5, 1, 0; a reset at every other opening makes every opening after it pass, whatever the count.
