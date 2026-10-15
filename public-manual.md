CalmSynth Alpha User Manual

Last updated 2026-10-15 by Claude, from Rory A. Michie's manual

# 1. Introduction
Note to sighted users: unfortunately, it is not usable from a GUI. I am blind and unable to add this functionality, and I figure you have other similar options if you want a plugin like this anyway. For free alternatives, you can try Surge XT, VCV Rack (likely the closest relative to CalmSynth) and Vital for a modern Serum-like.
CalmSynth is a screen-reader-friendly modular synthesizer, in the manner of Phase Plant or Eurorack.
It is a powerful synth in its own right, with lots of modern oscillators, filters and effects to choose from, packaged with a bespoke accessible interface that helps you stay in flow. No more losing your spot in the UI because you went to play the VMK!
Some of its standout offerings include its sampler, wavetable editor, MSEG, physical modelling parts, and broad array of modulation possibilities. The general idea of a modular synth is that anything connects to anything, and CalmSynth is exactly this idea in plugin form.

## 1.1. Feature list

* A CLAP plugin for Windows, primarily tested in Reaper, with an accessible Lightspeed-powered user interface.
* Custom signal path support including feedback, with audio-rate modulation suitable for PM, AM etc.
* Every value in natural units: hertz, seconds, semitones, decibels, or a plain number where that's what the parameter really is, like an FM operator's ratio.
* Synthesis engine with up to 64 simultaneous voices, legato/glide and smart polyphonic glide, and control over what happens to old notes when new ones begin.
* Pitch wheel, mod wheel, aftertouch and any MIDI controller, ready to connect wherever you like.
* All parameters visible in Reaper's parameter list, plus up to 1024 macros.
* Choose from virtual-analog, wavetable, sampler, granular, noise, and many other oscillators to get your sounds started.
* Synth kits for fun and easy experimentation.
* Flows: classic synths rebuilt inside CalmSynth and played from panels of their own, every knob and switch named and fully accessible. The Minimoog, DX7, Juno-106, Prophet-5, MS-20, TB-303, OB-Xa, Jupiter-8, CS-80, ARP Odyssey and SH-101 are all here, and since a flow is made of ordinary modules, you can open one up to see how it ticks, or turn part of your own patch into one.
* Physical modeling support capable of simulating a clarinet, flute, marimba, bell, bowed string and many more. Create your own instruments (including those which cannot exist) or mix and match these with more conventional oscillators just for fun!
* Incredibly large number of filters, including lowpass, bandpass and highpass in several flavours, ladder filters and analog emulations, combs and dispersers, phasers, vowels, and screaming, self-distorting oddities.
* Distortion: soft and hard clipping, wavefolding, a lopsided shaper, a dozen more shapes from tube to tape, a bit crusher, and a pickup. They include built-in oversampling for maximum quality.
* Some effects (read: a lot of effects). What? We just can't help ourselves! Reverbs, granular effects, a vocoder, chorus, compressors, a multi-tap delay, and more. Use them in whatever order and configuration you like, thanks to the synth's modular architecture.
* Mixing: gain, pan, and width, mid/side processing, plus polarity invert and other niceties.
* The first accessible synth to support...modulation? You'd be surprised (or perhaps you already know) how close to true this is. Any output can modulate any parameter: oscillators, envelopes, an envelope follower, even a Lorenz attractor if you're feeling chaotic. Spruce things up with surgical editing tools like the first fully-accessible MSEG.
* Tempo sync on anything with a rate or a time.
* Notes are signals too: an arpeggiator, a step sequencer, and a polyphonic sequencer that swallows MIDI clips whole, all keeping time with your host.
* Logic modules for when you want your patch to make decisions: comparators, flip-flops, counters, probability gates, and/or/xor, min and max, and crossfades. Build a sequencer, or a patch that never plays the same thing twice.
* Randomize: roll the dice on a module, a flow, or the whole patch. Pin what you'd rather keep, and every roll is checked before you hear it, so you won't be deafened or met with silence. Didn't like it? Undo randomize.
* A probe: audio in, info out, straight to your screen reader. Adjust its mode to taste - it can do a lot, from a simple readout to dB and range.
* Wavetable editor, with helpful bonuses like turning a recording into a wavetable. Read and adjust each harmonic of each frame, or use a formula for bulk edits.
* Patches saved as readable text files, and rendered to WAV straight from the controller; wavetables saved as WAV files other synthesizers read. Load patches in all at once, or select chains of modules from a patch and slot them into your current one without overriding the whole thing.
* Measuring tools that tell you about a sound in words: its level, pitch, partials and movement, or how it differs from a recording. A fitter turns the parameters you choose until your patch comes as close as it can to a recording.
* Serum 1 presets imported as CalmSynth patches.
* DX7 sysex imported onto the DX7 flow, one voice or a bank of 32 at a time. Decades of patches, one keypress apart.
* A factory library of over 1,000 patches, and 138 tutorials that build 558 of them step by step, each ending in a family of variations to play with.
* A command line, `calmsynth`, that does everything the controller does on a patch file or a live instance, renders, plays, and measures sound, written for working with an AI assistant.

# 2. Getting Started
By this point, you should have installed the CalmSynth controller in Lightspeed. CalmSynth.clap should be placed wherever you store your CLAP plugins, which on Windows is here by default:

C:\Program Files\Common Files\CLAP

This chapter explains the basics of the user interface. If you are not familiar with modular synths, don't worry - the next one includes a small tutorial.

Once you open the CalmSynth controller, instances of the plugin will connect to it automatically. If you accidentally close it or open instances before the controller is active, fear not: CalmSynth instances are rather hardy, and will repeatedly try connecting until they find a controller. If their connection is severed, they will go back to retrying.

Note that you can use CalmSynth without a controller connected, but it's not usually recommended. If you need to play live or use a project and you don't have Lightspeed, then automation and such will still function properly.

## 2.1. Instances and the tree

Pressing Tab moves between instances, and pressing F3 renames an instance; the name is saved with its patch. Use Ctrl+S to save a patch, Ctrl+O to load one, Ctrl+N to initialize, Ctrl+Right bracket and Ctrl+Left bracket to step to the next or previous patch in the folder, and Ctrl+Shift+R to render the patch as a WAV file. Section 2.4 has the details.

Ctrl+I reads information about the instance: its processing load and how far behind it has fallen, its thread pool, how many voices are sounding, memory, sample rate and block size, latency, its host, who the patch is credited to, and last of all the patch's description. If an instance falls more than 10 milliseconds behind, the controller tells you once, with how far into the sound it happened and how many voices were playing, so a patch too heavy for the machine doesn't go unnoticed.

Your modules are in a tree view. Each module has a spot on the root level. The tree is sorted so that connected modules sit near one another: sound flows downward, and a module's modulators sit directly above it.

If you hear a bracketed number after something, it means there are items inside; press right arrow to open it. On a module, this shows its parameters and ports. Some modules also have submodules, such as the operators of the FM kit or the points of an MSEG, and right arrow opens those up too.

F5 mutes the module under the cursor, F6 solos it, and F7 bypasses it, sending its sound straight past it as though it weren't there; press the same key again to undo it. Shift+F5, Shift+F6 and Shift+F7 unmute, unsolo and unbypass everything. Only a module with sound in and sound out can be bypassed, so to silence an oscillator, mute it instead. A patch that arrives with anything muted, soloed or bypassed tells you so.

Above the modules sits one line that belongs to the instance rather than the patch: MIDI velocity add, which adds a number from -127 to 127 to the velocity of every note the host plays before the patch hears it. It is for testing a sound at velocities a virtual keyboard cannot give, and is not saved with the patch. Below it come MIDI notes, the keys you hold (section 5.10), and the note, which holds the patch's polyphony, described in chapter 4.

## 2.2. Parameters and connections

Pressing Alt+Space on a module or parameter reads its description. Pressing Enter on a parameter allows you to change its value precisely. Pressing Ctrl+Up or Ctrl+Down nudges a parameter's value, or steps a whole-number setting. Enter on a setting opens its choices or a box to type in; an on/off switch flips straight away.

