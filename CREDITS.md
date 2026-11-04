# Credits

CalmSynth is licensed under GPL-3.0-only; the text is in `LICENSE`. Most of it is Rory Michie's, written with Claude. Some of it is ported from, or follows the code of, two GPL synthesizers and two GPL plugins, all released under GPL-3.0-or-later, which CalmSynth takes at version 3; from Mutable Instruments' Clouds, under the MIT licence, which allows its use in a GPL work so long as its notice is kept, as section 4 keeps it; and from Dexed, GPL-3.0-or-later, and the msfa engine within it, under the Apache License 2.0, which is compatible with GPL-3 so long as its notice is kept and changes are said, as section 5 does. This file says which parts, as GPL-3 section 5 asks of a modified work. Every file named here has been changed from its source: translated from C++ into Rust, run one channel at a time where the source runs several voices at once in SIMD, and reshaped to CalmSynth's modules. Each file's own header comment names what it follows, and its git history dates the changes, from 28 September 2026 on.

# 1. Surge XT

Copyright 2018 onwards, various authors, as described in the GitHub transaction log of github.com/surge-synthesizer/surge. Surge was a commercial product from 2004 to 2018, copyright Claes Johanson at Vember Audio, and was made open source in September 2018. Its filters are in sst-filters (github.com/surge-synthesizer/sst-filters, copyright 2019 onwards, various authors, GPL-3.0-or-later), its fast maths in sst-basic-blocks (github.com/surge-synthesizer/sst-basic-blocks), and its effects in sst-effects (github.com/surge-synthesizer/sst-effects, copyright 2018 onwards, various authors, GPL-3.0-or-later). Its spring reverb is Jatin Chowdhury's (ChowDSP), in Surge's own repository.

* `dsp/src/analog.rs`: the Korg 35 (MS-20) and the TB-303 diode ladder, ported from sst-filters, with its clamped Padé tanh. `engine/src/modules/filters/korg_35.rs` and `engine/src/modules/filters/diode_ladder.rs` run them as modules.
* `dsp/src/oversample.rs`: the halfband filters, Laurent de Soras's polyphase IIR as sst-filters' HalfRateFilter has it, with Surge's steep order-12 coefficients.
* `dsp/src/svf.rs` and `dsp/src/ladder.rs`: the rational tan and tanh of sst-basic-blocks.
* `dsp/src/eq.rs`: the bell and shelves of Andrew Simper's "Linear trap SVF" notes, as sst-filters' CytomicSVF has them.
* `dsp/src/reverb1.rs`: Reverb 1, from sst-effects' Reverb1.h: its sixteen lines and their four room shapes' lengths, its Householder feedback and damping, its pans, and sst-filters' high pass, LP2B low pass, and Orfanidis peaking band it is filtered by (BiquadFilter.h). Ported 5 October 2026.
* `dsp/src/reverb2.rs`: Reverb 2, from sst-effects' Reverb2.h: its input and loop allpasses, damping, swinging delays and taps, all their lengths and gains, and the quadrature sine of sst-basic-blocks that swings them. Ported 5 October 2026.
* `dsp/src/spring.rs`: the spring reverb, Jatin Chowdhury's, from Surge's src/common/dsp/effects/chowdsp (SpringReverbProc, SchroederAllpass, ReflectionNetwork, and the delay line, Lagrange and Thiran interpolation, and shelf of its shared folder), with sst-basic-blocks' fasttanh. Ported 5 October 2026.
* `engine/src/modules/effects/classic_reverb.rs`, `lush_reverb.rs`, and `spring_reverb.rs` run the three as modules, sharing `effects/surge.rs`.
* `dsp/src/clouds/mod.rs` and `dsp/src/clouds/util.rs`: Nimbus, from sst-effects' Nimbus.h and NimbusImpl.h: its resampling to 32 kHz in blocks of 8 and the mapping of its controls; and sst-basic-blocks' Lanczos resampler. `engine/src/modules/effects/nimbus.rs` runs it as a module. Ported 5 October 2026.
* `dsp/src/files.rs`: reading wavetables from WAV and .wt files, following Surge's reader (src/common/WAVFileSupport.cpp and SurgeStorage::load_wt_wt).
* `dsp/src/surge/`: what Surge's oscillators share: the windowed sinc of sst-basic-blocks' SurgeSincTableProvider (tables.rs); its lag and lipol smoothers, drift, unison spread and pans, and character filter (Lag.h, BlockInterpolators.h, OscillatorDriftUnisonCharacter.h; common.rs); and its pitch in notes (SurgeStorage::note_to_pitch; mod.rs). Ported 4 November 2026.
* `dsp/src/surge/classic.rs`: the Classic oscillator, from src/common/dsp/oscillators/ClassicOscillator.cpp: its four-impulse cycle, its convolution of each impulse into the buffer ahead, its random start, sync, unison, and leaky integrator. `engine/src/modules/surge/classic.rs` runs it as the SXT classic oscillator. Ported 4 November 2026.
* `dsp/src/surge/table.rs`: a wavetable as Surge keeps it, from src/common/dsp/Wavetable.cpp (`BuildWT`, `MipMapWT`, and its halfband `hrfilter`). Ported 4 November 2026.
* `dsp/src/surge/wavetable.rs`: the Wavetable oscillator, from src/common/dsp/oscillators/WavetableOscillator.cpp: its steps, mipmap choice, continuous and legacy morph, skews, saturation, formant, unison, and leaky integrator. `engine/src/modules/surge/wavetable.rs` runs it as the SXT wavetable oscillator. Ported 4 November 2026.
* `dsp/src/surge/envelope.rs`: the envelope, from src/common/dsp/modulators/ADSRModulationSource.h: its digital stages and curves, its analog mode, and its frozen release. `engine/src/modules/surge/envelope.rs` runs it as the SXT envelope. Ported 4 November 2026.
* `dsp/src/surge/waveshapers.rs`: every waveshaper of the Surge Synth Team's sst-waveshapers (include/sst/waveshapers/: Saturators.h, Effects.h, Harmonics.h, Rectifiers.h, Wavefolders.h, Fuzzes.h, Trigonometrics.h, ADAA.h, DCBlocker.h, WaveshaperLUT.h, WaveshaperTables.h): the 45 shapes from Off to Sine Fold, their tables, antiderivative steps, and DC blockers. `dsp/src/surge/scene_waveshaper.rs`: the scene waveshaper as a voice runs it, from src/common/dsp/QuadFilterChain.cpp and SurgeVoice.cpp (its smoothing, the drive's slide across a block, init at each block). `engine/src/modules/surge/waveshaper.rs` runs it as the SXT waveshaper. Ported 4 November 2026.

