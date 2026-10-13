# Ideas

Designs not built that have no module or area of their own yet. An idea that extends an existing module is in that module's file, under Open; one that extends an area (the engine, the plugin, the controller, the command line, the files) is in that area's Open section.

## 1. Modules not yet made

A survey of what the catalogue lacks, in a suggested order. None is built.

### 1.1. Early reflections from a shoebox room

Allen and Berkley's image sources: the room's size and where the sound and the listener are, in metres; each image a tap of delay distance / c and gain reflectivity^bounces / distance, feeding the reverb's network. Each tap could be placed as the binaural pan places a sound (docs/modules/mixing/binaural-pan.md), so the room is heard with its shape.

### 1.2. Filters

* OB-Xd's 2-pole filter, low pass, notch, and high pass on one morph; and its 4-pole with a slope from 6 to 24 dB an octave continuously, as Surge has them.
* Surge's tri-pole.
* A spectral filter whose gain is a formula over frequency or harmonic, by the spectral compressor's transform and the wavetables' formula language (docs/files/wavetables.md, section 3), which would also give freeze, blur, and shift.

### 1.3. Smaller effects and utilities

* A correlation output, for mono safety.
* An ensemble.
* A transient shaper.
* Tape saturation and wow (ChowTape is GPL, so it could be ported).
* A tape stop.
* A reverser.
* A slew limiter.

### 1.4. A crackle

Vinyl crackle and similar sparse noise: impulses at random times and sizes, filtered. No module makes it; fitting a recording with vinyl noise in it needs one (docs/cli/analysis.md, section 10.2).

## 2. Notes as signals, and voice groups

A design agreed and not yet built. What comes between the keys and the voices is hard-wired today: the keys, the release hold and the pedal, one voice pool with one polyphony for the whole patch, and the whole patch per voice behind it (docs/engine/voices.md). A flow that varies any of these builds itself several times over: CalmSynth-Factory's RMPx CL builds each layer three times, poly, arpeggiated, and mono, because the polyphony is the patch's, no module can make a note, and a note cannot be sent to one layer alone (docs/engine/performance.md, section 9). The design makes that stage a part of the graph.

### 2.1. Notes are signals

A note travels as signals, as a modular synthesizer's do: a cable of pitch, one of gate, one of velocity, and more as needed (pressure, random), each with a channel for every note. So the modules there are become note tools: a function of x + 4 on the pitch transposes; a comparator on the pitch multiplied into the gate splits the keyboard; a map on the velocity is a velocity curve; an MSEG in steps beside a clock is a sequencer; a cycle, by a delayed connection as any cycle is, makes a pattern that feeds itself.

### 2.2. Generational gates

A gate carries a note's number, not only open and closed: 0 is closed, and each note on a channel opens it at the next whole number, 1, 2, 3, and so on. A new note is a change to another number that is not 0, so a note played again needs no gap; a channel and its number name a note, so a release is matched to its note without the key; the number held while the pitch moves is a glide of the same note, legato, and a new number a new note, so a tie or a slide is a plain signal. A split multiplies the gate by 0 or 1, which keeps the number. A float holds every whole number to 2^24 exactly; a channel goes back to 1 after so many notes.

An output declares that it gives note numbers, as outputs declare their ranges. A new number is heard as a new note only where such an output is connected straight to a gate: at a voice group, at the note modules, and at an envelope's gate. Anywhere else, and through anything that changes the number on the way, a gate is open at 0.5 and above, as now, so an LFO into an envelope's gate does not begin it every sample.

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

### 2.6. In order

1. A voice group, and the MIDI input as a module, holding what the engine does now; every patch the same to the bit, against the reference scheduler as well, which learns the group's boundary.
2. Notes as cables, generational gates, and per input note: transpose, split, and velocity from the modules there are.
3. The stack, the arpeggiator, the sequencer, the MIDI clip, and the transport.
4. Several groups in a patch; RMPx built again on them, a group a layer with its own arpeggiator.
