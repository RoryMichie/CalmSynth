# The arpeggiator split among shards

## 1. What happens

With threads (CALMSYNTH_THREADS above 1; the plugin runs one by default), an arpeggiator whose channels are split among shards plays other notes than it does whole.

## 2. How to make it happen

testing/tests/shards.rs's edits_made_while_playing_sound_the_same_split finds it now and then. cases/arpeggiator-shards.calmsynth with cases/arpeggiator-shards-events.txt fails whole against split with no edits at all; cases/arpeggiator-shards-edits-case.txt is the shrunk case with edits.

## 3. Cause

Two, both in engine/src/modules/notes/arpeggiator.rs's process:

* A shard with no channel sounding returns before working out the span, so its arpeggio's state falls behind, and the next note on its channels plays from it.
* Every shard reads the controls (step length, note length, range, octaves, pattern, steps) from the first channel it holds. They differ where something per channel is connected to them, as the arpeggiator's own output fed back.

The fix belongs in what the arpeggiator is: one module for all channels, whose outputs carry every channel, or controls the planner takes once for all shards.
