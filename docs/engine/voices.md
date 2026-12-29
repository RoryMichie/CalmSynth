# Voices

How notes become voices: what is played, which modules have a voice for every note, how voices are given out, taken, held, and let go, how they are summed, and how pitch glides. Code: engine/src/engine.rs (the voice board), engine/src/polyphony.rs, and `Document::per_voice` and `connections_played` in engine/src/document.rs.

## 1. What is played

What a player does reaches the engine as `Played` events, each at a sample of its block (`Event`):

* **Pressed** a key, MIDI-numbered, with a velocity from 0 to 1; **Released** a key.
* **PressedNote** and **ReleasedNote:** a note on a key, known by a number its host gave it, as CLAP's note id is (section 1.1).
* **Macro:** the host set one of 1024 macros (`MACROS`) to a value, clamped to 0 to 1. The engine keeps the latest value of each, four bytes apiece; a macro module reads one (engine/src/modules/modulators/host_macro.rs).
* **Rest:** where an input rests was set (docs/engine/state.md, section 4).
* **Pedal:** the sustain pedal down or up (section 6.2).
* **Position:** where the host's song is: its beat, its bar's start and length, and whether it plays (`Transport` in engine/src/module.rs).
* **Controller:** a MIDI controller's channel, number, and 7-bit value. The engine keeps every controller of every channel and the latest of any channel (`MIDI_CONTROLS`, `midi_place`), a coarse part 0 to 31 and its fine part 32 more as one value, (coarse + fine / 128) / 127 held to 1, a coarse part setting its fine part to nothing. The MIDI controller module reads one (engine/src/modules/modulators/midi_controller.rs); controller 1 on any channel is the note's mod wheel.
* **Bend:** the pitch wheel, -1 to 1. Every voice's frequency, as the modules hear it, is bent by 2^(bend * range / 12), the range the note module's bend range (engine/src/modules/core/note.rs); the engine keeps notes unbent and bends a copy of each sounding voice's and the global note before every span, so that a glide, a chord, and a mono patch need know nothing of it.
* **Aftertouch:** channel pressure, 0 to 1; **KeyPressure:** one key's, 0 to 1, set to nothing when the key goes down.
* **Timing:** what the host's score says of the notes that begin from here on (section 1.2).

There is no other MIDI.

A module is told of notes without connections. Each voice has a `Note`: its frequency in hertz, gliding or not; its key; its velocity; its gate, true while its key is held; and the pedal, which is the patch's and not the voice's. A module is told:

* `note_on_at(voice, first, now)`: a key went down and this voice is to play it, at sample `now` of the stream. `first` is true where no key was held beforehand. Most modules take it as `note_on(voice, first)`; the wavetable oscillator may draw its copies' phases from `now`.
* `note_moved(voice)`: the voice's note moved to another key legato, with no new note: a mono glide or smart poly glide taking the voice.
* `holds(voice)`, asked: whether the voice has more to say after its key is up (section 4).
* `voice_ended(voice)`: the voice has been let go (section 4).

The note module gives a voice's note as signals, for sending velocity or the key where a connection can take it (engine/src/modules/core/note.rs).

### 1.1. Notes their host numbered

A key knows nothing of which note is which: two notes on one key are one key, and the first to end lets go both. A host that numbers its notes can end one of them (Rory, 10 December 2026: "a more intimate system than midi ... so that we can send note offs for our notes but not others"; CalmDAW gives each note of a song its own number, and lets go one edited while it sounds).

* **A note beginning** is its key going down. The voice it takes is known by the number (`VoiceBoard::tags`); the engine keeps the notes held, key and number, up to 256 (`Host::held_notes`), and a note past them is a key with no number.
* **A note ending while nothing else holds its key** is the key coming up, exactly: where no two notes hold one key, numbered notes are their keys, to the bit.
* **A note ending while another holds its key**, another numbered note or the key pressed with no number, lets go only the voices playing that note (`VoiceBoard::release_note`): after the group's release hold, and kept under the pedal, as a key's release is, each voice by itself. The key is still held: MIDI notes, a mono group, and smart glide's chords, which know keys, hear nothing. A key with no number coming up beside numbered notes likewise lets go only the voices pressed with none.
* **A number that began no note** ending is a key with no number coming up.
* A note that begins later than it is played, as one waiting for smart glide's chord, is not known by its number; nor is one that took a voice another note of its key was sounding (reusing old voices). Its end beside another note does nothing, and the last note to leave the key lets it go.

The reference scheduler takes a numbered note as its key (testing/src/reference.rs); two notes on one key are held by testing/tests/voices.rs.

### 1.2. What the score says of a note

A key says when it goes down and when it comes up. A host that has the score knows more as the note begins, and says it (Rory, 15 December 2026: "the note length modulator", for Music Editor): how long the note is written, how far into the song and into its section it begins, and how long after it begins the next note does. Each is a time in minims, a second at the tempo sync's 120 beats a minute (docs/engine/tempo.md), so a minim is 1 and a crotchet 0.5, and the length into a synced input in seconds is the note's length at any tempo.

