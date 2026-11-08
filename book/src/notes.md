# 5. Notes and triggers

The modules in the notes category make notes, or change them, before they become voices.

A note travels as a few signals together:

* a pitch, in semitones from the A at 440 Hz
* a gate
* a velocity
* sometimes a pressure.

The gate carries the note's number: 1 for the first note, 2 for the next, and so on. It is 0 when nothing is playing. A new number means a new note. So the same key played twice needs no gap between the notes, and a number that stays the same while the pitch moves is one note gliding.

## 5.1. MIDI notes and per input note

Every patch has a MIDI notes module. It is at the top of the tree, above the note. It is the keys being played, with a channel for each key you hold. It has outputs for pitch, gate, velocity and pressure.

Anything connected after MIDI notes is copied once for every key you hold. This voicing is called per input note. Here are two examples:

* Add 4 semitones to its pitch on the way, and every key you hold moves up a major third.
* Put a comparator on its pitch, and multiply the result into its gate. Now only the keys above a split point get through.

You cannot delete MIDI notes. It does nothing unless something is connected to it.

An input note is not a voice. It lasts while its key is held, and it has no release. Voices, which ring on after the key comes up, come later.

## 5.2. Playing notes from a source

The note module has four inputs, in its notes in category: pitch in, gate in, velocity in and pressure in.

Connect a source's gate to the note's gate in. That note's voices now play the notes the source brings, instead of the keys. Connect the source's pitch and velocity too. Anything you leave unconnected comes from the key. These connections are always plain connections, never modulations.

A source can be MIDI notes, through whatever modules you place on the way to change the notes. Or it can be one of the modules in section 5.3.

Notes that arrive by cable still pass through the note's release hold and the sustain pedal, as keys do. Polyphony and glide work as usual. Smart glide is off for them.

Connections into a group's note must come from before it. If a source is fed by the group itself, even indirectly, it is ignored, and the group goes back to playing the keys.

## 5.3. The modules

### 5.3.1. Arpeggiator

The arpeggiator plays the held keys one at a time, one step each, in the order you pressed them. It plays every key at one octave before it moves up to the next.

* Step length is in beats of the host's tempo. The default is 0.25, a sixteenth note.
* Note length is in seconds. The default is 0.5. Each note sounds for its note length, on a channel of its own, so notes can overlap. If a step comes back to a note that is still sounding, it restarts that note.
* Octaves goes from 1 to 4.
* Lowest key and highest key are MIDI numbers. Keys outside them are left alone.
* Mode. The choices are off, forward, back, forward and back, back and forward, and both of the last two with the ends played twice. Off plays the keys as you hold them, as if there were no arpeggiator. Forward is the default.
* There is a pattern of 16 steps. Turn on the pattern input (set it to 1), and every step whose place is off rests. The pattern, the octaves and the steps are inputs, so anything can move them.
* Keys sound until played. When this is on, a key you press sounds as itself straight away, until the arpeggiator reaches it.
* Notes at once is how many notes the arpeggiator carries at a time, from 1 to 32. The default is 8.

### 5.3.2. Step sequencer

The step sequencer is a loop of up to 64 steps. It plays one note at a time, while a key is held.

Each step is a note, a rest, or a glide. A glide is a tie into this step's pitch. Each step has its own semitones and velocity. Press Right arrow to open a step. You can split or delete steps, in the same way as an MSEG's points.

Step length is in beats. Gate length is how much of its step a note sounds, from 0 to 1.

A new step sequencer plays 0, 3, 7 and 12 semitones.

### 5.3.3. Polyphonic sequencer

The polyphonic sequencer holds notes placed in a loop. Each note has a start and a length in beats, semitones, and a velocity. As many notes sound at once as overlap. The loop length is in beats, from a quarter to 1024.

Import MIDI clip, in the command palette, fills the sequencer from a MIDI file. It reports how many notes it read, over how many beats, and on how many channels. A clip's pitches count from middle C with a fixed root. Its loop is the smallest number of whole bars that holds the last note.

### 5.3.4. Stack

The stack joins several sources of notes into one. It has a block of inputs for each source, from 2 to 8 blocks. Each block has a semitones setting.

For example, connect the keys from MIDI notes into three blocks, at 0, 4 and 7 semitones. Every key you hold now plays a major chord. Or put a sequencer's block beside the keys, and both play together.

### 5.3.5. Transport

The transport gives out the host's song position as signals:

* the position in beats
* how far through the bar and the beat it is
* whether the song is playing
* the tempo.

Use it to lock an LFO to the song, or to change a sound as the song goes on.

### 5.3.6. The sequencers' pitch and velocity

The sequencers' pitches count from a root. The root has two choices:

* Held key. This is the key you pressed most recently, so the pattern follows your hand.
* Fixed. This counts from a root key that you set. 60 is middle C.

The sequencers' velocity is the held key's velocity, multiplied by the step's or note's own velocity. Use this for accents.

### 5.3.7. Pitch detector

