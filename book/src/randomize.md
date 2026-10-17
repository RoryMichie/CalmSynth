# 9. Randomize

Randomize moves a module, a flow or the whole patch part of the way towards values drawn at random, listens to the result, and keeps it only if it is safe to hear.

## 9.1. Rolling

* Alt+R, Randomize, rolls what is under the cursor: a module, from its line or anything inside it; a modulation, from its connection; a flow, from its own line; a category of a flow, from the category; and a flow's control, the category it is in.
* Ctrl+Alt+R, Randomize whole, rolls the whole flow you are in or have open, and the whole patch anywhere else.
* Randomize patch, in the palette, rolls the whole patch from anywhere.
* Shift rolls fully: Alt+Shift+R is Randomize fully, Ctrl+Alt+Shift+R Randomize whole fully, and the palette has Randomize patch fully.

A roll is confirmed when done: "Randomized VA1.", "Randomized Filter.", "Randomized patch." Rolling the patch rolls every module and modulation of the patch itself, and each flow by its controls; modules inside a flow are left to the controls their maker chose. The note, the voice sum, the output and probes are never rolled.

Frequencies and times are drawn in equal ratios, so a cutoff is as likely to land in the lowest octaves as the highest. Levels are drawn from -36 to 12 dB, never from silence. Settings that cost processing rather than change the sound (oversampling, quality), counts that reshape a module (unison voices, operators, points), and anything that would remove a connection are left alone.

## 9.2. The amount

Set randomize amount, in the palette, takes a number from 0 to 1: how far each value moves towards the one drawn. 0.3 by default, and remembered. A small amount moves a sound a little; 1 rolls it afresh, as Shift does. A choice or switch changes with a probability equal to the amount.

## 9.3. Pins

Alt+P, Pin, pins or unpins what is on the line, so Randomize leaves it alone: a module, from its own line; any input or setting Randomize rolls; a modulation, from its connection; or a flow's control. It answers "Pinned." or "Unpinned.", and the line ends ", pinned". On a line Randomize never touches, it answers "Randomize leaves this as it is."

Every oscillator's pitch and key tracking start pinned, as do those of the kits and the tuned resonators (string, tube, comb, resonator, static phaser), so a roll changes the sound but keeps it in key. Unpin them to let it wander. A filter's key tracking and an effect's pitch shift are not pinned. Pins are saved with the patch.

## 9.4. Heard before it is kept

Each roll is played before it is kept: middle C at velocity 0.8, held for a second and heard for a second after. It is discarded and drawn again if:

* it is far too loud: past -8 LUFS, and more than a dB louder than the patch was;
* it is silent, or more than 24 dB quieter than the patch was, unless the patch was silent to begin with;
* it breaks, giving out something that is not a number.

After 12 attempts it gives up and leaves the patch as it was, with the reason: "Every one of 12 rolls was silent; the patch is as it was", or "None of 12 rolls was safe to hear". Struck sounds such as gongs and cymbals are the usual cause of the first. Playing and editing continue meanwhile, and edits are kept.

Allow silent randomize, in the palette, keeps rolls that come out silent or very quiet: "Silent rolls allowed." Chosen again, it refuses them: "Silent rolls refused." The choice is remembered. A roll far too loud is never kept.

Since the check plays only middle C, a patch silent there (a drum kit mapped to other keys, for instance) already counts as silent, and its rolls are not required to be heard.

## 9.5. Undo

Undo randomize, in the palette, restores everything the last roll moved, and keeps every edit made since. Only the last roll can be undone, and loading a patch forgets it.
