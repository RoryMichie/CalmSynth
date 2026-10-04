# CalmSynth: Next

What the next session is to do, written early on 4 October 2026 on the workstation, at the end of the session that heard the instrument kit with Rory by its listening set and then, at Rory's word, worked through the night alone, and added to through 4 October as Rory tried what was built; then the session of 4 October that built the disperser, upward and multiband compression, the vocoder's many bands, flattening a table, the convolver, and connections ending on a module, and matched the multiband compressor to OTT from Rory's recordings, until Rory closed it. Everything here is Rory's to reorder or strike.

## 1. To hear

Everything below was built after Rory last listened, and is held by measurement and not by ear. The listening set is in demos, a folder for each kit, with measurements.txt beside the sound; `python demos/make.py` makes it again (running.md).

* **The wavetable oscillator's interpolation and sync** (built.md; Rory's choices in decided.md, Claude's in open.md), built on 4 October 2026: the interpolation setting on a table of unlike frames, a sweep of the frame through each choice, and the sweep input moved; quality's aliased on a high saw; and one oscillator's phase output into another's sync input, its pitch swept, in each mode, smooth and raw. The one to confirm: the reset falls a sample after the rise so that the sound is on time, where Rory had agreed to the sound a sample late. Only the clap needs rebuilding; the protocol has not moved.
* **The kits' levels,** now that the kit evens its own keys (docs/kits/instrument-kit.md section 17): every preset should be about as loud on every key and as loud as the others. The marimba no longer falls away toward the top and nothing of it is over full scale.
* **The clarinet from A1 to C7** (section 18), where it spoke from C3 to C5: demos/clarinet, 1 keys. Its middle should be as Rory liked it.
* **The marimba's tubes and the piano's knock and damper noise are on,** Rory having heard and liked each (section 20); demos/marimba with strong tubes is there if more of them is wanted. **The knock on a marimba,** Rory's thought of a futuristic bell: demos/marimba with knock and demos/marimba with loud knock.
* **The surface, in the controller** (built.md, the kit's names; a pair as one line): the setting is "preset"; a pair is one line, "hardness 2170 Hz at C 4", with "bass" and "treble" inside; the soundboard's parts are spoken without its name. New inputs to find: prompt decay, jet offset and jet cutoff, soundboard strings level, knock, damper noise, and the tube's.
* **The disperser** (built.md), new on 4 October 2026: in the filters; on a drum or a pluck, 8 to 64 stages, a Q from 1 to 8, for a zap. Its choices are in open.md.
* **Upward and multiband compression** (built.md), new on 4 October 2026: the compressor's upward inputs, and the multiband compressor in the effects, rebuilt the same day to follow each band's level as OTT does, its rests fitted to Rory's recordings of OTT (tests.md, the multiband compressor against OTT). Rory heard the first design, close with its transients off, and not yet the second: a fresh one is to be inserted, as one already in a patch keeps its rests. On Rory's saw it came out 3.7 dB under OTT, perhaps the level the saw went in at; and the crossovers are assumed Linkwitz-Riley at 88 and 2500 Hz, which a slow sine sweep through OTT, recorded, would check.
* **Flattening, and protocol 22** (built.md): the clap and the controller must both be rebuilt, the protocol having moved. Flatten is in the wavetable editor's palette; tried on Rory's own resampling, with the brightness by `table show` before and after.
* **The convolver** (built.md): in the effects; Enter on its sample to choose a response. Tried with a hall and a cabinet, and REAPER's meter watched with a long response, the large blocks' work being spread over the small.
* **The spectral compressor and the buffer glitch** (built.md), ported from NIH-plug on 4 October 2026, both in the effects and neither yet heard. The spectral compressor after the voice sum, its ratios raised toward NIH-plug's pink-noise squash, and with a sidechain in either sidechain mode; it is 45 ms late at its defaults, which REAPER is told. The buffer glitch takes a sound from outside the voices, a loop or a beat into its audio, and is played from the keyboard; its new inputs, feedback under 1 and the tone down, make it a plucked string struck by what it caught. Two of Claude's choices want Rory's ear (open.md): Buffr Glitch's crossfade is always the whole period, by a slip in its arithmetic, where this one's 2 ms is 2 ms; and the spectral compressor's slope is per octave where NIH-plug's is per 1.44 octaves.
* **Inserting from another patch** (built.md; Rory's design in decided.md, Claude's choices in proposed.md), built on 4 October 2026 while Rory played on the laptop: Tab to "From a patch" in any insert's or Replace's kind dialog, choose a file, Space or Shift+Space on its modules, Enter. Protocol 23: the clap and the controller must both be rebuilt.
* **From patches** (built.md; Rory's design in decided.md, Claude's choices in proposed.md), built on 5 October 2026: insert something from a patch, then open any insert's kind dialog and type the patch's name; Enter inserts it again, Shift+Enter to change what is checked, Alt+Space for the file, Delete to take one out; every one is kept until "Clear from patches" in the palette. `calmsynth recent` lists the same. Only the controller needs rebuilding, and the command line for `recent`.
* **Granular** (built.md; Rory's decision in decided.md, Claude's choices in open.md), built on 4 October 2026 on the laptop, held by tests and not yet heard. **The full test suite has not been run on it:** Rory is to run `cargo test --workspace` on the workstation. The granular oscillator, in the oscillators: Enter on its sample, then mode "pitch synchronous" on a sung or spoken note with its root key set, played from two octaves below to an octave above, for the solemn vocal lead Rory wants; the formant in semitones moves the voice's size on its own. In the cloud, the density, length, scan 0 to freeze on a moment, and the spreads; the start and end points to leave out a file's silence. The granulator, in the effects, after a pluck or a voice, with freeze. No protocol change: the clap and controller want rebuilding only to have the new kinds.
* **The grain limit** (decided.md, open.md), 5 October 2026: a setting of both granular modules, 64, 128, or 256; the clap wants rebuilding to have it. The granulized sub's sound comes from grains dropped past 64 (open.md, frozen and even), so it is to keep 64; the limit is for clouds that are not frozen and even.
* **The lone jet** (decided.md, built.md): a breath set to jet into the voice sum alone no longer gives a constant. Rory is to try again whether REAPER's mute, once undone, left the sound loud with no keys held; if so it is a second fault, live only. The flute patch should sound as it did; the breath's even harmonics and first 50 ms are where to listen.
* **REAPER's meter with the marimba:** the plugin's tasks now flush numbers too small to be normal (tests.md, the kits' cost), which may be what the worst blocks over 100 percent were.

The laptop wants `git pull`, `.\build-clap.ps1` with REAPER closed, and `dotnet build` in controller, both at protocol 23. The workstation has all three built at the last commit.

## 1.1 Built on 4 October with Rory, to be used

* **The voice sum adds one signal once** (decided.md, the voice sum's job is not to multiply): an instrument kit, or any module for all voices, connects into the summed voices as anything does, is heard once whatever is played, and sounds with no key held. A patch with a module for all voices in the sum sounds otherwise than it did.
* **The function's memory, its range of anything, and formulas as programs** (built.md): the settings "memory" and "reset" and the input "reset", `m` in a function's formula, and the range "any". Following a pad's loudness with a noise over it is the level follower's job, as Rory took it; a signal that is the loudest of the voices' still cannot be made.
* **The piano's knock and the marimba's tubes are on,** at Rory's ear.
* **The kit offers only the settings of what it has** (built.md), and **the sympathetic strings are louder, in dB beside the strings, and follow the pairs as they are moved**: the piano's level is 0 dB, as loud as the strings under the pedal, set by measure and for Rory's ear, -3 or -6 being the steps down. The patch file is format 4.
* **Not yet measured:** many functions with a memory in one patch, which the stress patches would say; and whether REAPER's meter still shows blocks over 100 percent.

## 2. What is not done, and why

* **The bow's friction.** Friedlander's, tried twice and not in (section 15): in tune within a cent on every key in a copy of the loop, and on the kit's string unsettled from E6 up, the difference not found; a shorter top decay at the treble did not mend it. So the bowed string is 3 to 4 cents sharp, from its short top decay (tests.md, why the bowed string and the pan flute are sharp), and takes about 30 periods to settle on any key, half a second at C2. The next thing to try is the copy and the kit side by side on one key, E6, a sample at a time.
* **The pan flute is up to 7 cents sharp at the top,** its bell's low pass; left by choice (open.md).
* **A piano heard through its soundboard alone** (section 20): a plate of modes is 5 to 8 dB uneven from key to key as one. It wants another kind of body.
* **Half-pedalling:** the pedal is a switch through the engine, the plugin, and the protocol, and a half pedal is a number.
* **A pluck is still a blow and not a displacement; the duplex strings are not built.** The sympathetic strings follow the pairs now, and are louder, at Rory's ask (built.md).
* **The evening follows a kit's settings and its preset's rests,** not where its inputs rest now (section 17): a kit moved far from its preset is evened as the preset was. If that is met in use, the measure could take the patch's rests where a kit is planned.
* **Nudging a pair's own line** to move both its ends is not built; Rory has not been asked.

## 3. Choices to overrule

All in open.md under the instrument kit: the jet, the bow at a point, the piano's decay and its bridge, the hammer as two bodies, velocity on a breath and a bow, the names, a pair as one line, the evening, and the tubes and thumps. Rory left the mathematics to Claude on 3 October (open.md, what to do about the sharp notes); their ear, the surface, and the order are theirs.

## 4. Carried from before the kit

* **The piano's cost** stands at a median of 14.4 percent of one thread for 24 held voices as the kit has it (tests.md). What was left of the parts patch's cost, the cycle's machinery, the chains, and the line reads, is in tests.md, the piano's cost, and matters less now that the kit is where the piano is.
* **The stress patches and the instrument bench** have not been run since 3 October's engine changes.
* **Known wants:** a modulation that follows its source's declared range when the source's settings change; a reed's stiffness as an input; the felt's power as an input; an onset measure in `analyze`; two-way joins between parts; blooming; a tube's tone holes and a brass player's lips; the map's `split-point` and `remove-point`; the manual, public-manual.md, which is Rory's words and does not yet have the kit.
* **The listening set's pitch measure reads a short, dying note as much as 8 cents out,** the marimba's, which over a long note is in tune to a hundredth of a cent. A measure over the note's whole ring would not.

## 5. How to start

1. `git pull`; `cargo build --release -p calmsynth-cli`; `.\build-clap.ps1` with REAPER closed; `dotnet build` in controller. The protocol is 21 still.
2. Read docs/kits/instrument-kit.md from section 11 on, which is the session, and this file.
3. Hear section 1 with Rory, and fix what their ear finds before building anything new.
