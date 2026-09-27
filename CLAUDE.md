# CalmSynth

A screen-reader-first modular synthesizer in the manner of Phase Plant. The synthesizer is a Rust audio plugin; its interface is a separate C# program, the controller, written with SRUI. The cross-project guidelines, philosophy, and language notes live in the CalmComputers knowledge base at C:\CalmComputersCentral; read guidelines/philosophy.md, guidelines/screen-reader.md, and languages/rust.md there before designing anything here.

Nothing is built yet. This file records what is decided, what is proposed, and what is open.

## 1. Decided

* **The name is CalmSynth,** for the program, the repository, and the crates.
* **The DSP core is separate from the plugin framework.** The core knows nothing about hosts, plugin formats, or the controller.
* **The interface is out of process.** The plugin talks over IPC to a plugin controller written in C# with SRUI. The controller has a tab bar with one tab per connected plugin instance. A plugin identifies itself when it connects, so that the controller can later hold bespoke interfaces for other synthesizers; CalmSynth is the only one for now. The reason is keyboard focus: every host has focus quirks inside plugin windows, they differ by host, version, and machine, and they cannot be conclusively blamed on the host or the plugin. A window of our own has none of them.
* **Host automation reaches macros only.** The host sees a fixed bank of macros and a few globals. Module parameters are internal to the patch.
* **Windows only, tested in REAPER.**
* **GPL is acceptable.** If a GPL dependency or a GPL algorithm is the better one, it is used. Music made with the synthesizer is not affected by the licence of the synthesizer.
* **A cycle is broken by one sample of latency,** as Phase Plant's Aux module does it, and not by a chunk or a block. Rory's call, 27 September 2026.
* **Modules on a cycle run one sample at a time and the rest run in chunks, from the first version.** Rory's call, 27 September 2026: a simple scheduler that turns out too slow costs more to rip out than the clever one costs to build. The groups are the strongly connected components of the patch, found when the plan is built. This rests on every module giving the same output however its input is cut into spans, down to a span of one sample, which the block-size test demands anyway. Claude's addition, unconfirmed: the simple scheduler, everything one sample at a time, lives in the test suite as the reference that the real one must match bit for bit over random patches.
* **Every cycle contains a delayed connection.** Claude's call, left to Claude by Rory on the condition that the internals and the interface are observably isomorphic. The patch is a free graph, and a cycle is made with ordinary connections. Each connection carries a flag in the document, delayed, meaning one sample of latency. The rule is that the patch with its delayed connections taken out has no cycle. A connection that would break the rule is made delayed, and the controller is told so. Delay can be turned on for any connection, and turned off only where the rule still holds. Deleting can never break the rule. A delayed connection stays delayed when the cycle it closed is later broken elsewhere, so that no edit changes a connection the user did not touch. Because the flag is in the document, the sound is a function of the document and not of the order the patch was built in.
* **Tests and benchmarks come first.** The test suite and the benchmarks exist before the features they cover, and are the grounds for any claim of stability.

## 2. Proposed

Put forward in planning and not yet accepted or rejected.

* **Crate layout.** DSP primitives with no allocation and no plugin types; the engine (patch document, voices, modulation); an offline renderer that takes a patch and MIDI and writes samples; a thin plugin wrapper.
* **The patch is a document, and the plugin owns it.** The host saves state from the plugin, and a project must load and render with no controller running, so the controller is a view: on connect it receives the whole document, then sends commands and receives events.
* **A patch compiles to a plan.** A non-audio thread turns the document into an immutable plan with everything preallocated and hands it to the audio thread through a lock-free swap; the old plan returns the other way to be freed. Parameter changes do not recompile; structural edits do.
* **A structural edit costs what the edit costs, not what the patch costs.** Rory's constraint, 27 September 2026: if recompiling the graph means reallocating everything, avoid it. Claude's reading, unconfirmed: the plan is only the schedule - the order of modules, their buffer assignments, and the modulation routes - and refers to module state by address. State belongs to the module, is allocated once at full size when the module is created, never moves, and survives every plan that still contains the module. An edit allocates state for what is new, rebuilds the schedule, and swaps.
* **A memory region per instance.** Rory's proposal: a fixed scratchpad per instance for the audio thread to work in, 64 MB suggested. Claude's additions, unconfirmed: the address space is reserved and committed as needed, and each page is touched on a non-audio thread before the audio thread sees it; the audio thread calls no allocator, and whatever it must create at note speed (voices, grains) comes from fixed-capacity pools inside module state; running out is a refused edit reported to the controller, never a failure on the audio thread.
* **The region starts small and grows.** Rory's second proposal, 27 September 2026: a smaller default, 8 MB suggested, grown like a vector, which is possible because a module's memory is computable - modulated parameters are sized by the maximum they could reach. Claude's addition, unconfirmed: reserve a large address range and commit into it, so that the region grows in place and nothing moves; growing like a vector would mean copying live state on the audio thread, which is the click.
* **Connections are made and read in a tree view.** Rory's proposal, 27 September 2026, in their words: "The graph is already expressible as a tree of modules, which works nicely in a tree view. The user would hold down shift from the source of a connection, then move to the destination, then release shift to apply. Each module would have a node on the root, so you could find lonely ones. The tree view is then generated on-demand from the edges of each node. That trick works because for a blind user the tree doesn't need to exist in advance." An explicit send module in the manner of Aux is not the interface.
* **Cycles, background.** What is decided is in section 1. Memory does not bear on cycles: a patch's memory is a sum over its modules whatever the wiring, and a delayed connection costs one fixed delay. Phase Plant allows cycles: its generator section runs per sample, its Aux module sends audio anywhere in the generator stack with one sample of latency, and its product page claims self-modulation between generators (kilohearts.com/docs/phase_plant, read 27 September 2026).
* **User-supplied data is content-addressed.** Wavetables and samples are immutable blobs keyed by hash. Claude's addition, unconfirmed: the audio thread never holds the last reference to one, so that freeing happens elsewhere.
* **The IPC thread is never the audio thread.** The two exchange messages through lock-free ring buffers.
* **Opening the plugin's window in the host focuses its tab in the controller,** starting the controller if it is not running.
* **Test suite.** Bit-identical output across block sizes; property tests over random patches and automation (no NaN, no infinity, bounded output); spectral assertions for aliasing and pitch at several sample rates; a panic on any audio-thread allocation; benchmarks on worst-case block time; preset fixtures kept forever with migration tests; clap-validator and pluginval for the wrapper.
* **A readable text format for patches,** serving as preset format, test fixture, and editing surface.

## 3. Open

* **Plugin framework.** NIH-plug (github.com/robbert-vdh/nih-plug) is in maintenance mode as of September 2026 and names nice-plug (codeberg.org/RustAudio/nice-plug) as its successor. nice-plug is active and on crates.io, and describes itself as experimental. Both read the parameter list once at load. nice-plug reports the host's track name to the plugin; NIH-plug does not.
* **IPC transport and wire format.**

## 4. Git

Commit for each logical unit of work and push after each turn. Remote: github.com/RoryMichie/CalmSynth (private).
