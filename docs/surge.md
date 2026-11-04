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
* Airwindows' effects, each its own kind in the airwindows category with a branch for each of Surge's groups, run as Surge's AirWindowsEffect runs them (dsp/src/airwindows/, engine/src/modules/airwindows/): all 75 effects of Surge's registry, its NoOps aside. Each was checked against Surge XT itself on the same input; those without randomness match to about 120 dB or more below Surge's level, and those that draw on C's rand() while they play (Surge seeds it from the clock, so Surge differs from itself run to run) by their spectrograms (4 November 2026).
* Every waveshaper of sst-waveshapers (dsp/src/surge/waveshapers.rs, where Surge's WaveShaper and Distortion effects can reuse them), and Surge's scene waveshaper as the SXT waveshaper, in distortion (4 November 2026).
