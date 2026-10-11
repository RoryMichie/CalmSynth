# Dry wet

## 1. What it is

Mixes a dry sound and a wet one, each at its own level: the sound before an effect into dry, the effect's sound into wet. Bypassed (docs/engine/graph.md, section 6), its first sound input, the dry, goes straight past it unchanged, so an effect made of several modules that ends in one is switched off whole by one bypass. The Serum import ends every effect with a mix knob in one, "<effect> mix", its levels on Serum's mix law, and bypasses that mix for an effect that is off in Serum (docs/cli/import.md).

A new dry wet has both levels at 1.

Code: engine/src/modules.rs (`DryWet`).

## 2. Ports and settings

Inputs:

* dry and wet: sound.
* dry level and wet level: 0 to 2, each resting at 1 when new; what is connected adds.

No settings. Output: audio. Voicing: follows its inputs.

## 3. How it works

```text
out = dry * dry_level + wet * wet_level
```

for each side.

## 4. Tests

testing/tests/kinds.rs and allocation.rs, as every kind.

## 5. Open

Nothing.
