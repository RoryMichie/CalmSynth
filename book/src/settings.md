# 4. The patch's settings

The note module decides how the keys you play become voices. It is the line below MIDI notes, near the top of the tree. It holds:

* its outputs (section 4.5)
* its notes in inputs (chapter 5)
* a few settings of its own
* a category called polyphony, which holds the rest of its settings.

Some settings only matter when another setting needs them. These are hidden until then. For example, a mono patch has no notes held setting and no smart glide, and a patch that does not glide has no glide settings.

Ctrl+Up and Ctrl+Down nudge every number in the note module. The steps are:

* one millisecond for the chord window and the release hold
* half a millisecond for the fade time
* a hundredth of a second, or one semitone a second, for the glide
* a twentieth for the glide halfway.

## 4.1. Polyphony

### 4.1.1. The polyphony setting

The polyphony setting has three kinds of choice:

* A number of voices, from 1 to 64. The default is 16.
* Mono with glide.
* Mono retriggering.

In both mono modes, CalmSynth remembers the keys you are holding, in order. When you press a key while holding another, the note moves to the new key. When you release the key that is playing, the note goes back to the latest key that you are still holding.

With glide, moving to a new key does not start a new note. The same note slides its pitch to the new key, so its envelopes carry on.

When retriggering, every key starts a new note, at its own pitch and velocity. The previous note fades out underneath it. It is not cut off, so there is no click.

### 4.1.2. Notes held

Notes held sets how many notes a poly patch holds at once. It goes from 1 to 64, or you can choose all.

When you play a note beyond the limit, the note that has been held longest is released. It rings out through its envelopes. For plucks, try 1: each new note releases the one before, and the old notes ring on.

### 4.1.3. Release hold

Release hold holds back every key's release for a number of milliseconds before the patch hears it. So a note stays held for a moment after its key comes up. If you play a chord soon after, it can take that note over. In a mono patch, a key you press during the hold plays legato. The default is 0.

### 4.1.4. Reuse old voice if key is played again

When this is on, a key played again while its last note is still sounding takes over that note's voice. The note carries on from where it is, as on a synth that has one voice for each key. Since no new voice begins, anything that is set to restart only on a first note keeps running through it.

When it is off, as it is by default, the new note gets a voice of its own. The old note rings out beside it.

### 4.1.5. The sustain pedal

The sustain pedal works without anything connected to it. While the pedal is down, every key's release is held back. When the pedal comes up, the patch hears all of those releases at once.

## 4.2. Glide

Glide belongs to the note. So everything that follows the note's pitch glides together: the oscillators, and any filter with key tracking. Glide is used by mono with glide, and by smart glide (section 4.3).

### 4.2.1. Glide by

Glide by has two choices:

* Time. Every glide takes the same number of seconds. The default is 0.1.
* Rate. The pitch moves a fixed number of semitones per second. The default is 24. A wide leap takes longer than a small one.

Each choice keeps its own value, so you lose neither when you switch between them.

### 4.2.2. Glide halfway

Glide halfway sets the shape of the glide's curve, from 0 to 1. It says how far the pitch has travelled when half of the glide's time has passed.

* 0.5, the default, is a straight line in semitones.
* Lower values hang back at first, then rush into the key.
* Higher values leave at once, then settle slowly.

For comparison, Serum's glide curve at 0.25 is about a halfway of 0.06, and Serum's 0.4 is about 0.27.

### 4.2.3. Glide always

When glide always is on, a note still glides even when no key was held before it. It glides from wherever the last note's pitch had reached, however long the silence was.

When it is off, as it is by default, a note after silence starts at its own key.

Either way, the note is a new note with its own envelopes. Only the pitch glides. Some other rules:

* The first note after the instance starts, or after a change of polyphony, has nothing to glide from. It plays at its key.
* A key pressed while the last release is still held back, by the release hold or by the pedal, always counts as legato.
* Mono retriggering only glides when glide always is on. Each note then starts afresh from where the last one was.

## 4.3. Smart glide

Smart glide makes a poly patch glide. It has four modes: off, retargeting, nearest, and from the last note.

### 4.3.1. Off

Off means no glide.

### 4.3.2. Retargeting and nearest

In these two modes, a chord takes over the voices of the chord before it. Each voice glides to a new key.

A chord is every note played within the chord window of its first note. The chord window is in milliseconds, and the default is 50.

The two modes pair new notes with old voices in different ways:

* Retargeting pairs them so that, in total, they move as little as possible, without crossing each other. It pairs them again as each note of the chord arrives.
* Nearest gives each new note the nearest free old voice, and keeps that pairing.

If the new chord has more notes than the last one, the extra notes wait until the glide arrives. Then they start as notes of their own.

After silence, a chord plays as if smart glide were off.

### 4.3.3. From the last note

In this mode, each note starts at the pitch of the note you played last, and glides to its own key. If that last note is still gliding, the new note starts from wherever it has reached. This is how Serum's poly portamento works.

No voices are taken over. Earlier notes ring on at their own keys until you release them. So:

* A chord played over a held note fans out from that note, and all of the new notes arrive together.
* After silence, a chord fans out from its first note.
* A bass line played legato glides from note to note.

