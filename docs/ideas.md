# Ideas

Designs not built that have no module or area of their own yet. An idea that extends an existing module is in that module's file, under Open; one that extends an area (the engine, the plugin, the controller, the command line, the files) is in that area's Open section.

## 1. Modules not yet made

A survey of what the catalogue lacks, in a suggested order. None is built.

### 1.1. Early reflections from a shoebox room

Allen and Berkley's image sources: the room's size and where the sound and the listener are, in metres; each image a tap of delay distance / c and gain reflectivity^bounces / distance, feeding the reverb's network. Each tap could be placed as the binaural pan places a sound (engine/src/modules/mixing/binaural_pan.rs), so the room is heard with its shape. Now part of a larger design, docs/object-based-kit.md, section 6.3.

### 1.2. Filters

* OB-Xd's 2-pole filter, low pass, notch, and high pass on one morph; and its 4-pole with a slope from 6 to 24 dB an octave continuously, as Surge has them.
* Surge's tri-pole.
* A spectral filter whose gain is a formula over frequency or harmonic, by the spectral compressor's transform and the wavetables' formula language (docs/files/wavetables.md, section 3), which would also give freeze, blur, and shift.
* Beyond the filter table and the shaper table (built 19 October 2026: engine/src/modules/filters/filter_table.rs, engine/src/modules/distortion/shaper_table.rs; docs/files/wavetables.md, section 1.1), what the same idea leaves. Below.

### 1.2.1. Filter and shaper tables, further

A wavetable is a family of curves indexed by a position, and any effect set by one curve can read it.

* **Stereo:** a position each side is built. Equal magnitudes with random phases decorrelate without changing the tone, and a frame of decaying noise in raw mode is a 40 ms room. Effects that mix the sides need four kernels (left to left, right to left, and so on), or mid and side tables between an encoder and a decoder. A distortion that shapes the sides together is a surface, (L, R) to (L, R), two 2-D tables.
* **Made from sound:** a recording's spectral envelopes, by time, and by pitch are built (Import audio, docs/files/wavetables.md, section 4.3). Not yet: LPC in place of the cepstrum, for sharper formants; with the dry and wet of an effect, its response H = cross spectrum / power spectrum (noise as the dry, so every slice hears every frequency); a curve from the dry and wet of a distortion, the wet averaged at each dry level, a loop in the plot saying the unit has memory. A periodic effect is folded onto one cycle by averaging slices at the same phase, and the position may be indexed by the input's level or pitch as well as time. Copies, not derivations: for the command line's sound design they are as the resamplers are.
* **Cost:** the filter table's kernel is made afresh every 256 samples while it moves, about 4 percent of a core at minimum phase, 3 at linear, against 1 held still. Making it less often, or a transform of real signals, would halve that.
* **Other tables:** the same reading for any effect set by a curve: a delay time over the input level, a compressor's gain curve, a phaser's notches.

### 1.3. Smaller effects and utilities

* A correlation output, for mono safety.
* An ensemble.
* A transient shaper.
* A tape stop.
* A reverser.
* A slew limiter.

### 1.4. A crackle

Vinyl crackle and similar sparse noise: impulses at random times and sizes, filtered. No module makes it; fitting a recording with vinyl noise in it needs one (docs/cli/analysis.md, section 10.2).

## 2. Notes as signals, and voice groups

A design agreed and not yet built. What comes between the keys and the voices is hard-wired today: the keys, the release hold and the pedal, one voice pool with one polyphony for the whole patch, and the whole patch per voice behind it (docs/engine/voices.md). A flow that varies any of these builds itself several times over: CalmSynth-Factory's RMPx CL builds each layer three times, poly, arpeggiated, and mono, because the polyphony is the patch's, no module can make a note, and a note cannot be sent to one layer alone (docs/engine/performance.md, section 9). The design makes that stage a part of the graph.

### 2.1. Notes are signals

