CalmSynth Alpha
User Manual

Last updated 2026-10-12 by Claude, from Rory A. Michie's manual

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
* Physical modeling support capable of simulating a clarinet, flute, marimba, bell, bowed string and many more. Create your own instruments (including those which cannot exist) or mix and match these with more conventional oscillators just for fun!
* Incredibly large number of filters, including lowpass, bandpass and highpass in several flavours, ladder filters and analog emulations, combs and dispersers, phasers, vowels, and screaming, self-distorting oddities.
* Distortion: soft and hard clipping, wavefolding, a lopsided shaper, a dozen more shapes from tube to tape, a bit crusher, and a pickup. They include built-in oversampling for maximum quality.
* Some effects (read: a lot of effects). What? We just can't help ourselves! Reverbs, granular effects, a vocoder, chorus, compressors, a multi-tap delay, and more. Use them in whatever order and configuration you like, thanks to the synth's modular architecture.
* Mixing: gain, pan, and width, mid/side processing, plus polarity invert and other niceties.
* The first accessible synth to support...modulation? You'd be surprised (or perhaps you already know) how close to true this is. Any output can modulate any parameter: oscillators, envelopes, an envelope follower, even a Lorenz attractor if you're feeling chaotic. Spruce things up with surgical editing tools like the first fully-accessible MSEG.
* Tempo sync on anything with a rate or a time.
* Logic modules for when you want your patch to make decisions: comparators, flip-flops, counters, probability gates, and/or/xor, min and max, and crossfades. Build a sequencer, or a patch that never plays the same thing twice.
* A probe: audio in, info out, straight to your screen reader. Adjust its mode to taste - it can do a lot, from a simple readout to dB and range.
* Wavetable editor, with helpful bonuses like turning a recording into a wavetable. Read and adjust each harmonic of each frame, or use a formula for bulk edits.
* Patches saved as readable text files, and rendered to WAV straight from the controller; wavetables saved as WAV files other synthesizers read. Load patches in all at once, or select chains of modules from a patch and slot them into your current one without overriding the whole thing.
* Measuring tools that tell you about a sound in words: its level, pitch, partials and movement, or how it differs from a recording. A fitter turns the parameters you choose until your patch comes as close as it can to a recording.
* Serum 1 presets imported as CalmSynth patches.
* A command line, `calmsynth`, that does everything the controller does on a patch file or a live instance, renders, plays, and measures sound, written for working with an AI assistant.

# 2. Getting Started
By this point, you should have installed the CalmSynth controller in Lightspeed. CalmSynth.clap should be placed wherever you store your CLAP plugins, which on Windows is here by default:

C:\Program Files\Common Files\CLAP

This chapter will explain the basics of the user interface. If you are not familiar with modular synths, don't worry - the next one includes a small tutorial.

Once you open the CalmSynth controller, instances of the plugin will connect to it automatically. If you accidentally close it or open instances before the controller is active, fear not: CalmSynth instances are rather hardy, and will repeatedly try connecting until they find a controller. If their connection is severed, they will go back to retrying.

Note that you can use CalmSynth without a controller connected, but it's not usually recommended. If you need to play live or use a project and you don't have Lightspeed, then automation and such will still function properly.

## 2.1. Instances and the tree

Pressing Tab moves between instances, and pressing F3 renames an instance. Use Ctrl+S to save a patch, Ctrl+O to load one, Ctrl+N to initialize, and Ctrl+Shift+R to render the patch as a WAV file. Ctrl+I reads information about the instance: its host and thread pool, its processing load, how many voices are sounding, memory, sample rate and block size, latency, and the macros that are not at zero.

Your modules are in a tree view. Each module has a spot on the root level. The tree is sorted so that connected modules sit near one another: sound flows downward, and a module's modulators sit directly above it.

If you hear a bracketed number after something, it means there are items inside; press right arrow to open it. On a module, this shows its parameters and ports. Some modules also have submodules, such as the operators of the FM kit or the points of an MSEG, and right arrow opens those up too.

