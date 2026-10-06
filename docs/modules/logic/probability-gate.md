# Probability gate

## 1. What it is

A Bernoulli gate. Each time its trigger opens, it sends the opening to output a with its probability, or else to b. The chosen output follows the trigger's gate for as long as it stays open, and the other stays shut. Uses: rhythms with hits skipped or moved at random, or a random choice between two sounds. Code: `ProbabilityGate` in engine/src/modules/logic.rs. Short name "chance".

## 2. Ports

* trigger: a gate (docs/engine/graph.md), mono, rest 0.
* probability: the chance an opening goes to a, 0 to 1, a mono parameter, adding, rest 0.5. It is read only when the trigger opens.
* a, b: mono, sound, 1 while the trigger is open and the opening went that way, else 0. Never both.

No settings. Voicing follow by default.

## 3. How it works

```text
if trigger opens: to_a = u < probability       u uniform in 0..1
a = 1 if trigger open and to_a, else 0
b = 1 if trigger open and not to_a, else 0
```

Each voice draws from its own stream, seeded by its voice number, so the same patch and notes give the same choices every time and whatever the host's blocks.

## 4. Tests

testing/tests/modulators.rs, `a_probability_gate_sends_each_opening_one_way_by_its_probability`: of 100 openings, all go to b at 0 and all to a at 1; at 0.5 every opening goes one way, between 30 and 70 to a; never both, and neither while the trigger is shut.
