# Comparator

## 1. What it is

Gives out 1 while a is at or above b, and 0 once a falls more than its hysteresis below b, so that a signal hovering at b does not chatter. It turns any signal into a gate: open while an LFO is above a level, or while one sound's level is above another's. Code: `Comparator` in engine/src/modules/logic.rs. Short name "compare".

## 2. Ports and settings

* a, b: two channels each, taken straight (connections never become modulations; docs/engine/graph.md), adding, rest 0.
* out: two channels, sound, 1 or 0, declared 0 to 1.
* hysteresis: a plain number, 0 or more, default 0.05.

Voicing follow by default.

## 3. How it works

Channel by channel, each sample:

```text
if high: high = a >= b - hysteresis
else:    high = a >= b
out = 1 if high else 0
```

## 4. Tests

testing/tests/modulators.rs, `a_comparator_opens_at_b_and_closes_only_past_its_hysteresis`: a 10 Hz sine against b at 0.5 with a hysteresis of 0.1 opens only at 0.5 or above, closes only on crossing below 0.4, and gives only 0 and 1.
