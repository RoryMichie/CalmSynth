# CalmSynth: Next

What the next session is to do, written at the end of 3 October 2026 on the workstation, after the session that built the piano's tools and the piano, and amended later the same day on the main machine, after the session that brought the piano's cost down (tests.md, the piano's cost). Everything here is Rory's to reorder or strike.

## 1. To hear

Built on 3 October and measured, none of it heard; the order is the order of what would be most telling.

* **The piano,** patches/piano.calmsynth, re-voiced late on 3 October on the felt hammer that feels the string (built.md, the hammer made real), its soundboard made global later that day, which it was always meant to be: as the file had it, per voice after the summed voices, every sounding voice ran a board of its own on the same sound and they were added, so a chord's board was up to 27.6 dB louder than a single note's; a single note's is as it was, and a chord's is now the same, so **listen for the board under chords** first. And piano-demo.wav in the root, a phrase under the pedal, rendered on the workstation and not committed, as wav files are ignored; `calmsynth -p patches/piano.calmsynth render -o piano-demo.wav --notes "C3+G3:0.4* E4:0.4* G4:0.4* C5:1.5* _:0.5 C3+E3+G3+C5:3*" --velocity 0.7` makes one. What to listen for: whether the bass is thin or the top dull (built.md has the numbers; the hammer's hardness is `150 * 60 ^ x` of the key in "hardness by key", and the level a map in "level by key"); whether the damper is too quick at 0.12 seconds; whether the soundboard at -14 dB is heard at all, and whether the room is too much; whether three strings at 0.025 semitones beat as a piano's do. The pedal is MIDI controller 64, which REAPER's virtual keyboard may not send; `play --notes "C3* E3* G3* C4"` on the live instance plays a run under it.
* **The sustain pedal** in any patch: an envelope's release held while it is down and heard when it comes up; the note module's `pedal` output in the tree.
* **The function, the map, and the constant** in the tree: insert each, `describe` it, and see whether the entries of a map, "entry 3 in", read well under their categories.
* **The clarinet, the flute, and the bowed string** (patches/), still not heard, and the tube, breath, and bow in the tree; measured limits are in built.md and the skill.

## 2. The piano's cost

Brought from 62.8 percent of a core for 24 held voices to 34, and a block in which 24 notes begin from 6.8 ms to 0.8, on 3 October (tests.md, the piano's cost; the choices in open.md). What is left, largest first, with what would take it:

* **The three strings' allpass chains, 31 percent of what is left:** 32 first-order stages each, latency-bound at eight cycles a stage without fused multiply-add. Fewer stages would change the sound: built.md's measurements say doubling them halves the error, so 16 would be about twice the cents of 32 and 8 four times; a study of the error against the count over the keyboard is the first step, and Rory's to weigh. Compiling for x86-64-v3 (FMA) would halve the wait, and lanes of four the rest.
* **The cycle, about 6 points:** the hammer and the strings are called a voice and a sample at a time, each call going through the string's ten inputs; a per-sample way in for a module on a cycle, or the hammer and strings as one kit module (section 3, the piano kit), would take it.
* **The line reads, 13 percent:** a Catmull-Rom cubic for each string and each place, five a sample; a linear read for the places, or the places' lines shared, would take some.
* **The stress patches have not been run since,** nor the instrument bench; the figures in tests.md predate the day's engine changes, which should only have lowered them.

## 3. Open from the piano

* **A piano kit** would give what the patch cannot: sympathetic resonance and the duplex scale, which need every string present whether or not its key is down; strings per note by register, one, two, or three; no dampers in the top two octaves; the key and damper noises, which want a trigger on key-up; and a hammer that is thrown off by the string's returning wave, where the mallet's blow is fixed. docs/kits/piano.md would hold the design.
* **Half-pedalling** and a damper that follows the pedal by its own input: the note module gives `pedal`, and the string's damper is a setting; a `damper` gate input would let a patch do both.
* **The top's dullness was mostly the measure,** and what was left the felt hammer took back by 3 to 10 dB in the fourth to sixth partials (built.md). What remains for the ear: whether the give by key, half to 2, and the strike point by key, an eighth to a seventeenth, are right; they are a first guess from the physics.
* **A second string module for the top two octaves,** with no damper, if the one-module piano is kept.

## 4. Choices to overrule

All in open.md: the day's five tools under "The piano's tools", the piano under "The piano", the instruments of 3 October under their two entries, and the cost work under "The piano's cost", where the soundboard made global and the fit shared across a unison change what is heard, by design and by at most a third of a cent.

## 5. Known wants, carried

A fuller jet; a reed's stiffness as an input; the felt's power as an input; the whole-note harmonics measure, which `analyze` gives, hides an onset, so an onset measure in `analyze`, the partials over the first few tens of milliseconds, would have saved a wrong diagnosis today; a bow at a point along the string; two-way joins between parts; blooming; a tube's tone holes and a brass player's lips; the map's `split-point` and `remove-point`; the manual, public-manual.md, which Rory and Claude filled out on the other machine on 3 October and which does not yet have the pedal, the function, the map, the constant, or the string's damper: Rory's words, so Rory's to add or to ask for.

## 6. How to start

1. `git pull`; `cargo build --release -p calmsynth-cli`; `.\build-clap.ps1` with CalmSynth off every track; `dotnet build` in controller. The CLAP and the controller were both built for protocol 21 on 3 October; a plugin and a controller that differ say so and go no further.
2. Read docs/decided.md's last entry, the piano's tools, and this file.
3. Hear section 1 with Rory, and fix what their ear finds before building anything new.