# 2. Vital

Copyright 2013-2019 Matt Tytel; github.com/mtytel/vital.

* `dsp/src/warp.rs`: the phase distortions of Vital's wavetable oscillator (src/synthesis/producers/synth_oscillator.cpp).
* `dsp/src/spectral.rs`: its spectral morphs.
* `engine/src/modules/oscillators/wavetable.rs` and `engine/src/modules/oscillators/sampler.rs`: its unison - the detune curve, the equal-power blend, and the stereo spread.

# 3. NIH-plug's plugins

Copyright 2021-2024 Robbert van der Helm; github.com/robbert-vdh/nih-plug. The framework is ISC; the plugins in its plugins folder are GPL-3.0-or-later, each by its own Cargo.toml and COPYING. Ported 4 October 2026.

* `dsp/src/spectral_compressor.rs` and `engine/src/modules/effects/spectral_compressor.rs`: Spectral Compressor (plugins/spectral_compressor), its compressor bank, threshold curve, ratio rolloff, sidechain modes and channel link, and the settling of its levels after a reset; the short-time transform is CalmSynth's own.
* `engine/src/modules/effects/buffer_glitch.rs`: Buffr Glitch (plugins/buffr_glitch), its catch of a period, crossfade, and envelope.

# 4. Mutable Instruments' Clouds

Copyright 2014 Emilie Gillet; github.com/pichenettes/eurorack, as Surge's fork of it (github.com/surge-synthesizer/eurorack) builds it for Nimbus, with stmlib (github.com/pichenettes/stmlib), copyright 2012 onwards Emilie Gillet. Both are under the MIT licence, whose notice is this: "Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions: The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE." Ported 5 October 2026.

