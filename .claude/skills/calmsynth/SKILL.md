---
name: calmsynth
description: Build, play, and measure CalmSynth patches with the calmsynth command line - editing a patch file or a live instance in REAPER through the controller, making and changing wavetables by formula or from sound, rendering notes or MIDI offline, playing notes on a live instance for the player to hear, and analysing or comparing sounds against a WAV. Use when asked to make, change, voice, or match a sound in CalmSynth.
---

# Building sounds in CalmSynth

`calmsynth` does everything the controller does, on a patch file or on an instance running in a host, and adds what the player cannot do from the controller: playing a patch offline and measuring it.

## 1. Getting it

From the CalmSynth repository: `cargo build --release -p calmsynth-cli`, then run `target/release/calmsynth.exe`. `calmsynth help <command>` tells every option.

## 2. Where the patch is

- **A file:** `--patch x.calmsynth`, or set `CALMSYNTH_PATCH`. `calmsynth new x.calmsynth` makes the starting patch: a saw into the voice sum, with no envelope.
- **Live:** `--live` for the only instance, or `--instance <name>`. The controller (CalmSynth in Lightspeed) must be open. `calmsynth instances` lists them with their rate and the macros that are not at 0. Your edits show in the player's tree as they happen, and nothing is announced, so tell the player what you changed.

## 3. Working

