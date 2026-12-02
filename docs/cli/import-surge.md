# Importing Surge XT presets

`calmsynth import` for Surge XT presets, as for Serum's (docs/cli/import.md) and the DX7's (import-dx7.md): `calmsynth import <preset.fxp> -o <file>` knows a Surge preset by its FXP plugin id, `cjs3`, and the controller's Import Serum or Surge preset takes either (docs/controller/dialogs.md, section 7). It is built in two stages: reading a preset into what Surge holds once it has loaded it (section 1), and mapping that onto CalmSynth's ports of Surge's modules (docs/surge.md; section 2), checked against Surge itself (section 3). Code: surge/src/patch.rs for the first; surge/src/import.rs (the scenes, the filter block, the envelopes, the sends and master), import/oscillators.rs, import/lfo.rs, import/effects.rs, and import/modulation.rs (the routings) for the second; cli/src/app.rs, `import_surge_quietly`, which the plugin calls.

## 1. What is read

The surge crate's patch module (surge/src/patch.rs, with patch/params.rs and patch/upgrade.rs) reads a Surge .fxp, or a bare chunk or bare XML, into `Patch`: every parameter Surge has, by its streaming name, with its value and flags; the modulation routings; each LFO's step sequence, MSEG and formula; the macros; the oscillators' wavetables and extra settings; the tuning; and the rest of the patch that bears on its sound. Surge's upgrades for older revisions are applied as Surge applies them, so a revision-4 patch comes out as Surge XT at revision 31 holds it. `surge-host read <preset.fxp>` shows a reading.

### 1.1. The file