* `dsp/src/clouds/processor.rs`: the granular processor (clouds/dsp/granular_processor.cc) and its sample-rate converter by 2, with the 45-point filter of clouds/resources.cc.
* `dsp/src/clouds/buffer.rs`: the recording buffer (audio_buffer.h, mu_law.h).
* `dsp/src/clouds/granular.rs`: the grains and the granular player (grain.h, granular_sample_player.h).
* `dsp/src/clouds/wsola.rs`: the WSOLA player, its windows, and the correlator (wsola_sample_player.h, window.h, correlator.cc).
* `dsp/src/clouds/looping.rs`: the looping delay (looping_sample_player.h).
* `dsp/src/clouds/fx.rs`: the effects engine, reverb, diffuser, and pitch shifter (clouds/dsp/fx).
* `dsp/src/clouds/pvoc.rs`: the phase vocoder, its STFT, and its frame transformation (clouds/dsp/pvoc).
* `dsp/src/clouds/util.rs`: Clouds' lookup tables, worked out from clouds/resources/lookup_tables.py; and stmlib's state-variable filter, cosine oscillator, random numbers, soft limiter, semitone tables, Carmack's inverse square root, and fast_atan2r with its table.

# 5. Dexed and msfa

Dexed: copyright 2013-2025 Pascal Gauthier; github.com/asb2m10/dexed, GPL-3.0-or-later. Its engine, msfa (source/msfa): copyright 2012-2013 Google Inc. and 2016-2025 Pascal Gauthier, under the Apache License 2.0 (apache.org/licenses/LICENSE-2.0), whose notice is this: "Licensed under the Apache License, Version 2.0 (the "License"); you may not use this file except in compliance with the License. Unless required by applicable law or agreed to in writing, software distributed under the License is distributed on an "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied. See the License for the specific language governing permissions and limitations under the License." The changes: translated from C++ into Rust; the LFO's speed and delay read every block from the module's inputs; an envelope taking new rates and levels while it runs; the operators' sines and gains in floating point where msfa's and the Mark I core's are fixed point. Ported 13 October 2026.

* `engine/src/modules/kits/dx7.rs`: the DX7's laws, from msfa's env.cc (the envelope, its held segments and the jump at its attack), pitchenv.cc (the pitch envelope), lfo.cc (the LFO, its waves, and its delay), dx7note.cc (output level, velocity, keyboard level and rate scaling, the coarse, fine, fixed, and detune laws, the pitch and amplitude modulations, and the sensitivities), fm_core.cc (the 32 algorithms' buses), and sin.cc (the LFO's sine table); and from Dexed's Mark I core (source/engine/EngineMkI.cpp) its attenuation, its silence, its feedback of algorithms 4, 6, and 32, and for the kit's grit its logarithmic sine and exponential tables, mkiSin, and the stepping of its attenuation; and from Dexed's PluginProcessor.cpp the 16-bit output of a voice. `engine/src/modules/kits/classic_fm.rs` runs them as the classic FM kit's DX7 laws, in Dx7Note::compute's order, and `engine/src/modules/modulators/dx7_lfo.rs` the DX7 LFO as a module.
* `dx7/src/lib.rs`: the unpacking of a bank's packed voices, as Dexed's source/core/Cartridge.cpp does it.

# 6. Descriptions

`reference/vital-oscillator.md` and `reference/ladder-filters.md` describe what Vital's and Surge's code does, read from their source, with short excerpts of it.

# 7. Airwindows

Copyright Chris Johnson (Airwindows); github.com/airwindows/airwindows, as Surge XT carries his plugins in libs/airwindows (github.com/surge-synthesizer/surge). They are under the MIT licence, which allows their use in a GPL work so long as its notice is kept, whose notice is this: "Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions: The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE." Each plugin is translated from C++ into Rust, its processing split around its loop over the samples so that it is run a sample at a time, its random state seeded the same every time; its header, Foo.h, its parameters, Foo.cpp, and its processing, FooProc.cpp, are one file here, and they are run as Surge's AirWindowsEffect runs them, as the first file below has it. Ported 4 November 2026.

* `dsp/src/airwindows/mod.rs`: how Surge runs an Airwindows plugin, its parameters smoothed and handed it every 4 samples (Surge's src/common/dsp/effects/airwindows/AirWindowsEffect.cpp, GPL-3.0-or-later), and the list of the plugins with their names, groups, and order as Surge's registry has them (libs/airwindows/src/AirWinBaseClass_pluginRegistry.cpp).
* `dsp/src/airwindows/common.rs`: what the plugins share: their random state and its seeding, their floating-point dither, and their `overallscale`.
* `dsp/src/airwindows/galactic.rs`: Galactic (Galactic.h, Galactic.cpp, GalacticProc.cpp).
* `dsp/src/airwindows/mojo.rs`: Mojo (Mojo.h, Mojo.cpp, MojoProc.cpp).