If a port or parameter has a bracketed number, it means something is connected to it. The tree of modules is effectively endless because you can press right arrow to jump "through" a connection.

To sever a connection or delete a module, press Delete. The graph will be reconstituted automatically for you.

For example: you have osc into filter into voice sum. If you delete filter, which lies between osc and voice sum, the two remaining modules will be connected so that osc is not lonely.

To create a new connection, hold down Shift on the starting port. Then navigate, using multiletter navigation or with the arrow keys, to the target point, and release Shift. If the target module has only one audio input, you can release Shift on the module itself.

If it is a direct audio connection (voltage), you will immediately hear the number of connections to the input port increase by 1. Or, if the input port is a parameter, you will be placed in a dialog box where you can set the depth of the modulation.

If you want to modify the depth of modulations later, you can press Enter on a connection. The dialog has the minimum and maximum the modulation reaches, in the parameter's own units, and whether it adds to the parameter or multiplies it.

A connection that would close a loop is made "delayed": one sample of latency, which is what makes feedback possible. You will hear the word delayed after it. Modules in a loop are worked one sample at a time, which costs more than the rest of the patch, so a loop is a thing to build on purpose.

## 2.3. Inserting modules

There are a few ways to insert new modules, each serving slightly different functions. They are accessible from the command palette or with shortcuts:
* Insert Before (Ctrl+B) is used when the cursor is on an input port i. Connections to i are rerouted through the new module.
* Insert Between (Ctrl+T) is similar, but is used on a connection rather than a whole input port. The sister connections will be unaffected.
* Insert Beside (Ctrl+E) is used to create sister modules. Place your cursor on a module m; the new module is connected to wherever m's outputs go. None of m's modulations are copied, so you always know what you're getting; for a full copy, use Duplicate.
* Insert Free (Ctrl+F) creates a module with no connections at all. It often initializes them with different starting settings, like giving oscillators frequencies and turning off their key tracking - preparing them to be used to modulate other things, rather than output as sound.

Each of these opens a list of module kinds, grouped by category, which typed letters search, and Alt+Space describes the kind under the cursor. Some entries are shortcuts to a kind with a setting already chosen: "saw" is the VA oscillator with its shape set to saw, "low pass" the state-variable filter with that response.

Tab in that list reaches two buttons:
* From a patch: choose a patch file, then the modules you want from it. Space checks a module, and Shift+Space checks it along with everything that feeds it. Enter brings them in, connected to each other as they were, and slotted in wherever you were inserting.
* Flow: choose a flow file and insert it, as chapter 8 describes.

Anything you've brought in from a patch is remembered at the end of the list, under From patches, so you can insert the same chain again with Enter, or Shift+Enter to choose its modules afresh. Delete removes an entry, and Clear from patches, in the palette, empties the lot. Flows you've saved or inserted are listed after that, under My flows.

Ctrl+R replaces the module under the cursor with another kind, keeping its name and whatever connections the new kind has ports for; its list has the same buttons, so you can replace a module with modules from another patch, or with a flow. Ctrl+C duplicates a module, with its settings and every connection to and from it, modulations included. Finally, F2 renames a module.

## 2.4. Patch files

Ctrl+S saves the patch. If you've told the controller who you are with Set author, in the palette (your name in full, and a short tag), the patches you save are credited to you, and the file name it suggests ends with your tag. Saving a patch credited to someone else asks whether to keep their name or change it to yours.

Ctrl+O opens a patch. The instance keeps its name and velocity add, and a patch saved by an older CalmSynth is brought up to date as it loads.

Once you've opened a patch, Ctrl+Right bracket and Ctrl+Left bracket step to the next and previous patch in the same folder, wrapping round at the end. Each patch's name is said as you press the key, and nothing else, so you can hold the key to skim through a folder and stop on what you like. They work the same way after an import, stepping through Serum presets or DX7 voices instead (section 11.3). If you have unsaved changes, you'll be asked first. The keys remember where you were, so they carry on in your next session.

Ctrl+N initializes, loading your init patch: the one every new instance starts with. To make your current patch the init patch, choose Set as init patch from the command palette; Reset init patch goes back to the default, a wavetable sine. Neither has a key, so you can't lose your init patch by accident. Initializing keeps the instance's name and velocity add, and asks first if you have changes you haven't saved, as there is no undo.

Every patch can carry a description: what it is, how to play it, which macro does what. Choose Set description from the palette to write one. Its box takes as many lines as you like, Enter starting a new line, so Tab to OK when you're done. The description is saved with the patch and read last in Instance information (Ctrl+I); opening a patch without one clears it. Imports write their report here, and the command line sets it with `calmsynth description`.

# 3. A small tutorial: a filtered pluck

Until you set an init patch of your own, a new instance starts with the barest patch that makes a sound: a wavetable oscillator playing a sine, WT1, straight into the voice sum, with no envelope, so a note sounds while its key is held. The voice sum is the end of each voice; everything after it is heard once for all voices together.

1. A filter needs harmonics to work on, and a sine has none, so put the cursor on WT1, press Ctrl+R, Replace, and choose saw. It becomes VA1, a saw oscillator. Open it with the right arrow and listen to its parameters: pitch, in semitones from the note you play; phase; and its shape setting. Press Enter on the shape to make it a square if you like.
2. Open the voice sum. Its amplitude is a plain multiplier, resting at 0.25 so that four notes together cannot pass full scale. Put the cursor on amplitude and press Ctrl+B, Insert Before, then choose envelope. The envelope is now connected to the amplitude. Set the amplitude to 0 by pressing Enter on it and typing 0: the envelope alone now opens the voice, which is the right way round. In CalmSynth an envelope adds to a multiplier that rests at nothing; it does not multiply one that rests at full.
3. Open the envelope and set its decay to 0.5 seconds and its sustain to 0. Play a note: a pluck.
4. Go back to the connection from VA1 to the voice sum, press Ctrl+T, Insert Between, and choose low pass. Set its cutoff to 800 Hz.
5. Put the cursor on the filter's cutoff and press Ctrl+B to insert a second envelope before it. The dialog that opens is the modulation's depth: set the maximum to 3000, so the envelope opens the filter by up to 3000 Hz above its cutoff. Shorten this envelope's decay to 0.2 seconds for a snappy attack.
6. For movement, press Ctrl+F, Insert Free, and choose sine. It arrives as a 2 Hz sine for all voices, ready to modulate. Hold Shift on its audio output, go to the filter's cutoff, and release Shift; give the modulation a minimum of -200 and a maximum of 200.
7. Save the patch with Ctrl+S.

Every module's description, on Alt+Space, says what each parameter is in these terms, and the units are always said after the number.

# 4. The patch's settings

How your keys become voices is set on the note module, the line just below MIDI notes near the top of the tree. Open the note and you'll find its outputs, its notes in inputs (section 5.10), a few settings of its own, and a category called polyphony that holds the rest. A setting that the others leave unused is hidden until it matters: a mono patch has no notes held or smart glide, and a patch that doesn't glide has no glide settings. Ctrl+Up and Ctrl+Down nudge every number: a millisecond for the chord window and release hold, half a millisecond for the fade time, a hundredth of a second or one semitone a second for the glide, and a twentieth for its halfway.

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

Usually the whole patch shares one set of voices, set up by the note module as above. A flow can have voices of its own instead. Open the flow (Open flow, in the palette; chapter 8) and set its voicing, after its modules, to its own voices. That gives the flow a note module of its own, with its own polyphony category, so one part of a patch can be mono with glide while the rest plays chords, or one layer can be arpeggiated while the others play the keys (section 5.10). The other two voicings of a flow are as its modules, where each module plays as its own voicing says, and all voices, where everything inside plays once for the whole patch.