A note travels as signals, as a modular synthesizer's do: a cable of pitch, one of gate, one of velocity, and more as needed (pressure, random), each with a channel for every note. So the modules there are become note tools: a function of x + 4 on the pitch, its range any, transposes; a comparator on the pitch multiplied into the gate splits the keyboard; a map on the velocity is a velocity curve; an MSEG in steps beside a clock is a sequencer; a cycle, by a delayed connection as any cycle is, makes a pattern that feeds itself.

### 2.2. Generational gates

A gate carries a note's number, not only open and closed: 0 is closed, and each note on a channel opens it at the next whole number, 1, 2, 3, and so on. A new note is a change to another number that is not 0, so a note played again needs no gap; a channel and its number name a note, so a release is matched to its note without the key; the number held while the pitch moves is a glide of the same note, legato, and a new number a new note, so a tie or a slide is a plain signal. A split multiplies the gate by 0 or 1, which keeps the number. A float holds every whole number to 2^24 exactly; a channel goes back to 1 after so many notes.

An output declares that it gives note numbers, as outputs declare their ranges (`Output::numbers`), and is connected straight, never by way of a modulation. A new number is heard as a new note only where such an output is connected straight to a gate, alone, adding to a rest of 0 or multiplying one of 1, both ends copied for one source's notes (`Document::numbered_inputs`): at a voice group's note, at an envelope's gate, and at the trigger of a source begun by its trigger. Anywhere else, and through anything that changes the number on the way, a gate is open at 0.5 and above, as now, so an LFO into an envelope's gate does not begin it every sample.

### 2.3. Per input note

A module before a voice group is copied once for every channel of the notes that feed it: the voicing "per input note". Its notes are those of the source it is fed by: the keys held, from the MIDI input; a sequencer's notes, which are its own once it plays them, so that one key beginning a sequence is not what the modules after it count; an arpeggiator's. A follower fed by a source of notes takes its voicing from it, so a function on the keyboard's pitch transposes every key held without anything being chosen. A global module fed in reaches every channel, as one reaches every voice now. One module's copies are counted from one source: where two sources meet, the joining is refused unless it is by a stack, whose output is a source of its own.

An input note is not a voice. It lasts while it is held, and its channel is free when it ends; a voice rings on through its release, and may be taken.

### 2.4. Voice groups

A voice group is where input notes become voices: a new note number on a channel begins a note at the pitch and velocity that channel then has, and a gate closing lets it go. The polyphony, mono and glide, smart glide, the release hold, the pedal, the spares and the fade time are a group's settings. A group is a flow that owns its voices: the modules within it are per voice, what comes in from outside reaches every voice, and what it gives out is its voices summed, once. So per voice and global meet in one place, and a per-voice module wired into a global one outside its group, today summed without complaint (docs/engine/voices.md, section 9), is not possible.

A patch as it is now loads as the MIDI input feeding one group that holds the patch's per-voice modules, with the patch's polyphony as the group's settings, and plays the same to the bit. The tree changes as little as it can: the polyphony root becomes that group's settings.

### 2.5. Modules that cannot be made of others

* The MIDI note input: the keys held, one channel each, a channel kept while its key is.
* The voice group.
* The host's transport: its bars and beats, for an arpeggiator or a sequencer to lock to.
* The stack, which joins sources of notes into one with more channels: a chord is the pitch three times, through +0, +4, and +7, stacked.
* The arpeggiator: notes in, one channel out, by the transport.
* The sequencer's steps (a semitone offset and a length in minims each, as an MSEG's points), and a MIDI clip, played from a held key as its root.

### 2.6. How it is built

The decisions that shape the code, settled before it is written.

