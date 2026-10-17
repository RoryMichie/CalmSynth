# 4. The patch's settings

How your keys become voices is set on the note module, the line just below MIDI notes near the top of the tree. Open the note and you'll find its outputs, its notes in inputs (chapter 5), a few settings of its own, and a category called polyphony that holds the rest. A setting that the others leave unused is hidden until it matters: a mono patch has no notes held or smart glide, and a patch that doesn't glide has no glide settings. Ctrl+Up and Ctrl+Down nudge every number: a millisecond for the chord window and release hold, half a millisecond for the fade time, a hundredth of a second or one semitone a second for the glide, and a twentieth for its halfway.

## 4.1. Polyphony

* Polyphony: so many voices, from 1 to 64 (16 to begin with); mono with glide; or mono retriggering. Mono keeps a stack of the keys held. Pressing a key while another is held moves the note to it, and letting go of the playing key goes back to the latest one still held. With glide, a move keeps the same note and slides its pitch there, so envelopes carry on. Retriggering, every key starts a new note at its own pitch and velocity, and the one before fades out under it rather than being cut off, so there's no click.
* Notes held: how many notes a poly patch holds at once, from 1 to 64, or all. A note beyond the limit releases the one held longest, which rings out through its envelopes. For plucks, 1 holds one note and lets the rest ring.
* Release hold: how long, in milliseconds, every key's release is held back before the patch hears it, so a note stays held a little after its key comes up and a chord played soon after can take it over. In a mono patch, a key pressed within the hold is played legato. 0, none, to begin with.
* Reuse old voice if key is played again: on, a key played again while its last note is still sounding takes that note's voice and carries on from where it is, as on a synth with one voice per key. Because it isn't a new voice, anything set to restart only on a first note runs on through it. Off, to begin with, the new note gets a voice of its own and the old one rings out beside it.

The sustain pedal works with nothing wired: while it's down, every key's release is kept, and when it comes up they're all heard at once.

## 4.2. Glide

Glide belongs to the note, so everything that follows the note's pitch glides together: the oscillators, and any filter with key tracking. It is used by mono with glide and by smart glide (section 4.3).

* Glide by: time, where every glide takes the same number of seconds (0.1 to begin with), or rate, where it moves the same number of semitones per second (24 to begin with), so a wide leap takes longer. Both are kept, so switching between them loses neither.
* Glide halfway: the glide's curve, from 0 to 1. It is how far the pitch has got when half the glide's time has passed. 0.5, to begin with, is a straight line in semitones. Lower hangs back and then rushes into the key; higher leaves at once and settles in slowly. You can check it by ear at the middle of a glide. For reference, Serum's glide curve knob at 0.25 is about a halfway of 0.06 here, and its 0.4 is about 0.27.
* Glide always: on, a note begun with no key held still glides, from wherever the last note's pitch had got to, however long the silence was in between. Off, to begin with, a note after silence starts at its key. Either way it's a new note with its own envelopes; only the pitch glides. The very first note after the instance starts, or after a change of polyphony, has nothing to glide from and plays at its key. A key pressed while the last release is still held back, by the release hold or the pedal, counts as legato anyway. Mono retriggering glides only with this on: each note starts afresh, gliding from where the last one was.

## 4.3. Smart glide

Smart glide makes a poly patch glide. It has four modes.

* Off: no glide.
* Retargeting and nearest: a chord takes over the voices of the chord before and glides each one to a new key. A chord is every note played within the chord window, in milliseconds (50 to begin with), of its first note. Retargeting pairs the new notes with the old voices so that they move the least in total without crossing, and pairs them again as each note of the chord arrives. Nearest gives each new note the nearest free old voice, for good. If a chord has more notes than the last one had, the extras wait until the glide arrives and then start as notes of their own. From silence, a chord plays as if smart glide were off.
* From the last note: each note starts at the pitch of the note struck last, wherever that has got to on its own glide, and glides to its key, as Serum's poly portamento does. Nothing is taken over: the notes before ring on at their own keys until you let go of them. So a chord played over a held note fans out from it, every new note arriving together; from silence, a chord fans out from its first note, and a bass line played legato glides note to note. There is no chord window in this mode.

Holding a key keeps its note. In retargeting and nearest, if you hold one note of a chord and let go of the rest, the next chord takes only the voices you let go of, and the held note stays where it is. If you play legato with every old key still down, every voice can be taken.

