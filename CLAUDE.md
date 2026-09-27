# CalmSynth

A screen-reader-first modular synthesizer in the manner of Phase Plant. The synthesizer is a Rust audio plugin; its interface is a separate C# program, the controller, written with SRUI. The cross-project guidelines, philosophy, and language notes live in the CalmComputers knowledge base at C:\CalmComputersCentral; read guidelines/philosophy.md, guidelines/screen-reader.md, and languages/rust.md there before designing anything here.

The skeleton of the engine is built and tested (section 4). There is no plugin and no controller yet. This file records what is decided, what is proposed, what is open, and what is built.

## 1. Decided

* **The name is CalmSynth,** for the program, the repository, and the crates.
* **The DSP core is separate from the plugin framework.** The core knows nothing about hosts, plugin formats, or the controller.
* **The interface is out of process.** The plugin talks over IPC to a plugin controller written in C# with SRUI. The controller has a tab bar with one tab per connected plugin instance. A plugin identifies itself when it connects, so that the controller can later hold bespoke interfaces for other synthesizers; CalmSynth is the only one for now. The reason is keyboard focus: every host has focus quirks inside plugin windows, they differ by host, version, and machine, and they cannot be conclusively blamed on the host or the plugin. A window of our own has none of them.
* **Host automation reaches macros only.** The host sees a fixed bank of macros and a few globals. Module parameters are internal to the patch.
* **Windows only, tested in REAPER.**
* **GPL is acceptable.** If a GPL dependency or a GPL algorithm is the better one, it is used. Music made with the synthesizer is not affected by the licence of the synthesizer.
* **A cycle is broken by one sample of latency,** as Phase Plant's Aux module does it, and not by a chunk or a block. Rory's call, 27 September 2026.
* **Modules on a cycle run one sample at a time and the rest run in chunks, from the first version.** Rory's call, 27 September 2026: a simple scheduler that turns out too slow costs more to rip out than the clever one costs to build. The groups are the strongly connected components of the patch, found when the plan is built. This rests on every module giving the same output however its input is cut into spans, down to a span of one sample, which the block-size test demands anyway. The simple scheduler, everything one sample at a time, is kept as the reference that the real one must match bit for bit over random patches. Claude's addition, accepted by Rory on one condition: it is marked clearly as being for tests, so that nobody later is confused about which scheduler the synthesizer uses. It is in the calmsynth-testing crate, where every file opens with FOR TESTS ONLY.
* **Every cycle contains a delayed connection.** Claude's call, left to Claude by Rory on the condition that the internals and the interface are observably isomorphic. The patch is a free graph, and a cycle is made with ordinary connections. Each connection carries a flag in the document, delayed, meaning one sample of latency. The rule is that the patch with its delayed connections taken out has no cycle. A connection that would break the rule is made delayed, and the controller is told so. Delay can be turned on for any connection, and turned off only where the rule still holds. Deleting can never break the rule. A delayed connection stays delayed when the cycle it closed is later broken elsewhere, so that no edit changes a connection the user did not touch. Because the flag is in the document, the sound is a function of the document and not of the order the patch was built in.
* **Oversampling is allowed from the start.** Rory's call, 27 September 2026. It is the synthesizer's own work and not the plugin framework's: neither NIH-plug nor nice-plug offers it, and what a framework contributes is the host's sample rate, latency reporting, and the process mode (realtime or offline). How it is done is under Proposed.
* **Latency is part of the engine from the start.** Rory, 27 September 2026: there is a high chance that future modules will not be zero latency, so linear-phase oversampling filters alongside zero-latency ones are a way to test that early. What follows is Claude's, accepted by Rory the same day. A module kind declares its latency as it declares its memory, a function of its configuration that is fixed for the module's life; a parameter that changes latency is a structural edit. When the plan is built, each module's arrival latency is the longest path to it, taken over the patch with its delayed connections removed, and every connection arriving early gets a compensating delay; the longest path to the output is what the host is told. Delayed connections get no compensation, so a module with latency L on a cycle makes that loop L + 1 samples long. The oversampling filter sits after the patch and so tests only what the host is told; compensation inside the patch is tested with a test-only module, a pure delay of k samples that declares latency k, by splitting a signal, sending one side through it, inverting, and summing: the output must be exactly zero. A linear-phase halfband filter's delay is an odd number of samples at the doubled rate, which is half a sample at the host's, so the downsampler pads it to a whole number. How much latency the linear-phase filters add, estimated by Kaiser's formula for 100 dB of rejection and a passband to 20 kHz, and to be replaced by the real figures once the filters are designed: at 48 kHz about 20 host samples for a factor of 2, 23 for 4, and 24 for 8, half a millisecond; at 44.1 kHz about 35, where the last stage has less room between 20 kHz and half the rate.
* **Crate layout.** Accepted by Rory, 27 September 2026. DSP primitives with no allocation and no plugin types; the engine (patch document, voices, modulation); an offline renderer that takes a patch and MIDI and writes samples; a thin plugin wrapper. A fifth crate, for tests only, holds what the tests need and the synthesizer must not have. Section 4 has the names.
* **Tests and benchmarks come first.** The test suite and the benchmarks exist before the features they cover, and are the grounds for any claim of stability.

