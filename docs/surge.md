# Surge XT: its modules, then its presets

Agreed 4 November 2026 (Rory and Claude): every module of Surge XT is ported first, and only then does `calmsynth import` read Surge presets, so that no import is fitted by hand to make up for a module not yet there (as happened more than once with Serum, where a difference turned out to be another module's nonlinearity). Surge is GPL-3.0-or-later with its source open, so each port is read straight from the code and tested against it, not measured from outside. Many blind players use or have used Surge XT as their daily synthesizer, so faithful copies are worth having for their own sake.

Source: github.com/surge-synthesizer/surge with its sst-filters, sst-effects, sst-waveshapers, and sst-basic-blocks; Airwindows (MIT) as Surge's libs/airwindows carries it; Mutable Instruments' Plaits (MIT) for Twist. A checkout is at kb/repos/surge. Every ported file is listed in CREDITS.md, section 1.

## 1. Where they go

* **The Surge XT category** (engine/src/modules/surge/, dsp/src/surge/): Surge's oscillators, its effects, its envelope, and its LFO, each its own module in Surge's names, even where CalmSynth has something close: Surge's wavetable oscillator reads and moves through a table differently from ours, and its envelope's curves and controls are not ours.
* **Filters** go in the filter category, beside the Korg 35 and diode ladder already ported from sst-filters.
* **Waveshapers** go in distortion.
* Controls are in natural units, as the reverbs' are (seconds, hertz, decibels), and a port says in its header where it differs from Surge.

Surge runs its oscillators, filters, and waveshaper at twice the host's rate and halves the scene before the effects (sst-filters' halfband, already dsp/src/oversample.rs). An oscillator port does the same inside itself, so that one played alone sounds as Surge's scene does with nothing after it.

## 2. What there is to port

The counts are how many slots of the 3,561 presets Surge carries (factory and third party) use each, as of 4 November 2026: the order of usefulness, not of work.

### 2.1. Oscillators

Classic (the default, so most used), Wavetable 2,476, Sine 2,223, FM2 643, Modern 507, Twist 394, FM3 339, S&H Noise 260, Window 218, String 194, Alias 150. Audio Input (147) is not ported; a sidechain is another design.

### 2.2. Filters (sst-filters)

Built: K35 low and high pass, diode ladder. To port: the standard 12 and 24 dB low, high, band pass, and notch with their subtypes (about 3,370 slots); legacy ladder 725; comb + and - 746; OB-Xd 2-pole (low, high, band, notch), 4-pole, and Xpander, about 500; vintage ladder 180; sample and hold 118; the cutoff warp and resonance warp families, about 300; tri-pole 46; cascade SVF, Cytomic SVF, allpass.

### 2.3. Waveshapers (sst-waveshapers)

All 43. The first five (soft, hard, asymmetric, sine, digital) are about 1,660 of 1,900 uses.

### 2.4. Effects