* **Timing** (`Played::Timing`, `NoteTiming` in engine/src/module.rs) says it of the notes that begin from its sample until it is said again: a host says it straight before each note. What is not a number, or is below nothing, is nothing. The engine keeps what was last said (`Host::timing`) and, for each key, what had been said when the key last went down (`Host::timing_of`).
* **A voice's note has it** (`Note::timing`), taken when the note begins and kept for as long as the voice sounds: its key's, so a note that begins later than its key is played, as one waiting for smart glide's chord, still has its own. A note moved to legato, a mono glide or smart glide taking the voice, takes the new key's; a mono note going back to a key still held takes that key's again. A group that plays its cables' notes, whose keys are channels, takes what was last said. MIDI notes' channels have their keys'.
* **Until a host says,** every note is a crotchet at the start, the next a crotchet on (`NoteTiming::UNTOLD`).
* **The note timing** (engine/src/modules/modulators/note_timing.rs) gives one of the four as a signal, by its setting "reads": per voice to begin with, its voice's note's, and for all voices the latest note's. It is the only module that needs a host with the score (`kinds::needs_score`), and an instance in any other host leaves it out of the list of modules it gives a controller (docs/plugin/clap.md, section 3.2); a patch that has one plays anywhere, the module giving what a note has where nothing is said.

The reference scheduler passes Timing over, as it does the wheels and pressures (docs/testing.md, section 1).

## 2. Per voice, global, or follow

There is one graph, and whether a module has a voice for every note is a setting of the module (`Voicing`):

* **Per voice:** one module, one set of settings, and every voice passes through it separately.
* **Global:** one voice; the voices reach it already mixed. Its note is the key most lately pressed, with a gate open while any key is held.
* **Follow:** per voice if anything connected to it gives it a signal for every voice, and global if not.

A module starts as its kind usually is: an oscillator following the keyboard and an envelope per voice; an oscillator with no key tracking global; the echo, the reverbs, and the other heavy effects (convolver, spectral compressor, granulator, Nimbus) global, so a patch does not quietly make a reverb for every voice; a gain, a pan, a modulation, and anything else with no nature of its own follow. Some are fixed: the output and macros are global; the summed voices, the note, and a module of two halves are per voice.

A flow set to all voices makes everything within it global, whatever its own voicing says (docs/engine/flows.md, section 1).

A chain of partials is played per voice where any member is (docs/engine/partials.md, section 2), so in settling the voices a join of partials within a group carries them either way, whatever a member says of itself: a spectral echo told to play for all voices after harmonics per voice is per voice with them, and so is the render after it. Until 10 November 2026 the render was settled for all voices by the echo before it, and its sound, played per voice by the chain, was added once past the voice sum's amplitude, 12 dB louder at 0.25 (Rory: "everything is just louder").

Followers are settled when a plan is made (`Document::per_voice`): starting with every follower global, each that hears a signal for every voice by any connection, delayed or not, is made per voice, over and over until none changes. A connection brings a signal for every voice if its module is per voice, is not the summed voices, and the output it starts from is not in a whole half. So followers that feed only one another in a ring are global.

The default of follow exists because a gain that was global by default, placed between a per-voice oscillator and a per-voice envelope, heard every voice's oscillator summed and gave that sum to every voice: each new chord began with the last one in it.

### 2.1. Groups of voices

A patch's voices are its own group's, and a flow set to "its own voices" has a group of its own (`Flow::own_voices`; docs/ideas.md, section 2): a module is in the group of the nearest flow around it that has voices of its own, or the patch's (`Document::group_of`, `groups`). Each group's notes become voices as its note says, the first note module in it (`Document::group_note`, `group_settings`), in that note's category "polyphony": its polyphony, glide, notes held, smart glide, release hold, old notes, spares, and fade time, so one part of a patch can be mono while another is poly. Choosing "its own voices" makes a note in the flow where it has none; a note within a flow is not one of the modules every patch has (`Document::is_core`), and goes with the flow through a file.

* **Voicing within a group.** Per voice is per voice of the module's group; a follower is made per voice only by a per-voice module of its own group (`Document::voice_groups`). What comes into a group from another's voices arrives as from a global module: summed, or the newest voice's from a modulation, and heard by every voice; what a group gives out to a global module is its voices summed, as now.
* **Voices.** Voices are numbered within their group. The planner builds a per-voice module for its group's running voices and splits each group's voices among the shards as one group's are, voice v to shard v mod n, the count of shards set by the largest group (`VoiceGroup` in engine/src/plan.rs). The engine keeps a voice board for each group, `MOST_GROUPS` of them made with it and matched to a new plan's groups by their flow; what the host plays that is not a key or the pedal (macros, controllers, the wheels, the pressures, the tempo) is the engine's, once (`Host`). Each group hears every key, through its own release hold and its own releases kept by the pedal, unless it plays its cables' notes (section 2.2).
* **Global modules** are told of the patch's own group's notes, and hear its newest note, as before groups; where that group plays its cables' notes, they are told of the keys as they come, and hear the key pressed last, with a gate open while any is held (`Handover::key_on`, `Keys::global`).

