# Commands

Every command for working with CalmSynth outside a host: the `calmsynth` command line (section 1 to 9) and the cargo, script, and example commands for building, testing, benchmarking, and profiling (sections 10 to 13). `calmsynth help` and `calmsynth help <command>` say each command's own arguments. The measuring commands are in docs/cli/analysis.md.

## 1. The command line

The crate calmsynth-cli, in cli/, builds `calmsynth.exe`: `cargo build --release -p calmsynth-cli` puts it at target/release/calmsynth.exe. It is for Claude Code working with a player, or any player's agent: every gesture of the controller by name, on a patch file or a live instance; playing a patch offline to a WAV, or on a live instance for the player to hear; and measuring what it plays.

Its edits are calmsynth-editing's, the same code the plugin runs for the controller's requests, so the two cannot drift. Each run does one thing and ends; `batch` does many.

### 1.1. Where the patch is

* `--patch <file>` (`-p`), or the environment variable CALMSYNTH_PATCH: a patch file, read whole, edited in memory, and written back once everything asked has been done (`FileSession`).
* `--live` (`-l`): the one instance connected to the controller, which must be open, reached through its client socket (docs/plugin/protocol.md, section 1). `--instance <name>` (`-i`): the instance by the controller's name for it, its patch's name, or its hello's name. Either overrides `--patch`.

On a live instance each edit is a request, answered with the patch after it. Rendering, sweeping, tapping, and fitting play a copy of the patch, which the instance saves and the command line reads back; a copy is numbered afresh, so each finds what it plays in the copy by name (`Session::copy`) and turns its commands back to the instance's own modules by name (`session::to_instance`).

### 1.2. Names

Modules, inputs, outputs, and settings are named as `show` names them; a module may also be named `#` and its number. A module's name with spaces is found by the longest prefix that names one (cli/src/knob.rs). Connections are named by the numbers `show` gives them, which a file gives afresh on loading.

### 1.3. What an edit prints

After an edit, what changed: the lines that were, then the lines that are now, compared without connections' numbers. "Nothing changed" is said only where no line changed and the edit said nothing itself. A table's contents are in no line of the patch, so `wavetable`, `sample`, and `load`, and every table edit, say what was loaded or what the table became in a line of their own.

## 2. Reading the patch

* `show [module]`: the patch, or one module and its connections, a line for each thing, each whole in itself. The first line is `patch "x" by "<author>" tagged <tag>:` and the note's polyphony settings in use, "polyphony 16 voices, notes held all, ...", with "MIDI velocity add n" at its end only where it is not 0; then the description, a line `description: <line>` to each of its lines. A modulation of one source and one target is one connection, "connection 3 and 4: lfo1 audio to VA1 pitch, adds -1 to 1 semitones, by mod1"; a multiplying one is said without the input's unit; an input not used as its module is set says "not used as set", and a setting likewise; a choice of more than 16 options says its first and last and how many; a module bypassed, muted, soloed, or silenced says so. One stacked says how many, ", x8" (its setting "autostack", docs/engine/graph.md, section 6.1; `setting <module> autostack 8`).
* `describe <module> [part]`: what a module is, and each of its parts, or one part (engine/src/about.rs).
* `kinds [tag...] [--describe] [--json] [--list-tags]`: the kinds of module by the keys `insert` and `replace` take, each with its title and tags; given tags, only the kinds with every one, `kinds filters "Surge XT"`. `--list-tags` lists the tags instead, of every kind or of those with the tags given, each with how many kinds have it and what it means. `--json` prints each as a new one of it stands, with every input, output and setting and what it is; the book's module reference is made from it (book/generate.py).
* `instances`: the instances connected to the controller.
* `recent`: what the player last inserted from other patches in the controller, newest first (docs/controller/dialogs.md, section 5): each its title, then the file and names as `insert-from` takes them, and "(the file is gone)" where it is. It reads and never writes that list.

## 3. Making and changing the patch