* **A group's settings are its note module's.** The polyphony, the glide (by time or rate, its time, rate, halfway, and always), the notes held, smart glide and its chord window, the release hold, the old notes, the spares, and the fade time are settings of the note module, in a category "polyphony", beside the bend range and the random seed it already holds for the patch; today they are the patch's own fields. A patch may hold several voice sums, but its notes are one. A setting not in use (the glide of a patch that does not glide) is said to be unused, and kept: the controller and the command line pass it over, and a saved patch keeps it. The `Document` methods that read and set them read and set the patch's own note module's, the first outside every group, as the bend range is found now, so that the planner, the engine, and the command line read them as before. A patch file of format 6 loads with them moved onto its note module.
* **A group is the patch, or a flow with voices of its own,** a third voicing of a flow, which makes a note within it. A module is in the group of the innermost such flow around it, or the patch's. The note module's signals are its own group's voices' notes.
* **Voicing is within a group.** Per voice is per voice of the module's group. A follower is per voice where a per-voice module of its own group feeds it, other than its voice sum. A connection from one group's voices to another group's per-voice module brings the sum of the voices it starts from (from a modulation, the newest voice's), which every voice of the other hears: what comes in from outside a group reaches every voice, as from a global module.
* **Voices are numbered within their group.** The planner builds a per-voice module for its group's running voices, and splits each group's voices among the shards as the patch's are now, voice v of a group to shard v mod n. The engine keeps a voice board for each group; what the host plays that is not a key (macros, controllers, the wheels, the tempo) is the engine's, once. Each group hears every key until notes are cables, and has its own release hold and its own releases kept by the pedal, which is the engine's.
* **Global modules hear the patch's group.** A global module is told of the notes of the patch's own group, and hears its newest note, as now.
* **Notes as cables run in tiers.** Allocation happens inside the run: a voice group finds its notes in the cables that reach it, at samples within a span. The plan is cut into tiers at every group's note inputs: everything that does not depend on a group's voices runs first, over the whole span; then each group reads its notes, and what comes after it runs in pieces cut at the samples where its notes begin and end, a voice told of its note between two pieces. A module gives the same samples however its spans are cut, so this is the same as the engine cutting the span there, as it does now at a key. Nothing that comes after a group may feed that group's notes: such a connection is refused. Notes that begin together are begun in the order of their numbers, which a source counts across all its channels, so that keys pressed at one sample keep the order they were pressed in.

### 2.7. In order

1. Groups, built (docs/engine/voices.md, section 2.1): the note module's settings, groups as flows with voices of their own, voicing within a group, a voice board for each group, and the reference scheduler alike; every patch the same to the bit.
2. Notes as cables: the MIDI input as a module, per input note, the group's note inputs and the tiers, and what is made for the notes heard by note in the voices, built (engine/src/modules/core/midi_notes.rs; docs/engine/voices.md, sections 2.2 and 2.3); an output declaring it gives note numbers, and an envelope hearing a new number as a new note, not yet.
3. The stack, the two sequencers, and the transport. Agreed: the monophonic one is the "step sequencer", its steps a note, a rest, or a glide, each a category edited as an MSEG's points are; the polyphonic one, of notes placed in a loop with MIDI import beside it ("Import MIDI clip" in the palette), is the "polyphonic sequencer"; the joiner is the "stack"; the host's bars and beats the "transport". Steps are counted in beats; a sequence begins again when a key goes down with none held, with an option to follow the host's bar; its pitches count from the held key or a fixed root. Built: outputs giving note numbers and the inputs that hear them (section 2.2; `Output::numbers`, `Numbering::numbers`), sources of notes other than the keys (docs/engine/voices.md, section 2.4), the step sequencer (engine/src/modules/notes/step_sequencer.rs), and the polyphonic sequencer with Import MIDI clip (engine/src/modules/notes/polyphonic_sequencer.rs). the stack (engine/src/modules/notes/stack.rs), the arpeggiator of the keys held (engine/src/modules/notes/arpeggiator.rs), and the transport, with the sequencers keeping time with the host (engine/src/modules/notes/transport.rs).
4. RMPx built again on them, a group a layer with its own arpeggiator.

## 3. The code module

A design agreed and not yet built: a module whose sound is a program typed into it, of several lines, with variables of its own, for learning DSP and trying ideas out. The function module stays as it is, a curve of one input played from a table where it can be (engine/src/modules/logic/function.rs); the code module has several inputs and outputs, state kept from sample to sample, a multi-line editor, and a compile that says what is wrong in words.