### 2.2. Notes by cables

A group whose note has its gate in connected, without a delay, from something copied for a source's channels, MIDI notes' (engine/src/modules/core/midi_notes.rs) or a sequencer's (section 2.4), plays the notes its cables bring, and not the keys (docs/ideas.md, section 2.4). The note's pitch in, velocity in, and pressure in are read where connected from the same channels, and otherwise are the key's own. A stereo output into one of them is halved, as into any input of one channel. So a constant of 4 added with MIDI notes' pitch into a gain on the way, or a function of x + 4 with its range any, plays every key a major third up (a function over 0 to 1 holds the pitch there), and a comparator on the pitch multiplying the gate lets only the keys above a split through.

* **Each channel is a key.** A channel's gate turning to a whole number other than the one heard is a new note, begun at the pitch, velocity, and pressure the channel then has; turning to 0 lets it go. Endings come first, in the order of the channels, then beginnings in the order of their numbers, which MIDI notes counts over every key, so keys pressed together keep the order they were pressed in. Each goes through the group's release hold and the pedal as a key does (section 6), the channel standing for the key; a release held back is heard where a chunk begins once it is due, and not at its own sample.
* **The pitch.** A voice plays its note's pitch exactly, at the key nearest it (`key_of_pitch`) for whatever takes its key; a whole pitch is the key's own frequency to the bit. Where a chunk begins, each note held whose channel still holds its number takes the pitch and pressure its cable then has, straight, without a glide: a mono note through `Mono::retune`. A mono group glides between its notes as it does between keys, from the pitches its cables gave them.
* **Run in two parts** (docs/engine/planning.md, section 4.1). What does not depend on such a group's voices runs over the whole span first; then what does runs in pieces cut at each sample where a gate changes, the notes heard between. A group whose cables come from after itself, or after another such group, by any connection, delayed or not, hears the keys.

Smart glide is off for a group that plays its cables' notes; its chords know notes by key.

### 2.3. By note

What is copied for the channels of the source a group's voices play, its cables' or the keys', connected into those voices, is heard by note: each voice hears the channel its note came by, while that channel still carries its note, and after, what it last heard, held (`Across::ByNote`; docs/engine/planning.md, section 5.1). A voice's note holds its channel while the channel's gate is still its number, where the group plays its cables' notes, or while its key is held and was pressed for it, where the group plays the keys (`VoiceBoard::owns`); a note's number and channel are set when it begins, moves legato, or is taken by smart glide. So an LFO made for each key, its rate by the key's velocity, moves the voice that plays the key, as one made in the voice would; and a voice ringing on after its key, through a release, a release hold, or the pedal, or with its key pressed again under it, holds where the LFO last was, where one made in the voice runs on. What a voice last heard, and what was on its way to it, starts again at 0 with its note. Held values start again at 0 with a new plan; rings carry as others do.

### 2.4. Sources of notes

A module whose voicing is per input note is a source of notes, its channels a group of their own after the groups of voices (`Copies::Notes`, `VoiceGroup::notes`). MIDI notes plays the keys (`ModuleSpec::plays_keys`; engine/src/modules/core/midi_notes.rs): a channel sounds while its key is held. Every other source, a sequencer (engine/src/modules/notes/), plays every one of its channels always, each hearing the keys' latest note, with a gate open while any key is held, as its root, and no fades (`Keys::root_playing`); a modulation from its channels into a global module hears its first. A stack (engine/src/modules/notes/stack.rs) gives its channels out as its sources' notes begin. Keys never reach a source's channels as voices. A group may play any source's notes by its cables, and hears by note only from the source it plays (section 2.3). A plan has at most 16 groups, 8 of voices and 8 of sources (`MOST_VOICE_GROUPS`, `MOST_NOTE_SOURCES`): past them, a flow with voices of its own is not a group, its voices its group's around it, and a source plays as a global module, its one channel hearing the keys' latest note (`Document::groups`, `Document::voice_groups`).

## 3. Giving out voices

A patch is poly with 1 to 64 voices (16 for a new patch), mono with glide, or mono retriggering (`Polyphony`). This, and everything in sections 3 and 6.1, is the note module's settings, in its category "polyphony" (engine/src/modules/core/note.rs), read through `Document`'s methods for each.

### 3.1. Taking voices