* `new <file> [--force]`: a new patch file holding the default patch, a wavetable sine into the voice sum (docs/plugin/clap.md, section 1); never the player's init patch, so that a patch built here is built the same on every machine.
* `import <preset.fxp> -o <file> [--force]`: a patch file made from a Serum 1 preset, in Serum's names, built from the steps of a batch kept beside it as `<file>.batch.txt`, which makes the same patch, with a report of what was stood in for or left out, printed and kept as the patch's description (docs/cli/import.md). `import <file.syx> -o <out>`: DX7 voices on the DX7 flow, one voice to the file `out`, a bank to a patch each in the folder `out` (docs/cli/import-dx7.md). A Surge XT preset, told by its plugin id, is imported likewise onto CalmSynth's ports of Surge's modules (docs/cli/import-surge.md).
* `insert <kind> between <connection>` | `before <module> <input>` | `leaving <module> <output>` (before the connections leaving it) | `beside <module>` | `free` | `meta <module>` (by a meta connection with it: docs/engine/metamodules.md): as the controller's inserts (docs/controller/dialogs.md, section 2). A shortcut key ("ladder low pass 24 dB") inserts its kind with its choice made. `--name <name>` names the new module as it is made, so a script never depends on which "WT3" comes next.
* `insert-from <file> "<names>" [between|before|leaving|beside|free ...]`, or `--replace <module>`: modules of another patch by their names there, comma-separated, joined where the place says (docs/controller/dialogs.md, section 4); prints what is said of it.
* `replace <module> <kind>`, `duplicate <module>`, `rename <module> <name>`, `remove <module>`.
* `swap <module> <module>`; `move <module> between <connection>|before <module> <input>`; `rewire <connection> --from <module>,<output>` or `--to <module>,<input> [--side left|right]`; `swap-connections <connection> <connection>`: the controller's moves and swaps (docs/controller/tree.md, section 8.2.1; docs/engine/graph.md, section 7), a connection named as `disconnect` names one.
* Flows (docs/engine/flows.md): `insert ... --flow <flow>` puts the new module into a flow; `make-flow "<names>" [--name <name>]`, `dissolve-flow <flow>`, `save-flow <flow> <file>`, `insert-flow <file> [--into <flow>] [--name <name>] [--replace <module>] [between|before|leaving|beside|free ...]`, joined at a place as `insert` joins a module, by the flow's sound in and out controls, `update-flow <flow>`. `show` says each module's flow, and a control's label and categories. flows/README.md builds one by a batch.
* Randomize (docs/engine/randomize.md): `randomize [<module>] [--category "<outer>, <inner>"] [--amount <0 to 1>] [--seed <n>] [--may-be-silent]` rolls a module, a flow or one category of it, or the whole patch where no module is named, heard first as an instance hears it; it prints the seed it drew from so the roll can be had again, and the amount is 1 unless given. `pin <module> [<part>]` and `unpin <module> [<part>]` pin a module whole, or one of its inputs or settings by name.
* `connect <from> <output> <to> <input> [--side left|right] [--name <name>]`: sound to sound is a plain connection; anything else goes through a new modulation at the depth the input declares. `--name` names that modulation in place of the next free "modN", which is the lowest number not in use and so depends on what was made and renamed before; a name already taken, or a connection made straight, is refused.
* `modulate <from> <output> <to> <input> <minimum> <maximum> [--side left|right] [--name <name>]`: a new modulation with its depth given, named by `--name` as `connect` names one.
* `depth <connection> <minimum> <maximum>`: the depth of the modulation a connection goes through. Here and in `disconnect`, `combines`, and `delay`, a connection is named by its number or by its modulation's name ("mod2", or what it was renamed to); a number shifts as other connections come and go, and a name does not, so a script names.
* `disconnect <connection>`: by its number, its modulation's name, or `"<module> to <module>"` for the plain connection from the one straight to the other; one through a modulation takes the modulation with it.
* `connect <metamodule> meta <module> meta`: the metamodule governs the module (docs/engine/metamodules.md). `show` lists it among the connections, `connection 4: "time" meta to "lfo" meta`, and `disconnect` and `delay` take it by that number or as `"<metamodule> to <module>"`.
* `combines <connection> adds|multiplies`; `delay <connection> on|off`, whether a connection carries a sample of latency.
* `set <module> <input> <value>`: an input's rest, in its units, or by its option's name where the input is a choice, as a minimixer's auto gain is: `set dist1 "minimixer auto gain" static`. `show` says such an input as its option, its number, and its options. An input a setting has labelled is shown with its label after its name, `input harmonics (bank)` for Twist's Wavetable engine, and is still named by its name.
* `setting <module> <setting> <value>`: a number, a whole number, an option by its words, on or off, or a formula.
* `voicing <module> per-voice|global|follow`.
* `split-point <module> <point>`, `remove-point <module> <point>`: an MSEG's points, a step sequencer's steps, and a polyphonic sequencer's notes, from 1; a superfilter's filters, or with `--across` its snapshots. A filter split is a copy after it at 0 dB, and a snapshot split a new one halfway to the next.
* `clip <module> <file>`: a polyphonic sequencer filled with a MIDI file's notes (editing/src/clip.rs), saying how many notes, over how many beats, on how many channels.
* `mute <module> [--off]`, `solo <module> [--off]`, `bypass <module> [--off]`, `unmute-all`, `unsolo-all`, `unbypass-all`.
* `tidy`: folds each gain, pan, and dry wet that only trims a neighbour into that neighbour's minimixer, and takes out each at rest, the sound the same (docs/engine/tidy.md); says what was done, a line to each module gone, or "Nothing to tidy.". A patch file's; a live instance's patch is saved, tidied, and loaded.
* `name <name>`: the patch's (the instance's) name. `author "<in full>" [--tag <tag>]`: sets both, either left out cleared, so `author` alone credits no one. `description "<line>"...`: the patch's description, a line to each argument; `description` alone clears it.
* Polyphony, the note's settings in the category "polyphony" (docs/ideas.md, section 2.6), which `setting note <name> <value>` sets as well; these set them in their own words: `voices <n>`, `mono glide|retrigger`, `glide time|rate <amount>`, `glide halfway <0 to 1>` (0.5 straight), `glide always on|off`, `held <n|all>`, `release-hold <seconds>`, `old-notes ring-out|fade-out`, `spares <n>` (1 to 32, 8 unless set), `fade-time <seconds>` (0.0001 to 0.05, 0.003 unless set), `smart-glide off|retarget|nearest|from-last [--window <seconds>]`.
* `velocity-add <n>`, live only: what the instance adds to the velocity of every note its host plays, -127 to 127 (docs/plugin/clap.md, section 7).
* `wavetable <module> <file>`: a table from a WAV or .wt file, as Serum or Surge writes them. `sample <module> <file>`: a sample into a sampler from a WAV file, its root key and loop from the file.
* `save <file>`: the patch to a file, wavetables and all. `load <file>`: the patch from a file; the instance keeps its name.