### 3.1. The language

A program is statements, run in order once a sample, each assigning a variable; an output's last value at a sample is what it gives. It is compiled, off the audio thread, to a flat list of operations as the function's program is (`calmsynth_dsp::code`, dsp/src/code.rs, beside dsp/src/program.rs, whose operations it shares), handed to the module as the function's program is (`SettingChange::Program`), and keeps that list's rules: no jumps and no stack, single precision and libm's functions so every machine gives the same samples, and a result that is not finite kept and given as 0. What hears no earlier sample runs an operation at a time over a span of 32; what hears one runs a sample at a time, as the function's memory does now.

* A variable's past is read as `v[n-1]`, `v[n-2]`, and so on, for an input, an output, or any variable that keeps a history (section 3.3), so a difference equation is typed as a textbook writes it: `y = b0*x + b1*x[n-1] + b2*x[n-2] - a1*y[n-1] - a2*y[n-2]`.
* A loop of a fixed count, `for k in 0..8`, is unrolled when compiled, so FIR filters, additive banks and filter banks need no jumps.
* `sr`, the sample rate, is a constant, as are `pi` and `tau`, so coefficients are worked out as they are written.

Cost, from the survey in dsp/src/program.rs: a table read is 3.0 ns a sample, `0.5 * x * x + 1` 4.0, `max(abs(x), m * 0.5)` with its memory 8.3; at 48 kHz, 8 ns a sample is some 0.04 percent of a core a voice. A program that is mostly feedback, as a filter or an oscillator is, runs much of itself a sample at a time. Measured, from the survey in wavetables/src/code.rs: a one-pole low pass 11.0 ns a sample, a sine oscillator by a phase and `sr` 18.7, a biquad 27.8, some 0.13 percent of a core a voice, and a moving average of 16 by a loop 55.5, its 65 operations all a span at a time. A compiler to machine code (Cranelift) can sit behind the same list of operations if programs grow large enough to need one; the list is already close to the form it takes.

### 3.2. Variables

Variables are the module's settings: their count, then each one's name, its type, and that type's options. All the room they need, registers, histories and delay lines, is known from them and made when the module is built; nothing is allocated on the audio thread.

### 3.3. Types

A type says what a variable keeps, what it is measured in, and what it may hold. Unit and range types are checked when the program is compiled and cost nothing as it runs; a type that does something, as `smoothed` or `db` does, compiles to the operations that would have been typed by hand, so the types need not be put away for finished work. Types are added as lessons call for them; the first are these.

What a variable keeps:

* **number:** nothing; worked out afresh each sample.
* **history,** of k samples: its last k values, read as `v[n-1]` to `v[n-k]`.
* **delay line,** of a longest length and an interpolation: read at a position that may move, for combs, chorus, and Karplus-Strong strings.
* **phase:** kept within 0 to 1, wrapping, for oscillators.
* **smoothed,** over a time: a one-pole filter built in, so what is assigned to it glides there.
* **array,** of a length and values to begin with: a state read as `a[k]` and given as `a[k] = value`, its place wrapping round its length. Built.
* **wavetable:** a table of frames, edited in the wavetable editor as any module's table is, read band-limited or raw, so the aliasing of a raw read is there to be heard.

What it is measured in: **none, hz, seconds, samples, db, gain, semitones.** Units combine as in physics: hz times seconds is cycles; db plus db is gains multiplied; hz plus seconds, or db times db, is refused, the error naming what was combined and suggesting what was likely meant. A number written in the code takes whatever unit it meets, and one written over a value, as 440 / sr, whatever unit it needs. A unit is converted for itself only at a boundary where nothing else is possible, as a `db` variable multiplying a sound is taken as its gain; every such conversion is listed by its line, read with the code in its editor, so none is hidden.