* Every group hears every key, through its own release hold, unless its note plays notes brought by cables (section 5.10).
* Inside the group, per voice means one copy for each of the group's voices.
* Anything coming into the group from outside reaches every one of its voices at once. Sound arrives summed, and a modulation from another group's voices brings the newest voice's value.
* What the group gives out is its voices summed, heard once. The voice sum's amplitude, and an envelope on it, belong to the patch's own voices, so shape a group's voices with an envelope on a gain inside the flow.

A patch can have up to 8 groups of voices. Past that, a flow set to its own voices plays with the voices around it.

# 5. Modules

Every module is described in full on Alt+Space, with every input, output and setting. This chapter is the short version, by category.

Any module with a rate or a time in hertz, seconds or milliseconds has a tempo sync setting. With it on, the module follows the host's tempo, taking 120 BPM as what its numbers say: at 120 BPM a 2 Hz LFO is a quarter note, and at 60 it slows to half that speed.

## 5.1. Oscillators

* VA oscillator: sine, triangle, saw, or square, with aliasing corrected. Pitch in semitones from the note, or with key tracking at 0 a frequency in hertz, which is how it serves as an LFO. Its edge smoothing is on for sound and off for modulation, where a saw should be a clean ramp; Insert Free turns it off for you.
* Wavetable oscillator: plays a table of frames, each a cycle kept as harmonics. Ctrl+W opens its editor, chapter 6.
  * Frame position, crossfaded between frames by default, as Serum and Vital play a table. It can also crossfade at audio rate, for growls from an LFO or another oscillator on the frame; step from frame to frame, smoothly or at once; morph each harmonic on its own (spectral); or sweep the harmonics over one after another, like a filter opening into the next frame.
  * Up to 16 unison copies with detune, blend and spread, with a choice of laws for how the copies are spaced in pitch and how loud they are. Warp spread and frame spread give each copy a different warp or frame.
  * Random phase scatters where each copy starts its cycle. By default the scatter is new every note and every session, as Serum's is; set the random seed to by note, and a seed of your choice, for the same phases every time the patch plays from the start.
  * Phase warps: sync, formant, quantize, bend, squeeze, pulse width, half curves, midpoint, mirror, front pulse, steps, flip, three more syncs, and remap, where you draw the curve the phase is read through as you would an MSEG.
  * Spectral warps: vocode, formant scale, harmonic stretch and more.
  * Copy FM: one wavetable oscillator's unison copies into another's, each copy of one modulating the matching copy of the other, as Serum's FM does under unison.
* Sampler: plays a WAV, FLAC, MP3, Vorbis or Opus file at its root key, one-shot or looped, with start, end, loop and crossfade points that can move while it plays, unison, and a random start. Its remaining output, added to a timed release, lets the voice end just as the recording does.
* Granular oscillator: plays a sample as a cloud of short, overlapping grains, so it can be slowed, frozen or scrubbed without changing pitch, and played at any pitch without changing speed. Cloud mode scatters grains in place, pitch and stereo, for textures and pads; pitch synchronous mode plays a voice at any note with its formants where they were, so a vocal stays a person instead of a chipmunk. It does not hold a note by itself: put an envelope on it.
* MSEG: a wave drawn as points, each with a start level, a length in seconds and a curve, which can be a formula. With key tracking on, a second of the drawing is one cycle of the note, so a loop whose lengths add up to one second is in tune. With key tracking off it is an LFO, or in oneshot mode an envelope; its ended output opens once a oneshot has played through. Ctrl+L splits a point, Delete removes one. Like the VA oscillator, it has edge smoothing.
* Noise: white, pink or brown, in stereo or the same both sides.
* Sample and hold: a random value, or its input, taken at a rate, with the oscillators' pitch and retrigger controls.
* Mallet, breath and bow: the exciters of the physical modelling parts, chapter 7.

## 5.2. Kits

* Instrument kit: an acoustic instrument in one module, starting as a piano, marimba, clarinet, flute, pan flute or bowed string. Any exciter (hammers, a pluck, a bow, a reed, a jet of air) acts on any part (strings, a bar, a tine, a membrane, a plate, a bore), with a soundboard every note shares. Anything that changes over the keyboard is a pair of inputs, one for the bass end and one for the treble. Its voice and body outputs let you process each note on its own, or the soundboard alone.
* Classic FM kit: as many operators as you set, each with a ratio or fixed frequency, an index in radians, feedback, a destination (the output or an operator below it), a feedback source and one of the TX81Z's eight waves. Every operator also has a phase input and an output of its own, so anything the knobs do not reach is a connection.
  * Set its laws to DX7 and it becomes a Yamaha DX7: six operators in one of its 32 algorithms, each with the DX7's own envelope, output level, keyboard scaling and detune, plus its pitch envelope, in the DX7's own numbers, 0 to 99. A DX7 voice plays as it did.
  * Grit, under the DX7's laws, works the sine and the levels in whole numbers as the original chips did: a faint noise floor and a little aliasing, the DX7's grit. Off, the sine is clean.
  * For the DX7's vibrato and tremolo, connect a DX7 LFO (under modulators) to the kit's LFO and LFO fade inputs.

## 5.3. Filters

