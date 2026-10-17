# CalmSynth - Semimodular Synth Workstation

This application is a fully accessible hybrid synthesizer, which will remind you of mainstream products like Serum and Phase Plant.

It includes wavetable, virtual-analog, sample, granular, physical modeling and arbitrary oscillator constructions. The engine is powerful and advanced enough to compete with professional mainstream choices, and in some cases CalmSynth has a high level of interoperability with them.

The wavetable oscillator deserves particular mention. It offers up to 16 unison voices with a choice of detune, blend and spread laws, nineteen phase warps (sync, formant, bend, squeeze, mirror and a drawn remap among them), ten spectral warps from vocode to inharmonic stretch, and frame interpolation by crossfade, step, spectral morph or harmonic sweep, at audio rate if you wish. Its tables are written by formula, harmonic by harmonic, resampled from the patch itself, or loaded from Serum and Surge.

The design aims to meet the complex and unique requirements of any music producer or sound designer. Connect modules together via accessible drag-and-drop, navigate the topology of your patch with effortless fluency thanks to optimized multi-letter typeahead, or quickly deconstruct patches you've found with automatic signal-flow sort: modules appear in a sensible order, based on the path from the first LFO to the master bus.

CalmSynth is in Alpha.

## 1.1. Overview

* A CLAP plugin for Windows, with its interface in the CalmSynth controller, a Lightspeed program.
* Up to 64 voices, with legato, glide, and smart polyphonic glide.
* Any output modulates any parameter, at audio rate, feedback included.
* Oscillators, kits, filters, distortion, effects, mixing, modulators, logic, and note sources: arpeggiator, step sequencer and polyphonic sequencer.
* Physical modeling: exciters, resonators and bodies, assembled freely.
* A wavetable editor, with harmonic and formula editing. An MSEG with drawn curves, formulae and a release section.
* Flows: the Minimoog, DX7, Juno-106, Prophet-5, MS-20, TB-303, OB-Xa, Jupiter-8, CS-80, ARP Odyssey and SH-101, each played from its own panel.
* Serum 1 presets and DX7 sysex, imported.
* Randomize, with pins.
* A factory library of over six hundred patches, with tutorials that build them.
* A command line, for rendering, measuring and scripting patches.

## 1.2. This book

Chapters 2 to 11 are the manual. The module reference, the tutorials and the statistics are generated from CalmSynth and its factory library each time the book is built, so they match the release they were built from.

## 1.3. Note to sighted users

CalmSynth is not usable from a GUI. I am blind and unable to add this functionality, and you have other options if you want a plugin like this. For free alternatives, try Surge XT, VCV Rack (likely the closest relative to CalmSynth) and Vital.