An input has a unit it is given in and a unit it is read as, the same unless chosen otherwise: semitones read as hz, so a modulation moves it evenly in pitch, while the code reads a frequency, counted from the note by its key tracking of 1 and from the A at 440 Hz by one of 0, by the engine's pitch input; db read as gain, by its decibel input; milliseconds read as seconds; octaves and semitones read as a ratio of frequencies.

What it may hold: **bipolar,** -1 to 1, and **unipolar,** 0 to 1. Going outside is counted (section 3.5), not clipped.

A variable may be oversampled with the whole module, 2, 4, or 8 times: its inputs raised and its outputs brought down by the halfbands of calmsynth_dsp::oversample, `sr` the higher rate, and histories counted in its samples, until units give them in seconds.

### 3.4. Inputs and outputs

A variable may be shown outside the module as an input or as a further output.

* An input is read only in the program; its declared value is the input's rest, and modulation moves it from there.
* What it is given in chooses how a modulation moves it: a frequency given in semitones moves evenly in pitch, so an LFO is even on a pitch or a cutoff; a gain given in db evenly in loudness; anything else in its own unit, in a straight line.
* An output's range type gives the ends it declares, -1 to 1 or 0 to 1, so a modulation made from it knows them (docs/engine/modulation.md). Units are the module's own: other modules declare none, so none is checked across a connection.

The module's voicing follows its inputs (`Voicing::Follow`), with a setting to make it per voice or global.

Its channels are apart or together, a setting of the module's: apart, the code runs once for each side, each with its own states; together, once for both, every input and output read and given as `x.left` and `x.right` and its states shared. Built.

### 3.5. The inspector

A list of the variables chosen to be watched. With one selected, tab moves to a list of what is known of it, and tab again to a reset button, which forgets what the watching has gathered for that variable and nothing else: the program's state carries on, so a filter's tail can be measured alone. Each number is shown in the variable's unit, a frequency with its note beside it and a gain in dB too.

* Its value now, and the time since the last reset, in seconds and samples.
* Its lowest and highest.
* Its mean, a sound's DC offset, and its standard deviation.
* Its RMS, also in dB; its peak in dB; and its crest factor, peak over RMS, some 3 dB for a sine.
* Its zero crossings, and the frequency they suggest, half their count a second.
* How many of its values were not a number, infinite, or subnormal, and, for a range type, outside the range.

The mean and standard deviation are kept by Welford's method, which updates them a sample at a time without subtracting two large sums, in 64 bits as the probe keeps its sums; RMS squared is the mean squared plus the standard deviation squared, so the three agree. The statistics travel as a probe's readings do (docs/engine/reports.md), a few times a second for each watched variable; the controller keeps the latest of each and the inspector shows them. Per voice, they are of the note most lately pressed, as a probe's are by default.

### 3.6. Sleeping while nothing sounds

Whether a module's output still matters with no voice sounding cannot be known in general: a stable linear filter dies away, but a nonlinear feedback, a free-running phase, or a delay feeding itself has no practical test. So a setting says whether the module sleeps while no voice sounds, off by default, so that no tail is cut unless asked.

Asleep, the program does not run and the inspector keeps what it last showed, to be read at leisure after a note ends. When a note next begins with none sounding, as the function's memory resets when all are released, the program's state and the inspector's statistics are forgotten together, so each phrase is measured afresh.

### 3.7. The spectrum

A second piece of code, the spectrum, runs on every output's spectrum, each channel apart: the sound is cut into windows of 256 to 32768 samples, overlapping 4, 8, or 16 times, each weighed by a periodic Hann window and transformed, and the code runs once for each bin from the lowest, its samples the bins (dsp/src/spectrum.rs). A bin is read as `bin`, its number; `f`, its frequency in hz; and `mag` and `phase`, read as the bin comes and given out as they then stand, a sine of amplitude A reading A. `channel` is 0 for the left and 1 for the right, held with the module's inputs. Its sections are bins, or bands of 1 to 24 to an octave, ten octaves from 20 Hz to 20480, what is below and above in the lowest and highest: on bands, the code runs once a band, reading `band`, `f` its centre, and `mag` its level, its bins' squares added up as a sine reads its amplitude, and what it makes of `mag` and `phase` is done to every bin within, the size over the level a gain and the phase a turn. `rand` draws from -1 to 1, each voice, side, and stream of the spectrum from its own seed. `mags[k]` and `phases[k]` are the whole window's; `mag[n-1]` is the bin below. States and arrays are the spectrum's own, kept from bin to bin and window to window, so that a bin's memory of the windows before is an array by `bin`; the module's inputs are held for the window. Empty, there is none. With nothing changed the sound comes out as it went in, a window and a hop late, which the module declares as its latency.