Built: Reverb 1 (classic reverb), Reverb 2 (lush reverb), spring reverb, Nimbus. To port: Delay 2,012, EQ 1,500, Airwindows 1,089, Conditioner 737, Chorus 641, Distortion 475, Phaser 277, Flanger 251, Frequency Shifter 196, Graphic EQ 165, Rotary Speaker 151, Resonator 140, Combulator 120, Waveshaper 97, Tape 53, Ensemble 51, Ring Modulator 41, MS Tool 23, Treemonster 19, Neuron 11, Bonsai 8, Exciter 7, Chow 3, Floaty Delay, Convolution 5 and Vocoder 3 (CalmSynth has its own of both; Surge's are ported for the import).

Airwindows: all 77 of Surge's registry. Use is lopsided: Galactic 223, Logical 120, Capacitor 81, To Tape 57, Pocket Verbs 51, Mojo 35, NC-17 32, Drive 30, about 60 percent between them.

### 2.5. Modulators

Surge's envelope (analog and digital modes, its curves); its LFO, ten shapes each with a deform and its own delay, attack, hold, decay, sustain, release, among them the step sequencer and the MSEG (about 14 segment types, to be set against CalmSynth's MSEG's). The formula shape is Lua (LuaJIT), a whole language with state between calls: the import will translate what is shaped as an expression of the phase, and report the rest (42 slots).

## 3. The import, after

Built once the ports are: a Surge .fxp is a wrapper round plain XML, each parameter in its own units, modulation routings inside the parameter they reach, and any wavetables after the XML. Patches span revisions 4 to 31, and SurgePatch.cpp's upgrades for older revisions are repeated: the surge crate reads a patch into what Surge holds after loading it (docs/cli/import-surge.md, section 1), checked against Surge on all 3,561 presets it carries. Modulation depths are in Surge's normalised units, so its table of each parameter's range is needed. Surge XT is installed here as a CLAP, so a small host renders references as serum-host does for Serum. The scene (two scenes, split and dual modes, FM routing, ring modulators, noise, filter configurations, feedback, waveshaper) is built of flows, as the Serum import builds its voice.

## 4. Done

* The Surge XT category, and what the oscillators share (dsp/src/surge/: the sinc table, smoothers, drift, unison, character, pitch).
* The Classic oscillator, as the SXT classic oscillator (4 November 2026).
* The Wavetable oscillator, as the SXT wavetable oscillator, its table read at the frame length of the file it came from, which CalmSynth's wavetables now keep (4 November 2026).
* The envelope, as the SXT envelope, digital and analog (4 November 2026).
* Airwindows' effects, each its own kind in the airwindows category with a branch for each of Surge's groups, run as Surge's AirWindowsEffect runs them (dsp/src/airwindows/, engine/src/modules/airwindows/): all 75 effects of Surge's registry, its NoOps aside. Each was checked against Surge XT itself on the same input; those without randomness match to about 120 dB or more below Surge's level, and those that draw on C's rand() while they play (Surge seeds it from the clock, so Surge differs from itself run to run) by their spectrograms (4 November 2026).
* Every waveshaper of sst-waveshapers (dsp/src/surge/waveshapers.rs, where Surge's WaveShaper and Distortion effects can reuse them), and Surge's scene waveshaper as the SXT waveshaper, in distortion (4 November 2026).
* The Sine oscillator, as the SXT sine oscillator (4 November 2026).
* The FM2 and FM3 oscillators, as the SXT FM2 and FM3 oscillators (4 November 2026).
* The S&H Noise oscillator, as the SXT S&H noise oscillator (4 November 2026).
* The String oscillator, as the SXT string oscillator, every exciter but Scene A (4 November 2026).
* The Twist oscillator, Plaits and all sixteen of its engines, as the SXT twist oscillator (4 November 2026).
* The sample and hold, as the SXT sample and hold (4 November 2026).
* Comb + and comb -, half and all wet, as the SXT comb (4 November 2026).
* The vintage ladder, its three models with and without gain compensation, as the vintage ladder (4 November 2026).
* The legacy ladder, at its four slopes, as the legacy ladder (4 November 2026).
* The standard filters, low, high, and band pass at 12 and 24 dB, notch at 12 and 24, and the allpass, with every subtype, as the SXT filter (4 November 2026).
* The OB-Xd 12 dB, OB-Xd 24 dB, and Xpander filters, from sst-filters' OBXDFilter.h, in the filter category (4 November 2026).
* The cutoff warp and resonance warp filters, from sst-filters' CutoffWarp.h and ResonanceWarp.h, in the filter category (4 November 2026).
* The tri-pole filter, from sst-filters' TriPoleFilter.h, in the filter category (4 November 2026).
* The fast SVF and cascade SVF filters, from sst-filters' CytomicSVFQuadForm.h and CytomicSVFCascadeQuadForm.h, in the filter category (4 November 2026). The cascade is in sst-filters but not yet in Surge XT's own filter menu, so no Surge preset names it.
* The LFO, as the SXT LFO: its ten shapes (the formula shape silent, Lua not being ported), deforms, trigger modes, envelope, step sequencer, and Surge's own MSEG, as a voice or scene LFO (4 November 2026).
* The Window oscillator, as the SXT window oscillator, in Surge's integer arithmetic with Surge's own window table (4 November 2026).
* The Modern oscillator, as the SXT modern oscillator (4 November 2026).
* The Alias oscillator, as the SXT alias oscillator; of its memory waves, Alias Mem (its own output) and Step Seq Mem (untouched step sequencers) are carried over, Osc, Scene, and DAW Chunk Mem play as Alias Mem, and Audio In reads an input a block late (4 November 2026).
* The MS Tool, as the SXT mid-side tool (4 November 2026).
* The Frequency Shifter, as the SXT frequency shifter (4 November 2026).
* The Ring Modulator, as the SXT ring modulator, its Audio In carrier a carrier input on the module (4 November 2026).
* Not ported: the Audio Input effect, which brings the host's sidechain into the effect chain; a sidechain is another design in CalmSynth.
* Tape, Jatin Chowdhury's, with its hysteresis, loss, and degrade, as the SXT tape; and CHOW as the SXT chow, from Surge's chowdsp effects (4 November 2026).
* The Resonator effect, from ResonatorEffect.cpp, as the SXT resonator in the Surge XT category (4 November 2026).
* The Combulator effect, from CombulatorEffect.cpp, as the SXT combulator in the Surge XT category (4 November 2026).
* The Vocoder, as the SXT vocoder, its modulator an audio input of the module where Surge takes its own audio input (4 November 2026).
* The Convolution, as the SXT convolution, its response loaded as the convolver's is and convolved by CalmSynth's own convolver (4 November 2026).
* The Dual Delay, as the SXT delay, with what Surge's effects share (dsp/src/surge/fx_modulated.rs) (4 November 2026).
* The chorus, as the SXT chorus (4 November 2026).
* The flanger, as the SXT flanger (4 November 2026).
* The phaser, as the SXT phaser (4 November 2026).
* The rotary speaker, as the SXT rotary speaker (4 November 2026).
* The Floaty Delay, as the SXT floaty delay (4 November 2026).
* The Ensemble, as the SXT ensemble, on chowdsp's bucket-brigade model (4 November 2026).
* The EQ and Graphic EQ, as the SXT EQ and SXT graphic EQ (4 November 2026).
* The Conditioner, as the SXT conditioner (4 November 2026).
* The Distortion, every model, as the SXT distortion (4 November 2026).
* The WaveShaper effect, every shape, as the SXT waveshaper effect (4 November 2026).
* The Exciter, as the SXT exciter (4 November 2026).
* The Neuron, as the SXT neuron (4 November 2026).
* The Treemonster, as the SXT treemonster (4 November 2026).
* Bonsai, as the SXT bonsai (4 November 2026).
* The scene's ring modulators (ring 1x2 and 2x3, every combinator mode), as the SXT combinator (4 November 2026).
* The scene's noise (legacy and tilt, mono and stereo), as the SXT noise (4 November 2026).
* The scene's low cut (one to four high passes at Q 0.4), as the SXT low cut (4 November 2026).
* The scene and master hard clips (at +18 or 0 dBFS), as the SXT hard clip (4 November 2026).
* The filter block, as the SXT filter block: filter 1, the waveshaper, and filter 2 in all eight configurations with the balance, the feedback, the amp's gain, and the scene's volume, pan, and width, every filter type held by one per-voice unit (dsp/src/surge/filter_types.rs) that the filter modules now share, and the K35 and diode ladder ported again as Surge's scene runs them (4 November 2026).
* The import, `calmsynth import` of a Surge XT preset: each scene a flow of its own voices with its oscillators through filter block in a flow at twice the rate, every effect, every routing through its parameter's conversion (docs/cli/import-surge.md, sections 2 and 3) (4 November 2026).

## 5. Notes for the import

Each port's header says how its ports map to Surge's parameter units; these are what the ports found that the import must also know:

* Surge's extended ranges are not modelled (Rory, 4 November 2026: ranges are irritating and not useful in CalmSynth): each port's input takes the whole natural value, and the import multiplies a stored value by the parameter's extension. An oscillator's pitch, for one, is 7 semitones either way, 84 extended.
* A parameter's extend flag (extend_range in the XML) changes its mapping: Surge's Init patch has the sine's feedback and FM3's ratios extended, so a stored 0.1 shows as 40 percent. Read every parameter's extend and absolute flags, not only its value.
* FM3's ratios, extended: above 16, ratio = (v - 16) 31 / 16 + 1; below, 1 / ((16 - v) 31 / 16 + 1). Absolute: hertz = 8.1758 2^(n / 12), n = 69 + 69 (v - 16) / 16.
* FM2's ratios are settings in the port, as Surge never modulates them.
* The S&H noise's economy setting is off for patches older than revision 31.
* The String oscillator's decays: a stored v is v where not extended and 2 v - 1 where extended. Its string 2 detune is cents (100 v, 1200 v extended), or hertz where absolute (16 v, 192 v extended). Its oversampling and interpolation are the deform bits of Exciter Level (os_onex 2, os_twox 4; interp_zoh 8, lin 16, sinc 32), and its stiffness filter those of Stiffness (fixed 64, key track 128, compensate 256); patches of revision 18 and before are 1x sinc with a fixed filter, and their decays never extended. Its Scene A exciter (15) has nothing to map to.
* The Twist oscillator's harmonics, timbre, morph and aux mix are Plaits' 0 to 1, a stored v being (v + 1) / 2; LPG response and decay are as stored. Its Engine is param 0 (0 to 15), and its LPG is on where LPG Response (param 5) is not deactivated. Aux Mix extended is the port's aux mode "pan", which changes what the control does rather than its range. Its FM routed setting is on where the scene's FM routing reaches the oscillator.
* Patches of revision 25 and before play the wavetable oscillator's legacy morph.
* The SXT waveshaper's smoothing is on for the filter configurations Serial 1 to 3, Parallel, and Ring, and off for Stereo and Wide; an oscillator's wide setting is on only in Wide.
* The SXT classic oscillator's held saw carries a DC offset of about 0.14 percent of its peak, against Surge's 0.03 (4 November 2026, Init Saw at C4): about 72 dB down, heard only through the frequency shifter or ring modulator, where Surge's scene low cut would remove it. Not chased.
* The EQ's and Graphic EQ's deactivated bands are their band switch settings off; frequencies are hertz, 440 * 2^(v / 12).
* Surge's effects come with the values of their Init snapshots in resources/surge-shared/configuration.xml, not their parameters' own defaults (the conditioner's width is 100%, its threshold -6 dB); the ports rest there. A stored effect has every value, so the import reads them.
* surge-host's render-init, setting an effect's type by CLAP, leaves the effect's other parameters at 0 rather than its Init snapshot (a Distortion's high cuts at 440 Hz): set every parameter that matters when comparing.
* The WaveShaper effect's drive and gain are in its own dB: drive 2^(3 v / 18), gain 2^(v / 18); the ports take Surge's number as it is.
* The Exciter's attack is 2^(log2(100) v) ms and its release 10 times that of its v; the ports take seconds.
* The Neuron's rate is 2^v Hz; deactivated, the LFO stands at the phase (v + 8) / 18 (the LFO runs setting off). Its drive acts only from 0 to 1 dB, as in Surge.
* The Treemonster's parameters 2 and 3 are its high pass and low pass, though Surge labels them High Cut and Low Cut; its width, a percentage, is taken as dB.
* Bonsai's bass boost is extendable to three times (-72 to 72 dB) and its deform type is the bass routing (0 stereo, 1 mono); in mono Surge adds the boost to the left only, and the port keeps it. Its Init snapshot's saturation type is Gentle (0), though the control's own default is Normal.
* A global effect put between a per-voice oscillator and the voice sum showed faint arcs below the fundamental where the same effect after the voice sum did not, its DSP measuring clean alone (the EQ and tone port, 4 November 2026): to be looked at in the engine.
* The SXT filter block's two inputs are DL and DR: a source routed to both filters goes to both, but in Serial 1 to 3 to filter 1 alone, as Surge's routefilter has it. Its gain is Surge's in-loop Gain, db_to_linear(VCA Gain + Velocity > VCA Gain times (1 - velocity)) times the amp envelope; its volume is amp_to_linear(Volume) = v^3, after the loop. Surge's 0.5 on the volume is undone by its halfband's gain of 2, so the block has neither. Feedback is v, or 4 v extended; drive v dB, or 2 v extended. A filter type goes to the type setting at menu_place(type) (filter_types.rs, Surge's menu order), its subtype to the subtype setting of the same number. Surge's scene hands its filters no extra control, so a Fast SVF bell or shelf in a scene plays at an amplitude of 0 (the bell held at 0.001): the low shelf is a high pass and the high shelf a low pass there, in Surge and in the block alike.
* surge-host's render-init matches a subtype by its shown name across every type's list, so a name two types share ("12 dB") may set another index: give a subtype raw, (index + 0.1) / 15.

## 6. The import's structure

Agreed 4 November 2026 (Claude, from Surge's SurgeVoice.cpp, QuadFilterChain.cpp, and SurgeSynthesizer.cpp). A Surge voice runs at twice the host's rate from its oscillators to its filter block's output, its controls taken once a block of 32 and modulated by adding each routing's depth times its source to the parameter's normalised value. A scene of an imported patch is built so:

* **Oscillators:** the SXT oscillator of each slot's type, per voice, keytracked or held at Surge's keytrack root, FM between them as the scene's FM routing says (2 > 1, 3 > 2 > 1, 2 and 3 > 1) through each oscillator's FM input at the scene's FM depth.
* **Ring modulators and noise:** the SXT combinator (Surge's all_ring_modes_block, its modes from CXOR.h) for ring 1x2 and 2x3, and the SXT noise (legacy and tilt noise, mono or stereo).
* **The mixer:** each source's level, mute, solo, and route (filter 1, both, filter 2) as gains into the filter block's two inputs, then the pre-filter gain.
* **The SXT filter block:** filter 1, the waveshaper, and filter 2 at twice the rate in Surge's eight configurations (Serial 1 to 3, Dual 1 and 2, Stereo, Ring, Wide), the filter balance, the feedback through its soft clip, and the amp's gain (scene volume and velocity sensitivity times the amp envelope) inside the loop, then the scene's pan and width; one module, as the feedback runs a sample at a time at twice the rate and cannot be made of separate modules. Each filter's cutoff in semitones from 440 takes the filter envelope's amount and the keytrack by modulation.
* **After the voices:** the voice sum; the scene's low cut (Surge's high passes at Q 0.4, one to four by the slope); the clip at +18 dBFS; the scene's four insert effects; the sends to the four send effects and their returns; the four global effects; the master volume.
* **Modulators:** the SXT envelope for the amp and filter envelopes, the SXT LFO for each voice and scene LFO used, the note's outputs for velocity, keytrack, aftertouch, the wheels, and the random and alternate sources, a macro for each custom controller.

The oscillators reach the filter block at the host's rate, each brought down and raised again (the halfbands passing everything below 20 kHz); what this loses, content between the host's half rate and twice it reaching the filter block's nonlinearities, is the one known difference of building a voice from modules.
