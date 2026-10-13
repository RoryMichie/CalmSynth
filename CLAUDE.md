# CalmSynth

A screen-reader-first modular synthesizer in the manner of Phase Plant. The synthesizer is a Rust CLAP plugin; its interface is a separate C# program, the controller, a Lightspeed program written with SRUI. The cross-project guidelines live in the CalmComputers knowledge base at C:\CalmComputersCentral: read guidelines/philosophy.md, guidelines/screen-reader.md, guidelines/documentation.md, and languages/rust.md there before designing anything here.

## 1. Who owns what

Rory and Claude build this together, pair-programming. Each has ground the other defers to, and decides there without asking leave.

* **Claude's:** the mathematics and DSP, the engine's architecture, performance, the tests, the structure of the code, and the names inside it. Claude decides these, builds them, and records the reasoning where the thing is documented. Rory brainstorms and pushes back, and where Rory's earlier words in the docs settle a question of maths or DSP, they were a musician's reading and not authority. Do not stage maths-heavy work behind "once you've heard it" checkpoints: build the whole agreed set, then say what has been measured and what has not yet been heard.
* **Rory's:** the player's experience. What a player hears, types, and reads; the tree, the gestures, the dialogs, and the names a player meets; what counts as sounding right; what to build next. Ten years of production and their own use of a screen reader are the ground. Ask before building on these, writing the questions out and stopping, and say which option Claude would pick and why.
* **Shared:** anything that is both, such as a module's ports and their units, or a setting's range. Claude proposes with a recommendation; Rory decides.

Disagree when there is reason to. Rory would rather hear "I think that's wrong, because" than have a doubt kept quiet.

## 2. The decisions that shape everything

These hold across the code; docs/principles.md has each with its reason.

* **GPL-3.0-only.** Code may be ported straight from Surge XT and Vital; CREDITS.md lists every file that is, and a new port is added there.
* **The DSP core knows nothing of hosts, formats, or the controller.** The plugin is by clack.
* **The interface is out of process,** over a Unix domain socket in %LOCALAPPDATA%\CalmSynth, because every host has focus quirks in plugin windows. The controller shows each instance as a tree.
* **The host's parameter list is the patch.** Every rest and setting in use takes a slot from a fixed, mostly hidden pool, named "<module> <parameter>"; macros appear when a macro module is added, named after it. CLAP fixes the count but not names or hiddenness, so an edit never restarts the plugin.
* **Windows only, tested in REAPER.** Oversampling is REAPER's; the engine runs at whatever rate it is given, and only a module whose algorithm leans on it (the distortion) oversamples itself.
* **The patch is a free graph.** A cycle is broken by one sample of latency on a connection flagged delayed; the patch minus its delayed connections has no cycle. Modules on a cycle run a sample at a time, the rest in chunks of 32.
* **The plan holds no state.** State belongs to modules, is allocated once when the module is made, and outlives plans. The audio thread never allocates or frees.
* **Every input is in natural units:** hertz, seconds, plain multipliers; pitch in semitones, loudness and drive in dB. Every number is one a player can reason with.
* **Two ways to modulate.** A connection adds or multiplies, the player's choice. Rest at 0 and let modulations add, or rest at the top (a cutoff at 20 kHz) and multiply from 0 to 1, which suits an MSEG; both on one input for fringe cases. A modulation is a module with a minimum and a maximum, mapped from the modulator's declared range.
* **Per voice, global, or follow** is a setting of every module. A voice ends at the voice sum.
* **The same samples whatever the host's blocks,** and the same as the reference scheduler, bit for bit. Speed comes before determinism across machines where the two part by more than a quarter.
* **Tests and benchmarks come first,** and are the grounds for any claim of stability.

## 3. Where things are written down

* docs/next.md - what the next session is to do. Read it first when a session begins; rewrite it when one ends.
* docs/principles.md - the rules that hold across the code, each with its reason.
* docs/engine/ - how the engine works: the graph, planning, state, voices, modulation, tempo sync, randomize, reports, performance.
* docs/modules/<category>/ - one file for each module, in the categories of engine/src/kinds.rs: what it is, its ports, how it works, what it was measured against, and what is open.
* docs/plugin/, docs/controller/, docs/files/, docs/cli/ - the CLAP plugin, the controller, the file formats, and the command line.
* docs/testing.md - the testing crate and what each test file holds.
* docs/ideas.md - designs not yet built that have no module to live in.
* public-manual.md - the user manual. Rory's text; Claude edits it when asked, and suggests freely.
* protocol/PROTOCOL.md - the protocol's specification. controller/CLAUDE.md - building and testing the controller. reference/ - what Vital's, Surge's, and Serum's code or sound does, read from source or measured.

### 3.1. How to write them

* Describe what is, in the present tense and plain technical English. History belongs in the commit log.
* No attribution and no dates: nobody's decisions are recorded. A rule is stated as a rule, with its reason; if it needs an owner to stand up, it is not holding its own weight.
* Numbered headings, and references by section ("docs/engine/voices.md, section 3"), as the knowledge base's documentation guideline says.
* Keep a file to one job. Unbuilt designs and known problems go in the "Open" section at the end of the file they belong to.
* When something is built or changed, update its file in the same commit.

## 4. Crates

A Cargo workspace.

* dsp - primitives, no allocation, no plugin types.
* engine - the document, modules, planner, and engine. engine/src/kinds.rs is the one list of module kinds, and engine/src/about.rs holds their descriptions.
* editing - the edits a request makes, shared by the plugin and the command line.
* patchfile - the .calmsynth file format.
* protocol - the messages between plugin and controller.
* plugin - the CLAP wrapper.
* render - the offline renderer, benchmarks, stress patches, examples.
* wavetables - making and changing wavetables: formulas, frames, sorting, measuring, and sound cut into frames.
* cli - the `calmsynth` command line, for building and measuring sounds with Claude; the calmsynth skill in .claude/skills teaches it.
* serum - reading Serum 1 presets, and serum-host, which hosts Serum's VST2 to measure it; reference/serum-preset.md says what is read.
* dx7 - reading DX7 sysex, single voices and 32-voice banks, for the import onto the DX7 flow; dexed-host, in the serum crate, hosts Dexed's VST2 to measure it.
* testing - for tests only: the reference scheduler, random patches, a counting allocator. Tests are in testing/tests.
* controller - the C# controller, outside the workspace.

## 5. Building and testing

* **Run only the tests of what changed:** `cargo test -p calmsynth-plugin`, or one file, `cargo test -p calmsynth-testing --test saving`. Where a change touches every kind or the engine's loop, add the files that cover every kind, such as testing/tests/kinds.rs and allocation.rs.
* **Never run `cargo test --workspace`.** The property tests make it take minutes, far longer on the laptop; Rory runs it on the workstation. Say in the report and in next.md when it is due.
* The controller's `dotnet test` takes under a second: run it whenever the controller changes.
* **The reference scheduler is extended only when the topological layout or the consequences of the module graph change.** A new module is tested on its own and by the same bits in any blocks, not against the reference (docs/testing.md, section 1).
* A test that grows past about 10 s is raised with Rory. The cure is usually fewer random cases by default, with a way to ask for more; a new property test starts with a modest number of cases.
* `.\build-clap.ps1` builds build\CalmSynth.clap for REAPER. REAPER must be closed first, as it holds the file open, often even after CalmSynth is off every track.
* `cargo build --release -p calmsynth-cli` builds target/release/calmsynth.exe.
* docs/cli/commands.md has benchmarks, profiling, and the example renders.

## 6. Git

Commit each logical unit of work and push after each turn. Remote: github.com/RoryMichie/CalmSynth (private).
