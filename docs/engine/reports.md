# Reports and taps

How a module tells the player something as the patch plays (a probe's reading), and how a port is listened to offline (a tap). The probe module itself is engine/src/modules/debugging/probe.rs; what the command line makes of taps is docs/cli/analysis.md.

## 1. Reports

A module whose spec says it reports (`ModuleSpec::reports`) keeps what it has to tell in room made when it was built, and hands it over when asked (`Module::report`, `Voice::report`). A `Report` is:

* the patch's number for the voice it is about (none for a global module);
* the sample of the span it was made at;
* whether it is to be told only where its voice plays the latest note;
* the words of what it read ("peak"), and how many numbers a channel means, one or two (two for a range), for the left and the right.

The engine asks every reporting module after every span, a per-voice one shard by shard (`Handover::report`), and stamps each report with its module and the sample of the stream it was made at (`Reading`):

* a per-voice report asking for the latest note is kept only where its voice plays the key most lately pressed; among a source's channels other than the keys, only where its channel began the source's latest note by the report's sample. The engine hears every such source's gate (the output that gives note numbers, `Handover::source_gate`) after each span, as it hears a group's cables: a gate turning to anything but what was last heard, and not to 0, is a note begun, notes at one sample in the order of their numbers, then their channels (`SourceNotes`). Numbers are never compared otherwise: they start again from 1 after the last a gate carries, and a source may count each channel apart (Rory, 9 November 2026: "are numbers reused like this?");
* a global module's report has no voice, and is dropped while no voice sounds;
* the engine keeps at most 256 readings (`MOST_READINGS`) until they are taken (`Engine::take_readings`); more are dropped and counted.

Nothing is allocated on the audio side: the readings' room is made with the engine.

A module found to give out what is not finite tells the player the same way, by a reading that reads "not a number" with no numbers, once a second at most, and is built anew (docs/engine/state.md, section 7). And where the final output goes over full scale, the output module tells how far by a reading that reads "over full scale", once a second at most, the limiter having caught it (docs/engine/safety.md).

Where readings go:

* The renderer gathers them (`Rendered::readings`, render/src/lib.rs and notes.rs), for tests and the command line.
* The plugin hands them to the link through a queue of 1024, and the link sends each to the controller as a reading, dropping them while no controller listens (docs/plugin/protocol.md). The controller says them (docs/controller/tree.md).

## 2. Taps

`Engine::process_tapped` runs a block as `process` does and hands a callback what each asked-for port gave over every span (`TapHeard`): a per-voice module's once for each voice sounding, with the voice's number, key, and how many keys had been pressed before its note (`TapVoice`), which tells one note from the next on the same voice; a global module's once. A tap is an input, as its module hears it (its rest, every connection, and its map taken), or an output (`Tapped`). A port of one channel is given as both. A tap the patch has no port for is passed over. Taps run the shards in turn and are for rendering offline only; nothing in the plugin uses them.

## 3. Tests

* testing/tests/probe.rs: the probe's sound untouched to the bit; its timings; peak and RMS of a sine; not a number over infinities; latest note against every voice; a global probe's silence while nothing sounds; the same readings to the bit in any blocks and among 2 to 8 shards, on threads or in turn. Not filtering for the latest note, and numbering a shard's voices by its own count, are each caught.
* testing/tests/taps.rs: the output's input, tapped, is the sound to the bit; a per-voice port note by note.

## 4. Open

* The dropped count does not reach the controller.
* There is no history of readings to go back through in the tree.
