# CalmSynth

A screen-reader-first modular synthesizer in the manner of Phase Plant. The synthesizer is a Rust CLAP plugin; its interface is a separate C# program, the controller, a Lightspeed program written with SRUI. The cross-project guidelines, philosophy, and language notes live in the CalmComputers knowledge base at C:\CalmComputersCentral; read guidelines/philosophy.md, guidelines/screen-reader.md, and languages/rust.md there before designing anything here.

## 1. Where things are written down

The record of the project is in docs/. Read decided.md before designing anything; the rest when the work touches it.

* docs/decided.md - what Rory has decided, with their words, and what Claude added that Rory accepted.
* docs/proposed.md - put forward and not yet accepted or rejected, much of it built anyway: voicing, units, the modulation module, the wavetable oscillator, the command line, and more.
* docs/open.md - choices Claude made alone, each Rory's to overrule.
* docs/built.md - every crate, module, and feature as built.
* docs/internals.md - how the engine works: plan, state, handovers, chunks, connections, voices on threads.
* docs/tests.md - what the tests hold, and every benchmark and optimisation, including those tried and taken out.
* docs/running.md - every command, the examples and benches among them.
* docs/formulas.md - how a wavetable's formulas work, for a player: the language, the classic waves, phases, formulas over many frames, sorting, and what each refusal means; and the formulas of an MSEG's curve and of a resonator's modes.
* docs/analysis.md - the command line's tools for measuring sound: why, what Rory said of them, and the plan in order (probes, partial tracking, comparison by region, the modulation spectrum, sweeps and the fitter).
* docs/next.md - what the next session is to do, written at the end of the last: read it first when a session begins, and rewrite it when one ends.
* public-manual.md, in the root - Rory's user manual for players, begun 3 October 2026, early and unfinished; Rory's words, which Claude does not rewrite unasked.
* docs/kits/ - one file for each kit, a module that holds a whole way of making sound: what it is in Rory's words, why it is one module, its ports, and what is open. classic-fm.md is the first.
* protocol/PROTOCOL.md - the controller protocol. controller/CLAUDE.md - building and testing the controller. reference/ - what Vital's and Surge's code does, read from their source.

**The mathematics is Claude's.** Rory, 6 October 2026: where the docs record Rory deciding a mathematical or DSP question, it should not be read as authority; Rory's ground is ten years of practical music production and the accessible interface. Brainstorm and confirm with Rory, but own the maths.

When something is decided, proposed, or built, record it in the matching file in docs/, not here. Say who decided it and when, in the record's own words: paraphrase what was said in conversation rather than quoting it, and quote only where the exact wording is the decision, such as a name or a format. Mark Claude's own additions as unconfirmed until Rory confirms them.

## 2. The decisions that shape everything

In brief; decided.md has each in full.

* **GPL-3.0-only.** Code may be ported straight from Surge XT and Vital; CREDITS.md lists every file that is, and a new port is added there.
* **The DSP core knows nothing of hosts, formats, or the controller.** The plugin is by clack.
* **The interface is out of process,** over a Unix domain socket in %LOCALAPPDATA%\CalmSynth, because every host has focus quirks in plugin windows. The controller shows each instance as a tree; the tree gestures are Rory's design, in decided.md.
* **Host automation reaches macros only** (1024 of them). Module parameters are internal to the patch.
* **Windows only, tested in REAPER.** Oversampling is REAPER's; the engine runs at whatever rate it is given, and only a module whose algorithm leans on it (the distortion) oversamples itself.
* **The patch is a free graph.** A cycle is broken by one sample of latency on a connection flagged delayed; the patch minus its delayed connections has no cycle. Modules on a cycle run a sample at a time, the rest in chunks of 32.
* **The plan holds no state.** State belongs to modules, is allocated once when the module is made, and outlives plans. The audio thread never allocates or frees.
* **Every input is in natural units:** hertz, seconds, plain multipliers; pitch in semitones, and loudness and drive in dB. A connection adds or multiplies, the user's choice. A modulation is a module with a minimum and a maximum, mapped from the modulator's declared lowest and highest.
* **Two ways to modulate** (Rory, 6 October 2026, overturning "multipliers should not divide"): rest at 0 and let every modulation add, or rest at the top, a cutoff at 20 kHz, and multiply from 0 to 1, which suits an MSEG; both on one input for fringe cases. For an even sweep in pitch, a function such as `2 ^ (10 * (x - 1))` between the modulator and the cutoff.
* **Every number is one a player can reason with.**
* **Per voice, global, or follow** is a setting of every module. A voice ends at summed voices.
* **The same samples whatever the host's blocks,** and the same as the reference scheduler, bit for bit. Speed comes before determinism across machines where the two part by more than a quarter.
* **Tests and benchmarks come first,** and are the grounds for any claim of stability.

## 3. Crates

A Cargo workspace; built.md has each in full.

* dsp - primitives, no allocation, no plugin types.
* engine - the document, modules, planner, and engine. engine/src/kinds.rs is the one list of module kinds, and engine/src/about.rs holds their descriptions.
* editing - the edits a request makes, shared by the plugin and the command line.
* patchfile - the .calmsynth file format.
* protocol - the messages between plugin and controller.
* plugin - the CLAP wrapper.
* render - the offline renderer, benchmarks, stress patches, examples.
* wavetables - making and changing wavetables: formulas, frames, sorting, measuring, and sound cut into frames; for the wavetable editor.
* cli - the `calmsynth` command line, for building sounds with Claude; the calmsynth skill in .claude/skills teaches it.
* testing - FOR TESTS ONLY: the reference scheduler, random patches, a counting allocator. Tests are in testing/tests.
* controller - the C# controller, outside the workspace.

## 4. Running it

* `cargo test --workspace` runs every test, optimised, in about 45 s (running.md).
* **Testing while working** (Rory, 5 October 2026):
  1. While working, run only the tests of what changed: `cargo test -p calmsynth-plugin`, or one file, `cargo test -p calmsynth-testing --test saving`.
  2. Before each commit, run the whole suite once, and bring only its summary into the conversation: the `test result` lines and any failure, not the whole output.
  3. The controller's `dotnet test` takes under a second: run it whenever the controller changes.
  4. A test that grows past about 10 s is raised with Rory rather than lived with; the cure is usually fewer random cases by default, with a way to ask for more.
  5. A new property test keeps its default number of cases modest.
* `.\build-clap.ps1` builds build\CalmSynth.clap for REAPER. Close REAPER first: it holds the file open, often even after CalmSynth is off every track.
* `cargo build --release -p calmsynth-cli` builds target/release/calmsynth.exe.
* running.md has benchmarks, profiling, and the example renders.

## 5. Git

Commit for each logical unit of work and push after each turn. Remote: github.com/RoryMichie/CalmSynth (private).