Numbers may be negative where an argument is a number.

## 4. Batches

`batch <file>`, or `batch -` for what is typed in: commands one to a line, `#` for a comment, all or none. Every line is read before any is carried out, so a line that cannot be read changes nothing; a byte order mark at the start, as PowerShell pipes, is left out. A line refused stops the rest. On a file the patch is written only at the end. On a live instance, where each edit is carried out as it is asked, the instance saves its patch before the first edit, and a refusal loads it back, its connections then numbered afresh as after any load: "The patch is as it was before the batch." `new`, `instances`, `migrate`, and `batch` are not allowed inside a batch. Each line finds its modules and ports by name in the patch as it then is, made without what each part is or what is silenced (`patch_for_lookup`); a Serum import's 2,449 lines take 2.4 s in all, where the whole patch message and each input's rest made by building its module's every input took 30.

### 4.1. Tutorials

`tutorial steps`, `check`, `begin`, `end`, and `test`: a factory tutorial's lines and steps, the patch checked against the tutorial's at a step, and the tutorial's patch put in its place, for the controller's guided tutorials (docs/cli/tutorial.md).

## 5. Migrating

`migrate <file or folder>...`: brings patch files saved by an earlier CalmSynth to the format this one writes (docs/files/patchfile.md, section 4.1). Each file named, and every .calmsynth file directly in each folder named; the file as it was kept beside it with ".before" after its name; one in this format already left alone. A patch is brought over whenever it is loaded too, so this is for bringing files over without opening each.

