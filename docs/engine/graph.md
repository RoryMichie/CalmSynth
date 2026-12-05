# The patch as a graph

A patch is a document (engine/src/document.rs): modules, the connections between them, where each input rests, and how the patch plays its notes. It is a free graph; any output may be connected to any input, and cycles are allowed under one rule (section 3.2). The document is the editing side's; the planner turns it into a plan (docs/engine/planning.md).

## 1. The document

* **Modules,** each a spec (section 4) with a voicing (docs/engine/voices.md, section 2), a name the player hears, a generation, and whether it is muted, soloed, or bypassed. A module is named by a `ModuleId`, a number never reused within the document; modules are kept in the order they were added.
* **Connections,** each named by a `ConnectionId`, never reused, and kept in the order they were made. That order is part of the patch: an input adds its connections in that order, and a different order gives different bits.
* **Rests:** where an input rests, where the patch sets it; otherwise where the spec says. Setting a rest changes no module's state.
* **Polyphony, glide, notes held, release hold, and smart poly glide** (docs/engine/voices.md).
* **Flows:** each module is in one flow or none (docs/engine/flows.md).
* **A lineage:** a number given when a document is made and kept by every copy of it, so by a patch through all its edits. A new document, as one loaded from a file is, has a new lineage. Module numbers start from 0 in every document, so a number says which module only within one lineage; the planner carries state by number only within it (docs/engine/state.md, section 3).

Every document is made with its output module, which cannot be removed. The note and the summed voices are core modules too (`ModuleSpec::is_core`): every patch has one of each, named by its kind alone, and the gestures neither add nor delete them.

A module's name is its kind's short name and the first number from 1 that no module has after it ("VA1"), or for a core module the short name alone. A rename must have something besides spaces and be unique.

## 2. Ports

A port has a `Signal`: `Stereo` (two channels), `Mono` (one), or `Many(n)` for the hidden link of a module of two halves alone (section 5). Nothing else in the engine sets sound apart from a parameter.

Where a connection joins ports of different widths:

* a mono signal is heard alike on both channels of a stereo input;
* a stereo signal reaches a mono input as the mean of its two channels, `(left + right) * 0.5`, so a signal sent to both sides and brought back is the signal it was.

### 2.1. Inputs

An `Input` (engine/src/module.rs) says:

* `audio`: whether it is for sound. Sound and parameters carry the same signal; the flag only tells the controller to join sound to sound straight and anything else to a parameter by way of a modulation.
* `rest`: what it hears with nothing connected, in its own units.
* `unit`: as spoken after a number, "Hz", "semitones", "dB", or empty for a plain number.
* `usually`: whether a new connection adds or multiplies (docs/engine/modulation.md, section 1).
* `map`: nothing, pitch, or dB (docs/engine/modulation.md, section 2).
* `depth`: where a modulation made for a new connection starts, its minimum and maximum, audible and modest.
* `used`: whether the module listens to it as its settings stand. An unused input keeps its rest and connections and is saved, so nothing is lost when a setting takes it up again; the controller does not show it. An oscillator's pitch is unused at a key tracking of 0, and its frequency is used only then.
* `step`: a nudge of its own; otherwise a nudge is half the depth's span where it adds and 0.1 where it multiplies.
* `straight`: whether what is connected is heard as it is, never through a modulation: gates and triggers, where a minimum and maximum would only move the threshold, and the inputs of comparing, logic, and arithmetic.
* `range`: how far a host's automation of the rest reaches; otherwise by unit: 0 to 20 kHz, 0 to 10 seconds, 0 to 100 ms, -48 to 48 semitones, -60 to 24 dB, 0 to 1 cycle; for a plain number -1 to 1 where straight, 0 to 2 where it multiplies, 0 to 1 where it adds.
* `category`: the branch the controller's tree shows it under, for a module with many ports. "minimixer" is the minimixer's (docs/engine/minimixer.md), which `ModuleSpec::inputs` puts after a kind's own (`ModuleSpec::own_inputs`) on every module that makes or works on sound.
* `half`: which half of a module of two halves it is in.
* `steps`: whether a rest set while playing is heard at once, rather than in a straight line over 5 ms (docs/engine/state.md, section 4): a flow's choice control, whose line would pass through the options between (`Input::stepping`).