* Filter: a state-variable filter, low pass, band pass, high pass, notch or peak, with cutoff, Q and key tracking, or a gentle one-pole low or high pass at 6 dB. Its coefficients are worked out every sample, so it can be swept at audio rate. The 6 dB low pass also makes a good lag, to smooth a modulation.
* Chamberlin filter: a saturating state-variable filter, as Serum's: low, band, high, notch and peak, 6 and 12 dB, blends of three crossfaded by a morph, shelves, a bell, and add bass. At full resonance it sings on its own.
* Ladder filter: the classic four-pole ladder, low pass 24 or 12 dB, band pass, or high pass, with drive in dB.
* Digital ladder and saturating ladder: two more takes on the Moog ladder, Serum's MG and German filters.
* Looped low pass: a low pass fed back through two short delays, for a thick, hollow resonance (Serum's French LP).
* Diode ladder: 6, 12, 18 or 24 dB, the TB-303's kind.
* Korg 35: low pass or high pass, with saturation.
* EQ band: bell, low shelf or high shelf.
* Formant filter: a vowel from 0 to 1 and a shift.
* Vowel filter: Serum's formant filters, with a vowel and a voice.
* Comb: a delay one period long fed back, ringing at the note and its harmonics, or turned negative at the odd ones. Its flange form gives deep notches between the peaks instead.
* Feedback comb: Serum's combs and flangers, with a filter in the loop.
* Distorted comb and scream: a comb, or an allpass, fed back and driven into a hard clip. Loud, and the names are accurate.
* Static phaser: allpasses fed back at one pitch, keytracked, that do not sweep, for harmonic-ish resonances on a sound. Stage phaser: Serum's filter phasers, 2 to 8 stages.
* Disperser: a chain of allpasses at one frequency, which leaves every frequency's level alone and changes only when it arrives. A sharp attack is drawn out into a chirp, a zap or a springy smear: lasers from drums and plucks, or a softer attack on a bass.
* Comb reverb: a tiny reverb tuned to a pitch, from a small room to a metal box.
* Ring modulator: the sound times a sine, or two sines an interval apart.
* Band splitter: two or more bands, exact, Linkwitz-Riley or linear phase, each with an output of its own.
* String, resonator and tube: the resonating parts of the physical models, chapter 7.

## 5.4. Distortion

Soft clipper, hard clipper, wavefolder and lopsided shaper are one module, the distortion, with a shape setting, a drive in dB, a bias for the lopsided shape, a mix and an oversampling setting. Twelve more shapes come from Serum: tube, soft knee, diode, diode sine, linear fold, sine fold, zero square, asymmetric, rectify, sine shaper, stomp box and tape, each with an amount of its own; each has a shortcut in the list of kinds, from tube shaper to tape saturator. The bit crusher rounds every sample to so many bits. The pickup is an electric piano's, chapter 7.

## 5.5. Effects

Delay (a plain line, with a time that bends pitch like tape when moved), echo (feedback delay with dB a repeat, filters and ping pong), chorus, flanger, phaser, reverb, frequency shifter, pitch shifter, vocoder (its carrier and modulator two inputs), and compressor. The echo, the supertap, the reverbs and the heavier effects (convolver, spectral compressor, granulator and Nimbus) start as global modules, after the voice sum, so a patch does not quietly make a reverb for every voice.

* Supertap: a delay of many taps, as REAPER's ReaDelay: each tap has its own time, feedback, filters, level and pan, and an output of its own. A tap's filter cuts below and above by default, or set it to band and bring the cuts close for echoes that ring at a pitch, as an old delay's do. A tap can also play backwards. Or set it to one tape, and the taps are heads on a Space Echo.
* Hall reverb and plate reverb.
* Classic reverb: Surge's Reverb 1, in four room shapes, sparser and grainier than the reverb, with an EQ on its tail. Small rooms, chambers, and bright spaces on drums and plucks.
* Lush reverb: Surge's Reverb 2, dense and smooth with a gentle shimmer, for big pads and long ambient tails.
* Spring reverb: an amplifier's springs, drip and chirp included, with chaos to make them wander and a knock input that bumps the amp. Surf guitar, dub, organs, or knocked on its own as a sound.
* Convolver: the sound played through an impulse response, a WAV recording of a room, a cabinet, or anything else answering a click. Real halls and cabinets, or strange smears from any short sound.
* Nimbus: Mutable Instruments' Clouds, as Surge has it. It keeps recording what goes in and plays it back as grains, a pitch shifter, a looping delay or a spectral smear, with its own reverb and feedback; freeze holds what it has. Clouds and pads from anything.
* Granulator: plays the last few seconds of the sound back as a cloud of grains, spread in time, pitch and stereo, some reversed if you like. Freeze makes a pad from a moment.
* Buffer glitch: when a note begins, it catches one cycle of the sound coming in, at the note's pitch, and repeats it while the key is held. An in-tune glitch on a beat, or an instrument whose wave is whatever was sounding when you pressed the key; with the feedback and tone turned down, it is a plucked string struck by what it caught.
* Quad chorus, sweep flanger and spread phaser: Serum's chorus, flanger and phaser.
* Unison effect: copies of the sound held steadily sharp and flat, for a detuned unison on anything (Serum's Hyper and Dimension).
* Multiband compressor: compression downward and upward in each band, OTT style, starting set as OTT is, with three bands and room for many more.
* Three-band compressor: a multiband compressor that pushes down above a threshold and brings up below one, built as Serum's own.
* Spectral compressor: a compressor on thousands of narrow bands at once. Pushed, it brings any sound toward pink noise: it evens a spectrum out, tames resonances and brings up quiet harmonics. With a sidechain, it can give one sound another's colour, or duck a sound only where the sidechain is loud.

## 5.6. Mixing

Gain has two inputs that multiply together: amplitude, a plain multiplier where an envelope goes, and dB, where you set how loud something is. Pan places a sound from -1 to 1. Width narrows or widens the stereo image, with a frequency below which it is mono. Mid side split turns a stereo sound into a mid and a side, and mid side join puts them back, so whatever you put between works on one alone: a reverb on the side only, say.

* Dry wet: mixes a dry sound and a wet one, each at its own level. End an effect made of several modules here, and bypassing the dry wet switches the whole effect off.
* Binaural pan: places a sound as a head hears it, the far ear a little later and duller, by an angle in degrees. Outside the head on headphones, wider and more natural on speakers; a drift lets it wander a little.
* Imager: a widener that leaves the mono sum exactly as it was, so nothing combs or goes quiet in mono, with a frequency below which it is mono.
* Phase inverter: turns the sound upside down, on both sides or one. Added to the sound it came from, it cancels it.
* DC blocker: takes out a constant offset, which you cannot hear but which eats headroom and thumps. A gentle high pass at 5 Hz to begin with.

## 5.7. Modulators

* Envelope: attack, hold, decay, sustain, release, with a gate input, three modes (gated, one-shot, looping), and a halfway input for each stage's curve. The decay and release are each timed, exponential, or timed from full: timed lasts exactly its time, exponential's time is a fall of 60 dB, and timed from full measures its time from full to nothing, so a release from half way lasts half as long, as an analog envelope's does. Its end output is a gate for one sample when the release finishes.
* Level follower: the loudness of a sound, from 0 to 1, with attack and release times.
* Macro: one of the host's 1024 macros.
* MIDI controller: one MIDI controller number, on one channel or any, from 0 to 1.
* Constant: a number given out, resting at 1. Its value is an input, so it is also a place to add modulators together, or an offset; its spread parts the left and right, to spread whatever it moves across the stereo field.
* Alternator: gives each note the next step of a sequence, in turn or at random: with two steps it is a flip-flop of notes.
* Lorenz: the Lorenz attractor's three outputs, chaotic modulation at a speed you set.
* DX7 LFO: the Yamaha DX7's LFO, one for all the voices, as the DX7 has it, with speed, delay, key sync and six waves in the DX7's own numbers. It is for a classic FM kit under the DX7's laws.

## 5.8. Logic

Comparator, flip-flop, counter, probability gate, the gates and, or, xor and their inversions (nand, nor, xnor, not), and the math module's min, max, difference, absolute value and crossfade. Gates open at 0.5 and close below 0.45, so a wavering signal does not flutter. Inputs that take a signal straight, such as a gate's, are never turned into modulations.

* Function: a formula of its input, typed as the wavetable editor's are. Use it to bend a straight line: a velocity curve, or a number that changes a hundredfold across the keyboard, as a piano's do. It can also remember, for the hardest note of a phrase or a smoothed signal.
* Map: looks its input up in a table of entries, each an in and an out. Entries at the notes of a scale make a pitch quantizer; at velocities, velocity layers; at keys, key splits.

## 5.9. Debugging

The probe reads a signal and tells you about it: its value, mean, range, peak, RMS, the note it is nearest, or its frequency, once, at an interval, or when triggered.

## 5.10. Notes

The modules in this category make notes, or change them, before they become voices. A note travels as a few signals together: a pitch, in semitones from the A at 440 Hz; a gate; a velocity; and sometimes a pressure. The gate carries the note's number: 1 for the first note, 2 for the next, and so on, and 0 when nothing is playing. A new number is a new note, so the same key played twice needs no gap, and a number held while the pitch moves is one note gliding.

### 5.10.1. MIDI notes and per input note

Every patch has a MIDI notes module, at the top of the tree above the note. It is the keys you play, with a channel for each key held, and outputs for pitch, gate, velocity and pressure. Anything you connect after it is copied once for every key held: this voicing is called per input note. So adding 4 semitones to its pitch on the way moves every key you hold up a major third, and a comparator on its pitch, multiplied into its gate, lets only the keys above a split point through. You can't delete MIDI notes, and it does nothing unless something is connected to it.

An input note is not a voice. It lasts while its key is held and has no release; voices, which ring on after the key, come after.

### 5.10.2. Playing notes from a source

The note module has four inputs, in its notes in category: pitch in, gate in, velocity in and pressure in. Connect a source's gate to the note's gate in, and that note's voices play the notes the source brings, instead of the keys. Connect its pitch and velocity too: anything left unconnected is the key's own. These connections are always plain, never modulations.

A source can be MIDI notes, through anything you put on the way to change the notes, or one of the modules below. Notes that come by cable still go through the note's release hold and the sustain pedal as keys do, and its polyphony and glide work as usual. Smart glide is off for them.

The connections into a group's note need to come from before it. A source the group itself feeds, however indirectly, is ignored, and the group goes back to the keys.

### 5.10.3. The modules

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

### 5.10.4. Timing

The arpeggiator and both sequencers play by the host's tempo, and only while a key is held. Their timing setting has two choices:

* From the first key: they start from the beginning whenever a key goes down with none held, and stop when the last key comes up.
* With the host: while the song plays, their steps are laid on the song from its start, so whenever you press a key, the notes land on the host's beats and bars. While the song is stopped, they play from the first key.

### 5.10.5. An arpeggiated pluck

Start from the pluck in chapter 3.

1. Press Ctrl+F, Insert Free, and choose arpeggiator. It arrives as Arp1.
2. Open Arp1. Hold Shift on its pitch output, go to the note's pitch in (in the note's notes in category), and release Shift. Do the same from its gate to gate in, and from its velocity to velocity in.
3. Hold a chord. The arpeggiator plays its keys one at a time, a sixteenth each, in the order you pressed them.
4. Each note's gate stays open for the arpeggiator's note length, half a second to begin with, longer than a sixteenth step. Set Arp1's note length to 0.1 seconds so each note lets go before the next.
5. Set octaves to 2, and the mode to forward and back, so it climbs over two octaves and comes back down.
6. For a rhythm, set the pattern input to 1. Then set step 2 and step 6 to 0: those places in the 16 now rest.
7. To play the chord in time with your song, set timing to with the host.

To keep a pad playing the keys underneath, put the arpeggiated part in a flow with its own voices (section 4.7) and connect the arpeggiator to that flow's note instead. The rest of the patch still plays the keys.

## 5.11. Sources begun by a trigger

The VA oscillator, wavetable oscillator, MSEG, sample and hold, classic FM kit, sampler and granular oscillator all start again on each note, as their retrigger setting says. Each can instead be started by a trigger: set its retrigger to every trigger, and it gets a trigger input. Then notes no longer restart it. Each time that input opens (rising past 0.5), it starts over as a note would start it, at that very sample: an oscillator's phase goes back to its start, an MSEG to its first point, a sample and hold takes a new value, and a sampler or granular oscillator begins its recording again. A sampler or granular oscillator set to every trigger is silent until its trigger first opens.

Connect a rhythm to the trigger and it restarts on every step; connect an envelope's end output and it starts as the envelope finishes.

A sampler started by a trigger keeps its voice going until its sample has played through (unless it loops), even after the envelopes are done. So it can play a one-shot as a note ends: a key-off click, a damper thump, a breath. For a release noise on the pluck from chapter 3:

1. The voice sum's amplitude closes at the end of the envelope, which would silence the noise, so move the envelope onto a gain. Put the cursor on the connection from the filter to the voice sum and press Ctrl+T, Insert Between, and choose gain. Set its amplitude to 0.
2. Hold Shift on the amp envelope's output, go to the gain's amplitude, release, and give the modulation a minimum of 0 and a maximum of 1. Then delete the envelope's connection to the voice sum's amplitude, and set the voice sum's amplitude back to 0.25.
3. Put the cursor on the gain and press Ctrl+E, Insert Beside, and choose sampler. It goes to the voice sum alongside the gain. Choose your release recording as its sample, set its mode to one-shot, turn key tracking off so every note plays it as recorded, and set its retrigger to every trigger.
4. Hold Shift on the amp envelope's end output, go to the sampler's trigger, and release.

Now each note plays out its pluck, and as its release finishes, the noise plays once, in full.

# 6. The wavetable editor

Press Ctrl+W anywhere in a wavetable oscillator. The editor is a dialog of two lists. Be careful to be on one: everywhere else, Ctrl+W is Lightspeed's key for closing the task, which closes the controller.

* Frames: one line per frame, each said by its brightness, peak and number of harmonics. A new oscillator's table is one frame, a sine.
* Harmonics: all 1024 harmonics of the frame the cursor is on, each with its number, amplitude and phase. Typed digits find a harmonic by its number.

Enter on a frame goes to its harmonics. Enter on a harmonic opens its amplitude and phase to type. Delete removes a frame, or silences a harmonic.

The commands, on keys and in the palette:

* Wave formula (Ctrl+F): type a formula of x, from 0 to 1 through the cycle, and the frames you choose are written sample by sample. `sin(tau * x)` is a sine.
* Harmonic formula (Ctrl+H): an amplitude formula of h, the harmonic's number, and a phase formula under it; leave the phase blank to keep the phases as they are. `1 / h` is a saw, `if(h % 2 == 1, 1 / h, 0)` a square.
* Both dialogs end with a first and last frame, which start at the frame under the cursor, and have a list of snippets beside the box: ready-made formulas, found by typed letters, which Enter puts in the box. Alt+S jumps to the snippets. A last frame past the end of the table makes it longer, up to 1024 frames.
* Sort frames (Ctrl+T): by brightness, level, peak, crest, number of harmonics, highest harmonic, odd share, first harmonic, or a formula, least first or, with Greatest first checked, greatest.
* Resample patch (Ctrl+R): plays the whole patch, effects included, holding one key, and cuts the result into frames, a cycle to each, as Serum does. Length is in minims with Tempo sync checked, 2 being Serum's bar, or in seconds without it. Frames starts at 256. Pre-roll seconds lets the patch run in silence before the key goes down, so a chorus or anything else running freely is met partway; type a range such as 2-8 and a length is drawn at random from it, and said. Normalize brings the whole table to full scale by one gain, keeping its frames' levels against one another as Serum's own resampled tables do; you can choose each frame instead, bringing every frame to its own peak as Au5 does, or off. Each resample draws its unison's random phases afresh, as Serum does, so doing it again on its own result is fair game: every pass adds something new. The dialog remembers your choices while the controller is open.
* Hear frame (Ctrl+P): moves the oscillator to the frame under the cursor and plays C 3 for a moment, so you can hear it.
* Duplicate frame (Ctrl+D), move frame earlier and later (Ctrl+Up and Ctrl+Down), frame count (Ctrl+L), normalize (Ctrl+N) and normalize each frame (Ctrl+Shift+N), undo (Ctrl+Z, the last 32 changes), rename (F2).
* Flatten, from the palette: takes out a tilt in the spectrum, such as one that creeps in when a table is resampled over and over. It asks a slope in dB an octave (-6 to begin with), an amount from 0 to 1, a width in octaves, and whether to change this frame only.
* Open and save (Ctrl+O and Ctrl+S): wavetables are WAV files that other synthesizers read. Open also takes Surge's .wt files.
* Cut a recording into frames, from the palette: a file and then its pitch, left blank to find it, and the most frames to make. Whatever repeats at a steady rate becomes a table played at that rate with key tracking off.

Formulas may use `+ - * / % ^`, comparisons, `and`, `or`, `not`, `if(test, then, otherwise)`, and the usual functions: sin, cos, tanh, exp, ln, log2, sqrt, abs, floor, min, max, clamp, lerp, db and more. `frame`, `frames` and `z` (0 at the first frame made, 1 at the last) let one formula write a range of frames that change along the way. `a`, `p`, `w`, `amp(h)`, `phase(h)` and `wave(x)` read the table as it is, so a formula can change what is there rather than replace it. F1 in a formula's box reads a summary. The formulas you type are remembered while the controller is open, so a slip doesn't cost you a long one.

# 7. Instruments built from parts

These modules model what an instrument is made of, and you wire them as the instrument is built. Every number is physical: a hardness in hertz, a decay in seconds to fall 60 dB, a place along a string from 0 to 1.

## 7.1. The parts

* Mallet (oscillators): one blow for each note, a pulse as long as the mallet is in touch with what it strikes. Hardness is in hertz: 200 is soft felt, 1000 rubber, 5000 wood, and the blow drives what it strikes fully up to about half that frequency. Louder notes are struck harder and brighter by the dynamics (in dB) and stiffening (in octaves) inputs. There is a noise share, a bounce time and bounciness for a mallet left to fall, and a trigger gate that strikes too.
* Resonator (filters): a part of an instrument as its modes. Its kind is a bar, a tine (a bar held at one end, an electric piano's), a membrane (a drum skin), a plate, a string, a closed tube, or a formula of n, the mode's number, that says where the modes are. Decay and top decay in seconds; strike point and pickup point from 0 to 1 along the part, which drive and hear each mode by how far it moves there, so a string struck a seventh of the way along has no seventh partial; a damper that comes down with the key, with its own decay and point. With key tracking off it is a body at a fixed frequency: put one after the voice sum for a soundboard every note shares.
* String (filters): a Karplus-Strong string made stiff, with decay, top decay, inharmonicity, strike point and pickup point (0 for none), and a unison of up to 8 strings a detune apart, as a piano has three.
* Pickup (distortion): an electric piano's pickup. Distance is how far off it is (nearer bends the sound more, into a bark of harmonics), offset how far to one side the sound rests: at 0 the note comes out an octave up, like a bell.
* Tube (filters): a clarinet's or a flute's bore. Its mouth setting is closed (odd harmonics) or open (every harmonic); its decay says how readily it speaks and its bell how bright it is. It has two outputs: audio, the sound at the bell, and back, what returns to the mouth.
* Breath (oscillators): a reed or a jet. It blows while the key is held at its pressure, starting and stopping over 15 ms as a tongue does. A reed plays from a pressure of about 0.5 and overblows past 1.5; a jet speaks from 0.6 and chokes from 0.9, and its jet input, the travel share, picks the register: 0.3 plays the octave.
* Bow (oscillators): velocity and force. A bow sings at about a half of each; slower whistles on a harmonic, faster slips and falls silent.

## 7.2. Wiring them

Struck and plucked instruments are one-way chains and need no envelope, because a string or a resonator holds its voice while it rings on after the key:

* Mallet into resonator into voice sum: a marimba, a bell, a drum.
* Mallet into string into voice sum, with a resonator body after the voice sum: a piano in outline.
* Mallet into resonator (tine) into pickup into voice sum: an electric piano.

Blown and bowed instruments push back, so they are a loop of two modules:

* Breath audio into tube audio, tube audio into voice sum, and the tube's back output into the breath's back input. That last connection closes a cycle and is made delayed by itself.
* Bow audio into string audio, string audio into voice sum, and the string's output into the bow's string input.

Blow or bow too hard and the instrument does what a real one does: it overblows, squeals or chokes. Finding where the limits are is part of the point.

Example patches ship with the repository: marimba, electric piano, clarinet, flute and bowed string.

# 8. Flows

A flow is a patch within your patch, played as one module. Its modules are inside it; outside, you only see its controls, each named, ranged and described by whoever made it, sorted into categories of its own. A whole synthesizer behind its own panel is a flow, and so is a single knob that does the work of ten. Flows are saved as .calmflow files, so you can carry one from patch to patch.

A flow costs exactly what its modules cost, and plays exactly as they would without it: it is a way of organising, not a box that changes the sound.

## 8.1. Inserting a flow

Every insert dialog (Ctrl+T, Ctrl+B, Ctrl+E, Ctrl+F) has a Flow button beside From a patch, and so does Replace (Ctrl+R). The button goes straight to the file browser; choose a .calmflow file, and the flow is joined where the insert says, just like a module:

* Between two modules, the sound goes in through the flow's sound inputs and out through its outputs.
* Before an input, what came into it goes through the flow; before a parameter, the flow's outputs modulate it.
* Beside a module, the flow's outputs go wherever that module's go.
* Free, nothing is connected.
* Replace puts the flow in place of the module under the cursor: what came into the module goes into the flow, and where the module's outputs went, the flow's now go.

A flow with no outputs of its own, such as a whole synthesizer, plays straight into the voice sum, so insert it beside something or free; between and before are refused. A flow that is an effect after the voices, like an ensemble, goes between the voice sum and whatever it fed, so you don't hear the voices both through it and past it.

Every flow you have saved or inserted is listed under My flows, last in each insert dialog's list, newest first. Enter inserts one; Alt+Space says its path; Delete takes it off the list. A flow is always read fresh from its file, so you get the file as it is now. If the file has gone, the entry is removed and you're told why.

## 8.2. Playing a flow

A flow sits in the tree as one module. Press right arrow on it to find its controls, in their categories, categories within categories, laid out as the maker arranged them. Inside a category, a label that begins with the category's name is said without it: the Minimoog's filter cutoff, under Filter, is just "cutoff".

A control works exactly like any other line of the tree: Enter to set it, Ctrl+Up and Ctrl+Down to nudge it, Shift to connect to it, Delete on its connections, right arrow through them. Seen from outside, a connection to a control names the flow and the label, so an LFO on the Minimoog's cutoff says "Minimoog filter cutoff".

* A number: "cutoff 5". It stays within its range however hard you modulate it, like a real knob at its stop.
* A choice: "shape saw". Enter offers the options; a nudge steps to the next. Switching fades over 5 ms, so it doesn't click.
* Sound in and out: the flow's way in and out for sound, said by their labels: "osc in", "bass out".
* A wavetable: "wave saw". Enter offers the flow's tables by name, then custom, which asks for a file of your own. Ctrl+W edits the table. A new table can click on a held note.
* Exposed: a line of a module inside the flow, shown as it is, by the control's label. It may be one input, one setting, or a whole module, an MSEG with all its points, say.

Alt+Space on a control reads its description, and the maker can have it work out the natural units for you: a panel's knob from 0 to 10 tells you what it is in hertz at the value it's on right now. This is the one place in CalmSynth where a number may not be in natural units, because the knob is the instrument's own; the description gives the real value beside it.

Some controls only show while a choice is set a certain way: an oscillator's pulse width, say, only while its shape is a pulse. A hidden control keeps its value and connections; it is only left out of the tree while it does nothing.

A choice that nothing hears costs nothing. A flow with ten filters behind one choice plays only the one you've chosen, as long as the flow plays for all voices, so switch freely. (A choice that changes per voice, from a voice's own modulator, runs every option.)

## 8.3. Opening a flow

Open flow, in the palette, opens the flow under the cursor as a tree of its own, after the instances' trees: "Minimoog in Bass". Its roots are the modules inside, which you edit like any others; Insert free there puts the new module into the flow. After the modules come the flow's own settings: its description, version, file and voicing. Close flow takes the tree away and returns you to the instance. Any edit you make in a flow's tree shows in the instance's, and the other way round.

Flow information, in the palette, reads the flow's name, description, version, file, voicing, and how many controls it has, for the flow under the cursor, or the one you have open.

## 8.4. A flow's voicing

A flow has a voicing setting of its own, found when you open it:

* As its modules: the default. Every module inside plays as its own voicing says.
* All voices: everything inside plays once for the whole patch, whatever its own voicing says, including anything you add later. This is for effects: make a chain of effects a flow, set it to all voices, and it is heard once after the voices. Set it back to as its modules, and each module goes back to the voicing it had.
* Its own voices: the flow gets voices of its own, with a note module inside it, and its own polyphony, glide and so on, so one part of a patch can be mono while another is poly.

A module that is per voice by nature, like the instrument kit, can't be inside a flow for all voices.

## 8.5. Making your own

Make flow, in the palette, offers the modules of the tree as a checklist, the one under the cursor already checked: Space checks one, Shift+Space checks it and everything that feeds it, Enter makes the flow. It arrives as flow1, playing exactly as before; F2 renames it.

A new flow has no controls, so nothing of it shows outside. Open it and insert controls, from the Flows category of the insert dialog. A control is a module like any other: insert one before a cutoff and the cutoff is now on the flow's panel. Its settings say what it is:

* Type: number, choice, sound in, out, exposed, wavetable, or section.
* Label: what it's called outside; the module's own name if left empty.
* Category: where it sits outside. Separate categories within categories with commas: "Oscillators, Oscillator 2".
* Description: read on Alt+Space. A formula in braces is worked out each time: {value} is the control's own value, and every other control of the flow is there by its label in lower case, with underscores for spaces: "From 0 to 10, each step an octave: at {value}, {100 * 2 ^ value} Hz."
* Shown by and shown on: the label of a choice control in the same flow, and the options, separated by commas, during which this control is shown. Leave them empty to always show it.
* For a number: its unit (none, Hz, seconds, milliseconds, semitones, dB, cycles, octaves, or times), and its lowest and highest.
* For a choice: its options, separated by commas, up to 16. A choice gives out the number of the option chosen, and a level for each option, 1 while it's chosen and 0 otherwise: multiply each option's modules by its level, through a gain's amplitude, and you have a switch between whole arrangements of modules.
* For an exposed control: the module it shows, and the part, an input or setting by name, or empty for the whole module.
* For a wavetable control: the wavetable oscillator it chooses for, how many tables it holds (1 to 16), and each table, loaded from a file.
* A section is a category's own line: its description is read on Alt+Space on the category, and its shown by and shown on hide the whole category at once.
* For numbers, choices and wavetables, how Randomize treats it (chapter 9): whether it is randomized at all, and for a number, the range it's drawn from and whether evenly or around a middle.

Save flow writes the flow under the cursor to a .calmflow file, with everything inside it. What connected it to the rest of the patch stays behind. The flow remembers the file, and it joins My flows.

Every patch keeps its own copy of each flow it uses, so changing a flow file changes no patch until you ask. Update flow reads the file again into the flow under the cursor. Each control found again by its label keeps its value and everything connected to it from outside; you're told the versions, and which controls are new or gone: "Lead from version 1 to 2. New: drive. Gone: tone." The version is a setting of the flow, for you to count up as you change it.

Dissolve flow takes the modules out of the flow and deletes the flow. The sound does not change.

Deleting a flow deletes everything inside it; duplicating one copies it all, modulations from outside included; muting it mutes everything inside; soloing it solos what it sends out.

## 8.6. The morph

The morph, in the Flows category, moves many things with one position. Each target holds a value for each of up to 8 snapshots, spread evenly from the position's 0 to its 1, and the morph glides between them as the position moves. Modulate the position and the whole set sweeps at once: a growl knob that moves a filter, a drive and a warp, each along its own path.

Connect a target to a parameter and it takes that parameter over, in the parameter's own units: every snapshot starts at where the parameter was, and the parameter itself goes to 0, so nothing changes until you change a snapshot. Frequencies and times move in equal ratios (from 100 Hz to 1600 Hz, a quarter of the way is 200 Hz), everything else in a straight line; the target's space setting chooses. One target connected to two parameters moves both alike.

## 8.7. Flows in the host

Each control of a flow takes a parameter in the host, named for the flow and the label: "Minimoog filter cutoff". A choice is shown and set by its options' names. So a flow's panel is automatable in REAPER like a plugin's own. The modules inside a flow take no parameters of their own: they are the flow's design. If you want one automated, give it a control. Flows within flows show only the outermost flow's controls.

## 8.8. The factory flows

The factory library has a flows folder of synthesizers, each played as one module behind its own panel. The classics keep their panels' numbers (0 to 10, for most knobs) and sections, in panel order, and every description says what the number means in hertz, seconds or decibels. Polyphony and glide are the patch's, and each flow's description says how many voices the original had, or how to set the patch where it matters.

* Minimoog Model D: three oscillators, the mixer with noise, the ladder filter and its contour, the loudness contour, and the mod wheel's mix of oscillator 3 and noise, knob for knob.
* DX7: six operators, all 32 algorithms, the envelopes, keyboard scaling, pitch envelope and LFO, every parameter in the DX7's own names and its 0 to 99. Import DX7 sysex, in the palette, loads the first voice of a .syx file, a single voice or a bank of 32, as a patch on this flow; Ctrl+Right bracket and Ctrl+Left bracket then step through the file's voices, saying each name, and on to the next file in the folder.
* Juno-106: the DCO with saw, pulse and PWM, sub and noise, the four-place high pass, the filter, envelope and VCA, and the chorus, I, II, or both.
* Prophet-5: two oscillators with sync, Poly-Mod, the wheel's modulation, and the filter and amp envelopes.
* MS-20: its two screaming filters in series, high pass then low pass, with its two envelopes and modulation generator. Monophonic: the patch is set to mono, and its portamento is the patch's glide.
* TB-303: saw or square into the diode filter, with env mod, decay and accent; a note at velocity 108 or above is accented, and the description says how to set the patch's glide for its slide.
* OB-Xa: two oscillators, a 12 or 24 dB filter, voice detune, and the LFO with its wheel depth.
* Jupiter-8: two VCOs with sync and cross mod, the high pass, a 12 or 24 dB filter, and two envelopes with key follow.
* CS-80: two whole channels a voice, touch response from velocity and aftertouch, the sub oscillator, keyboard scaling, chorus or tremolo, and the ring modulator.
* ARP Odyssey: sample and hold, ring modulation, two VCOs with sync, and both filter revisions, the two-pole and the four-pole.
* SH-101: one VCO with its sub types, the filter, the modulator, and the envelope's three trigger modes. The description says how to set the patch for its portamento.
* Kruudster: Xenobioz's Kruudster, rebuilt and measured against the original: oscillators, its A-B and AB-C sections, ten filter modes, envelopes, LFOs, randomizer, step modulator, arpeggiator and delays, in its own names and ranges. It is big; a sound made with it plays far lighter once what its switches leave silent is out of the way.
* Crio: Solcito Musica's Crio 2.0, rebuilt with its maker's leave: three voices of sine, saw, square, pulse, FM and ring modulation, noise, a sub, a curved envelope, a state-variable or comb filter, an LFO that can step onto a scale, slide, and an amp with limiter, saturation and boost. Monophonic: play it in a mono patch with no glide, as its own slide glides.
* RMPx: Ian Webster's RMPx, two layers, each with its own key range and phrase arpeggiator: a unison oscillator with noise, vibrato, filters, echo, phaser and ensemble, and a plucked string phase-modulating an oscillator, then reverb. It is heavy on the processor.

Sounds made with each are in the factory patches, in patches\flows, a folder to each, including the factory banks of Kruudster, Crio and RMPx, converted.

# 9. Randomize

Randomize moves a module, a flow, or your whole patch part of the way towards values drawn at random, listens to the result, and only keeps it if it's safe to hear. It's for when you're stuck, or for finding a sound you'd never have dialled in.

## 9.1. Rolling

* Alt+R, Randomize, rolls what's under the cursor: a module, from its line or anything inside it; a modulation, from its connection; a flow, from its own line; a category of a flow, from the category; a flow's control, the category it's in.
* Ctrl+Alt+R, Randomize whole, rolls the whole flow you're in or have open, and the whole patch anywhere else.
* Randomize patch, in the palette, rolls the whole patch from anywhere.
* Add Shift to roll fully: Alt+Shift+R is Randomize fully, Ctrl+Alt+Shift+R Randomize whole fully, and the palette has Randomize patch fully.

You'll hear "Randomized VA1.", "Randomized Filter.", or "Randomized patch." once it's done. Rolling the patch rolls every module and modulation of the patch itself, and each flow by its controls; modules inside a flow are left to the controls their maker chose. The note, the voice sum, the output, and probes are never rolled.

Frequencies and times are drawn in equal ratios, so a cutoff is as likely to land in the bottom octaves as the top one. Levels are drawn from -36 to 12 dB, not from silence. Settings that cost processor rather than change the sound (oversampling, quality), and counts that reshape a module (unison voices, operators, points), are left alone, and so is anything that would cost you a connection.

## 9.2. The amount

Set randomize amount, in the palette, takes a number from 0 to 1: how far each value moves towards the one drawn. 0.3 to begin with, and remembered. A little moves a sound a little; 1 rolls it afresh, which is what Shift does. A choice or a switch changes with a chance of the amount.

## 9.3. Pins

Alt+P, Pin, pins or unpins what's on the line, so Randomize leaves it alone: a module, from its own line; any input or setting Randomize rolls; a modulation, from its connection; or a flow's control. You hear "Pinned." or "Unpinned.", and the line ends ", pinned". On a line Randomize never touches, you hear "Randomize leaves this as it is."

Every oscillator's pitch and key tracking start pinned, and so do those of the kits and the tuned resonators (string, tube, comb, resonator, static phaser), so a roll changes the sound but keeps it in key. Unpin them if you want it to wander. A filter's key tracking and an effect's pitch shift are not pinned. Pins are saved with the patch.

## 9.4. Heard before it's kept

Each roll is played before it's kept: middle C at velocity 0.8, held a second and heard for a second after. It's thrown away and drawn again if:

* it's far too loud: past -8 LUFS, and more than a dB louder than the patch was;
* it's silent, or more than 24 dB quieter than the patch was, unless the patch was silent to start with;
* it breaks, giving out something that isn't a number.

After 12 tries it gives up and leaves the patch as it was, saying why: "Every one of 12 rolls was silent; the patch is as it was", or "None of 12 rolls was safe to hear". Struck sounds like gongs and cymbals are the usual cause of the first. Meanwhile, you can keep playing and editing; your edits are kept.

Allow silent randomize, in the palette, turns on keeping rolls that come out silent or very quiet: "Silent rolls allowed." Choose it again to refuse them: "Silent rolls refused." It is remembered. A roll far too loud is never kept.

Since the check only plays middle C, a patch that's silent there (a drum kit mapped to other keys, say) counts as silent already, and its rolls are not held to being heard.

## 9.5. Undo

Undo randomize, in the palette, puts back everything the last roll moved, and keeps every edit you've made since. Only the last roll can be undone, and loading a patch forgets it.

# 10. The factory library

CalmSynth comes with a library of over a thousand patches, fourteen flows and a set of wavetables, made to drop straight into a mix. Every patch is made for a producer to play as it is or start from:

* At most four macros, each a named gesture such as "bark" or "space", with macro 1 the patch's main one. A macro at 0 is the patch as designed, and every point of its travel is usable.
* Matched in loudness, about -16 LUFS for a short phrase, with the peaks well under full scale, so stepping from patch to patch (Ctrl+Right bracket) does not jump.
* Reverb and delay kept modest, with their amount on a macro, so a patch is dry enough to mix and still sounds finished while you browse.
* Named for the sound, as "Warm Saw Pad"; the folder says what kind of sound it is. A file's name ends with its author's tag: CL for Claude, CC for CalmComputers, and the tags of the sound designers whose banks were converted.
* Each patch carries its own wavetables, so it never depends on a file being somewhere else.

## 10.1. The categories

* Bass, drum, FX, key, lead, pad and pluck: the everyday sounds, from an acid line and an 808 kit to a grand piano, a hoover and a choir pad.
* Physical: instruments built from the parts of chapter 7, a clarinet, a flute, a kalimba, a marimba and more, often beside the same instrument on a kit, so you can see how to go deeper.
* Modern 808s and dubstep essentials: two expansions built from studies of hundreds of commercial presets. Clicks, dispersion and saturation for the 808s; wobbles, growls, formants and resampled tables for the dubstep pack.
* The StaticMaster expansion: sixteen more, from a bouzouki to a big EDM stab.
* Flows: sounds made with the factory flows (chapter 8), a folder to each. Three patches each for the analog classics, and the converted factory banks of Kruudster, Crio and RMPx, which keep their own plugins' levels rather than the library's.

## 10.2. The tutorials

There are 138 tutorials, and between them they build 558 of the library's patches. If you have ever tried to learn sound design from a video where the steps happen on screen and nobody says them, these are the opposite. A tutorial leaves nothing out, because its steps are the very commands that make its patch, and a test replays every one against the shipped file, so a tutorial can never drift from its sound.

Each one:

* Starts from a new patch and builds one or two ideas that work musically on their own: a falling filter envelope, a pitch envelope on a sine, the ratio that makes a tine ring.
* Says why as well as what, in the terms of this manual: what the 303's diode ladder does that a Moog's doesn't, why an envelope's decay is exponential, where the accent goes.
* Shows each step as a block of `calmsynth` commands, which you can follow in the controller or paste into the command line (chapter 11).
* Ends with a family: three to five variations, each its own patch, made by moving a macro or changing one thing. Acid Bass, for example, ends with Acid Square, Acid Distorted and Acid Sub.

The tutorials sit beside the patches, in a folder for each category, as plain text files a screen reader reads from top to bottom. The categories with tutorials are bass, drum, FX, key, lead, pad, physical, pluck, modern 808s and dubstep essentials; the flow banks and the StaticMaster expansion have none.

# 11. Rendering, measuring and the command line

Ctrl+Shift+R renders the patch to a WAV file: it asks a note (the last one you rendered, C 3 the first time) and how many seconds it is held, then where the file goes, and plays the patch away from the host until it is silent, or for 30 seconds after the key comes up if it never is. You can keep playing while it works.

## 11.1. Measuring

The Analysis category of the command palette measures the patch and tells you about it in words. Each opens its report as a tree you can explore, and you can save reports and open them again later. You can keep playing and editing while one runs.

* Analyze: level, envelope, pitch, harmonics and spectrum of a note you choose.
* Partials: each sinusoid in the sound, followed through time.
* Movement: how the level, brightness, pitch and each part of the spectrum move, how far and how fast.
* Tap: on an input or an output, what that port hears, note by note, without touching the patch.
* Compare with a recording: where and when your patch and a recording would be heard to differ. Differ two recordings does the same for two files.
* Show report opens the last report again, and Open report reads one you saved.

Measuring and fitting use the command line, which the controller finds by itself; if it can't, point it there with Set command line.

## 11.2. Fitting

The fitter turns the numbers you choose until the patch sounds as close as it can to a recording. Ctrl+Space on a parameter, a modulation, a setting or a wavetable chooses it for fitting, with its range and how sure you are of where it should be. Ctrl+A sets the fit up: add one or more recordings as targets, each with its note, and how many minutes to search. While it runs it tells you how close it has got, and plays you the best so far. When it finishes, you can keep what it found or discard it.

## 11.3. Importing

All of these are in the palette's Patch category.

Import Serum preset makes a CalmSynth patch from a Serum 1 preset and loads it. Many come out close. What the import had to stand in for or leave out, including which features aren't made yet, isn't read out after it loads: it becomes the patch's description, so it's waiting at the end of Instance information (Ctrl+I) whenever you want it. Parts the preset's designer set up and then switched off come in muted or bypassed, ready for you to turn on in the tree. Save the result wherever you like.

Import DX7 sysex reads a .syx file, a single voice or a whole bank of 32, and loads its first voice onto the DX7 flow (chapter 8), saying the voice's name. Every number of the voice is set on the flow's controls, so it plays by the DX7's own rules, with nothing stood in for. Ctrl+Right bracket and Ctrl+Left bracket then step through the bank's voices, saying each name, and on into the next file in the folder, where you'll hear the file's name before the voice's. The report becomes the description here too; it mentions that the mod wheel's and aftertouch's ranges are the flow's own, since a DX7 keeps those outside its voices.

Import MIDI clip, on a polyphonic sequencer, fills it with a MIDI file's notes (section 5.10.3).

## 11.4. The command line

The command line, `calmsynth.exe`, does everything the controller does on a patch file or on a live instance through the controller, and more: it renders notes or MIDI files offline, plays notes on a live instance, and measures a WAV (level, envelope, pitch, harmonics, spectrum) or compares the patch against a target recording. It is written so that an AI assistant can build and voice sounds with you; `calmsynth help` lists its commands.

A few of the more recent tricks:

* MIDI files bring every controller along with the notes and the sustain pedal: the mod wheel, the pitch wheel, aftertouch and poly aftertouch, so a render hears them all.
* `import` takes Serum presets and DX7 sysex, a whole bank at once, a patch for each voice.
* `clip` fills a polyphonic sequencer from a MIDI file, and `description` sets the patch's description.
* `randomize`, `pin` and `unpin` do what Randomize does in the controller (chapter 9).
* `table history` reads what a wavetable remembers of how it was made: the detune of a unison it was resampled through, how many passes it has been through, and how its harmonics wobble from frame to frame. Give it another table with `--against` and it says how far apart their wobbles are, which helps when matching a resampled growl.