A patch runs its spares beyond its own voices, 8 for a new patch and 1 to 32 (`Document::spares`), for notes let go to ring out in and taken notes to fade out in; a mono patch has one voice of its own. The patch's old notes (`Document::old_notes`) say what becomes of the notes before when one begins: ring out, those let go ringing on through their release, or fade out, every note not held fading out in the fade time. A patch that has not said takes what its polyphony suits: a mono patch fades, as most mono synthesizers do, and a poly patch rings. A key pressed, poly or mono:

1. Where the patch holds at most so many notes (`Document::held`, none for all) and that many are held, the note held longest is released, as its key coming up would, so it rings out through its envelopes: for plucks, one held and the rest ringing. Its key is still down to everything else.
2. Where as many notes are held as the patch has voices, fading ones aside, the one held longest is taken: ringing out, it is let go as its key coming up would be, and rings on through its release; fading out, it fades too.
3. Fading out, every note let go and still ringing fades out. Ringing out, where as many ring as there are spares, the one that began longest ago fades, to make room.
4. The note takes the lowest voice not sounding; if none, which is only where more notes were taken within a fade than there are spares, the one fading longest, cut off.

A note fades down half a cosine to silence over the fade time, 3 ms for a new patch and 0.1 to 50 ms (`Document::fade_time`), where the voices are summed, and is let go at the first chunk after its fade, whatever its key and modules say:

       fade_gain(done) = 1/2 + cos(pi (done + 1) / length) / 2   for done < length, else 0

A voice not fading is added as it was, to the bit. Cutting a taken note off without a fade clicked; a straight line down 5 ms, as fades once were, has a corner at each end, and the corners are what is heard as a click, where half a cosine has none and is as clean at 3 ms. Under about a millisecond a fade catches a deep bass mid-swing, which is a thump whatever its shape: a patch heavy in sub takes a longer fade. A voice that nothing holds, let go to ring out, ends with its key as it always does, which is the patch's own sound at a key coming up.

### 3.1.1. Reusing old voices

Where the note's "reuse old voice if key is played again" is on, a key played again while a voice not fading out still sounds it, held or ringing, takes that voice, the newest such: none is let go or taken for it, the voice's note begins again in it (`note_on`, its modules going on from where they are, as each takes a note), and its old ring goes into the new note rather than beside it, as on a synthesizer with a voice for each key (RMPx). A note so begun is never a first note, though no key was held, as a legato note is not: the voice still sounds, so a module that restarts only at a first note, such as an oscillator so set, runs on through it, as RMPx's oscillators do when it opens a voice again. A key is the note's played key: for a cable's note, the key nearest its pitch. Mono passes it by. testing/tests/mono.rs holds it to the reference and to any blocks.

### 3.2. Mono

Mono is one note at a time and a stack of the keys held, up to 128. A key pressed with none held begins a note as a poly patch of one voice presses it (section 3.1), at its own pitch or, gliding always, gliding from the last (section 3.4), so a note still ringing in its release fades, or rings on beside the new one where the patch rings its old notes. One pressed while another is held moves the note to it; letting go of the key playing moves it back to the latest still held; letting go of a key held but not playing does nothing. Retriggering, a move is a new note (`note_on`, not first) at the new key's pitch and velocity, in a voice of its own, the one before taken as section 3.1 has it; gliding always, it glides there from where the note before had got to, still a new note, as RMPx's mono with portamento does. With glide, a move keeps the voice and the velocity, changes where the pitch is going, and tells the voice its note moved. Restarting the one voice in place, as mono once did, cut the note before off mid-wave and clicked.

### 3.3. Glide

Glide belongs to the note, not to a module, since the note reaches modules without connections; a slew on one connection would glide one oscillator and leave a filter's key tracking behind. A glide is by time, every glide taking the same seconds (0.1 for a new patch), or by rate, the same semitones a second (24); both are kept, so switching loses neither. The same glide moves a mono patch's note and smart poly glide's voices (section 7).

A glide is a line in semitones, a whole number of chunks long, the time rounded up to the next chunk, and moves only where a chunk begins, so where it is does not depend on the host's blocks (`Glider`). Its halfway, from 0 to 1 and 0.5 for a new patch, is how far of the way the pitch has gone halfway through the glide's time; 0.5 is a straight line, less hangs back and then rushes into the key, more leaves at once and settles slowly:

    chunks = ceil(samples / 32)                      samples = time * rate, or |distance| / semitones_per_second * rate
    u      = k / chunks                              at chunk k
    pitch(k) = from + (target - from) * u            halfway 0.5, and target exactly at k = chunks
    pitch(k) = from + (target - from) * (e^(c u) - 1) / (e^c - 1),   c = 2 ln((1 - h) / h)   otherwise

The bend is the MSEG's curved segment, the same code (calmsynth_dsp::mseg::Bend, dsp/src/mseg.rs), and h is held within 0.001 of either end as there. It is Serum's glide curve: Serum's knob s bends by 5 ln((1 - s) / s) (serum-notes/serum-preset.md, section 2.5), which is a halfway of s^2.5 / (s^2.5 + (1 - s)^2.5), so Serum's 0.25 is a halfway of 0.06 and its 0.4 one of 0.27. A halfway is a number a player can check by ear at the glide's middle, where Serum's knob is not. At 0.5 the line is worked as it was before glides could bend, to the bit, so no patch changes. By rate, the time is the rate's and the bend is over that time.