The constructors set these together: `audio` (stereo, rests at 0, adds), `parameter` (mono; depth -0.1 to 0.1 where it adds, 1 to 2 where it multiplies), `stereo_parameter`, `gate` (straight, depth 0 to 1, nudge 1), `straight` (stereo, adds), `frequency` (stereo, Hz, adds, depth -1 to 1 Hz), `decibels` (mono, dB map, adds, depth 0 to 6 dB, nudge 1 dB), `pitch` (stereo, semitones, pitch map, adds, depth -1 to 1).

### 2.2. Gates

A gate opens at 0.5 or above and closes only below 0.45 (`GATE_OPENS`, `GATE_CLOSES`, `module::Gate`), so a signal hovering at the line does not chatter. A gate from 0 to 1, as the note's and an envelope's are, opens halfway; a signal from -1 to 1 that is to open on its positive half is moved there by a modulation first. Each module that has a gate keeps the gate's state itself and looks for edges every sample.

### 2.3. Outputs

An `Output` says its signal, whether it is sound, whether it is in the units of whatever input it goes to (`in_units`, a morph's targets, which a gesture connects to a parameter straight and not by a modulation), and its lowest and highest: where its signal usually lies, sound from -1 to 1, an envelope from 0 to 1, a modulation from its minimum to its maximum. Anything may go beyond them; they are what a modulation made from the output takes as its ends. `ModuleSpec::output_range(port, rests)` gives the range as the patch stands, given where the module's inputs rest, where it depends on them, as a map's does on its entries' outs; `Document::output_range` asks it. `Output::sound()` gives a modulator's output out as sound, its range kept (docs/principles.md, section 5).

### 2.4. An oscillator's ratio and linear pitch

Two inputs beside an oscillator's pitch (engine/src/tuned.rs; Rory, 3 December 2026: "a ratio setting on oscillators (multiplies their pitch) and also a linear-pitch setting that changes it in hz ... The linear pitch one only appears when keytracking is on of course, since frequency already does that otherwise ... They all come next to one another"):

      hertz played = hertz of the pitch, or the frequency, * ratio + linear pitch

* **Ratio** rests at 1 and multiplies: 2 is an octave up, 3 an octave and a fifth, 0.5 an octave down, as an FM operator's ratio is. It multiplies the frequency too, where the oscillator has no key tracking.
* **Linear pitch** rests at 0 and adds hertz, after the ratio: the same number of hertz at every key, where the pitch's semitones are more hertz the higher the key, so two oscillators so detuned beat as fast all over the keyboard. Where the oscillator plays its frequency, which is hertz already, it is not listened to (`used`), and keeps its rest and connections. A kind with a key tracking but no frequency, a sampler or one of Surge's, listens to it at any tracking, having nothing else in hertz.
* Each has as many channels as the pitch, and what is connected adds. A host's lane reaches a ratio of 0 to 16 and a linear pitch of 1000 Hz either way; set by hand they go further, and nothing is held: hertz taken below 0 are what a frequency modulated below 0 is. The linear pitch is a pitch and not a rate, so tempo sync leaves it. Randomize leaves both at rest, in tune.
* The kinds: every oscillator with a pitch, the basic waves, the wavetable, the sample and hold, the sampler, the granular, Surge's eleven, and the additive sources; not the FM kit, whose operators have ratios and fixed frequencies of their own, nor the MSEG, whose speed is its ratio. Each lists them straight after its pitch, and its frequency where it has one, by `tuned::ratio` and `tuned::linear`: pitch, frequency, ratio, linear pitch, in a row, for which the basic waves', the sample and hold's, and the wavetable's frequency moved up beside the pitch. A patch file names ports, so one saved before loads as it was. The additive sync source has a ratio already, the follower's against the leader, and calls this one "pitch ratio".
* No kind works them out. `spec_to_build` builds such a module as `Tuned`, within whatever else it is built as, stacked, undersampled, companded: it gives the module its pitch input's hertz changed and every other input as it was, copying nothing else (`Inputs::replacing`). While the ratio is 1 and the linear pitch 0 through a span for every sounding voice, the module hears its own inputs untouched, the same bits as before there were either. A module of partials is never built alone, and its chain does the same to the member's pitch at every sample (`tuned::chain_ports`, engine/src/partials.rs).

## 3. Connections

A `Connection` has an output (`from`), an input (`to`), a side, whether it is delayed, and whether it adds or multiplies (`combines`), which starts as the input usually has it and may be changed.

### 3.1. Sides

A connection reaches both channels of its input, or the left or the right alone (`Side`). One side is refused on an input with one channel. To one side, a signal with two channels brings its channel of that side, and one with one channel its one; so a connection to both is, to the bit, one to the left and one to the right. The rest is one number, heard on both sides. The same two ports may be connected once to each side and once to both; the same pair and side twice is refused. Where a connection to one side has a delay, the ring of the side it does not reach is neither written nor read.

### 3.2. The rule of cycles

With its delayed connections taken out, the patch has no cycle. A delayed connection carries one sample of latency, which is what lets a cycle run (docs/engine/planning.md, section 3).

* `connect` makes a connection delayed where it would close a cycle: where the module it arrives at already reaches the module it starts from along undelayed connections. A module connected to itself is delayed.
* Delay may be put on any connection, and taken off only where the rule still holds (`EditError::WouldCloseCycle`).
* A delayed connection stays delayed when the cycle it closed is broken elsewhere, so no edit changes a connection the player did not touch. As the flag is in the document, the sound is a function of the document and not of the order it was built in.
* Deleting never breaks the rule.

### 3.3. Modulations

`Document::modulate` adds a modulation module, takes the modulator's lowest and highest from its output range as the patch stands, connects the modulator to the modulation's signal, and the modulation to the input, on the side asked; either connection that would close a cycle is delayed. The module itself is engine/src/modules/core/modulation.rs; what it means is docs/engine/modulation.md.

## 4. Specs and settings

A module is described by a spec (`ModuleSpec`, engine/src/module.rs), fixed for the life of the module. It names its inputs and outputs, says what it usually is (per voice, global, or follow) and whether the patch may say otherwise, how late it is, how many bytes building it allocates for a given number of voices, and builds it. It may also say it is core, a modulation, an oscillator (whose voicing a new oscillator inserted beside it takes), where the voices are summed, that it reports (docs/engine/reports.md), that it has two halves, how it is made when inserted free (`freed`: an oscillator with no key tracking at 2 Hz, running free, for all voices) or into a path of sound (`threaded`: a sample and hold set to hold its input at 8000 Hz), and what wavetables or samples a saved patch carries for it. A spec whose build depends on where the patch has its inputs rest gives itself back with them (`at_rests`), which the planner asks for as it builds a module: the instrument kit evens its keys by measuring itself, and measures itself as the patch has it, so a rest moved while the kit plays is taken up when the kit is next built.

Settings (engine/src/settings.rs) are what about a module is not an input: an oscillator's shape, which wavetable, how many bands. A setting is a number with a unit, a whole number in a range, a choice, a switch, a table, a key, a sample, or a formula. Changing one makes a new spec (`with_setting`), which `Document::replace` puts in the old one's place: the name, connections, and rests are kept port for port by number, the rests of ports the new spec lacks are forgotten, a connection to such a port is refused (`DifferentPorts`), and the generation is counted up, so the planner builds the module anew and what it held while playing is lost. An MSEG's points are split and removed by `replace_moving`, which moves connections with their inputs.

Every kind of module but the output is listed once in engine/src/kinds.rs by two names (5 November 2026): its shortname, which the engine, saved patches, and requests call it by, and its title in the player's list; then its tags, whether the player may insert one, and how a new one is made. A shortname is what the kind is and, where it did not come from CalmSynth itself, where it came from in brackets, "Korg 35 (Surge XT)", "Galactic (Airwindows)", "Density (Airwindows port)" (9 November 2026; before that, a path of categories, "filters/surge xt/korg 35"). A new one in a patch is named after its title in lower case, "korg 35 1", unless the kind has a short name of its own. Shortnames never repeat, letter case aside; nor do titles as the list says them, which add the origin in brackets where two are called alike, "chorus (Surge XT)" beside "chorus", CalmSynth's own keeping its title alone, or failing one, Chris's own Airwindows effect beside its port, "Galactic" and "Galactic (port)" (`kinds::shown_title`). A kind's tags are what the player's list finds it by (docs/controller/dialogs.md, section 1): first what it does, one of `FUNCTIONS` (oscillators, kits, physical, additive, filters, distortion, effects, mixing, modulators, gates, transforms, DSP code, notes, flows, debugging, Rory's specials); then any of `TAGS` more, what kind of effect, "reverb", "delay", "modulation effects", "dynamics", "pitch", "EQ", "tape", "lo-fi", "granular", "spectral"; then where it came from, one of `ORIGINS` (CalmSynth, Surge XT, Serum, Airwindows), and "port" for an Airwindows effect ported to Rust. An Airwindows effect's tags come from its category (`kinds::airwindows_tags`): its filters, biquads, and XYZ filters are among the filters, its distortion, clipping, saturation, and amp sims among the distortion, and the rest among the effects, with reverb, dynamics, pitch, lo-fi, or tape where one fits, and the category itself after. The core modules have no tags. A kind moved or renamed puts its old shortname in `RENAMED`, so that old patches and requests still find it; a request may also name a kind by its title, or as the list says it, where only one kind has it (`kinds::by_key`). What goes by category (the minimixer, Randomize) goes by what a kind does, `Kind::function`. The plugin's catalogue, the patch file's blanks, and the tests every kind is held to all read it, so a new kind is added there and nowhere else. Every kind and each of its parts is described in engine/src/about.rs.

