# 4. The patch's settings

How keys become voices is set on the note module, the line below MIDI notes near the top of the tree. The note holds its outputs, its notes in inputs (chapter 5), a few settings of its own, and a category called polyphony holding the rest. A setting the others leave unused is hidden until it matters: a mono patch has no notes held or smart glide, and a patch that does not glide has no glide settings. Ctrl+Up and Ctrl+Down nudge every number: a millisecond for the chord window and release hold, half a millisecond for the fade time, a hundredth of a second or one semitone a second for the glide, and a twentieth for its halfway.

## 4.1. Polyphony

* Polyphony: a number of voices from 1 to 64 (16 by default), mono with glide, or mono retriggering. Mono keeps a stack of the keys held. A key pressed while another is held moves the note to it, and releasing the playing key returns to the latest one still held. With glide, the move keeps the same note and slides its pitch, so envelopes carry on. Retriggering, every key starts a new note at its own pitch and velocity, and the previous note fades out beneath it rather than being cut off, so there is no click.
* Notes held: how many notes a poly patch holds at once, from 1 to 64, or all. A note beyond the limit releases the one held longest, which rings out through its envelopes. For plucks, 1 holds one note and lets the rest ring.
* Release hold: how long, in milliseconds, every key's release is held back before the patch hears it, so a note stays held briefly after its key comes up and a chord played soon after can take it over. In a mono patch, a key pressed within the hold plays legato. 0 by default.
* Reuse old voice if key is played again: on, a key played again while its last note is still sounding takes over that note's voice and continues from where it is, as on a synth with one voice per key. Since no new voice begins, anything set to restart only on a first note runs on through it. Off by default: the new note gets a voice of its own, and the old one rings out beside it.

The sustain pedal works with nothing connected. While it is down every key's release is kept, and when it comes up they are all heard at once.

## 4.2. Glide

Glide belongs to the note, so everything that follows the note's pitch glides together: the oscillators, and any filter with key tracking. It is used by mono with glide and by smart glide (section 4.3).

* Glide by: time, where every glide takes the same number of seconds (0.1 by default), or rate, where it moves a fixed number of semitones per second (24 by default), so a wide leap takes longer. Both values are kept, so switching between them loses neither.
* Glide halfway: the glide's curve, from 0 to 1, given as how far the pitch has travelled when half the glide's time has passed. 0.5, the default, is a straight line in semitones. Lower values hang back and then rush into the key; higher values leave at once and settle slowly. For reference, Serum's glide curve at 0.25 is about a halfway of 0.06, and its 0.4 about 0.27.
* Glide always: on, a note begun with no key held still glides, from wherever the last note's pitch had reached, however long the silence in between. Off by default: a note after silence starts at its key. Either way it is a new note with its own envelopes, and only the pitch glides. The first note after the instance starts, or after a change of polyphony, has nothing to glide from and plays at its key. A key pressed while the last release is still held back, by the release hold or the pedal, counts as legato regardless. Mono retriggering glides only with this on, each note starting afresh from where the last one was.

## 4.3. Smart glide

Smart glide makes a poly patch glide. It has four modes.

* Off: no glide.
* Retargeting and nearest: a chord takes over the voices of the chord before and glides each one to a new key. A chord is every note played within the chord window, in milliseconds (50 by default), of its first note. Retargeting pairs new notes with old voices so that they move the least in total without crossing, and pairs them again as each note of the chord arrives. Nearest gives each new note the nearest free old voice, permanently. If a chord has more notes than the last, the extras wait until the glide arrives and then start as notes of their own. From silence, a chord plays as though smart glide were off.
* From the last note: each note starts at the pitch of the note struck last, wherever that has reached on its own glide, and glides to its key, as Serum's poly portamento does. Nothing is taken over; earlier notes ring on at their own keys until released. A chord played over a held note fans out from it, every new note arriving together. From silence, a chord fans out from its first note, and a bass line played legato glides note to note. This mode has no chord window.

A held key keeps its note. In retargeting and nearest, holding one note of a chord and releasing the rest means the next chord takes only the released voices, and the held note stays where it is. Played legato with every old key still down, every voice can be taken.