A .fxp is a 60-byte FXP header (`CcnK`, plugin `cjs3`) round Surge's chunk: the tag `sub3`, the XML's size and the sizes of six wavetables (scene A's oscillators 1 to 3, then B's, little-endian), the XML, each wavetable in turn (a 12-byte header of samples per frame, frames and flags, then its frames, 16-bit or float), and last an optional zstd-packed block of effect data (the Convolution's impulse response, wavetable snapshots), kept as it is in `Patch::arbitrary_block`. A chunk not tagged `sub3` is read as bare XML, as Surge does.

Surge loads a patch two ways, and `Patch::read(bytes, as_preset)` takes which. As a preset opened from a file (`true`, what the import wants) Surge names the patch after the file, and so does not read the meta name and category, drops the global volume of a patch before revision 17 and the FX bypass of any, and reads no modwheel. As its state (`false`, what a DAW session and the CLAP host's state load do) it reads all of them. The meta is kept either way.

### 1.2. Parameters

`Patch::params` has all 766 of Surge's parameters in SurgePatch's order (`patch::specs()` gives each one's name, scene, and place), and `Patch::param("a_osc1_type")` finds one by streaming name. A name is a scene prefix (`a_`, `b_`, or none for a global), a group (`osc1_` to `osc3_`, `filter1_`, `filter2_`, `env1_` the amp envelope and `env2_` the filter's, `fx1_` to `fx16_`), and the name Surge gives: `a_osc1_param0` to `param6`, `a_lfo0_rate` (LFOs 0 to 5 the voice LFOs, 6 to 11 the scene LFOs), `fx3_p0` to `p11`, `a_ws_type`, `a_pan2` (the width). The views group them: `patch.scene(0).osc(1).param("param3")`, `.filter(0)`, `.env(1)`, `.lfo(7)`, `.param("volume")` for a scene's own; `patch.fx(4).kind()` and `.param(2)`. The FX slots are numbered as Surge streams them: fx1 and fx2 scene A's first two inserts, fx3 and fx4 scene B's, fx5 and fx6 sends 1 and 2, fx7 and fx8 global 1 and 2, then fx9 to fx16 the third and fourth of each (`patch::FX_SLOTS`). `patch::OSC_TYPES`, `FX_TYPES`, `LFO_TYPES` and `MOD_SOURCES` name Surge's numbers.

Each `Param` has its `value`, an integer (booleans among them) or a float in the parameter's own value type (`Value::i`, `Value::f` and `Value::b` read Surge's union whichever it is), and its flags as Surge holds them: `temposync`, `extend_range`, `absolute`, `deactivated`, `deform_type`, and the portamento's `porta_constrate`, `porta_gliss`, `porta_retrigger` and `porta_curve`. `streamed` says the XML named it. A flag means something only where the parameter has it: `deactivated` is true for every parameter that cannot be deactivated, as Surge leaves it, and what an oscillator's or effect's parameter can do is its type's.

What Surge holds for a parameter its XML does not name is read from Surge itself into surge/src/patch/defaults.tsv by `surge-host defaults`; each effect parameter's value type and range, and each oscillator parameter's value type, into ranges.tsv by `surge-host ranges`. Both are the 1.4.0 nightly's of 2 November 2026, and are written again from a newer Surge by the same commands.

### 1.3. The rest

* Routings (`Patch::routings`, `routings_onto(name)`): each `<modrouting>`, its target by its place in `params`, its source's number in `MOD_SOURCES` (`ms_lfo1` and the rest), the source's output for an LFO of several (`source_index`), its scene, depth, `muted`, and which of Surge's three lists it is in (global, or a scene's of scene-level or of voice-level sources), in Surge's order. A routing onto an integer parameter, or out of range, is dropped, as Surge drops it; before revision 9 a source past Macro 7 moves up one, and before 21 a routing onto the global volume is dropped.
* Each scene's `SceneData`: the mono voice priority and envelope modes, the repeated-key mode, the hard clip, the modwheel (a state's), each oscillator's `OscData` (its wavetable, the table's name, the Lua that made it, and `extra`, the oscillator type's extraConfig: Alias's harmonic levels), and each LFO's `LfoData`: its 16 steps with loop and trigger mask, its MSEG (segments with all their fields, edit, loop and endpoint modes, loop points), its formula as Lua text, its extra amplitude, and its outputs' names. All three shapes of every LFO are kept, as Surge keeps them, though only the one its shape plays is saved again; an LFO without them has Surge's init ones.
* The macros: value, bipolar, and label (cut to 19 bytes, as Surge's is).
* The patch's tuning (`.scl` and `.kbm` text), the tuning application mode, the hard clip, the sustain pedal as a modulator only, the tempo the patch was saved at, the comb filter's tuning, and the DAW extra state's settings that bear on sound (MPE, its bend range, the DAW's tuning).
* A wavetable as Surge holds it: its header as written, frames of the stated type, a sample padded to end in three silent frames as Surge pads it (counted in `n_tables`), and its flags after the upgrades. `built` is false for one Surge refuses (more than 512 frames with the padding, or frames longer than 4,096): Surge then plays whatever table the oscillator had.

### 1.4. Checked against Surge

`surge-host check <folder>` reads each preset with the patch module, loads it into Surge over the CLAP host (after a patch that leaves every deform type 0, then Init Saw, so each lands in a Surge as fresh as can be had), takes back the state Surge saves, and compares the two: every parameter's value and each flag Surge writes, every routing in order, and the meta, macros, voice modes, hard clips, tuning, oscillators' extra data and wavetables, and each LFO's sequence, MSEG or formula as its shape has it; numbers as Surge writes them (14 decimals for a parameter, 6 for an MSEG). It runs in up to 8 copies, each its own Surge.

On all 3,561 presets Surge carries (resources/data, factory and third-party, revisions 4 to 31; the 1.4.0 nightly, 4 November 2026), 3,558 agree in everything. The three others are what Surge takes from the patch before, which no reading can know: a Wavetable oscillator in each of factory FX Space Adventure 1 and Aggero carrying no wavetable, which plays Surge's last one, and LinnStrument MPE's Bowed String, whose two 512-frame samples Surge refuses. Read without the upgrades, 1,625 agree. Surge crashed twice in early runs, on Slowboat presets it then loaded; check starts a copy again at the preset Surge fell over on.

