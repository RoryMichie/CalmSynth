//! The plate reverb: Serum's reverb in its Plate mode, as its code builds it
//! (reference/serum-reverb.md, section 3), the arithmetic in calmsynth_dsp::plate: each side
//! through a high shelf and a low shelf, three allpasses whose lengths a slow LFO sweeps, and a
//! short line back into the other side's input, so the two sides ring through each other. Its
//! voicing is global. The Serum import makes Serum's reverb in its Plate mode with it. A new one is
//! a small, bright plate at a quarter wet. Its short name is "plate".
//!
//! The allpasses' lengths are milliseconds at any rate. The long lines are Serum's: handed
//! milliseconds, read as samples at 44.1 kHz, so a few milliseconds long, scaled by the rate here
//! so the plate sounds the same at any rate; the loop's gain is worked out from the same number,
//! so the loop decays faster than the decay says, as Serum's does. The lengths glide as Serum's
//! arithmetic does, so they stop where Serum's stop, a fraction of a sample short.
//!
//! Tested in dsp/src/plate.rs: a glide stops where Serum's did, to 2e-4 ms, and where 200,000
//! steps of it from nothing do, to the bit; the first sound out is the input times -0.625^3; a
//! tail at a decay of 8 s outlasts one at 0.5 s by over 20 dB; finite at every extreme; a long
//! line read a hair behind its start reads its start rather than past its end.
//! testing/tests/kinds.rs and allocation.rs hold it to the same bits in any blocks and to
//! allocating nothing. Measured against Serum: run over Serum's own dry sound, it gives Serum's
//! wet 51 to 69 dB under it with the LFO standing; imported, 80 presets with the Plate came a
//! median of 5.5 dB heard of Serum.
//!
//! Open: Serum's LFO runs while its effects are awake and stops while they sleep after a silence,
//! so its phase at a note depends on what was played before; here it starts at 0 when the module
//! is made. With the LFO running, a comparison with serum-host is apart by where the two phases
//! stand.

use calmsynth_dsp::plate::{DEEPEST, LONGEST_SIZE, Plate, PlateSettings};

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};

/// Serum's reverb in its Plate mode (dsp/src/plate.rs): each side through two shelves and three
/// swept allpasses, and a short line back into the other side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlateReverb {
    pub size: f32,
    pub decay: f32,
    pub low_cut: f32,
    pub low_gain: f32,
    pub high_cut: f32,
    pub high_gain: f32,
    pub rate: f32,
    pub depth: f32,
    pub dry: f32,
    pub wet: f32,
}

impl PlateReverb {
    pub const AUDIO: usize = 0;
    pub const SIZE: usize = 1;
    pub const DECAY: usize = 2;
    pub const LOW_CUT: usize = 3;
    pub const LOW_GAIN: usize = 4;
    pub const HIGH_CUT: usize = 5;
    pub const HIGH_GAIN: usize = 6;
    pub const RATE: usize = 7;
    pub const DEPTH: usize = 8;
    pub const DRY: usize = 9;
    pub const WET: usize = 10;
}

impl Default for PlateReverb {
    fn default() -> Self {
        Self {
            size: 0.06,
            decay: 2.0,
            low_cut: 90.0,
            low_gain: 0.0,
            high_cut: 3_330.0,
            high_gain: -6.0,
            rate: 0.5,
            depth: 0.0005,
            dry: 1.0,
            wet: 0.25,
        }
    }
}

struct PlateVoice(Plate);

impl ModuleSpec for PlateReverb {
    fn name(&self) -> &'static str {
        "effects/serum/plate reverb"
    }

    fn short_name(&self) -> &'static str {
        "plate"
    }

    /// The size is the middle left allpass's length; the left's others are 8 and 4 semitones'
    /// worth shorter, the right's 10, 6, and 2, and the long lines 7 and 5 longer. The decay is
    /// the time to fall 60 dB in a line as long, in milliseconds, as the long line reads in
    /// samples. The shelves are of Q 0.3. The depth is how far the LFO swings each length either
    /// way.
    ///
    /// Serum's knobs k, each from 0 to 1, in these units: the size is the period of the note
    /// 30 - 60 k, 21.6 ms at 0 and 692 ms at full; the decay the period of the note -120 k,
    /// 0.122 s at 0 and 125 s at full; the low cut 90 + 270 k Hz and the high cut 3,330 - 1,000 k^2
    /// Hz, each gain -24 k^2 dB; the rate 2 k Hz (its Spin Rate) and the depth 0.002 k seconds
    /// (its Spin Depth).
    fn own_inputs(&self) -> Vec<Input> {
        let seconds = |name, rest: f32, most: f32| {
            Input::parameter(name, rest, Combines::Adds).unit("seconds").range(0.0, most.into())
        };
        vec![
            Input::audio("audio"),
            seconds("size", self.size, LONGEST_SIZE).depth(0.0, 0.05),
            seconds("decay", self.decay, 200.0).depth(0.0, 1.0),
            Input::parameter("low cut", self.low_cut, Combines::Adds).unit("Hz").range(10.0, 20_000.0),
            Input::decibels("low cut gain", self.low_gain).range(-48.0, 24.0),
            Input::parameter("high cut", self.high_cut, Combines::Adds).unit("Hz").range(10.0, 20_000.0),
            Input::decibels("high cut gain", self.high_gain).range(-48.0, 24.0),
            Input::parameter("rate", self.rate, Combines::Adds).unit("Hz").range(0.0, 20.0),
            seconds("depth", self.depth, DEEPEST).depth(0.0, 0.001),
            Input::parameter("dry", self.dry, Combines::Adds),
            Input::parameter("wet", self.wet, Combines::Adds),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<PlateVoice>::memory(voices) + voices * Plate::bytes(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || PlateVoice(Plate::new(config.sample_rate)))
    }
}

impl Voice for PlateVoice {
    /// A voice let go, or heard again after standing still, forgets its tail.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(PlateReverb::AUDIO);
        let [size, decay, low, low_gain, high, high_gain, rate, depth, dry, wet] = [
            PlateReverb::SIZE,
            PlateReverb::DECAY,
            PlateReverb::LOW_CUT,
            PlateReverb::LOW_GAIN,
            PlateReverb::HIGH_CUT,
            PlateReverb::HIGH_GAIN,
            PlateReverb::RATE,
            PlateReverb::DEPTH,
            PlateReverb::DRY,
            PlateReverb::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            let settings = PlateSettings {
                size: size[at],
                decay: decay[at],
                low_cut: low[at],
                low_gain: low_gain[at],
                high_cut: high[at],
                high_gain: high_gain[at],
                rate: rate[at],
                depth: depth[at],
            };
            let out = self.0.next(x, &settings);
            left[at] = dry[at] * x[0] + wet[at] * out[0];
            right[at] = dry[at] * x[1] + wet[at] * out[1];
        }
    }
}
