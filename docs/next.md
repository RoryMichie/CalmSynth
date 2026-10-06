# CalmSynth: Next

What the next session is to do, rewritten on 6 October 2026 at the end of the analysis session. Rory has heard and tried everything built before that day, so the lists of what was to be heard are gone; what is still open stays. Everything here is Rory's to reorder or strike.

## 1. The analysis session, 6 October 2026

Rory asked what analysis Claude would want for sound design; the answer and the plan are docs/analysis.md, a doc of its own as proposed.md had grown too large (Rory: the docs' first structure will not scale, and how to divide the rest is open). Rory said the mathematics is Claude's to own (CLAUDE.md), and overturned "multipliers should not divide" for two ways to modulate (decided.md).

Built, each in built.md: taps, `render --tap`; partial tracking, `calmsynth partials`; the comparison by region, in `compare` and in `calmsynth differ` for two files; the movement within a sound, `calmsynth movement`, which found the piano's strings 2.6 cents apart from their beating against the 2.5 set; and loudness by EBU R128, with `compare` levelling by it. A modulation that multiplies is now said without its input's unit, in `show` and in the controller's tree.

* **The workspace suite is Rory's to run:** the engine's process loop changed for the taps, and only probe, rendering, allocation, halves, taps, and the command line's and renderer's tests were run, with the workspace checked to build. The controller's 212 pass.
* **The controller wants rebuilding** to say a multiplying modulation without its unit. No protocol change.
* **The piano's first partial drifting down 27 cents at C2** was the unison: with the strings' detune at 0 it drifts 2.3 cents (Rory's guess, measured). Rory: the model doing what it does, to be worked on in a later session.

**Sweeps were built later the same day,** `calmsynth sweep` (built.md): a parameter played at many values on copies of the patch, each measure's shape said, and against a target its dips. The first sweeps found that the heard distance is jagged step to step and spectral convergence smooth, and that pitch is to be measured, not searched (analysis.md, section 3.5). The least-heard figures behind "no heard change" are Claude's, unconfirmed.

**The fitter was built after them,** `calmsynth fit` (built.md), to Rory's design: only the parameters named, each within a range, at one note or several, C2 and C6 for a keys patch. It found three of the ladder's parameters exactly at two notes in 3 s. Not yet tried on a real recording, nor by Rory; its constants are Claude's, unconfirmed (built.md).

**A table can be fitted too,** `fit --table WT1` (built.md; analysis.md, section 3.5.1), solved for each candidate under a curve the fitter searches, kept from copying the recording by few frames, smoothing, and frames of one power; tried only on a table of the synth's own making.

**Tried on Rory's note.wav** (built.md, the fitter on a real recording): 26 dB heard apart to 5.85, the note's length and the effects' order the biggest wins, the reverb always fitted to nothing. Rory to say how note.wav was made, which says whether the patch's structure can make it.

**The distance now follows a fade, and the fitter chooses among options** (built.md): note.wav to 4.92 dB heard, patches/note fit 3.calmsynth, for Rory to hear. **The fitter in the controller is built** (built.md): Ctrl+Space chooses, Ctrl+A sets up and starts, the running dialog says what it favours and plays the best, Stop and keep or discard. **Next:** Rory to try it on note.wav, with a vibrato envelope or the chorus's rate held lower (analysis.md, the listening log); then a crackle for vinyl, which no module makes; whether brief fits of choices want a narrower spread from a patch already fitted; a small pull toward where a fit began, if fits wander where a parameter does nothing (analysis.md, section 3.5). Later: the analysis tools in the controller (analysis.md, section 4), the region list first.

**Serum's static filters, renders coming** (decided.md, the static phaser). Rory is to bring them to a session on the workstation: white noise through Comb, Flange, and Phaser, each plus and minus, keytracking off, drive 0, mix 100 percent, one cutoff noted in hertz, resonance at 0 and about 70 percent; about 3 s held, then a burst of about 5 ms with a second to ring; perhaps also Rory's keytracked phaser on a saw at A2, as a target. Claude is to find the peaks and notches and the ringing, and check them against the reading in decided.md: comb a feedback comb, flange feed-forward, the sign that of the mix or feedback. Then the static phaser (allpass stages, cutoff in semitones from the note, feedback, plus or minus, stages), and, if the flange is feed-forward, the comb choosing whether it rings or cuts, or a static flanger beside it; which is not yet asked.

## 2. Open from the hypergrowl session, 5 October 2026

* Within a category the tree lists inputs before settings, so the unison's count comes after detune, blend, and spread; Rory not yet asked whether to change it for every module.
* The chorus is not Hyper: a true Hyper, fixed-detune copies of the whole sound after the voice sum, is not built, and matters only for patches of more than one oscillator.
* Our tables still have slanted streaks where Au5's have round blobs. Serum's crossovers and its resample's internals are not known.

## 3. What is not done, and why

* **The bow's friction.** Friedlander's, tried twice and not in (docs/kits/instrument-kit.md, section 15): in tune within a cent on every key in a copy of the loop, and on the kit's string unsettled from E6 up, the difference not found; a shorter top decay at the treble did not mend it. So the bowed string is 3 to 4 cents sharp, from its short top decay (tests.md, why the bowed string and the pan flute are sharp), and takes about 30 periods to settle on any key, half a second at C2. The next thing to try is the copy and the kit side by side on one key, E6, a sample at a time.
* **The pan flute is up to 7 cents sharp at the top,** its bell's low pass; left by choice (open.md).
* **A piano heard through its soundboard alone** (section 20): a plate of modes is 5 to 8 dB uneven from key to key as one. It wants another kind of body.
* **Half-pedalling:** the pedal is a switch through the engine, the plugin, and the protocol, and a half pedal is a number.
* **A pluck is still a blow and not a displacement; the duplex strings are not built.**
* **The evening follows a kit's settings and its preset's rests,** not where its inputs rest now (section 17): a kit moved far from its preset is evened as the preset was. If that is met in use, the measure could take the patch's rests where a kit is planned.
* **Nudging a pair's own line** to move both its ends is not built; Rory has not been asked.
* **The multiband compressor's crossovers** are assumed Linkwitz-Riley at 88 and 2500 Hz, which a slow sine sweep through OTT, recorded, would check.
* **Not yet measured:** many functions with a memory in one patch, which the stress patches would say; whether REAPER's meter still shows blocks over 100 percent with the marimba; and the stress patches and the instrument bench, not run since 3 October's engine changes.

## 4. Choices to overrule

All in open.md, under the instrument kit and elsewhere: among them the jet, the bow at a point, the piano's decay and its bridge, the hammer as two bodies, velocity on a breath and a bow, the names, a pair as one line, the evening, the tubes and thumps, the wavetable oscillator's sync reset a sample after the rise, Buffr Glitch's crossfade and the spectral compressor's slope, the granular modules, Surge's reverbs' decays, and a modulator's sisters under solo. The name `movement` for the modulation spectrum is Claude's (built.md).

## 5. Known wants

A modulation that follows its source's declared range when the source's settings change; a reed's stiffness as an input; the felt's power as an input; an onset measure in `analyze` (analysis.md, section 3.6, the attack); two-way joins between parts; blooming; a tube's tone holes and a brass player's lips; the map's `split-point` and `remove-point`; the manual, public-manual.md, which is Rory's words and does not yet have the kit; a measure of pitch over a note's whole ring, as the listening set reads a short dying note up to 8 cents out. The piano's cost stands at a median of 14.4 percent of one thread for 24 held voices (tests.md).

## 6. How to start

1. `git pull`; `cargo build --release -p calmsynth-cli`; `.\build-clap.ps1` with REAPER closed; `dotnet build` in controller. The protocol is 25.
2. Read docs/analysis.md and this file.
3. Try the fitter on a real recording with Rory, or measure Serum's static filters if Rory has brought the renders.