## 5. Modules of two halves

A spec whose `link_channels` is above 0 is a module of two halves (`module::Half`), made for the instrument kit, whose parts are worked once for all the voices: a voice half, run for each voice as a per-voice module is, and a whole half, run once for the patch as a global module is. Each port is marked with its half (`Input::whole`, `Output::whole`). The patch sees one module, per voice, its voicing fixed.

The planner, and the reference scheduler likewise, make two bodies of it, each a slot of the plan, laid out by `module::half_ports`: the half's ports in the module's order, then the hidden link, which is the voice body's last output and the whole body's last input, of `link_channels` channels (`Signal::Many` beyond two). The link is a connection the document never sees, adding, from a per-voice body to a global one, so it is the voices summed, as any such connection is, and padded for latency like any other. `whole_latency`, `whole_memory`, and `build_whole` are the whole half's. From there on everything is as for any module, slots being bodies: the graph, the groups, the latency, what a connection does, and the carrying of state, which is keyed by the module and its half. A rest is set by the module's own port number, which each slot keeps for its ports. What follows the whole half's outputs is global; what follows the voice half's is per voice.

The whole half is told where the voice half's inputs rest, which it does not hear, by `Module::rest_moved` (docs/engine/state.md, section 5).

## 6. Muting, soloing, and bypassing