## 6. Tables

`table <command> <module> ...`, a wavetable oscillator's table, read in words and changed (docs/files/wavetables.md has what each does; `calmsynth help table` sets out the formula language). Frames and harmonics from 1; `--frames` is one frame (3), a range (1-16), or all, which is the default.

* `table show <module> [frame] [--harmonics <n|all>] [--hertz <pitch>]`: a line to a frame, or one frame with its sixteen loudest harmonics and as many more in order as asked, each with its frequency where a pitch is given. A filter table's or shaper table's frame line begins with the frame in words, as the editor says it (docs/controller/wavetable-editor.md, section 2.1).
* `table wave <module> "<formula>" [--frames ...] [--with <module or file.wav>]`; `table harmonics <module> "<amplitude>" [--phase "<phase>"] [--frames ...] [--with <module or file.wav>]`. A formula may begin with a minus. `--with` is a second table for the formulas to read (`wave2`, `amp2`, `phase2`, `w2`, `a2`, `p2`; docs/files/wavetables.md, section 3.4): a file where one is there by that name, and otherwise the module so named.
* `table harmonic <module> <frame> <harmonic> <amplitude> [phase]`.
* `table import <module> <file.wav> [--slicing time|pitch|envelope|true-envelope] [--frames 256] [--hertz <pitch>] [--window 1024|2048|4096] [--line-up] [--play-through]`: a filter table's or a shaper table's table from a recording (docs/files/wavetables.md, section 4.3); with `--line-up` and `--play-through`, what follows it as the editor asks.
* `table sort <module> "<formula>" [--descending] [--frames ...]`.
* `table duplicate <module> <frame>`; `table remove <module> <first> [last]`; `table move <module> <from> <to>`; `table resize <module> <frames>`.
* `table normalize <module> [--each]`; `table flatten <module> [--slope -6] [--amount 1] [--width 0.5] [--frames ...]`.
* `table resample <module> [--minims 2 | --seconds <s>] [--frames 256] [--normalize table|each-frame|off] [--velocity 0.8] [--pre-roll <seconds or a-b>] [--seed <n>]`: as Serum resamples (docs/files/wavetables.md, section 4.1), 2 minims, Serum's bar, unless a length is given; the whole table to a peak of 1 unless asked otherwise. The seed, `--seed` or drawn from the clock, is said, "seed: 1234": the patch plays with it as its time seed, so that random phases by time are drawn afresh each resample and the same again for the same seed; the pre-roll is a length, or a range from which one is drawn at random by SplitMix64 from the seed, and said.
* `table history <module> [--frames ...] [--against <table.wav or .wt>] [--json]`, or `table history --file <table.wav or .wt>`: what the table records of how it was made (docs/files/wavetables.md, section 2.8): the equivalent detune of its unison in cents and the outermost of 8 even copies that gives it, coherence from frame to frame by band, brightness, odd share, the fundamental's share, lumpiness and the passes of a resampled saw nearest it, the octave bands and their slope, steps, and the wobble: each band's depth of level movement in dB, harmonics 64 to 127's level and phase steps from frame to frame and the wobble's rate in cycles per 256 frames, and the correlation between neighbouring harmonics' wobbles by band, worded at harmonics 32 to 63 as broad shapes sliding (0.5 and up, a chorus or comb), harmonics flickering alone (0.2 and under, a unison), or between. `--against` says the distance between this table's wobble and another table's, 0 the same, the other's frames chosen by the same default. By default all but the first 8 frames of a table of 64 or more. Needs no patch with `--file`.
* `table slice <module> <file> [--hertz <pitch>] [--frames 256]`.
* `table rename <module> <name>`; `table save <module> <file>`; `table undo <module>` (a live instance only, which keeps 32 changes; a file has no undo).

Each change says the table after it in a line.

## 7. Playing

What is played, for `render`, `compare`, `play`, `sweep` (`--input` offline only):