Taking the place from the start each time, rather than adding a step, arrives exactly. A glide of less than a sample is a jump. At the target the frequency is the key's exactly.

### 3.4. Always

`Glide::always`, for mono with glide and for smart poly glide: a key pressed with no key held still glides, from where the pitch of the note before is, as Serum's Always and most synthesizers' "always glide" do; without it, as for a new patch, such a note jumps to its key. Section 7 says what smart glide sets out from. It is a new note all the same: it takes a voice of its own as section 3.1 has it, and its envelopes begin. The pitch goes on gliding after the last key is let go, as the note rings out, so a note pressed while the last was still on its way sets out from where it had got to.

* **The first note** since the patch started over (the plugin made, or every note cut off by a change of polyphony or voices, section 3.5) has nothing to set out from and plays at its key. Setting out from the A at 440 Hz, or from any pitch the patch did not play, would be a sound nobody asked for.
* **After any silence**, however long, it glides. A time beyond which a note jumps would be a second, hidden setting; Serum glides after any gap too (measured: after 0.75 s of silence its next note glided from the last).
* **Release hold and the pedal** come before it. A key pressed while the last key's release is held back or kept by the pedal is legato already, a move and not a new note (sections 6.1 and 6.2), whatever Always says; Always decides only what a note after the patch has heard every key let go does. So the rule is one: a note begun glides from the last note's pitch, and a move glides as it always has.
* Retriggering mono glides only with Always: each note starts afresh, its envelopes with it, and its pitch glides from where the note before had got to (`Engine`, the glide of `Polyphony::MonoRetrigger`). Without Always it plays every note at its key.

### 3.5. Changing polyphony

Going from poly to mono or back, or changing the number of voices or spares, cuts every note off (every per-voice module is rebuilt for its new count). From one mono to the other does not.

## 4. When a voice ends

A voice is let go only where a chunk begins, so the moment does not depend on the host's blocks; it costs a finished voice at most a chunk more. It is let go when its gate is closed and none of its per-voice modules holds it (`Module::holds`), or when it was taken and has faded out.

* An envelope holds its voice until its release has run out. A patch with nothing holding its voice loses it when the key comes up.
* A sampler begun by its trigger holds its voice while a sample that does not loop plays (section 6.3).
* A part may hold its voice by its sound, never by its note. The gate closes with the key, envelopes release, dampers come down; only the engine's decision to free the voice is held off. The string holds by a count of samples since it was last heard, the resonator by its modes as they stand at the chunk's start; each rule falls the same however the stream is cut. So a patch of a mallet and a part needs no envelope. A voice that only rings is not a held note to the notes-held limit or to smart glide, and is still a sounding voice when a new note must take one.
* A global module is never asked.

A voice let go is told to each per-voice module (`voice_ended`), where the chunk begins and before anything played then. What still rings in it is stilled, as a string and a resonator hold sound for seconds, and the voice's next note would otherwise begin with the last one's ringing at the new pitch; so is every module that takes sound in: a delay's line, a reverb's tail, a filter's state, a compressor's gain reduction, so a delay per voice does not bring the last note's echoes back with the next. Each, given silence afterwards, gives what one built afresh gives (testing/tests/forgetting.rs). A voice's delay rings start afresh with its next note.

## 5. Where the voices are summed

The summed voices (engine/src/modules/core/voice_sum.rs) are where a voice ends: a gain for every voice whose output is all the sounding voices added in the order of their numbers, starting from nothing, each fading voice brought down its line. What comes after it is global. A per-voice module connected straight to a global one, the output among them, is summed the same way; and a per-voice module fed from the sum hears the sum in every voice.

A modulation for every voice connected to a global module is the exception: it brings the newest sounding voice's value alone, the voice whose note began last (`Across::Newest`), and nothing where no voice sounds. A modulation moves one thing, and the voices summed would move it further with every note held: an imported preset's LFO per voice on its EQ's gain made a chord of three 16 LU louder than one note, where Serum's was 4. Serum, Vital, and Phase Plant all hear the newest voice there. The newest is the latest begun among those sounding, ringing out or fading among them, so a note let go and ended hands over to the newest still sounding. Sound into a global module, which is not a modulation, is still the sum.

Sound that is one signal and not one for each voice, connected to the sound input of the summed voices, is added once, and goes through the sum's amplitude and dB once (`Document::played_as_one`). Such sound comes from a global module, a follower settled global, another sum, or the whole half of a module of two halves. A sum that hears any has a second body for it, global (`SummedVoices::past_ports`; the planner and the reference scheduler each make it): a gain whose amplitude and dB rest where the sum's do, are set with them while playing, and hear whatever the sum's hear, a signal for every voice bringing the newest sounding voice's value alone, whatever brings it, and nothing where no voice sounds. Its sound goes wherever the sum's own goes, through the output's part of the sum's minimixer where that is in use; the input's part it does not pass.

