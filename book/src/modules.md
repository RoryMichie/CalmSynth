# 12. Modules

This part of the book lists every kind of module, with all of its inputs, outputs and settings. Each one is described as Alt+Space describes it in the controller. The reference is generated from the engine, so it matches the release it was built from.

Some modules can be inserted under several names. Each name is a different starting point. For example, saw and square are both basic waves, with a different shape chosen. These modules are described once, under the module's own name.

Each input rests at a value, in its own units. Connections to the input add to that value or multiply it. Each output gives out a signal, usually within the range shown.

Any module with a rate or a time, in hertz, seconds or milliseconds, has a tempo sync setting. When it is on, the module follows the host's tempo. Its numbers are read as if the tempo were 120 BPM. For example, at 120 BPM, one cycle of a 2 Hz LFO lasts a quarter note. At 60 BPM, it slows down to half that speed.

## 12.1. The minimixer

Most modules that make or change sound have a small mixer built in, called the minimixer. You find it under the minimixer category, at the end of the module's inputs. With it, you need no gain or pan module before or after a module just to set its level.

A module that takes sound in has these:

* **Input amplitude and input dB:** how loud the sound going into the module is. Into a distortion or a saturating filter, this is the drive.
* **Input pan:** moves the sound going in to the left or the right, by turning the other side down.
* **Dry amplitude and dry dB:** how much of the sound coming in is heard past the module. The dry starts at 0, so none is heard.
* **Wet amplitude and wet dB:** how much of what the module makes is heard. The wet starts at 1, all of it.
* **Auto gain:** off, measured or static. It keeps what the module makes about as loud as the sound coming in. Section 12.1.2 says how the two kinds differ.

A module that gives sound out has these:

* **Output amplitude and output dB:** how loud the module's sound is, dry and wet together. An envelope connected to the output amplitude shapes the sound, as it would through a gain.
* **Output pan:** moves the module's sound to the left or the right.

An oscillator or a kit makes its own sound, so it has only the output's three. Some of them do take sound in, such as the wavetable oscillator's copy FM, but that sound modulates them rather than being what they work on. The sample and hold is the exception: it works on the sound it is given, so it has the whole minimixer. The MSEG has no minimixer, because it is mostly used as a modulator. Modulators, gates, transforms, DSP code, notes, flows and debugging have none either, and neither do the additive modules yet. The sample interleaver has none, because it treats its two inputs alike. Every other module that makes or works on sound has one, the Airwindows effects and the filter wheel included.

### 12.1.1. How the parts fit together

The sound goes through the minimixer in this order:

1. The input amplitude, dB and pan act on the sound coming in.
2. The module works on that sound.
3. Auto gain, if it is on, brings what the module made back to the loudness of the sound before step 1.
4. The wet and the dry are mixed. The dry is the sound from before step 1, so turning the input up drives the module harder without making the dry louder.
5. The output amplitude, dB and pan act on the mix.

Some modules are late: a filter table in linear phase mode, for example, delays its sound by about 21 milliseconds. The dry is delayed by the same amount, so the dry and the wet line up and never comb.

### 12.1.2. Measured and static auto gain

Measured auto gain listens to the sound, as a loudness meter does. Over the last 50 milliseconds, it compares what the module makes with the sound coming in. Then it turns the module's sound up or down to match. This keeps the level steady whatever the sound does. It also flattens the punch a distortion adds, because a loud hit is turned down soon after.

Static auto gain does not listen. It works the gain out from the controls alone:

* On any module, it undoes the input amplitude and input dB. Turn the input of a filter up 12 dB, and static auto gain turns its sound down 12 dB.
* On the distortion, the shaper table, the pickup and the bit crusher, it also knows the module's curve. It works out how loud a sine at half of full scale comes out at the current drive, and makes up the difference.

So with static auto gain, the drive changes the tone but not the level, and the dynamics stay as the curve makes them. A sound louder than half of full scale still comes out louder, and a quieter one quieter.

The worked-out level is close for most shapes, within a tenth of a dB. The fold is the exception. Driven very hard, it makes harmonics above what the synthesizer can play, and the oversampling removes them. At 36 dB of drive in all, it comes out about 0.7 dB quieter than worked out, and at 48 dB about 3.4 dB quieter.

Use measured auto gain on filters and effects whose level depends on the sound, such as a resonant filter sweeping through harmonics. Use static auto gain on a distortion when you want to keep its punch.

### 12.1.3. What it costs

A minimixer left at its starting values costs nothing. The synthesizer plays the module as if the minimixer were not there. Once you move one of its inputs, or connect something to one, the minimixer is played. The first time you move one while a sound is playing, it glides there as any knob does, with no click.

Randomize leaves the minimixer alone, because it is your mix and not part of the sound's design. A saved patch keeps only the minimixer inputs you moved.
