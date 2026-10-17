# 9. Randomize

Randomize moves a module, a flow, or your whole patch part of the way towards values drawn at random, listens to the result, and only keeps it if it's safe to hear. It's for when you're stuck, or for finding a sound you'd never have dialled in.

## 9.1. Rolling

* Alt+R, Randomize, rolls what's under the cursor: a module, from its line or anything inside it; a modulation, from its connection; a flow, from its own line; a category of a flow, from the category; a flow's control, the category it's in.
* Ctrl+Alt+R, Randomize whole, rolls the whole flow you're in or have open, and the whole patch anywhere else.
* Randomize patch, in the palette, rolls the whole patch from anywhere.
* Add Shift to roll fully: Alt+Shift+R is Randomize fully, Ctrl+Alt+Shift+R Randomize whole fully, and the palette has Randomize patch fully.

You'll hear "Randomized VA1.", "Randomized Filter.", or "Randomized patch." once it's done. Rolling the patch rolls every module and modulation of the patch itself, and each flow by its controls; modules inside a flow are left to the controls their maker chose. The note, the voice sum, the output, and probes are never rolled.

Frequencies and times are drawn in equal ratios, so a cutoff is as likely to land in the bottom octaves as the top one. Levels are drawn from -36 to 12 dB, not from silence. Settings that cost processor rather than change the sound (oversampling, quality), and counts that reshape a module (unison voices, operators, points), are left alone, and so is anything that would cost you a connection.

## 9.2. The amount

Set randomize amount, in the palette, takes a number from 0 to 1: how far each value moves towards the one drawn. 0.3 to begin with, and remembered. A little moves a sound a little; 1 rolls it afresh, which is what Shift does. A choice or a switch changes with a chance of the amount.

## 9.3. Pins

Alt+P, Pin, pins or unpins what's on the line, so Randomize leaves it alone: a module, from its own line; any input or setting Randomize rolls; a modulation, from its connection; or a flow's control. You hear "Pinned." or "Unpinned.", and the line ends ", pinned". On a line Randomize never touches, you hear "Randomize leaves this as it is."

Every oscillator's pitch and key tracking start pinned, and so do those of the kits and the tuned resonators (string, tube, comb, resonator, static phaser), so a roll changes the sound but keeps it in key. Unpin them if you want it to wander. A filter's key tracking and an effect's pitch shift are not pinned. Pins are saved with the patch.

## 9.4. Heard before it's kept

Each roll is played before it's kept: middle C at velocity 0.8, held a second and heard for a second after. It's thrown away and drawn again if:

* it's far too loud: past -8 LUFS, and more than a dB louder than the patch was;
* it's silent, or more than 24 dB quieter than the patch was, unless the patch was silent to start with;
* it breaks, giving out something that isn't a number.

After 12 tries it gives up and leaves the patch as it was, saying why: "Every one of 12 rolls was silent; the patch is as it was", or "None of 12 rolls was safe to hear". Struck sounds like gongs and cymbals are the usual cause of the first. Meanwhile, you can keep playing and editing; your edits are kept.

Allow silent randomize, in the palette, turns on keeping rolls that come out silent or very quiet: "Silent rolls allowed." Choose it again to refuse them: "Silent rolls refused." It is remembered. A roll far too loud is never kept.

Since the check only plays middle C, a patch that's silent there (a drum kit mapped to other keys, say) counts as silent already, and its rolls are not held to being heard.

## 9.5. Undo

Undo randomize, in the palette, puts back everything the last roll moved, and keeps every edit you've made since. Only the last roll can be undone, and loading a patch forgets it.
