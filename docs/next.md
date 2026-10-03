# CalmSynth: Next

What the next session is to do, written at the end of 3 October 2026 on the workstation, after the session that built the piano's tools and the piano, and amended later the same day on the main machine, after the session that brought the piano's cost down (tests.md, the piano's cost). Everything here is Rory's to reorder or strike.

## 1. To hear

Built on 3 October and measured, none of it heard; the order is the order of what would be most telling.

* **The piano as the instrument kit has it,** patches/piano kit.calmsynth, built later on 3 October (docs/kits/instrument-kit.md; built.md): one module, with a room, where the parts patch had 29 modules a voice. It plays what the parts patch plays with the same numbers, to within the evening of the keys, which the kit measured for itself. Listen to it beside the parts patch below; if it is the same piano, the parts patch has done its work and the kit is where the piano goes on. Its settings and pairs are in the tree under hammer, strings, dampers, and soundboard; `describe` any of them.
* **Worst blocks over 100 percent near the starts of notes,** which Rory saw with six voices and never heard: a felt blow made anew at every voice let go, 2 ms on the audio thread, in the mallet and the kit alike; now made once (tests.md, the instrument kit). The CLAP must be built again for it to reach REAPER, with CalmSynth off every track. REAPER's rendering ahead is why nothing was heard; the controller's worst figure is the plugin's own block against its real time.
* **The parts patch's hammer is not what its function says** (found building the kit): the modulation from "hardness by key" kept a stale range, 200 to 3000 Hz mapped onto 150 to 9000, so the hammer the patch was voiced and measured with ran from about 450 Hz at A0 to 15 kHz at C8, and that is what the kit's hardness pair rests at. The patch is left as it was, since that is the sound that was measured; a modulation that follows its source's range when the source's settings change is a want (section 5).
* **The piano,** patches/piano.calmsynth, re-voiced late on 3 October on the felt hammer that feels the string (built.md, the hammer made real), its soundboard made global later that day, which it was always meant to be: as the file had it, per voice after the summed voices, every sounding voice ran a board of its own on the same sound and they were added, so a chord's board was up to 27.6 dB louder than a single note's; a single note's is as it was, and a chord's is now the same, so **listen for the board under chords** first. And piano-demo.wav in the root, a phrase under the pedal, rendered on the workstation and not committed, as wav files are ignored; `calmsynth -p patches/piano.calmsynth render -o piano-demo.wav --notes "C3+G3:0.4* E4:0.4* G4:0.4* C5:1.5* _:0.5 C3+E3+G3+C5:3*" --velocity 0.7` makes one. What to listen for: whether the bass is thin or the top dull (built.md has the numbers; the hammer's hardness is `150 * 60 ^ x` of the key in "hardness by key", and the level a map in "level by key"); whether the damper is too quick at 0.12 seconds; whether the soundboard at -14 dB is heard at all, and whether the room is too much; whether three strings at 0.025 semitones beat as a piano's do. The pedal is MIDI controller 64, which REAPER's virtual keyboard may not send; `play --notes "C3* E3* G3* C4"` on the live instance plays a run under it.
* **The sustain pedal** in any patch: an envelope's release held while it is down and heard when it comes up; the note module's `pedal` output in the tree.
* **The function, the map, and the constant** in the tree: insert each, `describe` it, and see whether the entries of a map, "entry 3 in", read well under their categories.
* **The clarinet, the flute, and the bowed string** (patches/), still not heard, and the tube, breath, and bow in the tree; measured limits are in built.md and the skill.

## 2. The piano's cost

Brought from 62.8 percent of a core for 24 held voices to 28.7, and a block in which 24 notes begin from 6.8 ms to 0.36, on 3 October (tests.md, the piano's cost; the choices in open.md); on eight tasks, as the plugin runs, a median of 10 percent. Rory allowed sound changes for speed at this stage; the one on offer, fewer allpass stages, was surveyed and would have mistuned the upper partials by 25 cents, so the stage count stays and the arithmetic was made cheaper instead: the chains as lanes with the fused multiply-add, whose last bits now differ between a machine with the instruction and one without. What is left, largest first, with what would take it:

* **The cycle's machinery, about a quarter:** the hammer and the strings are called a voice and a sample at a time, each call going through the string's ten inputs. Three ways: a cycle that sleeps while the hammer has left the string, the group then run in chunks for that voice, which the mallet could declare and which gives the same bits; a per-sample way in for a module on a cycle; or the hammer and strings as one kit module (section 3, the piano kit), which also gives the piano what the parts cannot.
* **The chains, a fifth:** 32 stages at four cycles each, fused. The one redesign that would pay is a cascade designed from the group delay (Abel and Smith, 2006), about five second-order sections for what 32 first-order stages do here, a third of the multiplies; a sound change in the last cents, to be measured by the survey's method before it is taken. Running several voices' strings together would hide the wait across voices but wants the string as a module of all its voices.
* **The line reads, an eighth:** a Catmull-Rom cubic for each string and each place, five a sample; a linear read for the places changes bits and dulls the comb's top a little.
* **The stress patches have not been run since,** nor the instrument bench; the figures in tests.md predate the day's engine changes, which should only have lowered them.

## 3. The instrument kit's next steps

Built on 3 October: the engine's module of two halves, and the kit's first step, the piano. In the order the design has them (docs/kits/instrument-kit.md):

* **Hear the piano kit** beside the parts patch, and fix what the ear finds. Rory's first report, volumes random and rising with the voices, was the kit's output wired into the summed voices by the insert, every voice hearing the whole and the sum adding it again; the gestures now route a whole half's output past the sum. A kit already in a patch that way should be reconnected to the output, or the patch made again; patches/piano kit.calmsynth was always wired past the sum. Its cost: 24 held voices at a median of 12 percent of one thread and 5 on eight, where the parts patch stood at 28.7 and 10; a block in which 24 notes begin at 0.5 ms.
* **Hear the marimba kit,** patches/marimba kit.calmsynth, the kit's second step (built later on 3 October): a bar of modes under a round mallet, Claude's first numbers, not measured against a marimba; and the part setting in the tree, where the piano kit can be made a tine or a membrane in one change. The instrument setting starts the kit afresh as a piano or a marimba; the kinds list has the two as shortcuts.
* **Hear the clarinet, flute, and bowed string kits,** patches/clarinet kit.calmsynth, flute kit.calmsynth, bowed string kit.calmsynth, the kit's third step (built later on 3 October), each from its parts patch's numbers, and the exciter setting, where a bow may be put to a bar; a pluck too, a blow of its own shape, on the piano's strings.
* **Sympathetic resonance and the duplex scale,** the whole half's second step, with a hidden link of a channel a key, which wants a Signal of more than two channels.
* **Pan by key,** a stereo width for the bridge, where everything in the kit is mono today.

## 4. Open from the piano

* **A string instrument kit,** designed in docs/kits/string-instrument.md on 3 October 2026 at Rory's word, with a module of two halves, one for each voice and one for the whole, as the engine facility it needs; the name, the bass and treble pairs, and the first step's scope are Rory's to settle before it is built. Before the design, the want read: **a piano kit** would give what the patch cannot: sympathetic resonance and the duplex scale, which need every string present whether or not its key is down; strings per note by register, one, two, or three; no dampers in the top two octaves; the key and damper noises, which want a trigger on key-up; and a hammer that is thrown off by the string's returning wave, where the mallet's blow is fixed. docs/kits/piano.md would hold the design.
* **Half-pedalling** and a damper that follows the pedal by its own input: the note module gives `pedal`, and the string's damper is a setting; a `damper` gate input would let a patch do both.
* **The top's dullness was mostly the measure,** and what was left the felt hammer took back by 3 to 10 dB in the fourth to sixth partials (built.md). What remains for the ear: whether the give by key, half to 2, and the strike point by key, an eighth to a seventeenth, are right; they are a first guess from the physics.
* **A second string module for the top two octaves,** with no damper, if the one-module piano is kept.

## 5. Choices to overrule

All in open.md: the day's five tools under "The piano's tools", the piano under "The piano", the instruments of 3 October under their two entries, and the cost work under "The piano's cost", where the soundboard made global and the fit shared across a unison change what is heard, by design and by at most a third of a cent.

## 6. Known wants, carried

A modulation that follows its source's declared range when the source's settings change, where it keeps the range it was made with (the piano patch's hardness, above); a fuller jet; a reed's stiffness as an input; the felt's power as an input; the whole-note harmonics measure, which `analyze` gives, hides an onset, so an onset measure in `analyze`, the partials over the first few tens of milliseconds, would have saved a wrong diagnosis today; a bow at a point along the string; two-way joins between parts; blooming; a tube's tone holes and a brass player's lips; the map's `split-point` and `remove-point`; the manual, public-manual.md, which Rory and Claude filled out on the other machine on 3 October and which does not yet have the pedal, the function, the map, the constant, or the string's damper: Rory's words, so Rory's to add or to ask for.

## 7. How to start

1. `git pull`; `cargo build --release -p calmsynth-cli`; `.\build-clap.ps1` with CalmSynth off every track; `dotnet build` in controller. The CLAP and the controller were both built for protocol 21 on 3 October; a plugin and a controller that differ say so and go no further.
2. Read docs/decided.md's last entry, the piano's tools, and this file.
3. Hear section 1 with Rory, and fix what their ear finds before building anything new.