Each module carries muted, soloed, and bypassed, saved with the patch. engine/src/silence.rs works out which connections are not played; `Document::connections_played` leaves them out, so the planner and the reference both play the patch without them, and every mute or solo is a new plan.

* **A mute:** every connection out of the module, and out of every modulation whose modulators are all muted (a modulation left without its modulator would hold the input at its minimum). The muted module still runs, so unmuted it is where it would have been.
* **A solo of a module with a sound connection** (one into an input for sound of a module that is not a modulation): every sound connection into anything downstream of it by sound that comes from neither it nor anything downstream of it. Soloing one of two oscillators into a filter takes the other's connection away. Modulations into the soloed path are left alone.
* **A solo of a modulator:** every connection from a modulation into the modules it modulates (through its modulations or directly), unless the modulation's modulators include something soloed.
* Two solos keep what either keeps. A module both muted and soloed is muted.
* **A bypass:** the module's first sound input is joined to wherever its first sound output went, so its sound goes past it. `Document::connections_played` plays each connection into that input instead to each place the output went that is not silenced, onward past every bypassed module in a row, delayed if any connection on the way is, and taken up as the last is; nothing the module gives is played. It still runs, hearing its inputs' rests where they were joined past, so put back it begins from silence. A core module, and one without both a sound input and a sound output, cannot be bypassed: a source is muted instead. A ring of bypassed modules goes nowhere.
* **Silenced modules,** for the controller to say: not muted, not modulations, with something going out and all of it silent or into modulations all of whose connections out are.