So an oscillator for all voices into the sum is heard once, the same with a chord down as with nothing, at the sum's amplitude and dB as they rest, and sounds with no key held; ocean waves of noise over a pad are made so. An envelope multiplying the sum's amplitude closes it to such sound between notes, the newest voice's envelope being what it follows, and nothing being what a modulation brings with no voice sounding: sound that is to carry on under the notes regardless is connected past the sum, to what the sum feeds. A sum that feeds nothing gives it nowhere to go.

Until 27 November 2026 such sound was played past the sum altogether, to each input the sum's outputs fed, and the sum's amplitude and dB did not touch it (Rory: "it should still 'go through' the voice sum (the amplitude and db values, if they are there), it just shouldn't get any louder if it's already one thing"). A patch saved before then, in format 11 or earlier, is loaded as what it played: each such connection is made into one to each thing the sum fed (`Document::keep_past_the_sums`, patchfile/src/migrate.rs), so that it sounds as it did.

## 6. Between the keys and the patch

### 6.1. Release hold

`Document::release_hold`, in seconds, 0 for none: every key's release is held back so long before the patch hears it, whatever the patch, mono or poly, so a note stays held and a chord played soon after can take it up (section 7). In a mono patch, a key pressed within the hold of the last is legato. A key pressed again while its release is held back has the release at once, just before it is pressed. The engine keeps a count of samples since the stream began and, for each key, when its release is due, and cuts spans there as at what is played, so a held release is heard at its sample whatever the host's blocks. Releases due at once come in the order of their keys, before anything played then.

### 6.2. The sustain pedal

While the pedal is down every key's release is kept, and a release held back and falling due under it is kept likewise. When the pedal comes up every kept release is heard at that sample, in the order of the keys, in the pedal event's place among what is played then. A key pressed again while its release is kept has the release first. A pedal put where it already is changes nothing. So every patch has the pedal with nothing wired, which is what a piano's dampers do; a key kept is a key still down to everything, the notes-held limit and a mono patch's held keys among them. Every note carries the pedal's state, and the note module gives it out, for a damper that follows the pedal and not only the key.

### 6.3. Begun by a trigger

Every source that a note restarts by its retrigger setting may instead be begun by a trigger of its own: the VA, wavetable, MSEG, sample and hold, classic FM kit, sampler, and granular oscillator, each with a retrigger of "every trigger". The module then has a trigger input, a gate resting at 0, what is connected adding, and no note restarts it. At each sample at which a voice's trigger opens (rising to 0.5 or above, as an envelope's gate does, and closing below 0.45), the voice begins again as a note that restarts it would begin it, before that sample is played: an oscillator's phases go back to their start, an MSEG to its first point, a sample and hold takes a value, a sampler and a granular oscillator begin their recording. Connected to an envelope's end output it begins as the envelope finishes; to a rhythm, on every step.

`Triggered` (engine/src/module.rs) wraps the module where its retrigger says so, and nowhere else, so that nothing else pays for it. It keeps each voice's trigger as heard, and cuts the span it is given at every sample where any voice's trigger opens: the piece before is played, each voice whose trigger opened there is told to restart (`Module::restart`), and the rest is played. A module gives the same samples however its spans are cut, so this gives what a sample at a time gives, and the reference scheduler needs nothing of its own. Where every voice's trigger holds one value on the side its gate is on, the span is passed whole. A voice let go forgets its trigger, so that its next note hears it afresh.

A sampler begun by its trigger is silent until it opens, and holds its voice while its sample plays, unless it loops (section 4): one begun as the voice's envelope ends, such as a key's release noise, is heard whole. Its voice let go, it is silent until its trigger opens again.

## 7. Smart poly glide

`Document::poly_glide`: off, retargeting, nearest, or from the last note, and a chord window (50 ms by default). Retargeting and nearest: a poly patch's notes take the voices of the chord before and glide them to their keys, by the patch's glide, legato. From the last note (section 7.2) makes no chords.