## 2. Proposed

Put forward in planning and not yet accepted or rejected.

* **The patch is a document, and the plugin owns it.** The host saves state from the plugin, and a project must load and render with no controller running, so the controller is a view: on connect it receives the whole document, then sends commands and receives events.
* **A patch compiles to a plan.** A non-audio thread turns the document into an immutable plan with everything preallocated and hands it to the audio thread through a lock-free swap; the old plan returns the other way to be freed. Parameter changes do not recompile; structural edits do.
* **A structural edit costs what the edit costs, not what the patch costs.** Rory's constraint, 27 September 2026: if recompiling the graph means reallocating everything, avoid it. Claude's reading, unconfirmed: the plan is only the schedule - the order of modules, their buffer assignments, and the modulation routes - and refers to module state by address. State belongs to the module, is allocated once at full size when the module is created, never moves, and survives every plan that still contains the module. An edit allocates state for what is new, rebuilds the schedule, and swaps. The engine is built this way (section 4.3), which does not make it confirmed.
* **A memory region per instance.** Rory's proposal: a fixed scratchpad per instance for the audio thread to work in, 64 MB suggested. Claude's additions, unconfirmed: the address space is reserved and committed as needed, and each page is touched on a non-audio thread before the audio thread sees it; the audio thread calls no allocator, and whatever it must create at note speed (voices, grains) comes from fixed-capacity pools inside module state; running out is a refused edit reported to the controller, never a failure on the audio thread.
* **The region starts small and grows.** Rory's second proposal, 27 September 2026: a smaller default, 8 MB suggested, grown like a vector, which is possible because a module's memory is computable - modulated parameters are sized by the maximum they could reach. Claude's addition, unconfirmed: reserve a large address range and commit into it, so that the region grows in place and nothing moves; growing like a vector would mean copying live state on the audio thread, which is the click.
* **Connections are made and read in a tree view.** Rory's proposal, 27 September 2026, in their words: "The graph is already expressible as a tree of modules, which works nicely in a tree view. The user would hold down shift from the source of a connection, then move to the destination, then release shift to apply. Each module would have a node on the root, so you could find lonely ones. The tree view is then generated on-demand from the edges of each node. That trick works because for a blind user the tree doesn't need to exist in advance." An explicit send module in the manner of Aux is not the interface.
* **Cycles, background.** What is decided is in section 1. Memory does not bear on cycles: a patch's memory is a sum over its modules whatever the wiring, and a delayed connection costs one fixed delay. Phase Plant allows cycles: its generator section runs per sample, its Aux module sends audio anywhere in the generator stack with one sample of latency, and its product page claims self-modulation between generators (kilohearts.com/docs/phase_plant, read 27 September 2026).
* **What oversampling does to an oscillator that modulates itself.** Simulated 27 September 2026 at 110 Hz, after Rory heard the example as a sawtooth that was not quite behind a low-pass filter. It never becomes a sawtooth. With the feedback at 1 radian and the delay shrinking towards nothing, the wave tends to the solution of Kepler's equation, whose harmonic n has the level (2 / n) J_n(n): an edge that is vertical at one point but does not jump, and harmonics that fall as n to the power of -4/3 where a sawtooth's fall as 1/n. Against a sawtooth that is a tilt of 2 dB an octave: 6.5 dB down at the tenth harmonic, 15 dB at the two hundredth. The one sample of latency adds a second, steeper fall on top, and that part is what oversampling removes: at a factor of 1 the fortieth harmonic is 24 dB below a sawtooth's, at 8 it is 12.6, and the limit is 10.5. Above 1 radian the wave does jump and comes nearer a sawtooth, within 2 dB to the fortieth harmonic at 1.5 radians and a factor of 16, but the loop then makes noise of its own between the harmonics, 50 to 60 dB down, and at 1.13 radians that noise appears only from a factor of 4 upwards: the delay was what kept it quiet.
* **Every signal is audio rate.** Rory's lean, 27 September 2026, with Claude agreeing that it is worth benchmarking before it is settled: modulators produce a value every sample as generators do, so there is one kind of signal and every connection means the same thing. The alternative is modulators at control rate, one value per chunk ramped across it, as Phase Plant does. The benchmark must include oversampling, which multiplies the cost. First figures are in section 4.4: affordable at factors of 1 and 2 as the engine stands, heavy at 4, too heavy at 8, with the two largest savings not yet made.
* **How oversampling is done.** Claude's proposal, unconfirmed. The whole engine runs at the host's rate times a factor of 1, 2, 4, or 8, set per patch, and the output is brought down through a cascade of halfband filters kept in the DSP primitives crate. No module assumes a sample rate; each takes the internal rate, which the layout function already does. Changing the factor rebuilds everything, as a change of sample rate does. One sample of latency on a delayed connection is one sample at the internal rate, so a patch with a cycle sounds different at a different factor or host rate, as in every synthesizer with one-sample feedback; fixtures are therefore per rate and factor. Both kinds of filter are offered, minimum phase (no latency) and linear phase (latency, reported to the host); see latency in section 1 for why. Open within this: whether a render may use a higher factor than playing does, given that a patch with a cycle would then render differently from how it was heard.
* **User-supplied data is content-addressed.** Wavetables and samples are immutable blobs keyed by hash. Claude's addition, unconfirmed: the audio thread never holds the last reference to one, so that freeing happens elsewhere.
* **The IPC thread is never the audio thread.** The two exchange messages through lock-free ring buffers.
* **Opening the plugin's window in the host focuses its tab in the controller,** starting the controller if it is not running.
* **Test suite.** Bit-identical output across block sizes; property tests over random patches and automation (no NaN, no infinity, bounded output); spectral assertions for aliasing and pitch at several sample rates; a panic on any audio-thread allocation; benchmarks on worst-case block time; preset fixtures kept forever with migration tests; clap-validator and pluginval for the wrapper.
* **A readable text format for patches,** serving as preset format, test fixture, and editing surface.