### 6.1. Autostack

A module that works on sound may be stacked (Rory, 28 November 2026; engine/src/stacked.rs): played as so many of itself in a row, 1 to 64 (`MOST_STACKED`), each hearing the one before at its first input for sound, and the last giving the module's outputs. Eight all-pass filters, or four of a filter for a steeper one, are then one module, with one set of inputs. The count is the patch's (`Document::stacked`, `set_stacked`), kept with the module as its tempo sync is, and offered as the setting "autostack" after the spec's own (`Document::settings`), so the controller, the command line, and the protocol set it as any whole number.

* **Which modules:** those `stacked::stack_ports` finds ports for: a first input for sound and a first output for sound of one channel or two, on a module that is not core, a modulation, a flow or a choice within one, a source of notes, of two halves, or a carrier of partials, and does not make sound rather than work on it (an oscillator, a kit, a bow, breath, or mallet, `minimixer::makes_sound`). The same test says which modules are duplicated before themselves (section 7).
* **How it is played:** `spec_to_build`, which the planner and the reference scheduler both build by, gives a spec of the row in the module's place (`stacked::Stacked`), whose module runs its instances one after another over each span from buffers of its own. So the patch and the plan have one module still: its minimixer is around the whole row, the dry the sound before the first instance; a bypass goes past the whole row; a rest set while playing reaches every instance; and its state is carried from plan to plan by the module's number. Within a cycle's program the row ticks where its kind does.
* **What every instance shares:** the module's other inputs, as they arrive, and its voices, so what one draws at random the others draw alike. Only the last instance's other outputs are given, and only it reports.
* **Latency:** the row is as late as its instances together (`stacked::latency`), and what goes beside it is padded by that.
* **Changing the count** counts the module's generation up, so it is built anew and starts from silence.
* **Copied** with the module by duplicating, by replacing where the new kind can be stacked, and by inserting from another patch. Saved as `autostack`, only where above 1.

Open: an instance after the first hears a parameter input as it arrives and not later by the latency of those before it; a shaper reckoning its own static auto gain (docs/engine/minimixer.md, section 3.1) gives the last instance's makeup alone.

## 7. Edits as a player makes them