Initializing loads your init patch: the one every new instance starts with. To make your current patch the init patch, choose Set as init patch from the command palette; Reset init patch goes back to the default, a wavetable sine. Initializing keeps the instance's name and velocity add, and asks first if you have changes you haven't saved, as there is no undo.

F5 mutes the module under the cursor and F6 solos it; Shift+F5 and Shift+F6 unmute and unsolo everything.

Above the modules sits one line that belongs to the instance rather than the patch: MIDI velocity add, which adds a number from -127 to 127 to the velocity of every note the host plays before the patch hears it. It is for testing a sound at velocities a virtual keyboard cannot give, and is not saved with the patch. Below the modules is the polyphony, described in chapter 4.

## 2.2. Parameters and connections

Pressing Alt+Space on a module or parameter reads its description. Pressing Enter on a parameter allows you to change its value precisely. Pressing Ctrl+Up or Ctrl+Down nudges a parameter's value.

If a port or parameter has a bracketed number, it means something is connected to it. The tree of modules is effectively endless because you can press right arrow to jump "through" a connection.

To sever a connection or delete a module, press Delete. The graph will be reconstituted automatically for you.

For example: you have osc into filter into voice sum. If you delete filter, which lies between osc and voice sum, the two remaining modules will be connected so that osc is not lonely.

To create a new connection, hold down Shift on the starting port. Then navigate, using multiletter navigation or with the arrow keys, to the target point, and release Shift.

If it is a direct audio connection (voltage), you will immediately hear the number of connections to the input port increase by 1. Or, if the input port is a parameter, you will be placed in a dialog box where you can set the depth of the modulation.

If you want to modify the depth of modulations later, you can press Enter on a connection. The dialog has the minimum and maximum the modulation reaches, in the parameter's own units, and whether it adds to the parameter or multiplies it.

A connection that would close a loop is made "delayed": one sample of latency, which is what makes feedback possible. You will hear the word delayed after it. Modules in a loop are worked one sample at a time, which costs more than the rest of the patch, so a loop is a thing to build on purpose.

## 2.3. Inserting modules

There are a few ways to insert new modules, each serving slightly different functions. They are accessible from the command palette or with shortcuts:
* Insert Before (Ctrl+B) is used when the cursor is on an input port i. Connections to i are rerouted through the new module.
* Insert Between (Ctrl+T) is similar, but is used on a connection rather than a whole input port. The sister connections will be unaffected.
* Insert Beside (Ctrl+E) is used to create sister modules. Place your cursor on a module m; the new module is connected to wherever m's outputs go. None of m's modulations are copied, so you always know what you're getting; for a full copy, use Duplicate.
* Insert Free (Ctrl+F) creates a module with no connections at all. It often initializes them with different starting settings, like giving oscillators frequencies and turning off their key tracking - preparing them to be used to modulate other things, rather than output as sound.

Each of these opens a list of module kinds, grouped by category, which typed letters search. Some entries are shortcuts to a kind with a setting already chosen: "saw" is the VA oscillator with its shape set to saw, "low pass" the state-variable filter with that response.

Ctrl+R replaces the module under the cursor with another kind, keeping its name and whatever connections the new kind has ports for. Ctrl+C duplicates a module, with its settings and every connection to and from it, modulations included. Finally, F2 renames a module.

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

The last lines of the tree belong to the patch as a whole.

* Polyphony: so many voices, from 2 to 64; mono with glide; or mono retriggering. Mono with glide keeps a stack of the keys held and slides between them; retriggering starts each note afresh.
* Glide: by time, in seconds, or by rate, in semitones per second.
* Notes held: how many notes a poly patch holds at once, or all. A note beyond the limit releases the one held longest, which rings out through its envelopes.
* Release hold: how long, in milliseconds, every key's release is held back before the patch hears it, so that a chord played soon after can take over the notes.
* Smart glide: off, retargeting, or nearest, with a chord window in milliseconds. With it on, a chord played within the window glides from the voices of the chord before.

