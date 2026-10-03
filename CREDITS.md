# Credits

CalmSynth is licensed under GPL-3.0-only; the text is in `LICENSE`. Most of it is Rory Michie's, written with Claude. Some of it is ported from, or follows the code of, two GPL synthesizers. Both are released under GPL-3.0-or-later, which CalmSynth takes at version 3. This file says which parts, as GPL-3 section 5 asks of a modified work. Every file named here has been changed from its source: translated from C++ into Rust, run one channel at a time where the source runs several voices at once in SIMD, and reshaped to CalmSynth's modules. Each file's own header comment names what it follows, and its git history dates the changes, from 28 September 2026 on.

# 1. Surge XT

Copyright 2018 onwards, various authors, as described in the GitHub transaction log of github.com/surge-synthesizer/surge. Surge was a commercial product from 2004 to 2018, copyright Claes Johanson at Vember Audio, and was made open source in September 2018. Its filters are in sst-filters (github.com/surge-synthesizer/sst-filters, copyright 2019 onwards, various authors, GPL-3.0-or-later), and its fast maths in sst-basic-blocks (github.com/surge-synthesizer/sst-basic-blocks).

* `dsp/src/analog.rs`: the Korg 35 (MS-20) and the TB-303 diode ladder, ported from sst-filters, with its clamped Padé tanh. `engine/src/modules/filter.rs` runs them as modules.
* `dsp/src/oversample.rs`: the halfband filters, Laurent de Soras's polyphase IIR as sst-filters' HalfRateFilter has it, with Surge's steep order-12 coefficients.
* `dsp/src/svf.rs` and `dsp/src/ladder.rs`: the rational tan and tanh of sst-basic-blocks.
* `dsp/src/eq.rs`: the bell and shelves of Andrew Simper's "Linear trap SVF" notes, as sst-filters' CytomicSVF has them.
* `dsp/src/files.rs`: reading wavetables from WAV and .wt files, following Surge's reader (src/common/WAVFileSupport.cpp and SurgeStorage::load_wt_wt).

# 2. Vital

Copyright 2013-2019 Matt Tytel; github.com/mtytel/vital.

* `dsp/src/warp.rs`: the phase distortions of Vital's wavetable oscillator (src/synthesis/producers/synth_oscillator.cpp).
* `dsp/src/spectral.rs`: its spectral morphs.
* `engine/src/modules/wavetable.rs` and `engine/src/modules/sampler.rs`: its unison - the detune curve, the equal-power blend, and the stereo spread.

# 3. Descriptions

`reference/vital-oscillator.md` and `reference/ladder-filters.md` describe what Vital's and Surge's code does, read from their source, with short excerpts of it.