* `--notes "<steps>"` (`-n`): steps one after another, a chord's keys joined by `+`, `_` a rest, `:seconds` after a step to hold it longer or shorter than `--length`, and `*` after a step, or before its colon, for the sustain pedal, down from the first marked step until the step after the last of a run of them: "C3+E3+G3 F3+A3+C4:2 _ G2", "C3* E3* G3* C4". Notes as C3 or C sharp 3; middle C is C4, key 60.
* `--midi <file>` (`-m`): a MIDI file instead, every track, by its tempo map (midly): its notes, the sustain pedal, every other controller (the mod wheel among them), the pitch wheel, channel pressure, and each key's pressure; `play` on a live instance sends its notes and pedal alone.
* `--length <seconds>` each step (1), `--gap <seconds>` between steps (0), `--velocity` of written notes, from 0 to 1 (0.8); any other is refused.
* `--tail <seconds>` after the last release; by default until half a second of silence (below -100 dB), at most 30 seconds. A phrase that ends in a rest is played at least to the rest's end, so `C4:0.25 _:3` lasts 3.25 s however soon the note is silent.
* `--rate <hz>`: by default a live instance's rate, or 48000; `compare` plays at its target's.
* `--macro <n>=<value>`, again for more: a macro from the start, numbered from 1, as its module gives it out, so from -1 to 1 where its range says; one from -1 to 1 not given is at 0, the middle, where the patch is as designed. A live instance's macros are taken as they are, under any given. `sweep macro <n>` and `fit` take a macro's values the same way.
* `--seed <n>`: where the notes' random values begin for a patch whose note seeds them by time, as a new instance draws from the clock; 0 where not given, so a rendering is the same every time (engine/src/modules/core/note.rs).
* `--no-limiter`: renders without the safety limiter on the final output (docs/engine/safety.md), so that a patch over full scale comes out as it is, for measuring it against a synth that does not limit, such as Surge; the file may then go over full scale, and it is not for listening at volume.
* `--tempo <bpm>`: the host's tempo, which modules with tempo sync on follow (docs/engine/tempo.md); 120 where not given, at which they play as unsynced.
* `--input <file.wav>`: what the host sends in, for the patch's host inputs (docs/engine/host-input.md): the file's channels in order onto the main input's left and right, then sidechain 1's, 2's, and 3's, at most eight; a mono file onto both of the main input's. Played from the start at the file's rate, which the rendering takes unless `--rate` says otherwise, when the two must agree. The rendering lasts at least as long as the file; with no `--notes` or `--midi`, the patch plays the file alone, as an effect would.
* `--tap "<module> <port>"`, again for more, the module's name quoted within where it has spaces and could be misread (`--tap "'kick gate' out"`), and `--tap-wav <folder>`: listen to a module's input or output through the rendering (docs/cli/analysis.md, section 2).

Commands:

* `render -o <out.wav> [--png <file> [--linear] [--resolution time|balanced|frequency]]`: plays the patch offline to a WAV of two channels of 32-bit floats, the latency a host would compensate taken off the start, at a live instance's rate and with its macros; says the rendering's level and loudness; `--png` writes its spectrogram too. calmsynth-render's `notes::render` (render/src/notes.rs) is the same code an instance's own rendering uses, so the two give the same file.
* `play`: the same notes played on a live instance itself, for the player listening to the host: sent through the controller and scheduled by the plugin's audio thread (docs/plugin/clap.md, section 9). It sounds only while the host runs the plugin.
* `stop`: releases every key `play` holds on a live instance, and forgets what waits.

## 8. Measuring

Each in docs/cli/analysis.md:

* `analyze [<file.wav>] [--json | --tree] [--harmonics 16] [--png <file> [--linear] [--resolution time|balanced|frequency]]`: level, loudness, envelope, pitch, harmonics, bands, brightness, stereo; given no file, of what the patch plays, with `--notes` or `--midi` and `--tap` as `render` takes them, the taps said first. `--tree` on any measure prints what is said as a tree of JSON, for the controller.
* `compare --against <target.wav> [--no-align] [--no-level] [-o <out.wav>]` with what to play: the patch rendered at the target's rate, lined up, levelled, and measured side by side, with the distance and the regions where they differ.
* `differ <file.wav> --against <target.wav>`: the same for two files.
* `partials [<file.wav>] [--count 24] [--hertz <spacing>] [--json | --tree]`, of a file or of what the patch plays.
* `movement [<file.wav>] [--json | --tree]`, likewise.
* `sweep <module> <input or setting> <from>..<to> [--steps 9] [--spacing even|ratio] [--measure ...] [--against <target>] [--json]`, or `sweep macro <n> ...`.
* `fit --param "<module> <part> <from>..<to>" --target <note>=<file.wav> [...]`, or `fit --setup <file.json>` as the controller runs it.

