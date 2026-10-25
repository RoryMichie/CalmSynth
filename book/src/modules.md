# 12. Modules

This part of the book lists every kind of module, with all of its inputs, outputs and settings. Each one is described as Alt+Space describes it in the controller. The reference is generated from the engine, so it matches the release it was built from.

Some modules can be inserted under several names. Each name is a different starting point. For example, saw and square are both the VA oscillator, with a different shape chosen. These modules are described once, under the module's own name.

Each input rests at a value, in its own units. Connections to the input add to that value or multiply it. Each output gives out a signal, usually within the range shown.

Any module with a rate or a time, in hertz, seconds or milliseconds, has a tempo sync setting. When it is on, the module follows the host's tempo. Its numbers are read as if the tempo were 120 BPM. For example, at 120 BPM, one cycle of a 2 Hz LFO lasts a quarter note. At 60 BPM, it slows down to half that speed.

## 12.1. The minimixer

Most modules that make or change sound have a small mixer built in, called the minimixer. You find it under the minimixer category, at the end of the module's inputs. With it, you need no gain or pan module before or after a module just to set its level.

A module that takes sound in has these:

* **Input amplitude and input dB:** how loud the sound going into the module is. Into a distortion or a saturating filter, this is the drive.
* **Input pan:** moves the sound going in to the left or the right, by turning the other side down.
* **Dry amplitude and dry dB:** how much of the sound coming in is heard past the module. The dry starts at 0, so none is heard.
* **Wet amplitude and wet dB:** how much of what the module makes is heard. The wet starts at 1, all of it.
* **Auto gain:** off or on. When it is on, what the module makes is kept as loud as the sound coming in.

A module that gives sound out has these:

* **Output amplitude and output dB:** how loud the module's sound is, dry and wet together. An envelope connected to the output amplitude shapes the sound, as it would through a gain.
* **Output pan:** moves the module's sound to the left or the right.

An oscillator or a kit makes its own sound, so it has only the output's three. Some of them do take sound in, such as the wavetable oscillator's copy FM, but that sound modulates them rather than being what they work on. The sample and hold is the exception: it works on the sound it is given, so it has the whole minimixer. The MSEG has no minimixer, because it is mostly used as a modulator. Modulators, logic and notes have none either.

### 12.1.1. How the parts fit together

The sound goes through the minimixer in this order:

1. The input amplitude, dB and pan act on the sound coming in.
2. The module works on that sound.
3. Auto gain, if it is on, brings what the module made back to the loudness of the sound before step 1.
4. The wet and the dry are mixed. The dry is the sound from before step 1, so turning the input up drives the module harder without making the dry louder.
5. The output amplitude, dB and pan act on the mix.

Some modules are late: a filter table in linear phase mode, for example, delays its sound by about 21 milliseconds. The dry is delayed by the same amount, so the dry and the wet line up and never comb.

### 12.1.2. What it costs

A minimixer left at its starting values costs nothing. The synthesizer plays the module as if the minimixer were not there. Once you move one of its inputs, or connect something to one, the minimixer is played. The first time you move one while a sound is playing, it glides there as any knob does, with no click.

Randomize leaves the minimixer alone, because it is your mix and not part of the sound's design. A saved patch keeps only the minimixer inputs you moved.