* A chord opens with a note played once the last chord's window has closed, and takes notes for the window. The voices held when it opens (sounding, not fading, gated) are the chord before's, and may be taken for as long as they stay held, which a release hold keeps them; a voice the notes-held limit released is not.
* A key still down keeps its note. Once any of the chord before's keys has been let go while the chord is open (its release held back or kept by the pedal, so its voice is still held), only voices whose keys have been let go may be taken, besides those the chord has already taken. So holding one note of a chord and letting go of the rest, the new notes take the voices let go and the note held stays. Where no key has been let go, as played legato with every old key still down, every held voice may be taken.
* A note takes one and glides it; the voice is told its note moved the first time the chord takes it, so an envelope may retrigger. The old key's release, when it comes, lets nothing go, as the voice plays the new key.
* **Retargeting:** as each note comes, the chord's notes so far and the old voices are paired again, the pairing that moves least in all with none crossing (`polyphony::pair`), and a voice whose note changes turns to it from where it is.
* **Nearest:** each note takes the nearest free old voice for good; of two as near, the lower, then the lower numbered.
* A note with no voice to take waits until no voice of its chord is gliding, then begins as a note of its own. A chord that has taken nothing, as from silence, plays at once, so from silence smart glide sounds as none, to the bit. A note let go while it waits is never heard. A chord opening starts the last one's waiting notes.

The pairing. Pitch is on a line, so where notes and voices are as many, the two sorted and paired in order is best. Where they are not, which of the more to leave out is found by dynamic programming over the two sorted lists, O(m p):

    best[0][0] = 0
    best[i][j] = min( best[i-1][j-1] + |note_i - voice_j|,
                      best[i-1][j]  if notes are the more,  else  best[i][j-1] )

walked back from the end, leaving out wherever that is as good as pairing, so that of pairings as good the lower pitches are paired. Nothing is allocated.

### 7.1. Gliding always

With Always (section 3.4), a chord opened with no voice held, every key let go and heard so, takes the last chord's pitches instead of its voices, where they have got to: the chord keeps each of its notes' pitch moving on, as its voices glide, after the voices have ended, however long the gap. A note that takes one of these pitches begins as a note of its own, in a voice of its own as section 3.1 has it, with its envelopes beginning, its pitch setting out from there and gliding to its key; from then on it is the chord's, as a voice taken is, and retargeting may turn it to another of the chord's notes. Everything else is as above: retargeting pairs again as each note comes, nearest takes for good, and a note beyond the last chord's pitches waits until the chord's voices have arrived. The last chord is every note of the chord most lately opened, the ones that began at once or after waiting among them. The first chord since the patch started over has nothing to set out from and plays as none.

Without Always, a chord after every key is let go sounds as none, to the bit.

### 7.2. From the last note

Serum's poly portamento (measured in CalmSynth-Factory, studies/dubstep-basses.md, section 9.4). Each note begins as a note of its own, in a voice of its own, at the pitch the note struck last has at that moment, wherever that has got to on its own glide, and glides to its key by the patch's glide, its time or rate and its halfway. The notes before are not taken: they ring on, at their own keys, until their keys come up. So a chord played over a held note fans out from it, every new note gliding from the one pitch and arriving together; and a chord of as many notes as the last, played over it, sets out entirely from the last note struck, the old chord sounding on under it.

The note struck last is the latest note begun, kept gliding after its voice has ended. A note begun with no key held (no voice held: a release held back, or kept by the pedal, still holds one) plays at its key, as Serum's does: Serum, played a note, a gap, and then a chord, jumped the chord's first note to its key and glided the rest from it. So from silence a chord fans out from its first note, and a bass line played legato glides note to note. With Always, a note begun with no key held sets out from the note struck last too, after any gap; the first note since the patch started over plays at its key. There is no chord window: every note is paired with nothing.

## 8. Tests