A window's work is spread over the hop after it, in shares of at most 512 butterflies, bins, or samples: the forward transform a part of a pass at a time, the bins read, the code over a span of bins, the bins above half the window made, the inverse transform, and the adding up. Measured, one channel giving every bin back, release, from the survey in dsp/src/spectrum.rs: some 160 ns a sample at an overlap of 4, whatever the window, and 610 at 16; a block of 128 samples some 20 us at the median and 100 at the 99.9th percentile, 280 at a window of 32768, of the 2667 us a block lasts at 48 kHz. Done all at once in the sample its hop ended, a window of 32768 had taken 2 ms.

### 3.8. In order

1. The language: statements, variables, histories, unrolled loops, and `sr`. Built: the language in wavetables/src/code.rs, which says how it is written, and the code it compiles to in dsp/src/code.rs; tested in both, against difference equations written out by hand and in spans of any length.
2. The module: its variables as settings, the storage types, its inputs and outputs, the multi-line editor in the controller. Built, with oversampling: engine/src/modules/logic/code.rs, which says how it is compiled and played; tested in testing/tests/code.rs. Ports moved by a setting carry their output connections too (`ModuleSpec::outputs_moved`).
3. Units and ranges, and the compile's errors and list of conversions. Built: the checks in wavetables/src/units.rs, which says the rules; an input's unit given in and read as in wavetables/src/code.rs and engine/src/modules/logic/code.rs; tested in both and in testing/tests/code.rs.
4. The inspector. Built: a variable's watch setting; its statistics kept on the audio thread and told as readings, one watched variable at a time in turn (engine/src/modules/logic/code.rs); reset by the hidden input "inspector reset", whose rest set anew forgets a variable's; and the controller's inspector, Alt+E on the module (controller/CalmSynth/Inspector.cs). The statistics are of each side, said once where the sides are alike; a frequency is said with its note, and a gain and a level with their dB.
5. Sleeping while nothing sounds.
6. The spectrum, built (section 3.7): engine/src/modules/logic/code.rs and dsp/src/spectrum.rs, compiled in calmsynth_patchfile::compile_code; tested in dsp/src/spectrum.rs and testing/tests/code.rs.
7. More of the language and its types, built, each said in wavetables/src/code.rs's own account: functions, `fn`, `return`, and `end`, each call put in place as the code is compiled; units of cycles and radians, met only by tau, metres and metres per second, and inputs come in cents, degrees, centimetres, or millimetres (wavetables/src/units.rs); types that act as they are assigned, clamped, wrapped, folded, saturated, whole, slewed, decaying, timers, integrated, and differentiated, and smoothed with a release; triggers and noise; measured values, of windows kept by the runtime (`calmsynth_dsp::code::Window`); arrays read between their places, of rows and columns, and of elements of those types; and complex numbers, made pairs of real statements before anything is checked. Tested in dsp/src/code.rs, wavetables/src/code.rs, and testing/tests/code.rs.
8. Not yet: the note and the host as names the code reads, `note`, `velocity`, `gate`, `tempo`, `beat`, without wiring the note and transport modules into inputs. The code voice is played per voice with its note alone (`Voice::process`), and its code's inputs are the module's ports in order, which the oversampling, the sides found alike, and the inspector's reset all count on; names of the engine's own would be inputs after those, filled by the voice, not raised by the halfbands, and the transport handed to a voice by a `Voice` method that has the voices.
