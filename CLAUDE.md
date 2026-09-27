# CalmSynth

A screen-reader-first modular synthesizer in the manner of Phase Plant. The synthesizer is a Rust audio plugin; its interface is a separate C# program, the controller, written with SRUI. The repository is named Warhammer, the first working title. The cross-project guidelines, philosophy, and language notes live in the CalmComputers knowledge base at C:\CalmComputersCentral; read guidelines/philosophy.md, guidelines/screen-reader.md, and languages/rust.md there before designing anything here.

Nothing is built yet. This file records what is decided, what is proposed, and what is open.

## 1. Decided

* **The name is CalmSynth.** Warhammer is a Games Workshop trademark and is not used in anything released.
* **The DSP core is separate from the plugin framework.** The core knows nothing about hosts, plugin formats, or the controller.
* **The interface is out of process.** The plugin talks over IPC to a plugin controller written in C# with SRUI. The controller has a tab bar with one tab per connected plugin instance. A plugin identifies itself when it connects, so that the controller can later hold bespoke interfaces for other synthesizers; CalmSynth is the only one for now. The reason is keyboard focus: every host has focus quirks inside plugin windows, they differ by host, version, and machine, and they cannot be conclusively blamed on the host or the plugin. A window of our own has none of them.
* **Host automation reaches macros only.** The host sees a fixed bank of macros and a few globals. Module parameters are internal to the patch.
* **Windows only, tested in REAPER.**
* **GPL is acceptable.** If a GPL dependency or a GPL algorithm is the better one, it is used. Music made with the synthesizer is not affected by the licence of the synthesizer.
* **Tests and benchmarks come first.** The test suite and the benchmarks exist before the features they cover, and are the grounds for any claim of stability.

## 2. Proposed

Put forward in planning and not yet accepted or rejected.

* **Crate layout.** DSP primitives with no allocation and no plugin types; the engine (patch document, voices, modulation); an offline renderer that takes a patch and MIDI and writes samples; a thin plugin wrapper.
* **The patch is a document, and the plugin owns it.** The host saves state from the plugin, and a project must load and render with no controller running, so the controller is a view: on connect it receives the whole document, then sends commands and receives events.
* **A patch compiles to a plan.** A non-audio thread turns the document into an immutable plan with everything preallocated and hands it to the audio thread through a lock-free swap; the old plan returns the other way to be freed. Parameter changes do not recompile; structural edits do.
* **The IPC thread is never the audio thread.** The two exchange messages through lock-free ring buffers.
* **Opening the plugin's window in the host focuses its tab in the controller,** starting the controller if it is not running.
* **Test suite.** Bit-identical output across block sizes; property tests over random patches and automation (no NaN, no infinity, bounded output); spectral assertions for aliasing and pitch at several sample rates; a panic on any audio-thread allocation; benchmarks on worst-case block time; preset fixtures kept forever with migration tests; clap-validator and pluginval for the wrapper.
* **A readable text format for patches,** serving as preset format, test fixture, and editing surface.

## 3. Open

* **Plugin framework.** NIH-plug (github.com/robbert-vdh/nih-plug) is in maintenance mode as of September 2026 and names nice-plug (codeberg.org/RustAudio/nice-plug) as its successor. nice-plug is active and on crates.io, and describes itself as experimental. Both read the parameter list once at load. nice-plug reports the host's track name to the plugin; NIH-plug does not.
* **IPC transport and wire format.**
* **Whether the repository is renamed.**

## 4. Git

Commit for each logical unit of work and push after each turn. Remote: github.com/RoryMichie/Warhammer (private).