engine/src/gestures.rs makes the player's edits out of the document's: connecting is straight where both ends are sound or the input is straight, and otherwise makes a modulation at the input's depth; deleting a module joins what fed its sound to where its sound went, but a source for every voice only to a module per voice, so nothing is joined past the voice sum to the output or a global module, where its voices would be summed without the sum's amplitude and what moves it; inserting goes between, before, beside, or free; swapping two modules trades what comes into their first sound inputs in use and where their first sound outputs go, and moving one takes it out as deleting would and threads it in between or before, connections to and from modulations staying with their module either way; the voice sum is swapped and moved as any module is, the one core module that is, so a filter swapped with it goes after it, and the sum moved closes up behind it whatever the voices; a module a swap or a move takes across the sum, into the voices or out of them, is made to follow its inputs, so it plays as its new side does, where kept per voice after the sum it heard the whole sum in every voice, summed again, and kept for all voices before it took no part in each voice's envelope (`follow_across`, Rory, 10 November 2026: "what does it sound like if this filter with nonlinear stages becomes global?"); one that stays on its side keeps what it was told; moving a connection's end, or swapping where two come from, keeps a modulation's range where the unit allows, reading it against a new modulator's range (`gestures::{swap_modules, move_module, move_connection, swap_connections}`, Rory, 5 November 2026). Each of the four keeps the numbers of the connections it rearranges where it can (`Document::reroute`), and is refused, leaving the patch as it was, where it would leave a connection delayed that was not, a loop the player did not make: feedback is made by connecting; replacing keeps what it can by port name; a module whose outputs are one sound in parts (`ModuleSpec::gives_parts`, a band splitter) gives the sound on from every part wherever any module would from its first, inserted between, before, beside, or from a patch, and in place of another; replaced by a module of one sound, everywhere any part went is gone to from it; swapped, moved, or duplicated, its parts go as one, but a swap or a move of one with a part taken elsewhere takes its first part alone, the others staying with it (`gestures::collapse_parts`); a setting that adds parts connects them wherever the last goes, and one that takes parts away folds them into the new last, refused where one of them goes where it does not (`gestures::change_spec`, Rory, 6 December 2026); duplicating copies a module with its settings, rests, voicing, and tempo sync, and every connection to or from it, each to or from the same module as the original's. A modulation is part of a connection, so one the original hears, or is the signal of, is copied with it, with the modulations of its minimum and maximum in their turn; a modulation the original only moves the minimum or maximum of is another connection's, and the copy moves the same one. Mutes and solos are not copied. A module that works on sound, an effect (`stacked::stack_ports`, section 6.1), is copied before itself (Rory, 28 November 2026): beside it, with the same connections, it played the sound twice over, which nobody duplicating a filter wants. Nothing the original gives is copied; the connections into its first input for sound are moved to the copy's, keeping their numbers, and the copy's first output for sound goes into the original's first input for sound alone. What else comes into the original is copied as above, modulations and all. docs/controller/tree.md describes them.

## 8. Tests

* testing/tests/document.rs: the rule of cycles through any run of edits, what a new connection starts as, and which modules are per voice.
* testing/tests/signals.rs: what an input hears of its connections and channels, sides among them.
* testing/tests/tuned.rs: an oscillator's ratio and linear pitch (section 2.4): the ratio multiplying a frequency to the bit and a pitch as 12 semitones do, the linear pitch the same hertz at any key and after the ratio, each side by its own, not listened to beside a frequency, at rest the same bits; modulated, with a rest set while playing, the same in any blocks, among shards, and as the reference, saved and loaded; an additive source's by its chain; every kind that has them having them in a row beside its pitch, described, built with them, heard, and never giving anything but a number at a ratio of 0 or hertz far below 0.
* testing/tests/halves.rs: a module of two halves, with calmsynth_testing::TestOnlyHalves, against the reference in any blocks and among shards; what follows each half; a plan made again carrying both halves.
* testing/tests/silence.rs: a mute or solo plays exactly as the patch would with the connections it silences taken out by hand, to the bit; a modulation goes with its modulator; a bypass plays as the patch with its sound joined past the module by hand, alone and two in a row; only a module with sound in and out is bypassed; all are saved.
* testing/tests/kinds.rs: every kind in the list is held to its name, to playing with every input moved and giving only numbers, to the rules of blocks and voices, and to saving and loading.
* testing/tests/settings.rs: what each module lists as settings, and what it refuses.
* testing/tests/stacked.rs: a module stacked plays to the bit as so many in a row by hand, modulations copied, in any blocks and as the reference; a rest set while playing reaches every instance; a late module's row is so many times as late and what goes beside it arrives with it; the minimixer's dry is the sound before the first; a row in a feedback loop; which kinds offer it; saved, and copied by duplicating.

## 9. Open

* A modulation's minimum and maximum have no nudge while a note sounds; they are reached by the connections listed after the modulation (docs/controller/tree.md).
* An input's range could be worked out and said by interval arithmetic along the connections (docs/engine/modulation.md, section 7).
