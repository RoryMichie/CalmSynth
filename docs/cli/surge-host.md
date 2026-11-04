# Measuring against Surge XT

surge-host plays Surge XT itself, over CLAP, as serum-host plays Serum (docs/cli/import.md, section 4), so that the ports of Surge's modules can be heard against the real thing. It is built with `cargo build --release -p calmsynth-surge` and renders a 32-bit float stereo WAV at 48 kHz:

* `surge-host render <preset.fxp> <out.wav> [key velocity held tail]`: a preset, one note, key 60 at velocity 100 held 2 seconds with a 2-second tail unless said.
* `surge-host render-init <out.wav> [key velocity held tail] [--set "<name>=<value>" ...]`: Surge's init patch, Init Saw, with parameters set by their exact CLAP names, to values as Surge shows them ("A Osc 1 Type=Wavetable", "A Filter 1 Cutoff=440 Hz") or, after a colon, to CLAP's 0 to 1 ("A Osc 1 Shape=:0.75"); each is set in turn, as a new oscillator type resets its oscillator's other parameters.
* `surge-host params <out.tsv>`: every parameter's id, name, and module, and its value in the init patch, as CLAP has it and as Surge shows it.
* `surge-host state <out.bin> [preset.fxp]`: the state Surge saves.

The Surge XT installed here is older than the source the ports follow, so `--plugin <path>` (or SURGE_CLAP) points it at another Surge XT.clap: the portable Windows nightly from the Nightly release of surge-synthesizer/surge on GitHub (`surge-xt-win64-NIGHTLY-<date>-<commit>-portable-install.zip`), unzipped anywhere, whose SurgeXTData sits beside the .clap. Its descriptor says only 1.4.0, so the commit is told by the zip's name.

What Surge takes as its state, how it scales its parameters, and the rest found by experiment are in surge/src/clap.rs.
