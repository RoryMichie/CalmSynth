# Tempo sync

What it is for: an LFO, an MSEG, an envelope, a delay, or anything else that keeps time, set in seconds or hertz as everything is, and following the host's tempo once the player turns it on, with no numbers to convert.

## 1. The rule

A module with any input in hertz, seconds, or milliseconds offers the setting "tempo sync", off when the module is made. On, the module is played at the pace

    pace = tempo / 120

where the tempo is the host's, in beats a minute: every one of its inputs in hertz is multiplied by the pace, and every one in seconds or milliseconds divided by it. At 120 beats a minute, REAPER's own, nothing changes, so turning it on in a new project changes nothing; a second is a minim, half a second a crotchet, a third of a second a crotchet triplet, and 1 Hz a cycle every two beats. At 140, 1 Hz is played at 1.1667 Hz and a second lasts 0.857 seconds.

* The numbers read the same either way: the rest, the controller, and the host's parameter all say the seconds or hertz as set, and the pace is applied after them.
* Only hertz and seconds. A pitch in semitones that follows the key is left in tune: an oscillator with key tracking plays its note at any tempo, and one with key tracking 0, an LFO, plays its frequency at the pace. A filter's cutoff in hertz is a time by this rule, and moves with the tempo. An input may say it is a pitch instead (`Input::pitched`), and stays where it is set: the filter wheel's frequency, whose module is synced for its rate.
* Only inputs. A setting in seconds or hertz, a delay's longest time, a granulator's memory, a splitter's latency, the lowest pitch a buffer is sized for, sizes memory made once with the module, and stays as it is set; a synced delay at a slow tempo is held to its longest.
* A time multiplier (docs/engine/metamodules.md) offers the setting too, though it has no time of its own: on, every module it governs is synced.
* Until the host says a tempo, it is 120. A tempo that is not above nothing is passed over.
* An input in beats, a sequencer's step length, follows the tempo always, synced or not, and does not make its module offer the setting: it is heard as so many seconds, beats times 60 over the tempo, 0.5 over the pace (`Pace::Beats`). A module that counts beats itself, the polyphonic sequencer, is given the pace by `Voices::pace`.

## 2. How the engine does it

The host's tempo is a played event, `Played::Tempo { bpm }`, at the sample the host gives it, so it is heard at the same sample whatever the blocks. The engine keeps the pace beside the macros and hands it to the plan with what is being played (`Playing::pace`).

Each input port of the plan has a `Pace` (engine/src/module.rs): free, a rate, or a duration, from the input's unit where its module is synced (`Input::pace`), and free otherwise. An input is heard as

    heard = (map(rest + what adds) * what multiplies) * factor
    factor = pace for a rate, 1 / pace for a duration, 1 for free

the factor taken last, after the map, by `Port::take_pace` in engine/src/plan.rs, and by the reference scheduler likewise sample by sample. A synced port is never constant, so its buffers are filled every span. A tempo changed while playing steps the pace at its sample, with no glide.

Whether a module is synced is the patch's, not the spec's (`Document::tempo_synced`, `set_tempo_synced`): changing it rebuilds nothing, and a replan carries every module's state as for any edit. `Document::settings` gives a module's settings as the player meets them, its spec's and then "tempo sync" where it offers it; the editing crate takes a change to "tempo sync" to the document, and every other to the spec. It is saved as the module's `tempo_sync` (docs/files/patchfile.md) and carried by a module taken from another patch.

The plugin reads the tempo from CLAP's transport at the block's start and from transport events within it, and sends it when it changes (docs/plugin/clap.md, section 3). The command line plays at `--tempo`, 120 where it is not given (docs/cli/commands.md).

## 3. Tests

testing/tests/tempo.rs: a synced rate multiplied by the pace, and sounding as an unsynced oscillator at that frequency, bit for bit; a synced time divided by it; a synced module at 120, or with no tempo said, the same bits as unsynced; an unsynced module deaf to the tempo; a tempo not above nothing passed over; a synced vibrato and envelope through tempos changed within blocks, the same in blocks of any size and as the reference, and different unsynced; tempo sync offered by every kind with an input in hertz, seconds, or milliseconds and by no other; saved and loaded, and not written where off.

## 4. Open

* A host's tempo ramp (CLAP's `tempo_inc`) is not followed between transport events; the pace steps at each.
* Anchoring a free-running synced module's phase to the host's song position, as Serum's "Anch" does, so that it is in the same place on every playback.
* The pace is not a host parameter, and "tempo sync" takes no host slot.
