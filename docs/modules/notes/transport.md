# Transport

## 1. What it is

Where the host's song is, as signals (docs/ideas.md, section 2.5): its position in beats, how far through its bar and its beat it is, whether it plays, and its tempo. For locking an LFO or a pattern to the song, or changing a sound as the song plays; the sequencers keep time with the host by the same (section 4). Code: `TransportSignals` in engine/src/modules/transport.rs; `Transport` in engine/src/module.rs. Voicing: global, fixed.

## 2. Outputs

Each mono and sound: position, the song's beat from its start, crotchets as hosts count them, standing still while it is stopped; bar phase, 0 at the bar's start to just below 1, by the host's time signature; beat phase, 0 to just below 1; playing, 1 or 0; tempo, beats a minute. No inputs and no settings.

## 3. Where the song is

The plugin tells the engine, at the start of every block, where the host's song is: its beat, the beat its bar began on, how many beats a bar is by its time signature (four without one), and whether it plays (`Played::Position`, from CLAP's transport, `position_of` in plugin/src/lib.rs). The engine keeps an anchor (`Transport`): the beat the song was at at a sample of the stream, from which, while it plays, it goes on at the host's pace; the beat at any sample is the anchor's beat and the samples since times the beats a sample, worked out afresh, so it comes out the same whatever the host's blocks. A tempo changing moves the anchor to where the song is then. A position told is taken only where it is not where the song had got to, within a thousandth of a beat, or where the song starts or stops, so a host telling it every block changes nothing, and a jump or a loop is taken at once. Each module is given the anchor and the sample its span begins at (`Voices::transport`). Until the host tells it, the song is stopped at its start, four beats a bar.

## 4. Sequencers with the host

The step sequencer and the polyphonic sequencer have a setting "timing": from the first key, as before, or with the host. With the host, while the song plays and a key is held, the steps or the loop are laid on the song from its start: the step sequencer's step is the song's beat over the step's beats, a new step begun wherever that whole number changes, its gate closing past the gate length's share of it; the polyphonic sequencer's place in its loop is the song's beat. A key pressed mid-step joins the pattern where the song is, so its notes fall on the host's beats and bars. While the song is stopped, each keeps time from the first key. Import MIDI clip keeps the sequencer's timing.

## 5. Tests

testing/tests/sequencers.rs: the transport's position stopped, then playing, at a new tempo, told again where it is (nothing changes), and moved back; its bar phase, playing, and tempo; the step sequencer and the polyphonic sequencer with the host joining where the song is; each the same in any blocks, as the reference, and split. The random playing tells positions and tempos, and the random patches add transports and sequencers keeping time with the host.

## 6. Open

* The host's loop points are not read; a loop is taken as the jump it makes.
* A sequencer with the host does not yet begin from the bar it is pressed in, as an arpeggiator that waits for the next bar would.