* Old notes: ring out or fade out. When a note begins, the notes before it either ring on through their release, or fade out quickly. Mono patches fade by default, poly patches ring.
* Spares: extra voices, from 1 to 32, for old notes to ring or fade out in, so they don't steal voices from the notes you're playing.
* Fade time: how long a faded note takes to go, in milliseconds.

The note module, at the top of every patch, gives out what you play: velocity, gate, key, pitch, the sustain pedal, the mod wheel, the pitch wheel, aftertouch and poly aftertouch, a random number, and the note's order among those held. Its settings include the bend range, how far the pitch wheel bends every note (2 semitones to begin with), and where the mod wheel starts until you move it. For any other MIDI controller, insert a MIDI controller module.

Macros are modules of their own, under modulators: a macro module reads one of the 1024 macros the host can automate, and you connect it where you want. A macro runs from 0 to 1, or from -1 to 1 if you set its range that way, and you can set its value from the controller with Enter on the macro's value line. Automation in the host reaches macros only; everything else lives in the patch.

# 5. Modules

Every module is described in full on Alt+Space, with every input, output and setting. This chapter is the short version, by category.

Any module with a rate or a time in hertz, seconds or milliseconds has a tempo sync setting. With it on, the module follows the host's tempo, taking 120 BPM as what its numbers say: at 120 BPM a 2 Hz LFO is a quarter note, and at 60 it slows to half that speed.

## 5.1. Oscillators

* VA oscillator: sine, triangle, saw, or square, with aliasing corrected. Pitch in semitones from the note, or with key tracking at 0 a frequency in hertz, which is how it serves as an LFO. Its edge smoothing is on for sound and off for modulation, where a saw should be a clean ramp; Insert Free turns it off for you.
* Wavetable oscillator: plays a table of frames, each a cycle kept as harmonics. Ctrl+W opens its editor, chapter 6.
  * Frame position, moved smoothly between frames by default, or at audio rate, or stepped.
  * Up to 16 unison copies with detune, blend and spread, with a choice of laws for how the copies are spaced in pitch and how loud they are. Warp spread and frame spread give each copy a different warp or frame.
  * Phase warps: sync, formant, quantize, bend, squeeze, pulse width, half curves, midpoint, mirror, front pulse, steps, flip, three more syncs, and remap, where you draw the curve the phase is read through as you would an MSEG.
  * Spectral warps: vocode, formant scale, harmonic stretch and more.
  * Copy FM: one wavetable oscillator's unison copies into another's, each copy of one modulating the matching copy of the other, as Serum's FM does under unison.
* Sampler: plays a WAV, FLAC, MP3, Vorbis or Opus file at its root key, one-shot or looped, with start, end, loop and crossfade points that can move while it plays, unison, and a random start.
* MSEG: a wave drawn as points, each with a start level, a length in seconds and a curve, which can be a formula. With key tracking on, a second of the drawing is one cycle of the note, so a loop whose lengths add up to one second is in tune. With key tracking off it is an LFO, or in oneshot mode an envelope; its ended output opens once a oneshot has played through. Ctrl+L splits a point, Delete removes one. Like the VA oscillator, it has edge smoothing.
* Noise: white, pink or brown, in stereo or the same both sides.
* Sample and hold: a random value, or its input, taken at a rate, with the oscillators' pitch and retrigger controls.
* Mallet, breath and bow: the exciters of the physical modelling parts, chapter 7.

## 5.2. Kits

* Instrument kit: an acoustic instrument in one module, starting as a piano, marimba, clarinet, flute, pan flute or bowed string. Any exciter (hammers, a pluck, a bow, a reed, a jet of air) acts on any part (strings, a bar, a tine, a membrane, a plate, a bore), with a soundboard every note shares. Anything that changes over the keyboard is a pair of inputs, one for the bass end and one for the treble. Its voice and body outputs let you process each note on its own, or the soundboard alone.
* Classic FM kit: as many operators as you set, each with a ratio or fixed frequency, an index in radians, feedback, a destination (the output or an operator below it), a feedback source and one of the TX81Z's eight waves. Every operator also has a phase input and an output of its own, so anything the knobs do not reach is a connection.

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
* Comb reverb: a tiny reverb tuned to a pitch, from a small room to a metal box.
* Ring modulator: the sound times a sine, or two sines an interval apart.
* Band splitter: two or more bands, exact, Linkwitz-Riley or linear phase, each with an output of its own.
* String, resonator and tube: the resonating parts of the physical models, chapter 7.

