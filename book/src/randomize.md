# 9. Randomize

Randomize moves a module, a flow or the whole patch part of the way towards new values, drawn at random. Then it listens to the result, and only keeps it if it is safe to hear.

## 9.1. Rolling

Each time you randomize is called a roll. These keys roll:

* Alt+R, Randomize, rolls what is under the cursor:
    * on a module's line, or anything inside it: that module
    * on a connection: that modulation
    * on a flow's own line: that flow
    * on a category of a flow: that category
    * on a flow's control: the category the control is in.
* Ctrl+Alt+R, Randomize whole, rolls the whole flow you are in or have open. Anywhere else, it rolls the whole patch.
* Randomize patch, in the command palette, rolls the whole patch from anywhere.

Add Shift to roll fully, as if the amount were 1 (section 9.2):

* Alt+Shift+R is Randomize fully.
* Ctrl+Alt+Shift+R is Randomize whole fully.
* The command palette has Randomize patch fully.

When a roll is done, CalmSynth confirms it: "Randomized VA1.", "Randomized Filter.", "Randomized patch."

### 9.1.1. What a roll changes

Rolling the patch rolls every module and modulation in the patch itself. Each flow is rolled through its controls. The modules inside a flow are left alone, apart from what the flow's maker chose to put on its controls.

Some things are never rolled: the note, the voice sum, the output, and probes.

Frequencies and times are drawn in equal ratios. This means a cutoff is as likely to land in the lowest octaves as in the highest. Levels are drawn from -36 to 12 dB, so a level is never set to silence.

Some settings are always left alone:

* settings that change the processing cost rather than the sound, such as oversampling and quality
* counts that reshape a module, such as unison voices, operators and points
* anything that would remove a connection.

## 9.2. The amount

Set randomize amount, in the command palette, takes a number from 0 to 1. This is how far each value moves towards the new value that was drawn. The default is 0.3, and your choice is remembered.

A small amount changes a sound a little. An amount of 1 rolls it completely afresh, as Shift does. A choice or a switch changes with a probability equal to the amount.

## 9.3. Pins

A pin tells Randomize to leave something alone. Alt+P, Pin, pins or unpins what is on the line:

* a module, from its own line
* any input or setting that Randomize rolls
* a modulation, from its connection
* a flow's control.

It answers "Pinned." or "Unpinned.", and the line then ends with ", pinned". On a line that Randomize never changes, it answers "Randomize leaves this as it is."

Some things start pinned, so that a roll changes the sound but keeps it in key:

* every oscillator's pitch and key tracking
* the pitch and key tracking of the kits
* the pitch and key tracking of the tuned resonators: string, tube, comb, resonator and static phaser.

Unpin them if you want the pitch to wander. A filter's key tracking and an effect's pitch shift are not pinned.

Pins are saved with the patch.

## 9.4. Heard before it is kept

Each roll is played before it is kept. CalmSynth plays middle C at velocity 0.8, holds it for a second, and listens for a second after it is released. The roll is thrown away, and a new one drawn, if:

* it is far too loud: louder than -8 LUFS, and more than 1 dB louder than the patch was before
* it is silent, or more than 24 dB quieter than the patch was before, unless the patch was silent to begin with
* it breaks, and puts out something that is not a number.

After 12 tries, Randomize gives up and leaves the patch as it was. It tells you why: "Every one of 12 rolls was silent; the patch is as it was", or "None of 12 rolls was safe to hear". Struck sounds, such as gongs and cymbals, are the usual cause of the first message.

You can keep playing and editing while a roll is being checked, and your edits are kept.

### 9.4.1. Allowing silent rolls

Allow silent randomize, in the command palette, keeps rolls that come out silent or very quiet. It says "Silent rolls allowed." Choose it again to refuse them, and it says "Silent rolls refused." Your choice is remembered. A roll that is far too loud is never kept.

The check only plays middle C. So a patch that is silent on middle C, such as a drum kit mapped to other keys, already counts as silent, and its rolls do not have to be heard.

## 9.5. Undo

Undo randomize, in the command palette, puts back everything the last roll changed. It keeps every edit you made since then. Only the last roll can be undone, and opening a patch forgets it.
