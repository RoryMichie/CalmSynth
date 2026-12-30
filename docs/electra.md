# Tone2 Electra X: its modules, then its presets

Agreed 29 December 2026 (StaticMaster and Claude), with Tone2's leave: Tone2 cannot make Electra X accessible to blind players itself, and gave leave for it to be taken apart and its presets imported into CalmSynth. As with Surge (docs/surge.md), Electra's modules are ported first, each its own module in the Electra X category in Electra's names, and only then does `calmsynth import` read Electra presets, so that no import is fitted by hand to make up for a module not yet there.

Electra is closed source. Each port is made from what Electra does, measured by hosting it (section 3), and from its code where that is clearer, read from the plugin with Ghidra. Electra's own wavetables are not copied into CalmSynth: the import reads them from the player's Electra folder (D:\tone2\electra here), as a preset needs them.

## 1. The preset

An Electra .fxp is a 60-byte FXP header (`CcnK`, `FPCh`, plugin `T2DI`, its program count field 1224, the number of parameters) round Electra's chunk:

* Byte 0, a version (1); from byte 1 the preset's name, null-terminated. Bytes up to 737 hold more of the name's field and a block of ASCII digits from about byte 608, not yet read.
* From byte 737, the 1224 parameters as big-endian 32-bit floats from 0 to 1, in the plugin's order, the values its VST parameters take (section 2).
* Then for each of the 12 oscillators (three a layer), 2048 samples, 16-bit little-endian: the oscillator's sample or drawn wave; after them, 12 headers of 32 bytes, each starting with its rate as a float (44100). A preset with a longer sample (Init_Sample.fxp) is longer.

Loaded, Electra keeps 1171 of a preset's 1224 values as written. The others it changes on load: an envelope attack of 0 is 0.02, and the arpeggiator steps of a layer that is off are reset; to be read in full.

## 2. Parameters

Globals 0 to 23: Volume, Modwheel, EqLow, EqMid, EqHigh, the master effect (Fx1Type, Fx1Mix, Fx1Par1 to 4), Layer1On to Layer4On, SoundMod, Microtun, Quality, PitchWhl. Then four layers of 300, layer n's parameter k at 24 + 300 (n - 1) + k - 24. Within a layer, each oscillator's parameters in threes (Oct, Interv, Detune, Tone, Pw, Vol, On, FiltMix, Start, KeyFol, KeyStar, KeyEnd, SynType, WTWave, SSWave, NoiWave, Semi, Pitch, OscAnal, LoopSta, LoopEnd, LoopMod, AnaWave), each filter's in twos (Cutoff, Reso, FilVol, FilPan, Drive, FilKey, FilEnv, FilType, DisType), the layer's (Sync, Fm, Ringmod, FilSeria, FilLink, FilBypas, LayerVol, the insert effect, MidiSpli, PlayMode, GlideSpd, VelRange, Split, Fine), three LFOs, the step LFO and its 16 steps, four envelopes (volume, filter, aux 1, aux 2: A, H, D, S, R, shape, velocity), the arpeggiator and its 32 steps of pitch and of volume, and the matrix's 16 slots (source, destination, amount; 10 shown).

Every parameter's name and the text Electra shows for it across its range are read from the plugin (section 3).

## 3. Measuring

Electra X is a 64-bit VST2 (ElectraX64.dll, its id `T2DI`). Hosted, it is silent until its editor has been opened: the host opens it in a window never shown. Its renders are the same sample for sample from one run to the next.

## 4. What there is to port

The counts are how many slots of the 1439 factory presets (ElectraX_sounds) use each: the order of usefulness, not of work. Of the presets, 653 use one layer, 365 two, 134 three, and 287 all four.

* **Oscillators:** wavetable 2787 (its tables: VA Tri Saw 845, PD Sine 471, VA Square 269, FM Waveforms 181, WT Waves 138, RES Laser 117, EL Noisy 110, and 19 more), sample 1042, hypersaw 604 (Saw 3x 229, Pulse 6x 146, Multinoise 122, Hypersaw 79, and four more), custom wave 484, noise 477 (white 220, and 13 more), analog 120 (16 waves).
* **Filters:** of 2 a layer, 1679 bypassed; LP 24 dB 683, LP digital 427, LP 12 dB 305, HP digital 290, HP 24 dB 233, LP 18 dB 163, LP ladder 129, BP 24 dB 110, vocals 95, LP Tone2 74, aliaser 70, phaser 58, and 26 more.
* **Distortion** after each filter: off 5224; sine shaper 205, soft 164, tube 151, crush 46, fuzz 31, asymmetric 28, and three more.
* **Effects:** each layer's insert (wide chorus 412, ping-pong 358, phaser 215, delay 178, multitap 166, ensemble 130, and 40 more) and the master effect (reverbs B 282, C 133, H 117, ping-pong 85, multitap 72, and 28 more), of one list of 74.
* **Modulators:** three LFOs a layer (sine 3038, triangle 2771, random, fades, squares, stairs), the step LFO, four envelopes, the arpeggiator (on in 519 layers), the matrix (most: modwheel, velocity, LFO 1, aux envelope 1, aftertouch; onto cutoff 1, volume, pulse width 1, cutoff 2, pan).
* **The layer:** play mode (polyphonic 2135, mono 514, legato 284), glide, velocity and key ranges, the sound mode (dynamic 1073, linear 177, bright 87), microtuning, quality.