* testing/tests/voices.rs: a chord is the sum of its notes; a modulation from every voice into a global module the newest voice's; a gain told to be global before the sum gives one signal, added once; sound for all voices into the sum added once whatever is played; a voice ends with its key if nothing holds it; an envelope holds it through its release; fading out, with every voice sounding the oldest note fades down half a cosine in the fade time, and then to the bit what it would be had the note never been; ringing out, a note taken from full voices is the same to the bit as its key let go then; fading out, a note ringing in its release fades when the next begins; a note beyond those held releases the oldest held as its key would; more taken than spares cuts the one fading longest; a global envelope at every note or the first, open while any key is held; an oscillator starting with the note; a module added under a held note joins it; a change in voices cuts every note; the note module's signals; release hold and pedal, each to the bit; mono legato within the hold; an envelope told to retrigger on glide.
* testing/tests/mono.rs: legato with glide and retriggering; a retriggered note fades the one before out in the fade time beside it; a bent glide on the formula, worked in the test, at every chunk, so far of the way at its middle as its halfway, and arriving exactly, by time and by rate; Always from a note finished and from one let go mid-glide, the first note jumping, a glide after two seconds of silence, retriggering unmoved by it, and the note after a gap a new note to an envelope; a bent glide gliding always the same in any blocks. All are held to the reference. engine/src/polyphony.rs's own: glides by time and rate arriving exactly, a jump for no time, going back to the latest key held; a straight glide the line it was, to the bit; the curve against the formula from a halfway of 0.001 to 0.999, and Serum's knob against it; Always from the last but not the first, and forgetting the pitch on starting over.
* testing/tests/glide.rs: a chord gliding the chord before's voices, halfway and arriving exactly; a voice taken gliding bent, its halfway at its middle; retargeting against nearest; a note beyond the old voices joining when they arrive; old voices not taken let go when their hold is over; from silence as none, to the bit, and after a gap without Always; a voice the held limit released not taken; a key still held keeping its note while voices let go are taken, in both modes; with every key still held, the chord taking them. Gliding always: a chord after every note has ended setting out from the last chord's pitches, halfway and arriving exactly, in both modes; pairing as legato does; a note beyond them waiting; the first chord as none. From the last note: a chord over a held note fanning out from it, halfway and arriving together, the held note untouched; a chord from silence fanning out from its first; a chord setting out from the note struck last, in either order, the old chord ringing until its keys come up; the halfway bending it; after a gap a jump, or with Always a glide, the first note jumping. Each is the same in any blocks and as the reference. The pairing is held to a brute-force search over 2000 random sets; engine/src/polyphony.rs's own hold the chords' pitches set out from, from the last note and gliding always.
* testing/tests/instrument.rs: a voice taken while a part rings is stilled.
* testing/tests/notes.rs, section 2.3: an LFO made for the keys' channels and the velocity, heard by note, sound as the same made in the voices to the bit while every key is held, the group playing the keys or its cables, the LFO a sample late or not; a voice outliving its key holds what it last heard, and is the same until then; each the same in any blocks, as the reference, and split. About one random patch in seven has a connection by note, which found a delayed one from before the cut written before the voices begun within the span were.
* testing/tests/notes.rs, section 2.2: a group cabled straight from MIDI notes plays as one that hears the keys, to the bit, the patch's own group or a flow's, poly, with two voices, and mono either way; 4 added to the pitch on the way, by a gain or by a function of x + 4 with its range any, plays every key a third up; a gate let through only above a key splits the keyboard; a pitch moving under held notes, a release hold of 20 ms, the pedal down over a release, and a global oscillator that follows the keys; each the same in any blocks, as the reference, and split. The random patches cable a group's note from MIDI notes, straight or through a gain for each part, so that about one in nine plays its cables' notes; this found the reference not emptying what was on its way along a delayed connection into a channel when its key was pressed again, which the engine does.
* testing/tests/groups.rs: section 2.1: a flow with voices of its own a group, its modules its voices; each group playing by its own polyphony as alone; the same in any blocks, as the reference, and split; a flow given voices of its own having a note, and keeping it through a file.
* testing/tests/triggers.rs: a sample begun by an envelope's end silent until then, playing what a note begun then plays, to the bit, and holding its voice to its own end; a saw restarted by a square giving its note's first two samples at every opening, to the bit; with nothing at its trigger, no note restarting it; the VA, wavetable, MSEG, sample and hold, FM kit, and sampler begun by one square the same in any blocks and as the reference has it. Restarting a sample late, and the sampler not holding its voice, were each caught. The random patches draw every trigger among the oscillators' retriggers.
* testing/tests/midi.rs, section 1.2: the note timing gives each of two notes what was said before it, in each of its four readings; two notes held together keep their own whatever is said after; the same in any blocks; what is not a number is nothing; a crotchet at the start until a host says; a mono note played legato takes the new note's, and the old one's again when it goes back.
* testing/tests/midi.rs: the pitch wheel bending every note by the bend range; the mod wheel and its fine part; channel and key pressure; each note's random number and order; the MIDI controller module; all the same in any blocks. The reference scheduler passes over the wheels and pressures, which do not change the graph's consequences (docs/testing.md, section 1).
* The random patches set mono with short glides, bent half the time and gliding always or not, held counts, smart glide in every mode with short glides gliding always or not, release holds, and the pedal, so the scheduler and shard tests hold all of it to the reference. The engine and the reference share `Mono`, `Chords`, and `Glider`, which therefore have tests of their own.
* Deliberate breakages caught: voices let go at any span, a voice's rings not restarted with its note, the newest voice taken in place of the oldest, every note reported as the first, nothing holding a voice, a global module told the wrong note, voices summed in falling order, a released key leaving the global gate open, the engine not telling a voice's modules it was let go.

## 9. Open

* MPE and CLAP's per-note expressions beyond pressure: a note is known by its key alone and its MIDI channel is dropped, so two notes of one key on two channels are one, and a channel's pitch wheel bends every note. Per-note bend, pressure, and controller 74 need the voice board to know notes by channel and key.

* Notes by cables (section 2.2): a gate fed by anything that follows MIDI notes begins a note at every new value, so a smoothly moving gate begins one every sample; only an output that declares it gives note numbers should be heard so (docs/ideas.md, section 2.2), and anything else open at 0.5. A pitch followed only where chunks begin steps every 32 samples; smart glide does not yet work on such notes; and a held-back release waits for the next chunk.

* A per-voice module connected straight to a global one other than through the summed voices is summed without complaint, which is how the old chords fault could be built. Refusing such a connection, the output perhaps excepted, is not done.
