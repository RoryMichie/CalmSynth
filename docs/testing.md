# Testing

Tests and benchmarks come first and are the grounds for any claim of stability (docs/principles.md, section 12). Most of the engine's tests live in the calmsynth-testing crate, testing/, against a second, simple scheduler and over random patches. Benchmarks are docs/engine/performance.md.

## 1. The testing crate

FOR TESTS ONLY: nothing in it is part of the synthesizer, and the synthesizer never depends on it. Every file in it opens so.

* **The reference scheduler** (testing/src/reference.rs, `render_one_sample_at_a_time`): a patch run the simplest way there is. Every body advances one sample at a time and one voice at a time, in one fixed order (repeatedly, the oldest that waits on nothing still to come); every delay is a queue; latency is pushed along the wires until nothing moves. There are no groups, spans, rings, shards, or plan. It shares no code with the planner, scheduler, or voice board, which is the point: the engine is right when it gives the same samples bit for bit, on any patch and whatever is played. It does share the document's settling of voicings, `connections_played`, `Rest`, and the polyphony crate's `Mono`, `Chords`, and `Glider`, each of which has tests of its own. It does the rest by its own code: spare voices and the 5 ms fade of a taken note, the notes-held limit, telling modules a voice ended, release hold and the pedal (by rewriting what is played before playing it), modules of two halves, rests set while playing, and `rest_moved`. It allocates as it goes, is many times slower than the engine, and cannot follow an edit. It builds each module from what the planner builds it from (`spec_to_build`, which gives the spec evened at the patch's rests where a spec has one), so the two cannot differ in what they build.

  Its scope is the scheduling and the consequences of the graph: order, cycles and their delays, latency, voices, modules of two halves, connection sides, rests reaching the modules, and what stands still. It is extended only when the topological layout or what the graph does changes. A module's own sound is not compared with it: a module is held by its own tests and by the same bits in any blocks, as a second implementation of every module's behaviour costs more in drift than it catches. Its tests are scheduler.rs, standing.rs, steady.rs, programs.rs, halves.rs, kinds.rs (every kind once, which costs a new kind nothing), and those of cycles (instrument.rs, wind.rs), latency (splitter.rs), voices (mono.rs), rests (rests.rs), sides (signals.rs), and the kit's halves (kit.rs).
* **TestOnlyDelay** (testing/src/delay.rs): passes sound through so many samples late and declares that latency, for the null test of latency compensation.
* **TestOnlyHalves** (testing/src/halves.rs): a module of two halves as plain as can be. The voice half gives each voice's sound times its amplitude, on its own output and down the link; the whole half gives the link, the voices summed, plus an offset. So the whole output is what a gain into the summed voices gives, plus the offset once.
* **The counting allocator** (testing/src/allocation.rs): linking the crate makes it the allocator of the whole test program. It passes every request to the system allocator and counts, per thread, allocations, frees, and bytes asked; `measure(work)` says what `work` asked on this thread.
* **Random patches** (testing/src/patches.rs, by proptest): a patch is a random run of edits made to an empty document (adding VA and wavetable oscillators, FM kits (the DX7's initial voice among them, bent by a DX7 LFO, with grit or without), instrument kits, resonators, mallets, pickups, strings, tubes, breaths, bows, gains, pans, envelopes, delays, macros, notes, and sums; connecting, modulating, to one side or both; delaying; changing what a connection does, settings, rests, names, and voicings; removing, MIDI notes excepted, as the controller cannot remove it; a group's note cabled from MIDI notes, straight or through gains; step sequencers of quick steps and polyphonic sequencers of quick loops, arpeggiators of quick steps, and stacks of the sources there are, often cabled into a group's note; polyphony, held counts, release holds, smart glide in every mode gliding always or not, and mono with short glides, bent or straight, gliding always or not), after which some modules are connected to the output, half of them by way of a pan, so most patches can be heard and many sound different on the two sides. Modules, ports, and connections are picked by position, wrapping round, so every edit means something on every patch. A change to a whole-number setting stays within 16 of its least, as a kit of a thousand operators took the reference minutes. Random playing: a few keys pressed and released with no regard to whether they were held, so keys are pressed twice, released unpressed, and pressed beyond the voices; the pedal; macros; rests set while playing; the host's tempo; and where the host's song is.
* **Threads:** a `Parallel` that runs every shard on a thread of its own, started for the call; for tests, as starting threads allocates.
* `test_table()`, a shared wavetable of a sine, a saw, and a square to the 200th harmonic; `assert_same_bits`, which says where two runs first differ.

## 2. What every module is held to

testing/tests/kinds.rs and allocation.rs hold every kind in engine/src/kinds.rs, so a kind added to the list is tested from the moment it is there:

* its name is the list's, found by key and name, and does not end in a digit; its shortcuts make it with their choice made;
* it is tagged by what it does first and where it came from last, its origin in its key unless it is CalmSynth's own; the list is alphabetical and no two titles are alike, a title saying its origin only where another is called alike; it is found by the shortname it had before tags;
* every parameter's automation range holds its rest;
* it plays with every input moved and gives nothing that is not a number;
* the same bits in blocks of any size, and as the reference has it (which advances one voice at a time);
* it is saved and loaded to the same file and the same sound;
* each of its outputs alone gives the same bits whether its others are heard by something or by nothing, so a module that leaves what nothing hears unwritten changes nothing heard;
* it takes the memory it declares, for 1, 5, and 64 voices.

And over random patches, built of the kinds whose interplay the engine most needs held (section 1): the same bits in any blocks and as the reference (scheduler.rs); the same bits among 2 to 8 shards (shards.rs); no allocation or free while running or installing (allocation.rs); the same file and sound saved and loaded (saving.rs).

## 3. The files of testing/tests

* about.rs: every kind described whole, every part with words of its own and nothing described it lacks; an ignored `print_parts` lists every part with its rest, unit, and nudge.
* allocation.rs: the counting allocator counts; a module takes the memory it declares; running and installing never allocate or free.
* autotune.rs: the autotune (engine/src/modules/effects/autotune.rs), a flat note moved onto the scale as late as the host is told with its pitch and shift given out, a target from the input followed, noise passed as it came, and the same in any blocks and split. The core's own tests are in dsp/src/autotune.rs.
* convolver.rs: the convolver's impulse response, mix and gain, blocks, and saving.
* document.rs: the rule of cycles, what a new connection starts as, which modules are per voice.
* edits.rs: an edit builds only what it added, and what was sounding goes on; a patch loaded over another takes nothing from it.
* dx7.rs: the DX7's laws held to Dexed's own code by checksums over grids, its algorithms' routing, the Mark I's sine and Dexed's 16-bit output, and the classic FM kit under them playing a voice within 0.1 dB of Dexed, with grit and without (engine/src/modules/kits/classic_fm.rs and dx7.rs).
* effects.rs: the delays, echo, chorus, flanger, comb, phaser, compressors, string's damper, DC blocker, mid side split and join, the erosion's sidebands and modes, the texture's envelope in each mode and its bands to the most, the vocoder's depth and gate, and the rest of the effects.
* envelope.rs: an envelope's times and sustain as inputs, turned mid-note.
* filter.rs: the core filter's cutoff moved by connections and the keyboard; the band reject's centre gone, its edges 3 dB down, and the rest at the formula's level, for each slope.
* fm.rs: the classic FM kit.
* foley.rs: a foley scene (docs/foley.md, section 8) of every kind of part, housed or not, indoors or out, asks nothing of the allocator once made, played or begun again; and begun again, at its end or part of the way through, is the scene as it was made, to the bit.
* sound_script.rs: the sound script kit (docs/foley.md, section 10): a note the scene played alone, to the bit, and the next the same, in any blocks; a voice held while its casing is in the air though its key is up; a point moved by its rest; a part given points moving the points after it with their rests; a point split and taken out; a part made another kind; a script looping while its key is held and ending as its setting says, by the key, a count, or a time, forward and back and forth, the same in any blocks, and at twice the tempo, synced, in half the time; every kind that goes on sounding as it is chosen and stopping at the script's length; every blueprint a script whose values and points its parts' kinds have, no part beyond the studio's walls or under the ground, each peaking between -24 and -3 dB; a blueprint chosen the blueprint played alone, to the bit, and saved and loaded the same patch; a motor swept from 20 to 400 turns a second under -8 dB throughout, on three bodies, alone and in a housing; and a patch saved under the kit's first names loading as the same patch.
* forgetting.rs: every kind that takes sound in, told to forget, holds nothing of the sound before (docs/engine/planning.md, section 9).
* gestures.rs: the controller's gestures on the document.
* groups.rs: groups of voices (docs/ideas.md, section 2.6): a flow with voices of its own is a group, its modules its voices and a follower in it made per voice only by its own; each group playing by its own polyphony as it would alone, added, to the bit; groups the same in any blocks, as the reference has them, and split among shards, a per-voice LFO of the patch's own voices moving a group's pitch. The random patches add groups and put modules into them.
* glide.rs: smart poly glide, and its glide bent.
* glitch.rs: the buffer glitch against Buffr Glitch.
* code.rs: the code module, compiled as it is added, code refused in its own words, filters and oscillators as their equations to the bit, variables renamed and moved carrying their connections and rests, saved and loaded, oversampled as the oversampler is; a pitch in semitones read in hz following the keys, a level in dB read as a gain, units refused and conversions listed, an output's range, the inspector's statistics of a square and their reset, an array as a filter of its values, channels together, and the spectrum: the sound a window late, a steep low pass, its names and refusals, its channel, bands, a spectral chorus, and rand.
* flows.rs: flows, their controls, and the morph (docs/engine/flows.md, section 7).
* randomize.rs: Randomize outside a flow, pins, the check, and undoing (docs/engine/randomize.md, section 8).
* clipboard.rs: a module copied to a file and pasted, with what moves it.
* grafting.rs: inserting from another patch.
* stack_chain.rs: what an autostack says its stack comes to.
* granular.rs: the granular oscillator and the granulator, and the pitch spread quantized.
* halves.rs: modules of two halves against the reference, in any blocks and among shards.
* hologram.rs: the hologram kit: a note the same each time and in any blocks, in stereo; keys and seeds apart, and every key at one place with no seconds for each; a pitch asked for heard there with a harmonic of it; the ground an input, and what it adds much the same at another speed; key tracking moving the speed; as loud at another engine rate; and the composition settings, each another piece where it is set and the seed's own as they rest. The piece itself is tested in dsp/src/hologram.rs.
* instrument.rs: resonators, mallets, pickups, strings; a part holding its voice and being stilled.
* kinds.rs: section 2.
* kit.rs: the instrument kit's halves against the reference (with and without a board, the pedal, a rest moved, off the preset's rests, and a per-voice module after the voice output); its parts, exciters, spacing, and board the same in any blocks; its outputs summed as they should be; ignored surveys of its level and of it beside the parts.
* latency.rs: the null test, the latency reported, a late module on a cycle.
* piano.rs: the grand piano kit (engine/src/modules/kits/piano.rs), its halves as the reference has them, the same in any blocks with its pitch and levels moved and with the pedal, and among shards; a note in tune, louder and brighter for a harder key; the dampers stopping a note, the pedal holding it, and a key above the dampers ringing on; the bass first heard on the left and the treble on the right, by the player's microphones and the close pair; the direct sound, the knock, the key noise, and the pull along the strings each in the sound and out of it, and the width at 0 the two sides as one; nothing played silent to the bit; the settings set, read back, and refused; every number the piano is made from and every input of the hammers changing a note, and the bass level leaving the top key alone; the strings nobody struck ringing under the pedal; and the top sharp of equal temperament with the tuning stretched. The piano's own tests are in dsp/src/piano: the scale, the board's modes, admittance, and microphones, the eigenvectors, a blow as the hammer's momentum, the partials where the scale has them, the two decays, a harder blow brighter, the pull along the string, the dampers, and the board heard where the key is, with ignored surveys of the decays, the modes, and what each pair of microphones hears.
* logic.rs: gates, the alternator, the flip-flop, sample and hold.
* minimixer.rs: the minimixer, at rest the module to the bit, moved as the reference plays it, its dry in line with a late module, auto gain measured and static, a rest set before it was played, its ports carried through a setting, and a bypass (docs/engine/minimixer.md, section 6).
* modulators.rs: envelope modes, modulators giving out sound, comparing, arithmetic, logic, counting, chance, chaos, the function, the map, the constant.
* midi.rs: the pitch wheel, mod wheel, pressures, random, and order on the note, and the MIDI controller module.
* mono.rs: mono legato with glide, and retriggering, a retriggered note fading the one before out; the glide's curve, and gliding always.
* mseg.rs: the MSEG.
* host_input.rs: the host input, by port and channels, into the voice sum and through the voices, nothing sent, and against the reference (docs/engine/host-input.md).
* pitch_detector.rs: the pitch detector (engine/src/modules/notes/pitch_detector.rs), notes from the host input at the sound's pitch, nothing from silence, quiet sound, or noise, continuous and notes modes through a glide, vibrato keeping a note, transients making a syllable a note, a probe reading each sung note with no key pressed, a group playing it, and against the reference and split. Its tracker's own tests are in dsp/src/pitch_tracker.rs.
* sequencers.rs: the step sequencer, the polyphonic sequencer, the arpeggiator, the stack, and the transport (engine/src/modules/notes/), groups playing their notes, an envelope hearing their numbers, past the most sources and groups, and a mono voice moved by an ending onto a channel whose note begins again at the same sample, which the reference once took for that note (it took up the channels' new numbers before the endings were heard).
* notes.rs: notes as signals (engine/src/modules/core/midi_notes.rs), and groups playing them by their note's inputs (docs/engine/voices.md, section 2.2).
* noise.rs: noise colours, the noise's density, and sample and hold.
* probe.rs: the probe and its readings, among them a source's gate into its trigger and the latest of a source's channels by the source's own gate (docs/engine/reports.md).
* rendering.rs: a patch rendered to a file as an instance renders it.
* rests.rs: rests set while playing.
* unsound.rs: a module whose state is not a number is found, told of once a second, and built anew with the rings at its ports (docs/engine/state.md, section 7).
* spectral_match.rs: the spectral match (engine/src/modules/effects/spectral_match.rs), the sound as it came at no mix and as late as the host is told, white noise brought to a darker reference's tilt in bins and cepstral modes, a band of noise mixed in where set and silent unless set, the follower carrying the reference's level, and the same in any blocks and split. The core's own tests are in dsp/src/spectral_match.rs.
* safety.rs: the engine's safety turned on, a patch too loud held to full scale and told of by its own peak; off, as the tests leave it, the patch's own sound (docs/engine/safety.md).
* sampler.rs: the sampler.
* saving.rs: any patch saved and loaded is the same file and the same sound.
* scheduler.rs: any patch the same in blocks of any size and as the reference, each rendered as planned (render::render_as_planned), with no module built anew where a block ends: building anew is by the block, so a patch that runs away sounds otherwise in other blocks, and the reference builds nothing anew (unsound.rs holds the building anew); a patch with a cycle.
* settings.rs: what each module lists as settings, and what it refuses.
* shards.rs: voices split among shards sound the same, through edits made to a patch with MIDI notes, as every patch has, so that the shard count, which its channels set, holds through them, and every stress patch eight ways; the host's threads asked only where two shards have voices.
* additive.rs: partials streamed between modules and rendered, the resynthesis of a recording and of sound as it comes among them (docs/engine/partials.md).
* signals.rs: what an input hears (docs/engine/modulation.md).
* standing.rs: an option not chosen standing still, sounding as muted, and the same bits in any blocks, among shards, and as the reference (docs/engine/planning.md, section 9).
* programs.rs: cycles run as programs, a plucked string in every voice and integrators of gains for all voices hearing the voices' sum, with a rest set while playing on a member: the same bits in any blocks, among shards, and as the reference (docs/engine/planning.md, section 6.1).
* tuned.rs: an oscillator's ratio and linear pitch, hertz * ratio + linear pitch, in every kind that has them (docs/engine/graph.md, section 2.4).
* stacked.rs: autostack, a module played as so many of itself in a row (docs/engine/graph.md, section 6.1).
* steady.rs: pure modules run for a span's first sample and kept from span to span, through a note begun again in a voice after something from beyond it changed while it was silent, and rests set while playing, connected and not: the same bits in any blocks, among shards, and as the reference (docs/engine/planning.md, section 5.4).
* stereo.rs: the binaural pan's time and shadow between the ears and its drift, and the imager's mono sum.
* silence.rs: muting and soloing.
* snippets.rs: the controller's formula snippets, read from controller/CalmSynth/snippets.json.
* specials.rs: Rory's Specials: the sample interleaver's turns, its follower, and its smoothing, polyBLEP and fade; the filter wheel's weights summing to 1, its wraps unheard, every kind finite, its rate spread and stereo offset, and tempo sync taking its rates and not its frequency; the whipcrack's sound at exactly its time and nothing else, its sweep's energy 1 and within the time and its lead, and a source with no envelope letting its voice go; the filter clasp's band taken out between its ends, what it closes to at each slope and in a row, its cutoffs halfway in ratios, its downsampler's folds on the note's harmonics at a whole multiple and off them between, by the morph, by its frequency, and under an oversampler, and its lateness and which inputs it uses.
* spectral.rs: the spectral compressor.
* splitter.rs: the band splitter; an ignored `cost` of the linear-phase bands.
* filter_table.rs: the filter table: the default low pass at, under, and over its cutoff and with key tracking; a flat table in linear phase the sound exactly its latency late, wet and half mixed; each phase mode's latency; auto gain.
* shaper_table.rs: the shaper table: its first frame the sound; a soft curve's odd harmonics, a bias's even ones, the DC filter; the overflow holding and folding.
* table_import.rs: importing a recording into a filter or shaper table: by time, brought to 0 dB; lined up; played through by an MSEG over the file's length, per voice as the filter is; envelopes a filter table's alone, and import refused an oscillator; each frame's voicing, a vowel's voiced and noise's not.
* table_readings.rs: the wavetable editor's readings: a filter table's frames as responses (low pass, band pass, high pass, comb, notch, flat) against its cutoff harmonic, a shaper table's as curves (clean, symmetric, folding, lopsided), and a curve's points.
* superfilter.rs: the superfilter: every type at 0 dB the sound, the morph at a snapshot that snapshot's chain and between them neither, the morph apart on each side, looped back round, filters and snapshots split and removed with their rests carried, the count of snapshots carrying its rests, and each port's category and across.
* supertap.rs: the supertap's taps, one tape, and reversed pieces.
* surge.rs: Surge XT's modules in the Surge XT category (docs/surge.md), each the same whatever the blocks with its inputs moved, and the classic oscillator's FM input heard.
* surge_reverbs.rs: Surge XT's reverbs and Nimbus.
* surge_effects.rs: Surge XT's mid-side tool, frequency shifter, and ring modulator, each fed a saw, the same whatever the blocks with its inputs moved.
* surge_effects_chow.rs: Surge XT's Tape and CHOW, each the same whatever the blocks with its inputs moved.
* surge_effects_filters.rs: Surge XT's Resonator and Combulator, each the same whatever the blocks with its inputs moved, in every mode.
* surge_effects_vocoder.rs: Surge XT's vocoder and convolution, each the same whatever the blocks with its inputs moved; the vocoder silent with no modulator.
* surge_modulation.rs: Surge XT's modulated-delay effects (the delay XT, chorus, flanger, phaser, rotary speaker, floaty delay, and ensemble as they are ported), each fed a saw, the same whatever the blocks with its inputs moved.
* surge_eq_tone.rs: Surge XT's EQ and tone effects (the EQ, graphic EQ, conditioner, distortion, WaveShaper, exciter, Treemonster, Neuron, and Bonsai), each the same whatever the blocks with its inputs moved, heard, and finite.
* airwindows.rs: Airwindows' effects as Surge XT carries them, every one the same whatever the blocks with each input moved and in every option of each choice, heard, and finite; and each a kind in its branch of the airwindows category, in Surge's order. And the library's, every Airwindows effect (calmsynth_airwin): each a kind in its branch of the airwindows category described by Chris Johnson's post, and each port's description ending in the post of the effect it came from; every one the same whatever the blocks with its inputs moved, and finite. calmsynth_airwin's own tests: every effect listed with its parameters, and an instance the same each time it is made and played. Each library parameter is in what the plugin shows: Distortion's input and output in dB from -12 to 12, its mode a choice of Chris's five, its dry/wet the knob; and every knob of every parameter, at each of the 201 places read, shown and set again is the knob it was, or in the same step or option, which the step to format 11 relies on.
* tables.rs: a wavetable made and changed by the protocol's commands.
* taps.rs: taps.
* tape.rs: the tape: a quiet sound at its level, saturation with drive and bias and its ceiling, the head's spacing loss and bump, wow and flutter within their depths, the latency, the same in any blocks, loud noise kept finite; an ignored `cost` at each oversampling.
* tempo.rs: tempo sync, as docs/engine/tempo.md, section 3, has it.
* metamodules.rs: the time multiplier and governings, as docs/engine/metamodules.md, section 7, has it.
* voices.rs: voices given out, taken, held, summed, and let go; release hold and the pedal.
* tidy.rs: tidying, as docs/engine/tidy.md, section 4, has it: gains, pans, and dry wets folded into minimixers with the same sound, and what is left alone.
* triggers.rs: sources begun by their trigger input in place of by notes (docs/engine/voices.md, section 6.3).
* wavetable.rs: the wavetable oscillator.
* wind.rs: breath, bow, and tube cycles.
* zones.rs: oversampled flows (docs/engine/flows.md, section 9), to the reference, in any blocks, and among shards.

What each holds is in the file it tests: docs/engine/*.md and the module's own file in engine/src/modules/.

Elsewhere: unit tests in each crate's source (dsp's primitives, the engine's plan and polyphony, the wavetables crate, the patch file and its migrations, the protocol's fixtures, the plugin's editing and link, the command line's analysis); the surge crate's reading of Surge presets, against what Surge holds of seven factory presets of revisions 4 to 30 (surge/tests/patch.rs; with SURGE_PATCHES set to a folder, every preset under it read), and `surge-host check` against Surge itself (docs/cli/import-surge.md, section 1.4); the controller's own (`dotnet test`, controller/CLAUDE.md).

## 4. Running them

* **While working, run only the tests of what changed:** a crate, `cargo test -p calmsynth-dsp`, or one file of testing/tests, `cargo test -p calmsynth-testing --test suite voices::`, or one test by name after it. The files of testing/tests are one test program, tests/suite.rs, a module to each (Rory, 10 December 2026): as a program to each file, which is what Cargo makes of a tests folder left to itself, every one of the ninety-four carried a copy of the engine and of its debug information, 30 GB of target\debug, and linking them was much of the suite's time. testing/Cargo.toml turns that off (`autotests = false`) and names suite.rs; a new file of tests is added to it by name, or its tests are never run.
* **Ten at a time:** .cargo/config.toml builds with ten jobs and runs ten tests at once (`RUST_TEST_THREADS`), not every thread the machine has, which leaves the screen reader none (Rory, 10 December 2026). Debug information is line numbers only (Cargo.toml's dev profile): a panic says its file and line, and a debugger that is to show variables wants `debug = true` for the while.
* **The whole suite, `cargo test --workspace`, is run on the workstation, not by Claude:** the property tests make it take minutes, far longer on the laptop. It is built optimised (Cargo.toml's test profile, opt-level 2, with debug assertions and overflow checks still on; optimising changes no sample). Where a change touches every kind or the engine's loop, the targeted run adds the files that cover every kind, such as kinds.rs and allocation.rs, and the report says the whole suite is due.
* **The controller's** `dotnet test` takes under a second; run it whenever the controller changes.
* **Slow tests:** a test that grows past about 10 s is raised rather than lived with; the cure is usually fewer random cases by default, with a way to ask for more. A new property test keeps its default number of cases modest. The property tests use proptest's default, 256 cases. Unoptimised, the five property-test binaries (scheduler, allocation, saving, and the two shard tests) were nearly all of a 471 s run.
* **Surveys** are ignored tests that print rather than assert, for voicing and measuring: `cargo test -p calmsynth-testing --test suite kit:: -- --ignored --nocapture`, dsp's `survey_stages` and `survey_program_cost`, wind.rs's `print_the_jet` and `print_the_bow`.
* **Regressions:** proptest keeps every failing case it has found in a `.proptest-regressions` file beside the test (scheduler, allocation, saving, shards) and tries those first, for good.

## 5. Deliberate breakages

A test is trusted for what it has been seen to catch. The engine has been broken on purpose, one fault at a time, and each was caught: among them cycles run a span at a time, no padding, rings carried whatever their delay, modules rebuilt every plan, the old handover dropped on the audio side, sums made in the opposite order, voices let go at any span, a voice's rings not restarted, the newest voice taken, every note reported as first, a released key leaving the global gate open, the map taken after what multiplies, a modulation ignoring its modulator's lowest, a ring's read turning a negative zero positive, voices added in the order of their shards, and the engine or the reference not telling a voice's modules it was let go. Two were not caught at first and each now has a test of its own. A fading voice cut early was in the engine and the reference alike, so their agreement could not show it; a test of the fade itself did. A patch loaded over another taking up its modules by number was found by ear, as every test until then made its second plan of the same document edited; edits.rs now holds it.

## 6. Open

* cargo-nextest would run every binary's tests at once and bring the suite's run near its slowest test; not adopted.
* testing/tests/shards.rs takes about 13 s on the workstation, past the 10 s line; its cases are left as they are until it is optimised.