## 9. Tests

cli's own tests (`cargo test -p calmsynth-cli`): note names and steps; pitch and harmonics of a known tone, and of a held one loudest at its very end; an envelope's onset and fall; a band; a sound later and quieter lined up and levelled to nothing apart; the live session against a controller played by the test; a command made against a live instance's copy reaching the module of that name in the instance; "Nothing changed" said only where nothing else was said; and the measuring tests of docs/cli/analysis.md, section 11.

## 10. Building

* `cargo build --release -p calmsynth-cli`: the command line, target/release/calmsynth.exe.
* `.\build-clap.ps1`: the plugin, build\CalmSynth.clap, for REAPER. Close REAPER first (docs/plugin/clap.md, section 13).
* `dotnet build` in controller/: the controller; a Debug build copies it into Lightspeed's programs-dev folder. controller/CLAUDE.md has the rest.

Builds target x86-64-v2 (.cargo/config.toml), so rounding is an instruction and not a call; Windows 11 from 24H2 needs such processors anyway (docs/engine/performance.md).

## 11. Testing

* `cargo test --workspace`: every test, optimised (Cargo.toml's test profile), about 45 s to run and a minute to build from nothing; unoptimised it takes nearly eight minutes, mostly five property tests. While working, run only the tests of what changed, `cargo test -p calmsynth-plugin` or one file, `cargo test -p calmsynth-testing --test saving`; the whole suite before a commit. docs/testing.md has what the tests hold.
* `cargo test -p calmsynth-testing --test kit -- --ignored --nocapture`: the instrument kit's surveys, its level over the keys with the evening table to paste, and the kit beside the parts.
* `dotnet test` in controller/: the controller's tests, headless, in about a second. `SRUI_RECORD=1 dotnet test` records the scenario files afresh.
* `CALMSYNTH_RECORD=1 cargo test -p calmsynth-protocol`: writes the protocol's fixtures afresh (docs/plugin/protocol.md, section 3).

## 12. Benchmarks and profiling

* `cargo bench -p calmsynth-render`: the block times (render/benches/block_time.rs): 32 voices of three oscillators and four modulators, at 48 kHz times the oversampling factor, modulators per voice, global, and per voice with a cycle in every voice; worst block first.
* `cargo bench -p calmsynth-render --bench stress`: the stress patches, each written to patches/stress as a .calmsynth file for the controller to open. The largest, bloat, is 8 MB and not committed; running the bench makes it. Runaway feedback gives out infinities and then NaN, and its modules are built anew once a second (docs/engine/state.md, section 7): open it with the track muted. Words after `--` measure only the patches whose names hold them: `-- wall` for the unison and audio-rate walls.
* `cargo bench -p calmsynth-render --bench threads`: the stress patches with their voices split among 1, 2, 4, 8, and 12 tasks, on a pool of spinning threads such as a host keeps (render/benches/pool.rs).
* `cargo bench -p calmsynth-render --bench mseg`: the MSEG beside the VA oscillator, by points, curve, pitch, points moved, and as a modulator, a line each, with its memory.
* `cargo bench -p calmsynth-render --bench instrument`: the resonator by modes, kind, the two sides apart, pitch, decay, and strike point moved, struck by a mallet and ringing, and at rest; the mallet alone; the string plain, with places, and in unison; the parts that push back; a line each, with a resonator's memory.
* `cargo run --release -p calmsynth-render --example profile -- <file> [tasks] [run]`: plays a patch file for ten seconds with every voice held, for a profiler, and prints the mean share of a block's real time, the median, the 99th percentile, the worst, and the first block's cost (the one in which every note begins). Given a number of tasks, it splits the voices among them on the threads bench's spinning pool, as the plugin does on a host's, which says what a host sees, the pool's noise in the mean; without, everything runs on one thread, which is what a profiler wants. `run` plays a key pressed every block and let go eight blocks on, so voices begin and end all the while. Denormals are flushed as in the plugin. Under Intel VTune give it Windows paths with the drive letter, `C:/...`, as it refuses a POSIX one; the example's header has VTune command lines whose reports are plain text. VTune's installer fails under NVDA 2026.1's release candidate (it does not pass the installer's signature check, 0xc0000428); run silently, `<installer>.exe -s -a --silent --eula accept`, it installs.

## 13. Example renders

Each writes a file to listen to, in the working folder:

* `cargo run --release -p calmsynth-render --example render_patch -- <file> <out.wav>`: a fixed phrase on a patch file (single notes up the keyboard, a chord, the lowest and a high key), for comparing one build's samples with another's bit for bit (`cmp`) after a change that should not change the sound.
* `--example piano_kit`: the instrument kit's six instruments as patches (piano kit, marimba kit, clarinet kit, flute kit, pan flute kit, bowed string kit), each with a room, and render_patch's phrase on each to a WAV of the same name.
* `--example chords`: chords.wav, four chords of two sines an octave apart (the upper 12 dB down) into the voice sum under an envelope, one slow global oscillator bending all their phases.
* `--example wavetable [-- <file>]`: wavetable.wav, the four chords with a bass note under each, on one wavetable oscillator of seven copies 15 cents out at most, 64 frames from sine through saw to square, the frame swept end to end and back every four seconds; or any wavetable file, brought to a peak of 0.8.
* `--example warps`: warps.wav, the six phase warps in turn, three seconds each on a held A of a five-copy saw, each amount swept from nothing to all and back.
* `--example spectral`: spectral.wav, the ten spectral warps in the same way over a saw-to-square table, each brought to one peak, the peaks printed.
* `--example feedback_fm`: feedback_fm.wav, three seconds of an oscillator modulating its own phase, the smallest patch with a cycle.
* `python demos/make.py [instrument]`: renders the instrument kit's listening set with the release command line (which must be built) and measures it: a folder in demos for each instrument and variant (the piano without its sympathetic strings, from parts, without its knock and damper noise; the marimba without tubes, with strong tubes, with a knock), an .ogg for each test (keys, velocities, a chromatic octave, chords, repeats, short and long notes, a phrase, and for the piano the pedal and the top), and measurements.txt: every note's peak and RMS in dB, its pitch from its key in cents, its strongest partial, and what looks wrong under Flags. It wants numpy and ffmpeg.
* Patches in patches/ to render with the command line, such as `calmsynth --patch "patches/marimba.calmsynth" render -o marimba.wav --notes "A2:0.3 _:1.2 C4+E4+G4:0.3 _:1.5"`: the marimba (a mallet and a resonator), the electric piano (a hammer, a tine, and a pickup), the clarinet (a reed into a closed tube and back), the flute (a jet into an open tube), and the bowed string (a bow on a string). "raindrop piano" is the piano kit set from a recording of a solo piano piece (tuned to A 444, a soft hammer, shorter decays, a high shelf and a room for the recording's darkness), "raindrop piano board" the same heard through the kit's board alone, and "arius grand" the piano through its board with no room and no shelf, tuned to A 440 with a stretch, from a recording of a Yamaha Arius.
* `python demos/raindrop_piano.py`: the raindrop piano four ways on one phrase (phrase.mid, written by the script), each new element beside the last: its plate, the plate with the spacing, the piano through its board alone, and the board at half its width; an .ogg of each and measurements.txt, the stereo of each whole render and of the first 60 ms of three notes, in demos/raindrop piano. Wants the release command line, numpy, and ffmpeg.
* `python demos/onsets.py <file.wav>` and `python demos/track_note.py <file.wav> peaks|track|velocity ...`: reading a polyphonic recording, which `partials` cannot (docs/cli/analysis.md, section 12). The first lists every onset with a rough pitch and the gap to the next; the second says which notes began at a time, follows one named note's partials through whatever else is sounding (their levels, inharmonicity, and two-stage falls), and tabulates a note's harmonics at every onset where it recurs, for a velocity curve. Both want numpy.