The pitch detector plays notes from a sound's pitch, so you can sing or play an instrument into a synth. It is made for one voice or instrument at a time.

To set it up:

1. Insert a host input and a pitch detector.
2. Connect the host input to the detector's audio input.
3. Connect the detector's pitch, gate and velocity to the note module's pitch in, gate in and velocity in.
4. Route your microphone to the plugin's input, on the port the host input module is set to. Its description says which port to use with CalmSynth as an instrument or as an effect.

The group's voices now play what you sing instead of the keys. A mono patch usually suits it best.

A note only plays while the sound is loud enough and pitched:

* The threshold is a gate on the level. Below it, nothing plays.
* The clarity input says how pitched the sound must be. A sung vowel is clear; breath, noise and most consonants are not, so they never play notes.
* The hold is how long a note keeps sounding through a short gap, such as a consonant.

It has two modes:

* Continuous. One note lasts the whole phrase, and its pitch follows your voice exactly, including slides and vibrato.
* Notes. The pitch snaps to the nearest semitone, and each new semitone is a new note. Vibrato around a note keeps the same note.

With transients on, which is the default, a sudden rise in level starts a new note even on the same pitch. So each syllable is a note of its own.

The pitch arrives about 17 ms late at the default settings. Set the lowest frequency just below the bottom of your voice to make it respond faster.

## 5.4. Timing

The arpeggiator and both sequencers play by the host's tempo, and only while a key is held. Their timing setting has two choices:

* From the first key. They start from the beginning whenever a key goes down with no other key held. They stop when the last key comes up.
* With the host. While the song plays, their steps are laid over the song from its start. So whenever you press a key, its notes land on the host's beats and bars. While the song is stopped, they play from the first key.

## 5.5. An arpeggiated pluck

Start from the pluck you made in chapter 3.

1. Press Ctrl+F (Insert Free) and choose arpeggiator. It arrives as Arp1.
2. Open Arp1. Hold Shift on its pitch output, move to the note's pitch in (in the note's notes in category), and release Shift. Do the same from its gate to gate in, and from its velocity to velocity in.
3. Hold a chord. The arpeggiator plays its keys one at a time, a sixteenth note each, in the order you pressed them.
4. Each note's gate stays open for the arpeggiator's note length. This is half a second by default, which is longer than a sixteenth step. Set Arp1's note length to 0.1 seconds, so that each note releases before the next one.
5. Set octaves to 2, and the mode to forward and back. It now climbs over two octaves and comes back down.
6. For a rhythm, set the pattern input to 1. Then set step 2 and step 6 to 0. Those places in the 16 steps now rest.
7. To play in time with the song, set timing to with the host.

To keep a pad playing the keys underneath, put the arpeggiated part in a flow with its own voices (section 4.7). Connect the arpeggiator to that flow's note instead. The rest of the patch still plays the keys.

## 5.6. Sources begun by a trigger

### 5.6.1. Retrigger: every trigger

These modules restart on each note, as their retrigger setting says:

* basic waves
* the wavetable oscillator
* the MSEG
* sample and hold
* the classic FM kit
* the sampler
* the granular oscillator.

Each of them can be started by a trigger instead. Set its retrigger to every trigger. It gains a trigger input, and notes no longer restart it.

Each time that input opens, by rising past 0.5, the module starts over as it would for a note, at that exact sample:

* An oscillator's phase goes back to its start.
* An MSEG goes back to its first point.
* A sample and hold takes a new value.
* A sampler or granular oscillator starts its recording again.

A sampler or granular oscillator set to every trigger is silent until its trigger opens for the first time.

Connect a rhythm to the trigger, and the module restarts on every step. Connect an envelope's end output, and it starts as the envelope finishes.

### 5.6.2. A release noise

A sampler started by a trigger keeps its voice alive until its sample has played to the end, even after the envelopes are done. (A looping sample is the exception.) So it can play a one-shot as a note ends: a key-off click, a damper thump, or a breath.

To add a release noise to the pluck from chapter 3:

1. The voice sum's amplitude closes at the end of the envelope, which would silence the noise. So move the envelope onto a gain. Put the cursor on the connection from the filter to the voice sum, press Ctrl+T (Insert Between), and choose gain. Set its amplitude to 0.
2. Hold Shift on the amp envelope's output, move to the gain's amplitude, and release Shift. Give the modulation a minimum of 0 and a maximum of 1. Then delete the envelope's connection to the voice sum's amplitude, and set the voice sum's amplitude back to 0.25.
3. Put the cursor on the gain, press Ctrl+E (Insert Beside), and choose sampler. It joins the voice sum next to the gain. Choose the release recording as its sample, and set its mode to one-shot. Turn key tracking off, so that every note plays the sample as it was recorded. Set its retrigger to every trigger.
4. Hold Shift on the amp envelope's end output, move to the sampler's trigger, and release Shift.

Each note now plays out its pluck. As its release finishes, the noise plays once, all the way through.
