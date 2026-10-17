# 5. Notes and triggers

The modules in this category make notes, or change them, before they become voices. A note travels as a few signals together: a pitch, in semitones from the A at 440 Hz; a gate; a velocity; and sometimes a pressure. The gate carries the note's number: 1 for the first note, 2 for the next, and so on, and 0 when nothing is playing. A new number is a new note, so the same key played twice needs no gap, and a number held while the pitch moves is one note gliding.

## 5.1. MIDI notes and per input note

Every patch has a MIDI notes module, at the top of the tree above the note. It is the keys you play, with a channel for each key held, and outputs for pitch, gate, velocity and pressure. Anything you connect after it is copied once for every key held: this voicing is called per input note. So adding 4 semitones to its pitch on the way moves every key you hold up a major third, and a comparator on its pitch, multiplied into its gate, lets only the keys above a split point through. You can't delete MIDI notes, and it does nothing unless something is connected to it.

An input note is not a voice. It lasts while its key is held and has no release; voices, which ring on after the key, come after.

## 5.2. Playing notes from a source

The note module has four inputs, in its notes in category: pitch in, gate in, velocity in and pressure in. Connect a source's gate to the note's gate in, and that note's voices play the notes the source brings, instead of the keys. Connect its pitch and velocity too: anything left unconnected is the key's own. These connections are always plain, never modulations.

A source can be MIDI notes, through anything you put on the way to change the notes, or one of the modules below. Notes that come by cable still go through the note's release hold and the sustain pedal as keys do, and its polyphony and glide work as usual. Smart glide is off for them.

The connections into a group's note need to come from before it. A source the group itself feeds, however indirectly, is ignored, and the group goes back to the keys.

## 5.3. The modules

* Arpeggiator: plays the keys you hold one at a time, a step each, in the order you pressed them, every key at each octave before going up to the next.
  * Step length, in beats of the host's tempo (0.25, a sixteenth note, to begin with), and note length, in seconds (0.5 to begin with). Each note sounds for its note length on a channel of its own, so notes can overlap; a step that comes back to a note still sounding begins it again.
  * Octaves, 1 to 4. Lowest key and highest key, as MIDI numbers: keys outside them are left alone.
  * Mode: off (the keys play as you hold them, as if there were no arpeggiator), forward, back, forward and back, back and forward, and both of those last two with the ends played twice. Forward is the default.
  * A pattern of 16 steps. Open the pattern input (set it to 1) and every step whose place is off plays nothing. Pattern, octaves and the steps are inputs, so anything can move them.
  * Keys sound until played: on, a key you press sounds as itself straight away, until the arpeggiator reaches it.
  * Notes at once: 1 to 32 (8 to begin with), how many notes it carries at a time.
* Step sequencer: a loop of up to 64 steps, one note at a time, played while a key is held. Each step is a note, a rest, or a glide (a tie into this step's pitch), with its own semitones and velocity; open a step with the right arrow, and split or delete steps as you would an MSEG's points. Step length is in beats, and gate length is how much of its step a note sounds, from 0 to 1. A new one plays 0, 3, 7 and 12 semitones.
* Polyphonic sequencer: notes placed in a loop, each with a start and length in beats, semitones and velocity, as many sounding at once as overlap. The loop length is in beats, from a quarter to 1024. Import MIDI clip, in the palette, on a polyphonic sequencer, fills it from a MIDI file and tells you how many notes it read, over how many beats, on how many channels. A clip's pitches count from middle C, with a fixed root, and its loop is however many whole bars hold the last note.
* Stack: joins sources of notes into one. It has a block of inputs for each source (2 to 8 of them), and each block has a semitones setting. Connect the keys from MIDI notes into three blocks at 0, 4 and 7 semitones, and every key you hold plays a major chord. A sequencer's block beside the keys' plays both together.
* Transport: where the host's song is, as signals: its position in beats, how far through the bar and the beat, whether it's playing, and its tempo. Use it to lock an LFO to the song, or change a sound as the song goes on.

The sequencers' pitches count from a root: held key, the key you pressed most lately, so the pattern follows your hand, or fixed, from a root key you set (60 is middle C). Their velocity is the held key's times the step's or note's own, for accents.

## 5.4. Timing

The arpeggiator and both sequencers play by the host's tempo, and only while a key is held. Their timing setting has two choices:

* From the first key: they start from the beginning whenever a key goes down with none held, and stop when the last key comes up.
* With the host: while the song plays, their steps are laid on the song from its start, so whenever you press a key, the notes land on the host's beats and bars. While the song is stopped, they play from the first key.

## 5.5. An arpeggiated pluck

Start from the pluck in chapter 3.

1. Press Ctrl+F, Insert Free, and choose arpeggiator. It arrives as Arp1.
2. Open Arp1. Hold Shift on its pitch output, go to the note's pitch in (in the note's notes in category), and release Shift. Do the same from its gate to gate in, and from its velocity to velocity in.
3. Hold a chord. The arpeggiator plays its keys one at a time, a sixteenth each, in the order you pressed them.
4. Each note's gate stays open for the arpeggiator's note length, half a second to begin with, longer than a sixteenth step. Set Arp1's note length to 0.1 seconds so each note lets go before the next.
5. Set octaves to 2, and the mode to forward and back, so it climbs over two octaves and comes back down.
6. For a rhythm, set the pattern input to 1. Then set step 2 and step 6 to 0: those places in the 16 now rest.
7. To play the chord in time with your song, set timing to with the host.

To keep a pad playing the keys underneath, put the arpeggiated part in a flow with its own voices (section 4.7) and connect the arpeggiator to that flow's note instead. The rest of the patch still plays the keys.

## 5.6. Sources begun by a trigger

The VA oscillator, wavetable oscillator, MSEG, sample and hold, classic FM kit, sampler and granular oscillator all start again on each note, as their retrigger setting says. Each can instead be started by a trigger: set its retrigger to every trigger, and it gets a trigger input. Then notes no longer restart it. Each time that input opens (rising past 0.5), it starts over as a note would start it, at that very sample: an oscillator's phase goes back to its start, an MSEG to its first point, a sample and hold takes a new value, and a sampler or granular oscillator begins its recording again. A sampler or granular oscillator set to every trigger is silent until its trigger first opens.

Connect a rhythm to the trigger and it restarts on every step; connect an envelope's end output and it starts as the envelope finishes.

A sampler started by a trigger keeps its voice going until its sample has played through (unless it loops), even after the envelopes are done. So it can play a one-shot as a note ends: a key-off click, a damper thump, a breath. For a release noise on the pluck from chapter 3:

1. The voice sum's amplitude closes at the end of the envelope, which would silence the noise, so move the envelope onto a gain. Put the cursor on the connection from the filter to the voice sum and press Ctrl+T, Insert Between, and choose gain. Set its amplitude to 0.
2. Hold Shift on the amp envelope's output, go to the gain's amplitude, release, and give the modulation a minimum of 0 and a maximum of 1. Then delete the envelope's connection to the voice sum's amplitude, and set the voice sum's amplitude back to 0.25.
3. Put the cursor on the gain and press Ctrl+E, Insert Beside, and choose sampler. It goes to the voice sum alongside the gain. Choose your release recording as its sample, set its mode to one-shot, turn key tracking off so every note plays it as recorded, and set its retrigger to every trigger.
4. Hold Shift on the amp envelope's end output, go to the sampler's trigger, and release.

Now each note plays out its pluck, and as its release finishes, the noise plays once, in full.
