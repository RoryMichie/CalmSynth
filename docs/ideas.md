# Ideas

Designs not built that have no module or area of their own yet. An idea that extends an existing module is in that module's file, under Open; one that extends an area (the engine, the plugin, the controller, the command line, the files) is in that area's Open section.

## 1. Modules not yet made

A survey of what the catalogue lacks, in a suggested order. None is built.

### 1.1. Early reflections from a shoebox room

Allen and Berkley's image sources: the room's size and where the sound and the listener are, in metres; each image a tap of delay distance / c and gain reflectivity^bounces / distance, feeding the reverb's network. Each tap could be placed as the binaural pan places a sound (engine/src/modules/mixing/binaural_pan.rs), so the room is heard with its shape.

### 1.2. Filters

* OB-Xd's 2-pole filter, low pass, notch, and high pass on one morph; and its 4-pole with a slope from 6 to 24 dB an octave continuously, as Surge has them.
* Surge's tri-pole.
* A spectral filter whose gain is a formula over frequency or harmonic, by the spectral compressor's transform and the wavetables' formula language (docs/files/wavetables.md, section 3), which would also give freeze, blur, and shift.
* A filter table and a shaper table, as Kilohearts' Filter Table and Shaper Table are (Rory and Claude, 19 October 2026): a wavetable read as a filter or a curve, its position morphing through the frames, made in the wavetable editor. Below.

### 1.2.1. Filter and shaper tables

A wavetable is a family of curves indexed by a position, and any effect set by one curve can read it; the two tables differ only in how a frame is read.

* **The filter table** reads a frame's harmonic amplitudes as a response: harmonic h at h * cutoff / H, H the harmonic the cutoff names (Kilohearts' is 24, which puts about 4.6 octaves of a frame's 10 below the cutoff; 32 would put 5 either side). The response becomes an FIR kernel, its phase by a mode: minimum (the cepstrum's, no latency), linear (symmetric, latency, safe in parallel), the frame's own, or raw (the frame itself as the impulse response). Amplitude 1 is 0 dB, with a trim, so a resonant peak is heard as loud as it is drawn. A 24 dB Butterworth low pass at H = 24 is the harmonic formula `1 / (1 + (h / 24) ^ 8) ^ 0.5`. Its limits: no ringing longer than the kernel (a resonance rings for Q / (pi f) seconds), points only every cutoff / H Hz, and nothing nonlinear. A kernel computed at double length and windowed keeps a sharp frame from wrapping round as pre-echo; harmonics past the Nyquist frequency are dropped, not folded.
* **The shaper table** reads a frame as a curve from input level to output level, without memory, with Kilohearts' bias, smooth, drive, DC filter, mix, phase, and overflow (repeat, hold, mirror). Its antialiasing is the distortion's first-order antiderivative (dsp/src/shaper.rs): a table's antiderivative is its running sum, made once, and blending two frames blends their sums, so a morph costs nothing more. Repeat makes a jump where the curve's ends differ, so aliases more, and needs each period's integral counted.
* **Stereo:** a table each side is two mono effects; equal magnitudes with random phases decorrelate without changing the tone, and a frame of decaying noise in raw mode is a 40 ms room. Effects that mix the sides need four kernels (left to left, right to left, and so on), or mid and side tables between an encoder and a decoder.
* **Made from sound:** a frame's response from a recording's spectral envelope, by cepstral smoothing or LPC, slice by slice, so the sound's moving tone becomes a table; with the dry and wet of an effect, its response H = cross spectrum / power spectrum (noise as the dry, so every slice hears every frequency); a curve from the dry and wet of a distortion, the wet averaged at each dry level. A periodic effect is folded onto one cycle by averaging slices at the same phase, and the position may be indexed by the input's level or pitch as well as time. Copies, not derivations: for the command line's sound design they are as the resamplers are.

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
