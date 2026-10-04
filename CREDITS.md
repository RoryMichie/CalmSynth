# Credits

CalmSynth is licensed under GPL-3.0-only; the text is in `LICENSE`. Most of it is Rory Michie's, written with Claude. Some of it is ported from, or follows the code of, two GPL synthesizers and two GPL plugins. All are released under GPL-3.0-or-later, which CalmSynth takes at version 3. This file says which parts, as GPL-3 section 5 asks of a modified work. Every file named here has been changed from its source: translated from C++ into Rust, run one channel at a time where the source runs several voices at once in SIMD, and reshaped to CalmSynth's modules. Each file's own header comment names what it follows, and its git history dates the changes, from 28 September 2026 on.

# 1. Surge XT

Copyright 2018 onwards, various authors, as described in the GitHub transaction log of github.com/surge-synthesizer/surge. Surge was a commercial product from 2004 to 2018, copyright Claes Johanson at Vember Audio, and was made open source in September 2018. Its filters are in sst-filters (github.com/surge-synthesizer/sst-filters, copyright 2019 onwards, various authors, GPL-3.0-or-later), its fast maths in sst-basic-blocks (github.com/surge-synthesizer/sst-basic-blocks), and its effects in sst-effects (github.com/surge-synthesizer/sst-effects, copyright 2018 onwards, various authors, GPL-3.0-or-later). Its spring reverb is Jatin Chowdhury's (ChowDSP), in Surge's own repository.

* `dsp/src/analog.rs`: the Korg 35 (MS-20) and the TB-303 diode ladder, ported from sst-filters, with its clamped Padé tanh. `engine/src/modules/filter.rs` runs them as modules.
* `dsp/src/oversample.rs`: the halfband filters, Laurent de Soras's polyphase IIR as sst-filters' HalfRateFilter has it, with Surge's steep order-12 coefficients.
* `dsp/src/svf.rs` and `dsp/src/ladder.rs`: the rational tan and tanh of sst-basic-blocks.
* `dsp/src/eq.rs`: the bell and shelves of Andrew Simper's "Linear trap SVF" notes, as sst-filters' CytomicSVF has them.
* `dsp/src/reverb1.rs`: Reverb 1, from sst-effects' Reverb1.h: its sixteen lines and their four room shapes' lengths, its Householder feedback and damping, its pans, and sst-filters' high pass, LP2B low pass, and Orfanidis peaking band it is filtered by (BiquadFilter.h). Ported 5 October 2026.
* `dsp/src/reverb2.rs`: Reverb 2, from sst-effects' Reverb2.h: its input and loop allpasses, damping, swinging delays and taps, all their lengths and gains, and the quadrature sine of sst-basic-blocks that swings them. Ported 5 October 2026.
* `dsp/src/spring.rs`: the spring reverb, Jatin Chowdhury's, from Surge's src/common/dsp/effects/chowdsp (SpringReverbProc, SchroederAllpass, ReflectionNetwork, and the delay line, Lagrange and Thiran interpolation, and shelf of its shared folder), with sst-basic-blocks' fasttanh. Ported 5 October 2026.
* `engine/src/modules/surge_reverbs.rs` runs the three as modules.
* `dsp/src/files.rs`: reading wavetables from WAV and .wt files, following Surge's reader (src/common/WAVFileSupport.cpp and SurgeStorage::load_wt_wt).

# 2. Vital

Copyright 2013-2019 Matt Tytel; github.com/mtytel/vital.

* `dsp/src/warp.rs`: the phase distortions of Vital's wavetable oscillator (src/synthesis/producers/synth_oscillator.cpp).
* `dsp/src/spectral.rs`: its spectral morphs.
* `engine/src/modules/wavetable.rs` and `engine/src/modules/sampler.rs`: its unison - the detune curve, the equal-power blend, and the stereo spread.

# 3. NIH-plug's plugins

Copyright 2021-2024 Robbert van der Helm; github.com/robbert-vdh/nih-plug. The framework is ISC; the plugins in its plugins folder are GPL-3.0-or-later, each by its own Cargo.toml and COPYING. Ported 4 October 2026.

* `dsp/src/spectral_compressor.rs` and `engine/src/modules/spectral.rs`: Spectral Compressor (plugins/spectral_compressor), its compressor bank, threshold curve, ratio rolloff, sidechain modes and channel link, and the settling of its levels after a reset; the short-time transform is CalmSynth's own.
* `engine/src/modules/glitch.rs`: Buffr Glitch (plugins/buffr_glitch), its catch of a period, crossfade, and envelope.

# 4. Descriptions

`reference/vital-oscillator.md` and `reference/ladder-filters.md` describe what Vital's and Surge's code does, read from their source, with short excerpts of it.