With glide always on: in retargeting and nearest, a chord played after everything has been let go sets out from the last chord's pitches, each of its notes a new note with its own envelopes. In from the last note, a note after silence sets out from the note struck last.

A release hold keeps voices held for a little after their keys come up, which gives a chord played a moment later something to take over.

## 4.4. Old notes and spares

* Old notes: as the polyphony suits, ring out, or fade out. When a note begins, the notes before it either ring on through their release, or fade out quickly. As the polyphony suits, to begin with, fades in a mono patch and rings in a poly one.
* Spares: extra voices, from 1 to 32 (8 to begin with), for old notes to ring or fade out in, so they don't take voices from the notes you're playing. When more notes are ringing than there are spares, the oldest fades.
* Fade time: how long a faded note takes to go, in milliseconds, from 0.1 to 50 (3 to begin with). The fade is a smooth curve, so 3 milliseconds is clean. A patch heavy in sub bass may need a longer fade, because a very short one catches the bass mid-swing and thumps.

Changing the polyphony, the number of voices, or the spares cuts off every note that is sounding. Switching between the two mono modes does not.

## 4.5. The note module's signals

The note module also gives out what you play as signals, for connecting wherever you like:

* Velocity, from 0 to 1.
* Gate, 1 while the key is held (or kept by the pedal), 0 after.
* Key, in whole semitones from the A at 440 Hz. It jumps straight to each new key, even while the pitch glides.
* Pitch, in semitones from the A at 440 Hz. It glides with the note and bends with the pitch wheel.
* Pedal, 1 while the sustain pedal is down: for a damper that follows the pedal, say.
* Mod wheel, pitch bend (from -1 to 1), aftertouch, and pressure, which is the key's own poly aftertouch. The mod wheel and both pressures glide over a few milliseconds so they don't step audibly.
* Random and random 2: two separate random numbers from -1 to 1, drawn when the note begins and held for the whole note.
* Order: which note this is among those playing when it began, 1 for a note on its own, 2 for the next, and so on. Use it to spread a chord across the stereo field, or play each note of a chord differently.

And its settings, outside the polyphony category:

* Bend range: how far the pitch wheel bends every note at its ends, in semitones, from 0 to 48 (2 to begin with).
* Mod wheel at start: where the mod wheel sits, from 0 to 1, until your keyboard moves it. 0 to begin with. An imported Serum preset brings its own.
* Random seed: by time or fixed. By time, as a new patch has it, draws new random numbers every time the instance is loaded, so they differ from one session to the next. Fixed draws them from the seed, in the same order every time, for a patch whose chance should play back the same.
* Seed: which series a fixed random seed draws, a whole number from 0 to 1,000,000. Each gives its own numbers.
* Order counts: held keys, to begin with, counts the keys held down (or held by the pedal) when the note began, so a new phrase starts again at 1 while old notes ring out. Sounding voices counts every note still sounding, released tails included.

For any other MIDI controller, insert a MIDI controller module.

## 4.6. Macros

Macros are modules of their own, under modulators: a macro module reads one of the 1024 macros the host can automate, and you connect it where you want. A macro runs from 0 to 1, or from -1 to 1 if you set its range that way, and you can set its value from the controller with Enter on the macro's value line. Automation in the host reaches macros only; everything else lives in the patch.

## 4.7. Groups of voices

Usually the whole patch shares one set of voices, set up by the note module as above. A flow can have voices of its own instead. Open the flow (Open flow, in the palette; chapter 8) and set its voicing, after its modules, to its own voices. That gives the flow a note module of its own, with its own polyphony category, so one part of a patch can be mono with glide while the rest plays chords, or one layer can be arpeggiated while the others play the keys (chapter 5). The other two voicings of a flow are as its modules, where each module plays as its own voicing says, and all voices, where everything inside plays once for the whole patch.

* Every group hears every key, through its own release hold, unless its note plays notes brought by cables (chapter 5).
* Inside the group, per voice means one copy for each of the group's voices.
* Anything coming into the group from outside reaches every one of its voices at once. Sound arrives summed, and a modulation from another group's voices brings the newest voice's value.
* What the group gives out is its voices summed, heard once. The voice sum's amplitude, and an envelope on it, belong to the patch's own voices, so shape a group's voices with an envelope on a gain inside the flow.

A patch can have up to 8 groups of voices. Past that, a flow set to its own voices plays with the voices around it.
