# CalmSynth project claude.md
This is CalmSynth, an accessible modular synthesizer.
The controller (in other words, accessible user interface) is written in C# with SRUI. All other project code is in Rust, which includes the DSP algorithms, modules, command-line wrapper, CLAP plugin wrapper and core tests.
Upstream is solely developed by RoryMichie; we're GPL though, so forks are fine.
Each module documents itself in its source file under `engine/src/modules/<category>/`. The rest of the documentation is in `docs/`: the engine, plugin, controller, file formats and command line, with `docs/bugs/` holding one file per known bug and `docs/changelog.md` the releases. A few core patches are in `patches/`; the larger factory library is in a separate repository, `CalmSynth-Factory`, cloned at kb/repos/CalmSynth-Factory.
If you're asked to design sounds, you probably want the CLI. It's at `target/release/calmsynth.exe`, and --help will give you an overview of how to use it.
Note: the textual analysis tools (the reports of `analyze`, `compare`, `partials` and `differ`) are mostly for me, not you. Ignore [avoid even reading] them and use spectrograms instead (`--png <file>` on `analyze`, `compare` or `render`), unless you know for certain they are specifically what you want--when recreating novel sounds, they often aren't. They're more useful for testing new DSP modules against expectations we already have, like "this sawtooth's harmonics roll off as they should".
Usually the workflow goes something like this: start by having me use my perfect pitch to find the most audibly salient parts of a sound. This gives us a decent starting search neighbourhood. It's musical perfect pitch and only works to about a quarter-tone accuracy. Relative pitch is finer because one already has a starting point, but the perfect pitch is more like a logarithmic FFT in how it operates. Then we use the spectrograms and re-derive the sound from first principles; this is where your math and physics knowledge comes in, and you're much better at a-priori sound design than I am.

## Building and testing

- The CLAP plugin: `.\build-clap.ps1`, which writes build\CalmSynth.clap.
- The command line: `cargo build --release -p calmsynth-cli`, which writes target\release\calmsynth.exe.
- The controller: `dotnet build` in controller\. A Debug build copies it into Lightspeed's programs-dev folder, so the next Lightspeed launch picks it up.
- Rust tests: run the tests of what you changed, `cargo test -p <crate>` or one file, `cargo test -p calmsynth-testing --test <file>`; docs/testing.md says what each file covers. The whole suite, `cargo test --workspace`, takes several minutes.
- Controller tests: `dotnet test` in controller\, about a second. While Lightspeed is running it holds the Debug build open, so use `dotnet test -c Release`.