With glide always on, in retargeting and nearest, a chord played after everything has been released sets out from the last chord's pitches, each of its notes a new note with its own envelopes. In from the last note, a note after silence sets out from the note struck last.

A release hold keeps voices held briefly after their keys come up, which gives a chord played a moment later something to take over.

## 4.4. Old notes and spares

* Old notes: as the polyphony suits, ring out, or fade out. When a note begins, the notes before it either ring on through their release or fade out quickly. As the polyphony suits, the default, fades in a mono patch and rings in a poly one.
* Spares: extra voices, from 1 to 32 (8 by default), in which old notes ring or fade out without taking voices from the notes being played. When more notes are ringing than there are spares, the oldest fades.
* Fade time: how long a faded note takes to go, in milliseconds, from 0.1 to 50 (3 by default). The fade follows a smooth curve, so 3 milliseconds is clean. A patch heavy in sub bass may want a longer fade, as a very short one catches the bass mid-swing and thumps.

Changing the polyphony, the number of voices or the spares cuts off every sounding note. Switching between the two mono modes does not.

## 4.5. The note module's signals

The note module gives out what is played as signals, to be connected anywhere:

* Velocity, from 0 to 1.
* Gate, 1 while the key is held (or kept by the pedal), 0 after.
* Key, in whole semitones from the A at 440 Hz. It jumps straight to each new key, even while the pitch glides.
* Pitch, in semitones from the A at 440 Hz. It glides with the note and bends with the pitch wheel.
* Pedal, 1 while the sustain pedal is down, for a damper that follows the pedal.
* Mod wheel, pitch bend (from -1 to 1), aftertouch, and pressure, the key's own poly aftertouch. The mod wheel and both pressures are smoothed over a few milliseconds so they do not step audibly.
* Random and random 2: two independent random numbers from -1 to 1, drawn when the note begins and held for the whole note.
* Order: which note this is among those playing when it began, 1 for a note on its own, 2 for the next, and so on. Use it to spread a chord across the stereo field, or to play each note of a chord differently.

Its settings outside the polyphony category:

* Bend range: how far the pitch wheel bends every note at its extremes, in semitones, from 0 to 48 (2 by default).
* Mod wheel at start: where the mod wheel sits, from 0 to 1, until the keyboard moves it. 0 by default; an imported Serum preset brings its own.
* Random seed: by time or fixed. By time, as a new patch has it, draws new random numbers each time the instance is loaded, so they differ between sessions. Fixed draws them from the seed, in the same order every time, for a patch whose chance should play back identically.
* Seed: which series a fixed random seed draws, a whole number from 0 to 1,000,000.
* Order counts: held keys, the default, counts the keys held down (or held by the pedal) when the note began, so a new phrase starts again at 1 while old notes ring out. Sounding voices counts every note still sounding, released tails included.

Any other MIDI controller is read with a MIDI controller module.

## 4.6. Macros

Macros are modules, under modulators. A macro module reads one of the 1024 macros the host can automate, and is connected wherever it is wanted. A macro runs from 0 to 1, or from -1 to 1 if its range is set that way, and Enter on its value line sets it from the controller. Host automation reaches macros only; everything else lives in the patch.

## 4.7. Groups of voices

Usually the whole patch shares one set of voices, set up by the note module as above. A flow can have voices of its own instead. Open the flow (Open flow, in the palette; chapter 8) and set its voicing, after its modules, to its own voices. The flow then has a note module of its own, with its own polyphony category, so one part of a patch can be mono with glide while the rest plays chords, or one layer can be arpeggiated while the others play the keys (chapter 5). A flow's other two voicings are as its modules, where each module plays as its own voicing says, and all voices, where everything inside plays once for the whole patch.

* Every group hears every key, through its own release hold, unless its note plays notes brought by cables (chapter 5).
* Inside the group, per voice means one copy for each of the group's voices.
* Anything entering the group from outside reaches all of its voices at once. Sound arrives summed, and a modulation from another group's voices brings the newest voice's value.
* What the group gives out is its voices summed, heard once. The voice sum's amplitude, and any envelope on it, belong to the patch's own voices, so shape a group's voices with an envelope on a gain inside the flow.

A patch can have up to 8 groups of voices. Beyond that, a flow set to its own voices plays with the voices around it.
