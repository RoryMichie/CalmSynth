# CalmSynth: Next

What the next session is to do. Read it first; rewrite it when a session ends. What is built is described in its own file; this holds only where things stand and what is open.

## 1. Where things stand

* **The Serum import** (docs/cli/import.md; reference/serum-*.md) is at a median of 3.0 dB heard from Serum and a mean of 3.7 over 800 presets drawn at random (3.9 and 5.2 at the start of 11 October). Every one of the stash's 8,254 presets imports and renders with no panic and nothing that is not a number (checked before the filter work of 11 October's evening; sweep again).
* **The workspace suite** passed on the workstation on 12 October, with smart glide keeping held keys, and again with the newest voice, bypass, and dry wet (1,029 tests). **Protocol 34**: the clap in build/ and the Debug controller are not yet rebuilt; both together, with REAPER and Lightspeed closed (`.\build-clap.ps1`, then `dotnet build` in controller/).
* **Old presets:** 690 of the 800 were saved by Serum 1.60 or before, and Serum keeps some older laws for them (the filter mix's dry, at least; docs/cli/import.md). Every law measured on the init patch is the current Serum's; where an old preset parts from it, try the preset's version first.
* The workstation's disk filled twice from scratch output. An import now deletes its scratch tables; the harness's renders in the session's scratchpad still gather (several GB a day) and are safe to delete.

## 2. To hear

Built and measured but not yet heard by Rory:

1. The supertap's band filter: a tap's filter set to band, its cuts close, so the echoes ring (docs/modules/effects/supertap.md, section 3.1).
2. Copy FM: two wavetables, one's copies into the other's copy FM, unison on both (docs/modules/oscillators/wavetable.md, section 3.9).
3. The warp spread and frame spread on a detuned unison, by place and Serum's (section 3.10), and the audio-rate step.
4. The three new syncs: sync at start, sync tapered, sync windowed; and the remap warps with a drawn curve, its points edited and split as an MSEG's.
5. A Serum preset with its filter's Stereo (Pan) turned, the two sides' cutoffs parted by the constant's spread; and the old driven basses (Bass - TKO, Punching Bag) through the filter's new mix.
6. The core filter's low pass 6 dB as a lag on a modulation, and an imported preset with a smoothed LFO.
7. The note's mod wheel at start, and the MIDI wheel, bend, and pressures from a keyboard.
8. The init patch (docs/plugin/clap.md, section 1.1): Ctrl+N, Set as init patch, Reset init patch, a new instance starting on it, and the new default, a wavetable sine. public-manual.md, section on a new instance, still says a saw; Rory's text to change.
9. The factory library's three remade variations (Piccolo, Gritty, and Blurred Gated Keys), made more different from their parents (CalmSynth-Factory's review.md).
10. Smart poly glide keeping a held key (docs/engine/voices.md, section 7): with a release hold, hold one note of a chord, let go of the rest, and play the next; the held note stays while the rest glide. A key kept only by the pedal counts as let go, and may be taken.
11. Next and previous patch, Ctrl+Right and Left bracket (docs/controller/dialogs.md, section 7): step through a folder of Serum presets after an import, and of patches after Open patch; hold the key to skim. public-manual.md does not mention them yet; Rory's text.
12. A modulation per voice into a global module hears the newest voice (docs/engine/voices.md, section 5): Cymatics KEYS - Ballerina 1, a chord no longer far louder than its notes (4.0 LU over one note, Serum's 3.8).
13. Bypass, F7 and Shift+F7 (docs/controller/tree.md, section 8.6), and the import's off parts kept muted or bypassed (docs/cli/import.md, section 1): an early Cymatics preset with effects set up and off, each turned on in the tree.
14. The note's random seed (docs/modules/core/note.md): a new instance by time, its random different each session; fixed and a seed to play the same; the wavetable's seed for its random phases; an imported preset with NoteOn Rand.

## 3. Open: the Serum import

In order of what is likely heard most. Before working on an area the regression ranks high, switch it off in both Serum and the import over 80 presets that use it (offcheck.py), as was done for the Hyper, the distortion, the voice filter, and the unison: the ranking charges a feature with whatever comes with it. The unison is clean (5 of 80 a dB nearer off, 6 further).

1. **The filter's mix in old presets.** Serum's laws for presets of 1.60 and before are not read; the import's rule is chosen by the 800 (docs/cli/import.md). SQ SEQUENCE 008 (MG Low 18, 1.511, a mix of 0.79) goes from 10.5 to 22.4 dB heard with no dry; STR HYBRD Tropical Stabs (MG Low 12, 1.531, its mix moved by an LFO) is 3.8 with the driven dry, 6.6 with the sound as it came, and 7.8 with none. The init patch given an old version is no clean test (6 dB louder with the filter off, and a version of 1.601 to 1.625 key-tracks its MG cutoff), so read the loader's handling of the version in Serum's code instead.
2. **Why PLUCK - Pika smooths quickly everywhere.** Smoothing is made (docs/cli/import.md): a one-pole, four times quicker into an oscillator's volume, stopping when a oneshot ends. In Pika (Serum 1.501) every destination smooths at the quicker rate, read through the master tune, the noise's level, and the sub's (+103 cents falling 85, 58, 42 against the import's +30), looping or oneshot; on the init patch only the volumes do. Not the version (all quick before 1.601 over the 800: 9 better, 9 worse), not the oneshot (on the 800: 1 and 1), not the retrigger flag. A bisection of Pika's parameters into the init patch (smpbisect.py) is spoiled where they change the readout (WarpOscA, LFO 1's delay, slot 1's amount); bisect the rest by small groups. Pika is 15.1 dB heard and 25 LU quiet, its reverb's wet, which LFO 2 moves, the part apart; quick there it is 3.4 LU.
3. **Ring Modx2** is within 0.3 dB only at Var a half: elsewhere its second ring goes far below 8 Hz or past the top, where the import's ringing stage grows huge (36 dB loud at Var 0); Serum holds it within its table. Rare in the 800.
4. **The Hyper**: 11 of 80 Hyper presets come a dB or more nearer with it off in both; look at those (a slot moving its unison count is not made).
5. **FM from the sub** (129 k^4) was read by the same first-sideband method that made FM from the other oscillator a sixth too deep; refit it from all the harmonics, as was done for that. FM from the noise likewise.
6. **The effects filter's Reverb type** (599 presets): a small reverb whose time follows the cutoff.
7. **Read from Serum's code, not yet:** Serum's chaos (SQ Minor Sequence); the X-Shapers' tables and the 12 Hz high pass after three distortion modes; the Hall's high cut at 0.8 and above (about 150 presets, BS Rich Donk 11 dB off); the comb reverb at low cutoffs and high resonance; Phs 12-; the driven Dist.Combs and Screams; full resonance self-oscillating; where the unison's whole factor applies.
8. **Measured, not made:** the phaser's sweep, the formant filters, the reverb's lows, the chorus's feedback, two-filter blends past their first filter, polyphonic glide (an engine feature).
9. **The effects' level knobs** (from 0.1601) follow 20 log10(4 k^2) dB on every effect; only the compressor's is made, as only 3 presets move another.
10. **Presets not understood:** HMIS_Kit6_Synth_Stab3 (32 dB), PD ChampionBassPad (Serum's pitch strays 1,100 cents), BASS - Skriddim (29), LEAD - Venom Toad (+15 LU), SYN Introvert (11), BS Incorrect Password (12), FX Nature By Night (16), BA - Pluckstep's distortion clean in Serum, BASS - UFO Twist near silent.
11. **The controller's Import Serum preset**: how much of the report is said (it is said whole). With off parts kept it grows by a line for each.
12. **Slots still left out** (140 over the 800 at random, from 357). Many do nothing in Serum either, and the report should say so rather than "is not made": a slot on Env 3's or an LFO's own knobs where nothing uses that modulator; a warp knob with no warp mode; Fil Var and FX Fil Var on types without one; Dist_Freq with the distortion's filter off. Real misses, to measure through serum-host and make: the noise's Fine (Serum shows plus or minus 1 %, of the pitch knob it seems), Phase, and RandPhase (21); Fil Stereo on filter types made with one cutoff for both sides (15); FX Fil Pan (4); the multiband compressor's band amounts (6); the delay's offsets and right time (7); the effects' level knobs (FX Delay Level, FX DimExp Level); a slot on an oscillator's random phase, which is a setting here.

## 4. Open: the engine

1. A module now hears which of its outputs anything hears (docs/engine/planning.md, section 8). The supertap and the copies use it; other modules with costly outputs nothing hears, and coefficients worked out every sample from inputs at rest (`steady` would do), are to be gone through.
2. Met by the factory agents, each to be fixed or documented: `insert "sample and hold" before "voice sum" audio` makes it global where its doc says per voice; a resonator inserted free with key tracking off stays per voice; the instrument kit's bass and treble level rests make no difference; a legato fourth on the clarinet kit in mono clicks 8 dB over the note; the soft clipper at 4 times oversampling rings past 1 on bright noise; a constant's output is declared -1 to 1 whatever its value, so a modulation from a constant formula gives nothing; changing a function's formula changes the ends of modulations from it; the bow jumps pitch on some keys, bowed bars are 15 dB down at C2 and C3 and silent at C7, and a jet on a closed tube does not speak steadily.
3. MPE: notes known by channel and key (docs/engine/voices.md, section 9).
4. A supertap's reversed pieces on the bar, which needs the host's song position (docs/engine/tempo.md, section 4).
5. The factory check hears only loudness, peak, and brightness, so a macro moving a rate, pitch, width, or tail reads as no change; measures of those would close it.
6. The branches pp-second-bell and pp-second-bell-2 on the remote are superseded and may be deleted (Rory's to do or say).

## 5. Names for Rory to look over

Claude's names for what was made for the import; each may be changed. Kinds: "sweep flanger" (sweep), "spread phaser" (spread), "digital ladder" (dladder), "vowel filter" (vowel), "stage phaser" (stages), "comb reverb" (creverb), "hall reverb" (hall), "plate reverb" (plate), "feedback comb" (fcomb), "saturating ladder" (sladder), "ring modulator" (ring), "looped low pass" (looped), "distorted comb" (dcomb), "scream", "three-band compressor" (3band), "supertap". Added on 12 October: the kind "dry wet" (its "dry", "wet", "dry level", "wet level"), the import's "<effect> mix" now one, and "<effect> out" and "Filter out" for an off effect or filter with no mix; the note's "random seed" (fixed, by time), "seed", and "random 2", and the wavetable's "seed"; the commands "Bypass" and "Unbypass all", and what they say, "Bypassed.", "Unbypassed.", "Nothing is bypassed." Settings and ports added on 11 October: the core filter's responses "low pass 6 dB" and "high pass 6 dB" (one pole, and shortcuts of those names), and the import's "LFO n smoothed quickly" and "... stops"; the MSEG's output "ended"; the constant's "spread" (taken from the left and added to the right), and the import's "Filter stereo", "Filter dry drive", "Filter dry", and "Filter dry level"; the supertap's "tap n filter" (cuts, band); the wavetable's "remap once" to "remap four times", "remap points", and "remap point n" (start, length, halfway, curve, as an MSEG's); its "copies", "copy FM", "copy FM depth" (category FM, resting at 0.25 cycles), "warp spread", "frame spread", "spread law" (by place, Serum's), the warp modes "sync at start", "sync tapered", "sync windowed", and the interpolation "audio-rate step"; the note's "mod wheel at start". The earlier ones (the Chamberlin filter's responses, the distortion's shapes and shortcuts, each new kind's inputs and settings) are in each kind's file under docs/modules.

## 6. Tools

The harness that measures the import is not in the repository. Its latest copy is the scratchpad of the session of 11 October, C:\Users\Rory\AppData\Local\Temp\claude\c--CalmComputersCentral-repos-CalmSynth\d706e48b-e9a1-46da-963e-5583900e4c02\scratchpad (and the session before, bb20072a-..., which also holds serum.asm, Serum_x64.dll disassembled). Its method is in docs/cli/import.md, section 4.

* par.py: compares jobs with Serum in a pool of ten, each preset rendered by serum-host and played by each build given.
* big.py and cost.py: the 800-preset sample with each preset's features, and the regression that ranks what costs most; subset.py compares the presets holding one feature before and after.
* vrset.py: the VR 2024 set.
* parts.py: a preset split into its sources, effects, and filter, each against Serum. fxbisect.py: halves of a preset's state copied into the init patch to find the word behind a difference.
* sweep.py: every preset imported and rendered, for panics and non-numbers.
* offcheck.py: a feature switched off in both, over the presets of the 800 that use it. vary.py: a preset with parameters changed, each against Serum. loudbisect.py: the bytes of a preset that make the import louder than Serum. vercatch.py, vercut.py: the filter object's words at two versions. rebig.py: the 800 again with given builds.
* harness.py, phcase.py, sinecase.py: the init patch with parameters changed, against Serum. catch.py, catchmany.py, profile.py, asm.py: reading Serum's code and memory while it renders.

## 7. How to start

1. `git pull`; `cargo build --release -p calmsynth-cli`; `.\build-clap.ps1` with REAPER closed; `dotnet build` in controller.
2. Read this file, then the files of whatever is being worked on.
