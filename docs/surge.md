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

Built once the ports are: a Surge .fxp is a wrapper round plain XML, each parameter in its own units, modulation routings inside the parameter they reach, and any wavetables after the XML. Patches span revisions 4 to 31, and SurgePatch.cpp's 25 upgrades for older revisions are to be repeated. Modulation depths are in Surge's normalised units, so its table of each parameter's range is needed. Surge XT is installed here as a CLAP, so a small host renders references as serum-host does for Serum. The scene (two scenes, split and dual modes, FM routing, ring modulators, noise, filter configurations, feedback, waveshaper) is built of flows, as the Serum import builds its voice.

## 4. Done

* The Surge XT category, and what the oscillators share (dsp/src/surge/: the sinc table, smoothers, drift, unison, character, pitch).
* The Classic oscillator, as the SXT classic oscillator (4 November 2026).
* The Wavetable oscillator, as the SXT wavetable oscillator, its table read at the frame length of the file it came from, which CalmSynth's wavetables now keep (4 November 2026).
* The envelope, as the SXT envelope, digital and analog (4 November 2026).
* Every waveshaper of sst-waveshapers (dsp/src/surge/waveshapers.rs, where Surge's WaveShaper and Distortion effects can reuse them), and Surge's scene waveshaper as the SXT waveshaper, in distortion (4 November 2026).
* The Sine oscillator, as the SXT sine oscillator (4 November 2026).
* The FM2 and FM3 oscillators, as the SXT FM2 and FM3 oscillators (4 November 2026).
* The S&H Noise oscillator, as the SXT S&H noise oscillator (4 November 2026).
* The sample and hold, as the SXT sample and hold (4 November 2026).
* Comb + and comb -, half and all wet, as the SXT comb (4 November 2026).
* The vintage ladder, its three models with and without gain compensation, as the vintage ladder (4 November 2026).
* The legacy ladder, at its four slopes, as the legacy ladder (4 November 2026).
* The standard filters, low, high, and band pass at 12 and 24 dB, notch at 12 and 24, and the allpass, with every subtype, as the SXT filter (4 November 2026).
* The EQ and Graphic EQ, as the SXT EQ and SXT graphic EQ (4 November 2026).
* The Conditioner, as the SXT conditioner (4 November 2026).
* The Distortion, every model, as the SXT distortion (4 November 2026).
* The WaveShaper effect, every shape, as the SXT waveshaper effect (4 November 2026).
* The Exciter, as the SXT exciter (4 November 2026).
* The Neuron, as the SXT neuron (4 November 2026).
* The Treemonster, as the SXT treemonster (4 November 2026).

## 5. Notes for the import

Each port's header says how its ports map to Surge's parameter units; these are what the ports found that the import must also know:

* Surge's extended ranges are not modelled (Rory, 4 November 2026: ranges are irritating and not useful in CalmSynth): each port's input takes the whole natural value, and the import multiplies a stored value by the parameter's extension. An oscillator's pitch, for one, is 7 semitones either way, 84 extended.
* A parameter's extend flag (extend_range in the XML) changes its mapping: Surge's Init patch has the sine's feedback and FM3's ratios extended, so a stored 0.1 shows as 40 percent. Read every parameter's extend and absolute flags, not only its value.
* FM3's ratios, extended: above 16, ratio = (v - 16) 31 / 16 + 1; below, 1 / ((16 - v) 31 / 16 + 1). Absolute: hertz = 8.1758 2^(n / 12), n = 69 + 69 (v - 16) / 16.
* FM2's ratios are settings in the port, as Surge never modulates them.
* The S&H noise's economy setting is off for patches older than revision 31.
* Patches of revision 25 and before play the wavetable oscillator's legacy morph.
* The SXT waveshaper's smoothing is on for the filter configurations Serial 1 to 3, Parallel, and Ring, and off for Stereo and Wide; an oscillator's wide setting is on only in Wide.
* The EQ's and Graphic EQ's deactivated bands are their band switch settings off; frequencies are hertz, 440 * 2^(v / 12).
* Surge's effects come with the values of their Init snapshots in resources/surge-shared/configuration.xml, not their parameters' own defaults (the conditioner's width is 100%, its threshold -6 dB); the ports rest there. A stored effect has every value, so the import reads them.
* surge-host's render-init, setting an effect's type by CLAP, leaves the effect's other parameters at 0 rather than its Init snapshot (a Distortion's high cuts at 440 Hz): set every parameter that matters when comparing.
* The WaveShaper effect's drive and gain are in its own dB: drive 2^(3 v / 18), gain 2^(v / 18); the ports take Surge's number as it is.
* The Exciter's attack is 2^(log2(100) v) ms and its release 10 times that of its v; the ports take seconds.
* The Neuron's rate is 2^v Hz; deactivated, the LFO stands at the phase (v + 8) / 18 (the LFO runs setting off). Its drive acts only from 0 to 1 dB, as in Surge.
* The Treemonster's parameters 2 and 3 are its high pass and low pass, though Surge labels them High Cut and Low Cut; its width, a percentage, is taken as dB.
