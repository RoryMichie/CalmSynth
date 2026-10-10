# MIDI controller

## 1. What it is

One MIDI controller as a signal, 0 to 1: what the player's controller of that number most lately sent, on one channel or on any. A module for each controller in use, rather than every controller of every channel on the note, as the engine writes every output of every voice every span, and a tree of 2048 outputs is long to walk. The mod wheel is on the note as well (docs/modules/core/note.md).

Global, and cannot be told otherwise. Its short name is "MIDI". A new one is the mod wheel on any channel.

Code: `MidiController` in engine/src/modules.rs; the controllers' values in the voice board (docs/engine/voices.md, section 1).

## 2. Ports and settings

No inputs. Output: value, 0 to 1.

Settings:

* controller: 0 to 127, each by its number and, where MIDI names it, its name: "1 mod wheel", "2 breath", "4 foot", "7 volume", "11 expression", "64 sustain", "74 brightness", and so on (`CONTROLLER_NAMES`).
* channel: any, or 1 to 16. Any is the latest value whatever channel sent it.

## 3. How it works

The engine keeps every controller's value (docs/engine/voices.md, section 1): a value of seven bits is value / 127, and a controller 0 to 31 with its fine part, 32 more, is (coarse + fine / 128) / 127, held to 1, so that a controller of seven bits alone reaches 1 at 127 and one of fourteen moves smoothly between the coarse steps. The module reads its place each span and glides to it in a straight line over the rest's glide (5 ms), as a macro does.

## 4. Tests

testing/tests/midi.rs: `a_midi_controller_follows_its_number_and_channel`, any channel the latest, one channel its own; `the_mod_wheel_glides_to_its_value_and_takes_its_fine_part`.