This mode has no chord window.

### 4.3.4. Held keys

A held key keeps its note. In retargeting and nearest, suppose you hold one note of a chord and release the rest. The next chord only takes over the released voices, and the held note stays where it is. If you play legato, with every old key still down, every voice can be taken over.

### 4.3.5. Smart glide with glide always

With glide always on, in retargeting and nearest, a chord played after everything has been released starts from the last chord's pitches. Each of its notes is a new note with its own envelopes.

In from the last note, a note after silence starts from the note you played last.

A release hold keeps voices held for a moment after their keys come up. This gives a chord played a moment later something to take over.

## 4.4. Old notes and spares

When a note begins, the notes before it either ring on through their release, or fade out quickly. Three settings control this.

* Old notes. The choices are as the polyphony suits, ring out, and fade out. As the polyphony suits is the default. It fades old notes in a mono patch and lets them ring in a poly one.
* Spares. These are extra voices, from 1 to 32, where old notes ring or fade out. Because of the spares, old notes do not take voices away from the notes you are playing. The default is 8. When more notes are ringing than there are spares, the oldest one fades.
* Fade time. This is how long a fading note takes to go, in milliseconds, from 0.1 to 50. The default is 3. The fade follows a smooth curve, so 3 milliseconds is clean. A patch with a lot of sub bass may need a longer fade. A very short fade can catch the bass in the middle of a swing, and you hear a thump.

Changing the polyphony, the number of voices or the spares cuts off every note that is sounding. Switching between the two mono modes does not.

## 4.5. The note module's signals

### 4.5.1. Outputs

The note module gives out what you play as signals. You can connect them anywhere:

* Velocity, from 0 to 1.
* Gate. This is 1 while the key is held (or kept down by the pedal), and 0 after.
* Key, in whole semitones from the A at 440 Hz. It jumps straight to each new key, even while the pitch is gliding.
* Pitch, in semitones from the A at 440 Hz. It glides with the note and bends with the pitch wheel.
* Pedal. This is 1 while the sustain pedal is down. Use it for a damper that follows the pedal.
* Mod wheel, pitch bend (from -1 to 1), aftertouch, and pressure. Pressure is the key's own poly aftertouch. The mod wheel and both kinds of pressure are smoothed over a few milliseconds, so you do not hear them step.
* Random and random 2. These are two separate random numbers from -1 to 1. They are drawn when the note begins, and stay the same for the whole note.
* Order. This says which note this is, among the notes playing when it began. It is 1 for a note on its own, 2 for the next note, and so on. Use it to spread a chord across the stereo field, or to play each note of a chord differently.

To read any other MIDI controller, use a MIDI controller module.

### 4.5.2. Settings

These are the note module's settings outside the polyphony category:

* Bend range. This is how far the pitch wheel bends every note at its ends, in semitones, from 0 to 48. The default is 2.
* Mod wheel at start. This is where the mod wheel sits, from 0 to 1, until the keyboard moves it. The default is 0. An imported Serum preset brings its own value.
* Random seed. The choices are by time and fixed. By time is what a new patch has. It draws new random numbers each time the instance is loaded, so they are different in each session. Fixed draws them from the seed, in the same order every time. Use it for a patch whose random parts must play back the same way every time.
* Seed. This picks which series of random numbers a fixed seed draws. It is a whole number from 0 to 1,000,000.
* Order counts. This decides what the order output counts. Held keys, the default, counts the keys held down (or held by the pedal) when the note began. So a new phrase starts again at 1 while old notes ring out. Sounding voices counts every note that is still sounding, including released tails.

## 4.6. Macros

Macros are modules, in the modulators category. A macro module reads one of the 1024 macros that the host can automate. You connect it wherever you want it.

A macro goes from 0 to 1, or from -1 to 1 if you set its range that way. Press Enter on its value line to set it from the controller.

Host automation can only reach macros. Everything else lives inside the patch.

## 4.7. Groups of voices

### 4.7.1. A flow with its own voices

Usually, the whole patch shares one set of voices, set up by the note module as described above. A flow can have its own voices instead.

To do this, open the flow (Open flow, in the command palette; chapter 8). After its modules is its voicing setting. Set it to its own voices. The flow now has its own note module, with its own polyphony category. So one part of a patch can be mono with glide while the rest plays chords. Or one layer can be arpeggiated while the others play the keys (chapter 5).

A flow's voicing has two other choices:

* As its modules. Each module plays as its own voicing setting says.
* All voices. Everything inside the flow plays once, for the whole patch.

### 4.7.2. How groups work

* Every group hears every key, through its own release hold. The exception is a group whose note plays notes brought in by cables (chapter 5).
* Inside the group, per voice means one copy for each of the group's voices.
* Anything coming into the group from outside reaches all of its voices at once. Sound arrives summed. A modulation from another group's voices brings the value of the newest voice.
* What the group gives out is its voices summed, heard once. The voice sum's amplitude, and any envelope on it, belong to the patch's own voices. So to shape a group's voices, put an envelope on a gain inside the flow.

A patch can have up to 8 groups of voices. If you set more flows to their own voices than that, the extra flows play with the voices around them.