## 3. Open

* **Plugin framework.** NIH-plug (github.com/robbert-vdh/nih-plug) is in maintenance mode as of September 2026 and names nice-plug (codeberg.org/RustAudio/nice-plug) as its successor. nice-plug is active and on crates.io, and describes itself as experimental. Both read the parameter list once at load. nice-plug reports the host's track name to the plugin; NIH-plug does not.
* **IPC transport and wire format.**

## 4. What is built

A Cargo workspace of four crates. There are no voices, no parameters, no MIDI, no memory region, no oversampling filter, no patch text format, no plugin, and no controller.

### 4.1 Crates

* **calmsynth-dsp,** in dsp. Primitives: a delay ring over storage handed in by the caller, and a sine oscillator. Sines and the like come from the libm crate and not from the platform's C library, so that the same patch gives the same samples on every machine.
* **calmsynth-engine,** in engine. The document and its rule (document.rs), what a module is (module.rs), the modules there are so far - sine, gain, output (modules.rs), the planner and the plan (plan.rs), and the engine that runs plans (engine.rs).
* **calmsynth-render,** in render. The offline renderer, a WAV writer, the benchmark, and an example that writes a sound to listen to.
* **calmsynth-testing,** in testing. FOR TESTS ONLY. The reference scheduler, a module that is late by a known amount and says so, an allocator that counts, and random patches. The tests are in testing/tests.