What the check cannot see: the upgrades only patches before revision 4 need, as no preset is that old, which follow Surge's code; a preset opened as a preset rather than as state, whose differences are few and tested in surge/tests/patch.rs; and the convolution's data, kept unread.

### 1.5. For the importer

* Read values with the accessor their type wants. A float parameter an old patch wrote as an integer (Audio In's scene A settings, a Sine's detune) reads as the tiny float Surge plays; the reading gives it in its type already.
* Extended ranges and absolute modes are flags beside the value; docs/surge.md, section 5, has what the ports take.
* An effect's parameters are its effect's, held to their ranges; an Airwindows slot's are its chosen effect's (`fx1_p0`), and an integral one of its holds a float's bits as an integer, as Surge leaves it on its first block.
* The step sequence's trigger mask is kept for scene LFOs, though Surge saves it only for voice LFOs.
* A Wavetable or Window oscillator with no wavetable of its own plays the one Surge had; the import must choose one (Surge's first factory table, as a fresh Surge does).

## 2. What is made

The import gives the steps that make the patch (calmsynth_steps::Step, shared with the Serum and DX7 imports), each one of the command line's own edits; the command line carries them out on the saw patch (`build`), writes them as a batch beside the patch, and the report is printed and is the patch's description. The last step tidies the patch (docs/engine/tidy.md): a level made below as a gain becomes the minimixer of the module it trims, and a gain at rest, as "Mix", "FX sum", a send's sum, a return and the master volume at rest are, is taken out, so that what is left of them is what trims more than one thing: the level of an oscillator that is also an FM modulator or in a ring, a send two scenes feed. Modules are named for Surge's parts: "A Osc 1", "A Filter block", "A Amp EG", "B LFO 2", "A S-LFO 1", "A Insert 1 Delay", "Return 1", "Master volume".

### 2.1. The scenes

* **Which:** Single plays the active scene; Key Split, Dual, and Channel Split play both. A scene whose Volume is deactivated (Surge's scene mute) is left out.
* **One scene alone** is made straight in the patch, with no flow (Rory, 3 December 2026; `import::alone`): its note is the patch's own, with Surge's polyphony, glide, and bend range, and its voices are summed by the patch's voice sum, at an amplitude of 1, before the low cut. So it is where one scene is made (Single, or the other muted), the mode is not Key Split, and nothing is routed from the channel's aftertouch or the pitch bend: those two are the patch's note's, and the effects hear them only from a note for all voices, which the patch's is not when it is the scene's. The mod wheel and the sustain pedal, the other sources for all voices, are then MIDI controllers 1 and 64.
* **Two scenes** are each a flow, "Scene A", with voices of its own (docs/engine/voices.md, section 2.1), so each has its own polyphony and glide as Surge's do; its note, renamed "Scene A note", holds them. A scene's voices are summed where its sound leaves its flow, and the patch's voice sum stays, unheard.
* **Twice the rate:** an oversampler, "A Oversampler" at 2x (docs/engine/metamodules.md, section 5.1), governs what Surge runs at twice the host's rate: the oscillators, the ring modulators, the noise, the mixer's gains, and the filter block, each Surge module skipping its own oversampling there and the scene's sound lowered once where it leaves them. It was a flow within the scene's, "Scene A voice", before there was the metamodule; the two play the same bits. The envelopes and LFOs are not governed, their modulations held on the way in.
* **Play mode:** Poly at the patch's Polyphony Limit (Surge's for both scenes together, here each scene's); Mono as mono retriggering, Mono ST as mono with glide (a legato note keeps the voice and its envelopes), Mono FP and Mono ST+FP as mono with glide (said for FP), Latch as poly (said). Portamento above its least (2^v seconds) is the note's glide by time, gliding always as Surge glides after a gap; in poly mode it is smart glide from the last note. Constant rate and a curved portamento are said and made straight in time.
* **Key Split:** each scene's note plays MIDI notes' keys by its cables, a comparator on each key's pitch letting its gate through below the split key (scene A) or from it up (scene B). Channel Split plays every channel in both.
* **Pitch bend range:** the up range, as the note's bend range; where the down range differs it is said.
* **The patch's own note,** with two scenes, is made global: the wheel, the pitch bend, channel aftertouch, and the pedal come from it, for the scenes' voices and the effects alike.

### 2.2. A voice

* **Oscillators:** the SXT oscillator of each slot's type (import/oscillators.rs), made only where heard: unmuted (or soloed, where any source is soloed), or needed by a ring modulator or as an FM modulator. Its pitch input rests at the scene's pitch and octave, the oscillator's octave, and its own pitch (7 semitones either way, 84 extended), from the note, or from 440 Hz where its keytrack is off, Surge's root then being key 60 (SurgeVoice's override); a routing onto the scene's pitch reaches every oscillator's. Retrigger and the patch's character are the oscillator's settings; the scene's drift its drift. Each type's parameters as its module's header says (import/oscillators.rs): FM3's extended ratios as Surge's own extended value (negative for one over it) and its absolute mode as fixed hertz; String's and Modern's deform bits as settings; Twist's (v + 1) / 2; wide only in Wide, character only where the module has it. Wavetable and Window: the table the preset carries written as a .wt to the scratch folder and loaded (a sample played as a wavetable of its frames, said), or Surge's own found by name among its wavetable folders (installed, beside SURGE_CLAP's Surge, and a checkout of Surge's source; `Places::usual`), or else its first factory table, said. Audio In has no port: said and left out.
* **FM:** 2 > 1, 3 > 2 > 1, and 2 and 3 > 1 as connections into the carrier's FM input, the scene's FM Depth (dB) as the carrier's FM depth gain; only where oscillator 1 is heard.
* **Ring modulation 1x2 and 2x3:** the combinator of the two oscillators' own outputs, its mode the level's deform type, its level the amplitude cubed.
* **Noise:** the noise XT, its generator and stereo from Noise Color's deform type (stereo only in Wide), its colour and level.
* **The mixer:** each source through a per-voice gain, "A Osc 1 level", the level cubed (Surge's amp_to_linear) and the pre-filter gain in dB, into the filter block's "to filter 1", "to filter 2", or both by its route, "both" being filter 1 alone in Serial 1 to 3 as Surge's routefilter has it.
* **The filter block:** the configuration; each filter's type at Surge's menu place and its subtype, off where deactivated; cutoff in semitones from 440 Hz, key tracking as the setting with keytrack times (69 - Keytrack Root Key + the scene's pitch and octave) on the rest, as Surge tracks the scene's pitch, the note moved by its pitch and octave; resonance (filter 2's linked where Link Resonance is on); FEG Mod Amount as a modulation from the filter envelope of that many semitones; filter 2's offset mode; the waveshaper's type and drive (twice extended); balance, feedback (four times extended), volume (cubed), pan, and width; the legacy comb tuning where the patch has it. The gain rests at VCA Gain as a gain, multiplied by the amp envelope, and, where Velocity > VCA Gain is not 0, by a function of the velocity, 10^(velsense (1 - velocity) / 20).
* **Envelopes:** the amp envelope always, the filter envelope where a filter's envelope amount or a routing uses it, each as the envelope XT: digital or analog, its three shapes, times 2^v seconds, sustain as it is.

### 2.3. After the voices

* The voices summed into the scene's low cut (where Highpass is not deactivated: hertz 440 x 2^(v / 12), its slope the deform type), then the hard clip at the scene's Hard Clip mode (+18 or 0 dBFS; none where bypassed; once, where Surge clips three times), then the scene's four insert effects in Surge's order (A: fx1, fx2, fx9, fx10).
* "Mix" sums the scenes. Each send slot with an effect is fed by a gain from each scene whose send level is above 0 or routed, its level cubed, and comes back through "Return n", Surge's FX return cubed, into "FX sum" beside the mix; then the global effects; then "Master volume" in dB and the master hard clip.
* FX bypass: All FX makes everything, No Sends leaves the sends out, Scene FX Only leaves out the sends and the global effects, and No FX every effect. A slot disabled in fx_disable is left out and said.
* **Effects:** each as the SXT effect, reverb (Reverb 1 the classic reverb, Reverb 2 the lush reverb, the spring reverb), Nimbus, or Airwindows module of its type (import/effects.rs), every parameter as its module's header says, global, its output in the sound's place as each mixes its own dry sound. Tempo sync: the delays, chorus, flanger, phaser, rotary speaker, and ensemble are synced where any of their Surge parameters is, the rest of their times held at the patch's tempo; elsewhere a synced value is taken at the patch's tempo, said. The reverbs' units are from sst-effects' Reverb1.h and Reverb2.h and chowdsp's spring reverb: Reverb 1's size 2 v, its damping a pole at 48 kHz in hertz; Reverb 2's decay times 1.665, Surge's counting only the loop's delays; the spring's decay by Surge's T60 at the patch's size. Airwindows: p0 through Surge's registry to the effect, its NoOps passing the sound. Audio Input passes the sound, said; the Convolution's response, kept packed in the patch, is not yet read, so it passes the sound until one is loaded; the vocoder's modulator and the ring modulator's Audio In carrier are left unconnected. A routing onto a parameter whose units bend in no conversion the import has (reverb damping, some Airwindows parameters) follows the straight line at its rest.

### 2.4. Modulation

Surge adds `depth x source` to a parameter's value in the parameter's own units once a block (SurgeVoice::applyModulationToLocalcopy, and SurgeSynthesizer's scene and global equivalents); the depth is stored in those units (Parameter::set_modulation_f01 only scales the editor's fraction of the range into them). So:

* Every parameter an input stands for is a target: the module, the input, and the conversion from Surge's value to the input's (a line, as an extension or a cents scale; 2^v; hertz from semitones; a cube; decibels to a gain).
* A routing onto a target whose conversion is a line is a modulation from the source, its minimum and maximum the line's slope times the depth times Surge's value of the source at the source's two declared ends: an LFO -1 to 1 (0 to 1 unipolar), an envelope 0 to 1, velocity 0 to 1, keytrack the note's pitch -69 to 58 as Surge's (pitch + scene pitch - root) / 12 octaves.
* A routing onto a target whose conversion bends multiplies the input by a function of the source, `natural(v + u) / natural(v)`, u the depth times the source: exact for 2^v, hertz, and decibels however many routings there are, and for a cube with one. A cube at rest at 0 takes the routing's u cubed, added. The formula is written plainly (`import::line`, `figures`): its numbers to seven figures, all a Surge float holds, nothing that does nothing ("2 ^ (3.285402 * x)", "x ^ 3", "(0.701767 + 0.189132 * x) ^ 3 - 0.7071075"), held to nothing below only where it goes below, and within a factor of 10^9 only where it would pass it.
* Sources: the scene's note for velocity, keytrack, poly aftertouch, and random (bipolar and unipolar from its "random"); the patch's note for channel aftertouch, pitch bend, the mod wheel, and the sustain pedal; the envelope XTs; each LFO used as the LFO (import/lfo.rs), a voice LFO per voice and a scene LFO global within its scene, its outputs the LFO, raw wave, and envelope; a macro module for each of Surge's macros used, labelled as Surge's, bipolar where Surge's is, its value in the patch file; MIDI controllers for breath (2), expression (11), and timbre (74); an alternator for Alternate. Release velocity and lowest, highest, and latest key are left out and said.
* A muted routing is left out and said; a routing onto a part not made (an effect or a filter off, an oscillator unheard) is left out, the parameters listed in one line.
* LFOs: the shape, deform type, trigger mode, unipolar, rate (2^v Hz; rate off where deactivated), phase (shuffle for the step sequencer, 2v - 1 extended), amplitude, deform, the envelope (off where Delay is deactivated; times 2^v seconds, -8 none; a release at its greatest, Forever, as envelope releases off), tempo sync where Surge's rate or times are synced (for the whole LFO, said where Surge syncs some), the step sequence's steps, loop, and triggers, the MSEG's segments and modes. A voice LFO's step or segment triggers go into the scene's amp and filter envelopes' retrigger inputs, from where each envelope is for a voice per key or a mono voice restarting from its latest, from nothing otherwise; a step sequencer with triggers is made though nothing is routed from it, as Surge runs one. A Formula LFO plays silent, said.

### 2.5. Said and left out

The tuning (scale and mapping), MPE's per-note bend and timbre, Audio Input oscillators and effects, Formula LFOs, release velocity and the key sources, the step sequencer's envelope triggers, an oscillator's absolute pitch (taken as semitones), and what each module's header says it cannot be.

## 3. How it is checked

* **Structure:** surge/tests/import.rs, on the seven presets in surge/tests/data: one scene alone made in the patch and two as flows of their own voices, each with its oversampler at 2x governing the filter block and not the envelopes, the steps ending with the tidying; the mixer's and the filter block's rests in Surge's units; velocity onto a cutoff a modulation of its depth; an envelope time's routing a function of 2^(depth x source). The arithmetic of the conversions, FM3's ratios, String's and Twist's units, a .wt written and read back, and the effects' units are unit tests in the import's files. The command line's `a_surge_import_built_from_its_steps_is_the_patch_its_batch_makes` builds each of the seven from its steps and from its batch and holds the two patch files equal.
* **Every preset:** all 3,561 presets Surge carries import without a refused step (4 November 2026).
* **Against Surge:** `surge-host render <preset.fxp> <out.wav>` (the 1.4.0 nightly, by `--plugin`) renders key 60 at velocity 100 for 2 seconds and a 2-second tail; `calmsynth --patch <import> compare --against <out.wav> -n C4:2 --png <file>` renders the import the same way and draws the two spectrograms side by side, Surge left. The verdicts are by the pictures: alike (every partial, its movement, and the envelope as Surge's), close (the same structure, a part a little apart, said), or apart.

### 3.1. Presets checked

Factory presets unless said; checked 4 November 2026.

| Preset | What it tests | Verdict |
|---|---|---|
| Templates/Init Saw | Classic, Wide | alike |
| Basses/Attacky | Classic unison, filter | alike |
| Basses/Crush Bass | Classic, noise | alike (the noise its own draw) |
| Basses/Helmeto | filter envelope, decays | alike |
| Basses/Bass 4 | three Classics, feedback | alike |
| Basses/Square Bass | velocity onto FEG amount | alike (before the amount's routing was made, the attack was missing) |
| Basses/Distorted Bass | waveshaper, velocity onto FEG amount | alike |
| Leads/Triple | LFO vibrato | alike |
| Leads/Classic Lead 1 | Mono ST+FP, portamento, legacy ladder | close: clicks where the legacy ladder is driven 13 dB hot by the pre-filter gain, gone with the gain at 0; the port's to look at |
| Plucks/Simple PW | Stereo, PWM by LFO | alike |
| Sequences/Ripping Sequence | step sequencer, tri-pole | close: a step near the start falls apart; alike at 2x and with the oversampling off |
| Brass/Brassy (Buggy Brass) | dual scenes, delay, send reverb | alike |
| Keys/Artificial 1 | rotary speaker, mod wheel onto it | alike |
| Keys/DX EP | FM, delay | alike |
| Keys/Church | send Reverb 1 | alike |
| Pads/Bell Pad | delay, EQ, Reverb 1 | close: partials alike, the tail's beating a little apart |
| Pads/Burden | scene an octave down, resonant LP | close (an octave high before the filter's key tracking counted the scene's octave) |
| Plucks/Bell 1 | Reverb 1 | close: our tail a little longer |
| Plucks/ACME | delay, EQ | alike |
| Leads/Acidofil | distortion, send delay | alike |
| Polysynths/Anthemish 1 | EQ, phaser, delay, Reverb 1 | close: Surge's tail more diffuse |
| Percussion/Kick 909ish | pitch envelope | alike |
| Sequences/Acid Seq 1 | scene LFO synced, delay | alike |
| Winds/Clarinet | noise through a comb with feedback, scene octave down | alike (apart before the key tracking fix) |
| FX/Alarm | scene LFOs, Reverb 1, conditioner | close |
| Templates/Init Sine, Init Wavetable, Init FM2, Init Modern, Init Square, Init Experimental, Init Karplus-Strong | each oscillator type | alike |
| Basses/FM Slap, FM Bass 6 | FM3 | alike |
| Basses/FM Bass 2 | Sine | alike |
| FX/Vinyl | S&H noise | alike |
| Robo Tenor | Alias | alike |
| Percussion/Snare 1 | Twist | alike |
| Sub 1 | 64-sample wavetable | close: one faint middle band apart |
| Soft Sync Saw | Window, formant by LFO, Wide | close: faint bars below the fundamental in ours |
| Cyan Sky | FM3 ratios extended | close: the sidebands at 2 and 1/2 both there |
| Belle Bell | two Twists, ring modulation, reverb | close |
| Organ 2 | phaser | close |
| Geiger | frequency shifter | close |
| Deep End | distortion | close |
| Very Chorus | chorus, delay | close |
| Rumble | conditioner | close |
| Ayay (third party) | waveshaper, Reverb 2, conditioner, Mojo, mid-side tool | close |
| Almost Hoover (third party) | ring modulator | close |
| Brassy Sync (third party) | spring reverb | close |
| Journey (third party) | tape, MatrixVerb | close |
| Perc 4 (third party) | distortion, Nimbus | close |
| Mollusk | Reverb 1 | apart: its tail louder in the low end than Surge's, the low cut weaker; the classic reverb's to look at |
| Leady | ensemble | apart: Surge's short falling tail after release missing |

The oversampling at 2x against off (then a flow's, now the oversampler's): alike in the pictures for Ripping Sequence (the tri-pole); the filter block's top, said to be a little weaker without the zone, is not told apart at this scale.

### 3.2. Against the import before

The import with the oversampler, the scene alone, and the tidying (docs/engine/tidy.md), against the import before them, on every 6th of the 3,561 presets, 594: each imported both ways, a phrase of two notes and a chord rendered, and the two subtracted (3 December 2026). No import failed, nor did any of the 3,561 in a run of them all; 46.4 modules a preset where there were 54.8 (gains 4,785 to 481, flows 1,400 to 304, notes 1,294 to 898, and 700 oversamplers); the same to the bit for 208, below -90 dB for 340, and nowhere above -51 dB, with the numbers of the formulas as they were. Three things were found:

* Where one key's release and the next's press fall on the same sample, a flow's note and the patch's order the two differently, and a scene made alone follows the patch's: 10 of 297 presets were 40 to 60 dB apart for the moment of the change with notes end to end, and none with 50 ms between them. Which order is right is not settled (docs/bugs/release-and-press-on-one-sample.md).
* A few presets differ from the second note on, below -51 dB: what a voice draws for itself, drift and random phase, where the second note has another voice's number.
* The formulas' seven figures move a level by a part in ten million, which a patch with feedback through a distortion makes much of: Cybersoda's Perc 9 is 31 dB under itself apart, and the same to the bit with the figures as they were. Five of 594 are 20 to 28 dB apart so, at the same level.

### 3.3. What is left

* The legacy ladder driven hot clicks (Classic Lead 1); the classic reverb's low end (Mollusk); the ensemble's release tail (Leady): the ports', not the import's.
* The Convolution's impulse response, kept packed in the patch's arbitrary block, is not read.
* Glide, mono modes, and Key Split are made but not compared against Surge, whose host renders one note.