## 5.4. Distortion

Soft clipper, hard clipper, wavefolder and lopsided shaper are one module, the distortion, with a shape setting, a drive in dB, a bias for the lopsided shape, a mix and an oversampling setting. Twelve more shapes come from Serum: tube, soft knee, diode, diode sine, linear fold, sine fold, zero square, asymmetric, rectify, sine shaper, stomp box and tape, each with an amount of its own; each has a shortcut in the list of kinds, from tube shaper to tape saturator. The bit crusher rounds every sample to so many bits. The pickup is an electric piano's, chapter 7.

## 5.5. Effects

Delay (a plain line, with a time that bends pitch like tape when moved), echo (feedback delay with dB a repeat, filters and ping pong), chorus, flanger, phaser, reverb, frequency shifter, pitch shifter, vocoder (its carrier and modulator two inputs), and compressor. Effects start as global modules, after the voice sum.

* Supertap: a delay of many taps, as REAPER's ReaDelay: each tap has its own time, feedback, filters, level and pan, and an output of its own. Or set it to one tape, and the taps are heads on a Space Echo.
* Hall reverb and plate reverb.
* Quad chorus, sweep flanger and spread phaser: Serum's chorus, flanger and phaser.
* Unison effect: copies of the sound held steadily sharp and flat, for a detuned unison on anything (Serum's Hyper and Dimension).
* Three-band compressor: a multiband compressor that pushes down above a threshold and brings up below one, OTT style.

## 5.6. Mixing

Gain has two inputs that multiply together: amplitude, a plain multiplier where an envelope goes, and dB, where you set how loud something is. Pan places a sound from -1 to 1. Width narrows or widens the stereo image, with a frequency below which it is mono. Mid side split turns a stereo sound into a mid and a side, and mid side join puts them back, so whatever you put between works on one alone: a reverb on the side only, say.

## 5.7. Modulators

* Envelope: attack, hold, decay, sustain, release, with a gate input, three modes (gated, one-shot, looping), timed or exponential decay and release, and a halfway input for each stage's curve. Its end output is a gate for one sample when the release finishes.
* Level follower: the loudness of a sound, from 0 to 1, with attack and release times.
* Macro: one of the host's 1024 macros.
* MIDI controller: one MIDI controller number, on one channel or any, from 0 to 1.
* Alternator: gives each note the next step of a sequence, in turn or at random: with two steps it is a flip-flop of notes.
* Lorenz: the Lorenz attractor's three outputs, chaotic modulation at a speed you set.

## 5.8. Logic

Comparator, flip-flop, counter, probability gate, the gates and, or, xor and their inversions (nand, nor, xnor, not), and the math module's min, max, difference, absolute value and crossfade. Gates open at 0.5 and close below 0.45, so a wavering signal does not flutter. Inputs that take a signal straight, such as a gate's, are never turned into modulations.

## 5.9. Debugging

The probe reads a signal and tells you about it: its value, mean, range, peak, RMS, the note it is nearest, or its frequency, once, at an interval, or when triggered.

# 6. The wavetable editor

Press Ctrl+W anywhere in a wavetable oscillator. The editor is a dialog of two lists.

* Frames: one line per frame, each said by its brightness, peak and number of harmonics. A new oscillator's table is one frame, a sine.
* Harmonics: all 1024 harmonics of the frame the cursor is on, each with its number, amplitude and phase. Typed digits find a harmonic by its number.

Enter on a frame goes to its harmonics. Enter on a harmonic opens its amplitude and phase to type. Delete removes a frame, or silences a harmonic.

The commands, on keys and in the palette:

* Wave formula (Ctrl+F): type a formula of x, from 0 to 1 through the cycle, and the frames you choose are written sample by sample. `sin(tau * x)` is a sine.
* Harmonic formula (Ctrl+H): an amplitude formula of h, the harmonic's number, and a phase formula under it; leave the phase blank to keep the phases as they are. `1 / h` is a saw, `if(h % 2 == 1, 1 / h, 0)` a square.
* Both dialogs end with a first and last frame, which start at the frame under the cursor, and have a list of snippets beside the box: ready-made formulas, found by typed letters, which Enter puts in the box.
* Sort frames (Ctrl+T): by brightness, level, peak, crest, number of harmonics, highest harmonic, odd share, first harmonic, or a formula, least first or greatest.
* Resample patch (Ctrl+R): plays the whole patch at a note you choose for so many seconds and cuts the result into frames, effects included. Each frame is brought to its own peak, as Au5 does, or you can choose the whole table by one gain, or no normalizing at all. Doing it again on its own result is fair game.
* Hear frame (Ctrl+P): plays the note with the oscillator on the frame under the cursor.
* Duplicate frame (Ctrl+D), move frame earlier and later (Ctrl+Up and Ctrl+Down), frame count (Ctrl+L), normalize (Ctrl+N) and normalize each frame (Ctrl+Shift+N), undo (Ctrl+Z), rename (F2).
* Open and save (Ctrl+O and Ctrl+S): wavetables are WAV files that other synthesizers read.
* Cut a recording into frames, from the palette: a file and then its pitch, left blank to find it. Whatever repeats at a steady rate becomes a table played at that rate with key tracking off.

Formulas may use `+ - * / % ^`, comparisons, `and`, `or`, `not`, `if(test, then, otherwise)`, and the usual functions: sin, cos, tanh, exp, ln, log2, sqrt, abs, floor, min, max, clamp, lerp, db and more. `frame`, `frames` and `z` (0 at the first frame made, 1 at the last) let one formula write a range of frames that change along the way. `a`, `p`, `w`, `amp(h)`, `phase(h)` and `wave(x)` read the table as it is, so a formula can change what is there rather than replace it. F1 in a formula's box reads a summary.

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

# 8. Rendering, measuring and the command line

Ctrl+Shift+R renders the patch to a WAV file: it asks a note and how long it is held, then where the file goes, and plays the patch away from the host until it is silent.

## 8.1. Measuring

The Analysis category of the command palette measures the patch and tells you about it in words. Each opens its report as a tree you can explore, and you can save reports and open them again later. You can keep playing and editing while one runs.

* Analyze: level, envelope, pitch, harmonics and spectrum of a note you choose.
* Partials: each sinusoid in the sound, followed through time.
* Movement: how the level, brightness, pitch and each part of the spectrum move, how far and how fast.
* Tap: on an input or an output, what that port hears, note by note, without touching the patch.
* Compare with a recording: where and when your patch and a recording would be heard to differ. Differ two recordings does the same for two files.

Measuring and fitting use the command line, which the controller finds by itself; if it can't, point it there with Set command line.

## 8.2. Fitting

The fitter turns the numbers you choose until the patch sounds as close as it can to a recording. Ctrl+Space on a parameter, a modulation, a setting or a wavetable chooses it for fitting, with its range and how sure you are of where it should be. Ctrl+A sets the fit up: add one or more recordings as targets, each with its note, and how many minutes to search. While it runs it tells you how close it has got, and plays you the best so far. When it finishes, you can keep what it found or discard it.

## 8.3. Importing Serum presets

Import Serum preset, in the command palette, makes a CalmSynth patch from a Serum 1 preset and loads it, then tells you what it had to stand in for or leave out. Many come out close; the report says which features aren't made yet. Save the result wherever you like.

## 8.4. The command line

The command line, `calmsynth.exe`, does everything the controller does on a patch file or on a live instance through the controller, and more: it renders notes or MIDI files offline, plays notes on a live instance, and measures a WAV (level, envelope, pitch, harmonics, spectrum) or compares the patch against a target recording. It is written so that an AI assistant can build and voice sounds with you; `calmsynth help` lists its commands.
