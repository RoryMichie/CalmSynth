# Stack

## 1. What it is

Joins sources of notes into one (docs/ideas.md, section 2.5): each source's notes, by what is copied for its channels connected to the stack's block of inputs for it, given out on the stack's own channels, each note moved by its block's semitones. Three blocks of the keys at 0, 4, and 7 semitones play every key held as a major chord; a sequencer's block beside the keys' plays both. What follows the stack is copied for its channels, and into a note's inputs a group plays them (docs/engine/voices.md, section 2.2). Code: `Stack` in engine/src/modules/stack.rs; its channels in engine/src/engine.rs (`StackBoard`). Voicing: per input note, fixed.

## 2. Ports and settings

* Inputs: a block for each source, "source 1" to "source n", each a category holding source k pitch, gate, velocity, and pressure, the module's inputs 4(k - 1) to 4(k - 1) + 3 (`Stack::pitch` and the rest, from 0), each resting at 0, what is connected adding, straight, never by way of a modulation.
* Outputs, each mono and sound: pitch, gate (declared as giving note numbers), velocity, and pressure.
* Settings: sources, 2 to 8; notes at once, 1 to 128, 16 to begin with, its channels; source k semitones, -48 to 48, whole, in its block's category.

## 3. How it works

* **Which source a block carries.** The source whose copies feed the block's gate input, without a delay, itself not a stack (`VoiceGroup::blocks`, found as the planner finds a cabled group's source). A block fed by nothing, or by something else, carries nothing.
* **Channels given out.** A channel carries one note of one block's source at a time, the lowest free taken (`StackBoard::give`): a sequencer's every channel, block by block, for good, from when the plan is made; a key, as it goes down, a channel in each block of the keys, its modules told of a note on it, and let go as the key comes up, its modules told it ended. A key pressed again while held keeps its channels, the new number on its gate being the new note. A note beginning with every channel taken is not carried. The reference scheduler gives channels out alike.
* **What a channel hears.** A connection from a block's source into that block, at once, is heard channel by channel (`Across::Block`; docs/engine/planning.md, section 5.1): each channel carrying a note of the block hears the source's channel it carries, made ready for each channel on the audio thread, and every other channel nothing. A channel's note is its source's, its lane the block it carries, by which the stack plays its block's inputs alone and adds its semitones; a sequencer's channel's note is the keys' latest, as its own is.

## 4. Tests

testing/tests/sequencers.rs: a stack of the keys at 0, 4, and 7 into a group's note plays each key held as the three keys pressed together would, to the bit, channels let go and taken again; a stack of a step sequencer and the keys, more keys than it has channels, the same in any blocks, as the reference, and split. The random patches add stacks of the sources they have, often cabled.

## 5. Open

* A connection into a block with a delay or latency on it is heard as from beyond the stack, summed.
* A stack of stacks: a block fed by a stack carries nothing.
* The controller does not yet say which source a block carries.
