# Performance

What the engine costs, how it was brought down, and what was tried and taken out, so nobody tries it again blind. A single module's cost is in that module's file; it is here only where it says something about the engine. Every figure is a share of a block's real time unless it says otherwise; the main machine is an i7-12700F (eight performance cores, four efficient).

## 1. How it is measured

* `cargo bench -p calmsynth-render` (render/benches/block_time.rs): the block times of section 2, as plain lines.
* `cargo bench -p calmsynth-render --bench stress`: the stress patches of section 3, written to testing/patches/stress as patch files.
* `cargo bench -p calmsynth-render --bench threads`: the stress patches split among 1, 2, 4, 8, and 12 tasks on a pool of spinning threads such as a host keeps (render/benches/pool.rs).
* `cargo run --release -p calmsynth-render --example profile -- <file> [tasks]`: a patch file played for ten seconds with every voice held, printing the mean, median, 99th percentile, worst, and the first block, in which every note begins; for VTune.
* `cargo run --release -p calmsynth-render --example render_patch -- <file> <out.wav>`: a fixed phrase, for holding one build to another bit for bit after a change that should not change the sound.
* The bench profile keeps debug symbols. docs/cli/commands.md has the rest.

## 2. The block times, and what brought them down

Blocks of 64 at 48 kHz; 32 voices, each of three sine oscillators into the summed voices, an envelope, and four modulators each by way of a modulation; every signal at audio rate, sound in two channels; one thread. The factor is the host's oversampling, which multiplies the cost. Median share of a block:

| Factor | Modulators per voice | Modulators global | Per voice, a cycle in every voice |
| --- | --- | --- | --- |
| 1 | 5.9 | 2.7 | 17 |
| 2 | 11.8 | 5.4 | 35 |
| 4 | 24 | 10.7 | 69 |
| 8 | 48 | 21 | 141 |

The modulation modules cost about 1 percent of a block; the oscillators about 80 before the savings below. Every signal at audio rate is affordable at factors of 1 and 2, heavy at 4, too heavy at 8 with cycles.

Engine-wide savings, each the same bits:

* **Two channels only where they differ.** An oscillator or a modulation whose two sides are alike to the bit, inputs and state, computes the left and copies it; with it, the patch above went from about three times its cost before parameters had two channels to about twice. Modules with two sides follow the same rule where they can.
* **An input that hears its rest and nothing else is filled once,** when the handover is built, not every span.
* **A connection with no delay and no voices to sum is taken up straight** from the output into the input, with no buffer between.
* **The engine goes through only the inputs that hear something** (the plan's live ports). A step had gone through every input twice to pass over those at rest: for an MSEG of a thousand points, 6146 looks a chunk, 5 ns a sample a voice. A thousand points played a second long went from 9.4 ns a sample a voice to 4.5; the block times above came out level or a little better.
* **Builds target x86-64-v2** (.cargo/config.toml), so rounding is an instruction and not a library call. Windows 11 from 24H2 requires the same processors, and the samples are the same, as v2 has no fused multiply-add.
* **The 64-bit phase** made the sine about a tenth slower (6.5 against 5.9 percent at a factor of 1) and was kept for the wavetable's precision.

The rest of a patch without a cycle is about half the oscillators' arithmetic (2.6 ns a sample for a sine) and half the plumbing of ports, 47 channels a voice twice a block.

## 3. The stress patches

render/benches/stress.rs, made to find the engine's limits. Blocks of 64 at 48 kHz, one thread, flushing numbers too small to be normal as the plugin does; the median with a chord of every voice held, and again with a new note every block, stealing a voice every block. The two came out alike, so a note costs little beside a sounding voice. Worst blocks of 250 to 330 percent appear in every one and are mostly the operating system.

* **Unison wall:** 64 voices of three wavetable oscillators of 16 copies, sync, harmonic stretch, frame, warps, and detune each swept by an LFO: 268 percent at first, 190 after the wavetable's own savings (engine/src/modules/oscillators/wavetable.rs). A patch this wide affords about 24 voices on one thread.
* **Audio-rate wall:** the unison wall by the audio-rate crossfade, each oscillator's frame moved by a sine at 200, 237, and 274 Hz, so every copy reads two frames of the mipmaps every sample: on the laptop about 297 percent with every voice held, about 1.25 times the unison wall in the same runs; 1.6 times before the two frames' samples were mixed ahead of one cubic.
* **FM ring:** 64 voices of six sines each modulating the next's phase, the last the first's, so the voice is one cycle: 124 percent, about 50 voices.
* **Ladder stack:** 64 voices of a saw through four ladders, each cutoff swept at audio rate and by its own output, a cycle on each: 118 percent.
* **Modulation tower:** 64 voices of one sine under 32 LFOs, each moving the rate of the one before, every depth moved by a Lorenz attractor: 101 modules, 91 percent.
* **Sprawl:** 16 voices of eight saws each through 60 gains and 60 pans, 971 modules: 74 percent, about 1 ns a sample a voice for a module that does next to nothing; planned in 12.7 ms, which each edit of it costs.
* **Extreme values:** 64 voices with every input swept at audio rate far past its range (pitches by 600 semitones, cutoffs by a million hertz, Q to 1000): 136 percent, finite throughout.
* **Runaway feedback:** a saw into a gain of 2 fed back into itself, then a filter after the summed voices: infinite within 128 samples. The bench runs the engine alone; in the plugin and the renderers the modules are found unsound and built anew once a second, and blow up again at once (docs/engine/state.md, section 7).
* **Denormal tail:** section 7.
* **Bloat:** four wavetable oscillators each with 256 frames of every harmonic, an 8.4 MB file: loaded in 41 ms; saved in 62 ms once saving used zlib at its fastest (it was 1.3 s at its best, for a file 0.6 percent smaller).

The gain's dB, mapped by the engine (docs/engine/modulation.md, section 2), cost the sprawl nothing measurable: two runs of one build differ by 15 percent on the slower machine, and the dB stayed within that.

## 4. Cycles

A cycle is dear. With every voice's first oscillator on one, most of the cost is the machinery of calling a module a voice and a sample at a time: in a small patch, switching the modules off saved 70 of 123 microseconds, half of that the oscillators' own arithmetic; writing the rings cost 15 and filling each port's rest 12. A modulation on the cycle makes it two modules, about 4 percent of a block more.

**A cycle takes what it hears from outside once a span** (docs/engine/planning.md, section 6). The piano's hammer and string, about ten inputs each, had every port filled with its rest and its connections taken up for spans of one sample, 32 times a chunk, when two of the twenty connections came from within the cycle. Marking the ports took the cycle's cost from 13.4 points of the piano's block to 5.9. What is left is the module called a voice and a sample at a time.

## 5. Voices side by side

The threads bench, median with one task and with eight: unison wall 181.5 and 30.7 percent; FM ring 121.9 and 20.8; ladder stack 121.1 and 19.1; modulation tower 93.6 and 15.2; extreme values 123.8 and 19.3; sprawl, 16 voices, 77.3 and 16.3. Two tasks halve it and four quarter it almost exactly; eight give about six times. Twelve are slower than eight on every patch, as the four efficient cores are slower and a phase waits for its slowest shard. On the RMPx flow, 16 notes held, on the bench's spinning pool: one task a median of 85 and a 99th percentile of 157; two, 61 and 91; four, 49 and 103, worst 2,320; eight, 48 and 2,116. Each chunk there has six side-by-side phases, each a wait for every thread, 96 to a block of 512, and the global parts run alone between them; a thread put aside by the system holds up the block. So the plugin runs every voice on the audio thread unless asked otherwise (docs/plugin/clap.md). One task costs nothing against the scheduler before shards: 181.5 against 184.

**The host's threads are asked only where two shards have voices.** With nothing sounding, a wavetable oscillator into a multiband compressor showed blocks around 100 percent and one over 400. The engine alone, timed for a minute, was at 0.65 percent; the blocks were its waiting, as every chunk of 32 samples it asked the host's threads to work the shards and waited for them to wake, sixteen times in a block of 512. A side-by-side phase now runs in turn on the audio thread unless more than one shard has a voice sounding, with the same samples. Not yet measured in REAPER.

## 6. Machine-dependent bits: the fused multiply-add

The one place the engine's bits differ by machine, taken under the rule that speed comes before determinism across machines where the two part by more than a quarter (docs/principles.md, section 8). The piano's strings run 32 allpass stages a sample each, a chain where every stage waits on the one before. A unison's strings share a fit, so their chains run as lanes of vector arithmetic, four for up to four strings and eight beyond, the value kept in registers from stage to stage; and each chain is written twice, plainly and with the fused multiply-add, chosen at run time (`is_x86_feature_detected!("fma")`). A stage's y = a v + s is one instruction of four cycles' wait where a multiply then an add were about eight. The fused result is rounded once where the plain is rounded twice, so the last bits differ by machine; on any one machine they are the same, and the reference shares the code. The dsp crate denies unsafe code, allowed in the one call of a function compiled for the instruction. The piano from 34.3 to 28.7 percent on one thread, and its first block, 24 notes beginning, from 790 to about 360 microseconds. The string's own figures are in engine/src/modules/filters/string.rs.

Compiling the whole for x86-64-v3 (AVX2 and the fused multiply-add) was tried for the wavetable and not taken: 5 to 10 percent on top, mostly in building waves, the same samples as v2 without the fused instruction, and a free choice if processors without AVX2 are ever given up. It would shut out machines from before about 2013.

## 7. Numbers too small to be normal

Arithmetic on subnormal floats is some hundred times slower. A filter ringing down, or a part of modes dying away, has such numbers for seconds. `dsp::denormals::Flushed` flushes them to zero on its thread while it lives, putting back what it found: the plugin holds one on the audio thread for a block and in each task on the host's thread pool for as long as it runs; the command line's renderer (render/src/notes.rs) holds one for a rendering, as a board of 768 modes dying away otherwise took a note of two seconds five seconds to render, and a tenth of that flushed; the instrument kit holds one on each thread that measures its evening; the profile example and the stress bench flush too. The tests and the reference scheduler do not. The denormal-tail stress patch (24 state-variable filters at Q 25 and 8 ladders after the summed voices, left ringing a minute) is 3.5 percent flushed and 65.6 not. The marimba, 24 voices held, a median of 3.3 percent and a 99th percentile of 7.0 flushed, against 11.2 and 91.2 unflushed.

## 8. The piano, as a case study

testing/patches/piano.calmsynth was at 62.8 percent of a block, 24 voices held, one thread. The causes were four, none of them audio rate itself (its thirteen modulations a voice cost a third of a percent):

* **A global module made per voice.** The soundboard sat per voice after the summed voices, so every voice heard the sum (`Across::SummedAndSpread`) and ran a 48-mode plate on the same sound, and the room heard them added: 27.6 dB too loud with 24 voices, and 4 points of a block. Made global in the file.
* **Inputs read every sample though they stood still.** The map read its 16 entries through the layout at every sample, several times over. Now it and the function module work out once a span what stands for the span (`steady`), about 11 points.
* **The cycle's inputs taken a sample at a time** (section 4).
* **The strings' chains** (section 6), and a note's fit of the allpasses at 90 microseconds, three a note, which made a chord a glitch of itself: now about 15 microseconds a note, the first block from 6.8 ms to 0.8.

After all of it, 28.7 percent on one thread, 250 ns a sample a voice; on eight tasks a median of 10.3. The floor by the arithmetic alone is about 500 floating-point operations a sample a voice, 30 to 60 ns.

## 9. The RMPx flow, as a case study

CalmSynth-Factory's flows/RMPx CL.calmflow rebuilds a SynthEdit synthesizer of 2012 from its netlist: 1,416 modules, 422 of them per voice once followed, 564 modulations, 216 functions, 48 echoes making two Freeverbs, and each layer built three times, poly, arpeggiated, and mono, with switches choosing among them. Sixteen voices held, one thread, it was at 491 percent of a block; its converted Layer Harp + Pad, pruned of what its switches leave silent, at 185. The causes, in the order they were found:

* **Functions working out every sample what stood still.** Pitches in volts become hertz, and SynthEdit's filter controls become cutoffs and Qs, through chains of functions whose inputs are controls and keys. A program ran every sample whatever its x; now a steady x settles (engine/src/modules/logic/function.rs, `FunctionVoice::run`). With the next, 491 to 259, and the pad 185 to 123.
* **Two to a power by libm's general power,** 28 ns where exp2f takes 2.3 (same section). It was a fifth of the flow's time on its own.
* **The echo's dB and two tangents every sample** (engine/src/modules/effects/echo.rs, `EchoVoice::factor`): kept until they move, 259 to 254.
* **Switches the gates did not know.** The flow writes "every option but this one" as an option read from 1 to 0, and switches a path on by adding an option to an amplitude resting at 0; neither was a gate, so every path ran. Both are now (docs/engine/planning.md, section 9.1): the mono paths stand still, 254 to 231, and with the arpeggiators off the arpeggiated path's oscillators too, 257 to 208.

* **The wavetable oscillator's plain case,** nine single copies a voice, asked every feature every sample: about 30 ns a sample each with nothing modulating them, where a copy of a unison costs 3.3. It has a loop of its own (engine/src/modules/oscillators/wavetable.rs, `Wavetables::play_plain`), about 14 ns: the flow 231 to 205, the pad 114 to 103.

* **Every envelope's release on a cycle.** The flow fed each envelope's level, a sample late, through a gain into its release, so that a release lasts its share of a full swing, as RMPx's does. That put every envelope on a cycle, run a sample at a time, its shape made again every sample as its release input moved. An envelope's release may now be timed from full (`Shape::from_full` in dsp/src/envelope.rs), and the flow and its programs, as version 1, use it, the same samples to the bit: the flow 206 to 176, the pad 103 to 91.

* **Building each layer three times.** Version 2 of the flow (CalmSynth-Factory's tools/rmpx2.py) builds each layer once, a flow with voices of its own played by the arpeggiator: the whole flow, 16 notes held, 177 to 93; an arpeggiated program about 91 to 33 to 51; the others, already pruned, as they were.

* **Working out every span what stood still for the note.** Seven spans in ten of a pure module's voice are now kept, and many of the rest run for one sample (docs/engine/planning.md, section 5.4): the pad 93 to 85, the whole flow 94 to 85, SimpleARP 52 to 47, the piano 29 to 27.5. The stress patches came out within a few points of before, a little slower: sprawl 105 to 108 or so, the FM ring 121 to 124, as the asking costs where nothing stands still.

* **The envelope's eight stage inputs compared every sample** for whether its shape must be made again: looked at once a span where all eight stand still, about a point of the pad.

Where the whole flow's time goes, 16 notes held, each kind's share with the taking of its inputs (timed by kind, which slows it): the wavetable oscillators 16 percent; the envelopes 10, eight a voice; per-voice gains 10, delays 9, and dry wets 5, nearly all of them layer 2's string, a loop of two delays, a mix, and a gain run a sample at a time in every voice; the global gains 10, the reverbs' echoes 7 and the pitch shifters 6; modulations and functions 10 between them; the arpeggiator 3. Without its cycles (their delayed connections taken out of a copy, not the sound), the pad was at 66 against 88: the string 14 points of it, layer 1's filters made of gains 2.6.

* **Cycles run by the general step a sample at a time,** some 80 nanoseconds a module a sample whatever the module: a gain on SynthEdit's filters cost 86 nanoseconds a sample for one multiply. Cycles of modules that tick now run as programs (docs/engine/planning.md, section 6.1): a cycle of twenty gains in every voice 37 to 24, and with voices eight side by side and each input made in its place, to about 10, some 6.5 nanoseconds a gain a voice a sample; the same for all voices hearing the voices' sum 7.2 to 2.9; the pad 85 to 67, the whole flow 84 to 67, SimpleARP 46 to 36.5 before the voices side by side; the piano and the stress patches, whose cycles are of modules that do not tick, as they were.

* **The envelope worked out every sample while it held its sustain.** It now fills the span once it holds (`Envelope::holding` in dsp/src/envelope.rs): the pad 67 to 64, the whole flow 67 to 63.

* **The pitch shifter worked out 2 to the power of its shift every sample,** and wrapped its places by a remainder. Once a span where the shift stands still, and wrapped by a whole turn, the same bits (engine/src/modules/effects/pitch_shifter.rs): the whole flow 63 to 58.

What was left, on the pad at 91 before these: the engine's taking of inputs, filling every live port with its rest and adding each connection, about a quarter; and the rest spread over modulations, functions, strings, and filters. The flow builds each layer three times, poly, arpeggiated, and mono, and with the arpeggiators on, the poly and arpeggiated paths both run in every voice.

## 10. Tried, measured, and taken out

* **Remembering what a pitch at rest maps to** for each voice, so the exponential is taken once a note and not once a span. Tried twice; neither time did it show.
* **Oscillators side by side,** four voices or sides at once: the same bits and slower, 90 microseconds a block against 82, as once the phase chain was one addition, carrying four together saved little and gathering the runs in and out cost more. Computing voices together will pay where the work for each sample is heavy and alike across voices, as unison copies reading one wavetable are.
* **Doubles converted to and from 64-bit phases side by side,** exactly, by adding 2^52: slower than the processor's one-instruction conversion (the unison wall from 184 to 210 percent).
* **Working a gain's dB out once a span:** dearer than keeping the gain of the dB last heard; and that keeping, moved into the engine's map, cost nothing either way and is less code.
* **The allpass chains as lanes through memory:** each stage waited on a store and a load as well, and the piano came out at 39.5 percent against 34.3 with the strings in turn. In registers they pay (section 6).

* **Taking every input a voice at a time,** each input's one value found as it was taken: slower than a port at a time, the pad 92 to 109, as a port's voices lie side by side; a pure module's voices that stand still are taken so, and every other a port at a time.
* **Reading every buffer by its mark of standing still,** the marks in an array beside the buffers: every connection taken up read a mark first, and sprawl went 105 to 113. A buffer standing still is now filled whole, and read as any other.
* **Keeping an input that stood still and heard nothing new,** its buffer filled whole once and left: asking each channel of each voice whether all it hears stands still cost more than the filling it saved, a fill of 32 samples being a few stores. Sprawl 105 to 132, the modulation tower 100 to 115, the pad a point or two worse. In a clean chain of gains the span's way costs about 1.3 nanoseconds a gain a voice a sample, the filling, taking up, and multiplying in three passes; a gain reading its sound straight from where it was made would need inputs that are not copied, and a rest of 0 that is not added, which is the sign of a zero.
* **One shard a voice on one thread,** so that a voice's buffers fit the second cache: slower with every shard more, 92 at one, 166 at sixteen. The plumbing's cost is not the cache.

## 11. Loading a patch

How long a patch takes to load, as a host opens a project, was first measured on 11 December 2026 (Rory, of Music Editor: a project of many heavy patches opened slowly). A patch of one object-based kit, testing/patches/objects/objects kalimba smash.calmsynth, took 80 ms, 52 to make the document and 27 to plan it, in a million allocations of 583 MB between them; and eight loaded at once on eight threads took 1133 ms, twice as long as one after another. Three things, in the order found:

* **A name made at run time was found under one lock** (`module::lasting`), some thousands of times a patch, so threads loading patches waited on one another at every name. A thread now finds the names it has asked for before without the lock. Eight at once: 1133 ms to 313.
* **The kit made its 420 inputs anew each time they were asked for,** 831 allocations and 63 microseconds, and a patch loading asks at every rest it sets and every setting, as the planner does at every connection. The kit keeps them once made (`ObjectKit::inputs`, a `Made`, which a copy of the kit starts without; a build that checks itself compares what is kept with what would be made). One: 80 ms to 10.
* **Setting a rest worked out the module's output ranges twice,** for modulations from it to take new ends, though a patch loading sets every rest before it makes a connection. `Document::set_rest` works them out only where something is connected from the module. One: 10 ms to 6. Eight at once: 29 ms.

The same day, of every edit and not only of loading (Rory: "you can get the tree view to slow down to unuseable speeds when using a superfilter, fm kit etc with lots of modules"). The controller's tree was measured and is not it: with a patch of 139 modules and 3862 inputs a key is under 2 ms and a patch that arrives is shown in 10. What is slow is the plugin's side of an edit, which plans the whole patch again, and the planner asks each module for its inputs at every connection and rest: a sound script cost 4.1 ms of every edit, a superfilter 1.9, an object-based kit 1.6, each at the size it starts at and more as it grows. Held keys then pile up, each nudge waiting on the one before.

* **The sound script, the superfilter and the FM kit keep their inputs once made** (`module::kept`): for each thread, by where the spec is, and given only where the spec kept with them equals the one asked of, so nothing kept is given for a spec that has changed; a build that checks itself compares what is kept with what would be made. A sound script: 4.1 ms of an edit to 0.6. A superfilter: 1.9 to 0.2. The patch of 139 modules, 12 superfilters, 6 FM kits and 3 sound scripts among them: 49 ms to plan again after an edit, to 7.

Not done: a module's inputs are still copied whole at each asking, some hundred megabytes as the kit's patch loads; `settings()` is asked for at every setting loaded; an edit still plans the whole patch and sends the whole of it to the controller, 2 MB for the patch of 139 modules, 4 ms to make and 3 to write; and a nudge held is not yet held back to the pace of the replies.

## 12. Open

* A cycle with a delay of at least a chunk on it could run a chunk at a time: RMPx's string is about a sixth of the pad.
* A per-sample way in for a module on a cycle, or a cycle run a chunk at a time through a delay (docs/engine/planning.md, section 11).
* A modulation fused into the input it feeds, saving a module and a buffer.
* Several voices of one module computed together where their work is alike, such as the strings of several voices, which would hide the chain's wait across voices.
* What stands still is known to the engine for pure modules alone (docs/engine/planning.md, section 5.4); a module that is not pure but settles, an envelope at its sustain, could be kept too, and the function and the map still ask `steady` themselves.
* An engine that told a module which of its inputs are at rest, so `steady` need not compare.