### 4.2 Running it

* `cargo test --workspace` runs every test.
* `cargo bench -p calmsynth-render` prints the block times as plain lines.
* `cargo run --release -p calmsynth-render --example feedback_fm` writes feedback_fm.wav, three seconds of an oscillator modulating its own phase: the smallest patch with a cycle in it.

### 4.3 How it works

* **Two sides.** The editing side holds the document and a planner, and may allocate. The audio side holds the engine, and never allocates or frees. They are not yet on two threads; what passes between them is what will.
* **The plan is the schedule and the places for state.** State is the modules themselves and the delay rings on connections. Both are boxed and so never move. When a plan is installed, the engine moves into it the boxes that the plan before it held for whatever the patch still contains, and hands the old plan back to be dropped on the editing side; what the old plan still holds by then is the state of what the edit removed. A planner therefore belongs to one engine, and every plan it builds must be installed, in order.
* **Buffers are scratch.** Nothing is read from a buffer that was not written earlier in the same span, so each plan has its own. There is one buffer to a port; sharing them would save 128 bytes a port and has not been done.
* **Chunks.** Time is cut into chunks of 32 samples counted from the start of the stream, whatever the host's block sizes, and a span never crosses from one chunk into the next.
* **A connection with a delay has a ring.** The module it starts from writes to the ring after it runs, and the module it ends at reads from the ring before it runs. For a delayed connection on a cycle the read comes first, which a delay of one sample allows. Padding for latency is the same ring with a longer delay. A ring passes from plan to plan while its delay is unchanged; when an edit changes a latency, the padding is new and the edit is heard for as long as it takes to fill.
* **An input hears the sum of its connections, added in the order they were made.** The order is part of the patch, because floating-point addition gives different bits in a different order.
* **A module is described by a spec,** which says how many ports it has, how late it is, and how much memory building it allocates, and which builds it. The spec is fixed for the life of the module. Ports carry one channel.

### 4.4 What the tests hold

Twenty-eight tests, all passing on 27 September 2026. Six deliberate breakages of the engine were each caught by one of them: cycles run a span at a time, no padding, rings carried over whatever their delay, modules rebuilt on every plan, the old plan dropped on the audio side, and sums made in the opposite order.

* **The document keeps its rule** through any run of edits.
* **Any patch gives the same bits in blocks of any size,** and the same bits as the reference. Of the random patches, about three quarters make a sound, over half contain a cycle, and over half are late.
* **The null test:** a late path and a straight one cancel to exact silence, for delays from 0 to 1000 samples, and again after an edit that changes the latency. A patch that is late without saying so does not cancel.
* **The output is as late as the engine says.**
* **An edit elsewhere in the patch is not heard,** an edit builds only what it added, and what an edit removed is handed back to be dropped.
* **Running a plan and installing one never allocate or free,** on any patch and after any run of edits.
* **A module takes the memory it declares.**

Block times, first figures. Blocks of 64 samples at 48 kHz; a patch standing in for 32 voices of three oscillators and four modulators, 385 modules, every signal at audio rate; one thread; the machine the engine was first run on. Median time for a block, as a share of the block's real time:

| Oversampling factor | Without cycles | With a cycle in every voice |
| --- | --- | --- |
| 1 | 7 percent | 11 percent |
| 2 | 14 percent | 23 percent |
| 4 | 29 percent | 45 percent |
| 8 | 57 percent | 90 percent |

That is 3.9 nanoseconds for one module to make one sample, and 5.6 with the cycles. The worst blocks were several times the median and some were longer than the block's real time; on a desktop with an ordinary thread that is mostly the operating system, and it will need measuring again inside a host on an audio thread. Two savings are not yet made: the sine is libm's general one, and nothing is computed for several voices at once.

## 5. Git

Commit for each logical unit of work and push after each turn. Remote: github.com/RoryMichie/CalmSynth (private).