1. Run `show` first, and again whenever you are unsure. Each line stands on its own: modules, their inputs with rests and units, outputs with their ranges, settings with their options, and connections by number. A modulation with one source and one target is shown as one connection, "connection 3 and 4: ... adds 0 to 0.25, by mod 1".
2. `describe <module> [part]` gives what a module and its parts are. `kinds [category] --describe` lists the kinds by the keys that `insert` and `replace` take.
3. Edit. Every edit prints what changed, as "was:" and "now:" lines, so read them.
   - `insert <kind> between <connection>`, `insert <kind> before <module> <input>`, `insert <kind> beside <module>`, `insert <kind> free`
   - `connect <module> <output> <module> <input>`. Sound to sound is a plain connection; anything else becomes a modulation at the input's starting depth. `--side left` or `--side right`, on `connect` and `modulate`, reaches one side alone of an input that `show` calls stereo, so a cutoff's or a pitch's two sides can each have a modulator of its own; the rest is still one number for both.
   - `modulate <from> <output> <to> <input> <min> <max>`, `depth <connection> <min> <max>`, `combines <connection> adds|multiplies`
   - `set <module> <input> <value>` sets a rest, in the input's units. `setting <module> <setting> <value>` takes a number, an option's words, on and off, or a formula in quotes. An MSEG (`insert mseg ...`) is a wave drawn as points, each a `point N start` (a level), a `point N length` (seconds), and a `point N curve` (linear, square, slow start/end, fast start, fast end, curved, steps, or formula, the formula of `t` from 0 to 1 in `point N formula`): `split-point <module> <N>` puts a point halfway along point N's segment, `remove-point <module> <N>` takes one out, and the `points` setting adds at the end. With `key tracking` on, a second of the drawing is one cycle of the note, so lengths that add up to 1 play in tune; off, it is an LFO or, with `mode` oneshot, an envelope, and `range` "0 to 1" puts a modulation's minimum at a level of 0.
   - Instruments are built from parts (docs/built.md, instruments built from parts). `insert mallet ...` gives one blow a note: `hardness` in hertz (200 felt, 1000 rubber, 5000 wood; one over it is the contact time, and it is the frequency the blow drives by half), `dynamics` in dB and `stiffening` in octaves for how much softer and duller the softest note is, `noise`, `bounce time` and `bounciness`, and a `trigger` gate. Put it into a `resonator`, whose `kind` is bar, tine, membrane, plate, string, closed tube, or formula (`ratio formula` of `n`, the mode's number, such as `"n ^ 1.5"`; every kind has a `level formula`, such as `"1 / n"`), with so many `modes`; `decay` and `top decay` are seconds to fall 60 dB at the lowest mode and at 4 kHz; `strike point` and `pickup point`, 0 to 1 along the part, drive and hear each mode by how far it moves there (a string struck at 0.143 has no seventh partial); `damper` on makes the key coming up damp it in `damped decay`, at `damper point`. With `key tracking` off it is a body at its `frequency`: put it after the voice sum for one that every note shares. The `string` has `strike point` and `pickup point` too (0 is none), and a `unison` of strings a `detune` apart. Both ring on after the key until they have died away, so a patch of mallet and part needs no envelope. `insert pickup ...` is an electric piano's pickup, a module of its own: `distance` is how far off it is, where 1 is as far as full scale swings, so 0.25 bends a struck tine moderately and 0.1 fiercely, without changing how loud a quiet sound is; `offset` is how far to one side the sound rests, 0 for an octave up and further off for the note itself. A louder note swings further and so barks more: check the second harmonic at two velocities with `render --velocity` and `analyze`. A mallet's blow of amplitude 1 rings each mode at up to a quarter of full scale, so several modes add to about full scale; turn the mallet's `amplitude` down for chords. The parts that push back are wired as a cycle: `insert breath` and `insert tube`, the breath's audio into the tube's audio, the tube's `audio` to the voice sum, and `connect tube1 back breath1 back`, which the patch makes delayed by itself; a `bow` likewise, `connect string1 audio bow1 string`. A breath blows while the key is held: `pressure` 0.7 plays either kind, a reed speaks from 0.5 and overblows past 1.5, a jet speaks from 0.6 and chokes from 0.9, and the jet's `jet` share of 0.3 plays the octave; the tube's `mouth` is closed for a reed (odd harmonics) and open for a jet, its `decay` how readily it speaks and its `bell` how bright. A bow sings at `velocity` 0.5 and `force` 0.5 on a string with its places at 0, whistles slower, and slips faster; the highest notes want 0.7.
   - `wavetable <module> <file.wav|.wt>` (and `table`, section 4, to make and change one), `sample <module> <file.wav>` (a sampler; its root key and loop come from the file's `smpl` chunk where it has one, and it plays at its root key unchanged), `remove`, `disconnect`, `replace`, `rename`, `name`, `voicing`, `voices`, `mono`, `glide`, `held`, `release-hold`, `smart-glide`
   - `batch <file|->` applies many edits in one go: one command to a line, quotes around names with spaces (a new module's has none, "VA1", "WT1"; one a player gave may), and `#` for comments. It is all or nothing.
   - `save <file>` and `load <file>` write and read whole patches. For a large build it is often quicker to write the patch in a file, check it offline, and load it.
4. Listen:
   - `render -o out.wav --notes "A2:1.5"` or `--midi file.mid`. Steps run one after another, a chord's keys are joined by `+`, `_` is a rest, and `:seconds` sets how long a step lasts. Live, the render uses the instance's rate and macros; `--macro 3=0.5` overrides a macro.
   - Live only: `velocity-add <n>` adds n, from -127 to 127, to the velocity of every note the host plays, before the patch hears it: the instance's, not the patch's, for testing a sound at velocities a keyboard cannot give; 0 puts it back. `play --notes ...` or `play --midi ...` plays on the instance itself, for the player to hear in REAPER. `stop` releases everything `play` is holding.
5. Measure:
   - `analyze file.wav` reports level, envelope, pitch, harmonics, bands, brightness over time, and stereo.
   - `compare --against target.wav --notes ...` plays the patch at the target's rate, lines the two up and brings them to one loudness, then gives every measure as the patch against the target.
   - `--png x.png` writes spectrograms you can read as images. Frequency runs up on a logarithmic scale from 20 Hz, time runs to the right, and grey lines mark 100 Hz, 1 kHz, 10 kHz, and each second. The difference picture is red where the patch is louder and blue where the target is.
   - `--json` gives the numbers for scripting.

## 4. Wavetables

A wavetable oscillator's table is frames, each one cycle of a wave kept as up to 1024 harmonics: an amplitude, where 1 is a sine of full scale, and a phase in cycles, where 0 is a sine and 0.25 a cosine. Frames and harmonics are numbered from 1. `calmsynth help table` sets out what a formula may say, and docs/formulas.md teaches it, with the classic waves and every example measured.

- **Read it:** `table show <module>` gives a line to a frame: peak, RMS, crest, brightness (the mean harmonic by power), how many harmonics, the highest, and the odd share. `table show <module> <frame> --harmonics 32 --hertz 110` gives one frame: its sixteen loudest harmonics, then so many in order, each with its frequency at that pitch.
- **Write it by formula:** `table harmonics <module> "1 / h"` is a saw and `"if(h % 2 == 1, 1 / h, 0)"` a square; `--phase "<formula>"` sets the phases, which otherwise stay. `table wave <module> "sin(tau * x)"` writes samples, `x` from 0 to 1. `--frames 3` or `--frames 1-64` says which frames, all by default, and makes frames past the table's end; `frame`, `frames`, and `z` (0 at the first frame made, 1 at the last) put the frame in the formula. `a`, `p`, `w`, `amp(h)`, `phase(h)`, and `wave(x)` read the table as it is, so `"amp(h - 3)" --phase "phase(h - 3)"` moves every harmonic three places up, which at a fixed pitch is a frequency shift.
- **Reach for harmonics before a wave.** A target's measured spectrum is a harmonics formula directly; a wave formula's corners put energy in every harmonic up to the 1024th.
- **From sound:** `table resample <module> --note C3` plays the patch for a second and makes 256 frames of it, each a period of the note, brought to a peak of 1; effects are included, and doing it again on its own result is fair game. `table slice <module> file.wav --hertz 19.44` cuts a recording into frames, a period to each; without `--hertz` the pitch is found. Whatever repeats at a steady rate is a table played at that rate with key tracking 0.
- **Arrange it:** `table sort <module> brightness` (or `peak`, `rms`, `crest`, `harmonics`, `highest`, `odd`, `"amp(2) / amp(1)"`, `--descending`), `duplicate`, `remove`, `move`, `resize`, `normalize`, `save <file.wav>`, and, live, `undo`.
- A table played with nearly all its 1024 harmonics in use, as at 20 Hz, loses its top: 3.5 dB at half the harmonics and 10 dB at four fifths, by the oscillator's reading of its wave.

## 5. How CalmSynth thinks

Read the repository's docs/decided.md before designing anything. In brief:

- **Units are natural.** Pitch is in semitones and everything else is in its own unit: hertz, seconds, gains. An adding connection adds in those units; a multiplying one scales.
- **Multipliers do not divide.** A modulation that multiplies should run from 1 upwards. Set the cutoff at its lowest and let the LFO multiply it up. An amplitude envelope *adds* to an amplitude that rests at 0; it does not multiply an amplitude that rests at 1. If an envelope multiplies a resting amplitude, the release only takes it down to its rest, and then the voice is cut off. `analyze` shows that as a fall of 60 dB in a few milliseconds.
- **A gain has two inputs, and so have the summed voices:** "amplitude", a plain multiplier, where an envelope goes, since only it can be silent; and "dB", resting at 0, where loudness is set and what is connected adds in dB. The sound is multiplied by both. Set how loud a thing is in dB, and leave the amplitude to the envelope. The drives of the ladder filter and the distortion are in dB too, 0 being no drive, and are added to. On any input in dB, a connection that multiplies scales the gain the dB are, as one on a pitch scales hertz.
- **A patch file from an earlier format is brought over when it is loaded,** and written in the new format when it is next saved. `calmsynth migrate <file or folder>...` does it to files without opening each, keeping each as it was with ".before" after its name.
- **A new envelope's decay and release are timed:** each lasts exactly its seconds, along the curve its halfway input sets, a share from 0 to 1 of the stage's height left halfway through, 0.5 a straight line, which a new envelope has. Set "decay shape" or "release shape" to exponential and the time is the time to fall 60 dB, and the halfway is not there.
- **Exponential envelope times and feedback times are the time to fall 60 dB.** Compare them with the envelope's "60 dB in" figure from `analyze`.
- **The voice sum is the end of each voice,** and what comes after it is global. Effects like reverb start global.
- **Every modulator gives out sound,** and every output declares its lowest and highest values, which a modulation's minimum and maximum map onto.

## 6. Things to watch

- In file mode, connection numbers are given afresh each time the file is loaded. Run `show` again before naming a connection by its number, if you have made an edit since.
- A command that is refused says why; read the reason rather than retrying.
- Tell the player in words what you built and why. They read your commands in Claude Code, and the tree only shows the result.
