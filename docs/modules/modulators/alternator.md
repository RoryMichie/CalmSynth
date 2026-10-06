# Alternator

## 1. What it is

A note alternator. It counts the notes played on the whole instrument and gives each note a step, in turn or at random, held for as long as the note sounds. With two steps in turn, alternate notes are 0 and 1: alternating timbres, or notes panned left and right in turn. Code: `Alternator` in engine/src/modules/logic.rs. Short name "alt".

## 2. Ports and settings

* No inputs.
* Output: step, mono, sound, from 0 at the first step to 1 at the last in equal steps, `step / (steps - 1)`. A modulation from it goes from its minimum to its maximum in equal steps.
* steps: 2 to 128, default 2.
* order: in turn (the steps one after another, round and round) or at random (a step drawn for every note). Default in turn.

## 3. How it works

It is one module over all its voices, not a voice apiece (it implements `Module`, not `Voice`): the count must be shared across voices, while each voice keeps the step its note was given. A per-voice count could not do this, as every voice begins afresh with its note.

```text
note on, voice v:
  in turn:   step = next mod steps;  next = (step + 1) mod steps
  at random: step = min(floor(u * steps), steps - 1),  u uniform in 0..1 from the module's own stream
  held[v] = step / (steps - 1)
each span: every sounding voice's output is held[v]
```

Per voice by default. Global, there is one held value, so the step is the latest note's.

The random stream is seeded the same way every time the module is built, so a render is repeatable.

## 4. Tests

testing/tests/logic.rs: steps given in turn; the count runs across voices while each voice keeps its step; at random it gives only its steps, and not always the same one.
