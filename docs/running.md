# CalmSynth: Running it

Commands for testing, building, benchmarking, profiling, and the example renders.

* `cargo test --workspace` runs every test.
* `cargo build --release -p calmsynth-cli` builds `calmsynth`, at target/release/calmsynth.exe; `calmsynth help` says the rest, `calmsynth help table` what a wavetable's formulas may say, and the skill in .claude/skills/calmsynth how Claude works with it.
* `calmsynth migrate <file or folder>...` brings patch files saved by an earlier CalmSynth to the format this one writes: each file named, and every .calmsynth file of each folder named, not those of the folders inside it. Each file as it was is kept beside it with ".before" after its name, and one in this format already is left alone. A patch is brought over whenever it is loaded, too, so this is for bringing files over without opening each.
* `.\build-clap.ps1` builds the plugin and puts it at build\CalmSynth.clap, for REAPER to find there. REAPER holds the file open while the plugin is loaded, so take CalmSynth off every track, or close the project, before building again.
* `cargo bench -p calmsynth-render` prints the block times as plain lines.
* `cargo run --release -p calmsynth-render --example profile -- <file>` plays a patch file for ten seconds for a profiler; Intel's VTune is installed on Rory's machine as of 30 September 2026, and the example's header has the command lines whose reports are plain text. Its installer's windows fail under NVDA's 2026.1 release candidate, which does not pass the installer's check of signatures (0xc0000428); run silently, `<installer>.exe -s -a --silent --eula accept`, it installs.
* `cargo bench -p calmsynth-render --bench threads` plays the stress patches with their voices split among 1, 2, 4, 8, and 12 tasks, on a pool of spinning threads such as a host keeps.
* `cargo bench -p calmsynth-render --bench mseg` measures the MSEG beside the VA oscillator: by how many points, by curve, by pitch, with its points moved, and as a modulator, a line each, with the memory it takes.
* `cargo bench -p calmsynth-render --bench stress` measures the stress patches and writes each to patches/stress as a .calmsynth file, for the controller to open with Ctrl+O. The largest, bloat, is 8 MB and not committed; running the bench makes it. Runaway feedback gives out infinities and then NaN: open it with the track muted.
* `cargo run --release -p calmsynth-render --example chords` writes chords.wav, four chords on the voice Rory set out: two sine oscillators an octave apart, the upper one turned down 12 dB, both into the summed voices, whose gain an envelope modifies; and one slow oscillator for the whole patch bending the phase of them all.
* `cargo run --release -p calmsynth-render --example wavetable` writes wavetable.wav, the four chords with a bass note under each, on one wavetable oscillator of seven copies 15 cents out at most, whose 64 frames run from a sine through a saw to a square, the frame swept from end to end and back every four seconds.
* The wavetable example plays any wavetable file instead, given its path after `--`, brought to a peak of 0.8.
* `cargo run --release -p calmsynth-render --example warps` writes warps.wav, the six phase warps one after another, three seconds each on one held A of a saw of five copies, each warp's amount swept from nothing to all and back.
* `cargo run --release -p calmsynth-render --example spectral` writes spectral.wav, the ten spectral warps one after another in the same way, over a table from a saw to a square, each brought to the same peak, with the peaks they had printed.
* `cargo run --release -p calmsynth-render --example feedback_fm` writes feedback_fm.wav, three seconds of an oscillator modulating its own phase: the smallest patch with a cycle in it.
