//! The hall reverb: Serum's reverb in its Hall mode, as its code builds it
//! (reference/serum-reverb.md, section 2), the arithmetic in calmsynth_dsp::hall: both sides
//! summed into a pre-delay and an allpass, a high cut and a low cut, then five combs for each side
//! with a low pass in each loop, each side's sum through six allpasses in a row, and the two sides
//! crossed by the width. Its voicing is global. The Serum import makes Serum's reverb in its Hall
//! mode with it. A new one is a large, slightly damped room at a quarter wet. Its short name is
//! "hall".
//!
//! The lengths are Serum's at 44.1 kHz scaled by the rate, so the room is the same at any rate,
//! where Serum's lengths are samples whatever the rate. The comb lengths come from the size each
//! sample, floored, so moving the size steps the lines a sample at a time, as Serum's do.
//!
//! Tested in dsp/src/hall.rs: a click comes back after the shortest comb and not before; a tail at
//! a size of 0.95 outlasts one at 0.6 by over 20 dB; at no width both sides are the same to the
//! bit; a low cut at half the rate is silence and a high cut there passes a sound whole; finite at
//! every extreme. testing/tests/kinds.rs and allocation.rs hold it to the same bits in any blocks
//! and to allocating nothing. Measured against Serum: a model of the code as read, run over
//! Serum's own dry sound, gives Serum's wet 31 to 75 dB under it; imported, PLUCK - Afterlife came
//! 2.8 dB heard from Serum, and 80 presets with the Hall a median of 5.2.
//!
//! Open: whether Serum makes its lengths and its filters' scale at the host's rate is not known,
//! as serum-host plays at 44.1 kHz; if it does not, its room shrinks at a higher rate, where this
//! module keeps the room's sound in time and hertz.

use calmsynth_dsp::hall::{Hall, HallSettings, LONGEST_PRE_DELAY};

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};

/// Serum's reverb in its Hall mode (dsp/src/hall.rs): the two sides summed into a pre-delay,
/// filtered, through five combs a side and six allpasses, and crossed by the width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HallReverb {
    pub size: f32,
    pub pre_delay: f32,
    pub damping: f32,
    pub low_cut: f32,
    pub high_cut: f32,
    pub width: f32,
    pub dry: f32,
    pub wet: f32,
}

impl HallReverb {
    pub const AUDIO: usize = 0;
    pub const SIZE: usize = 1;
    pub const PRE_DELAY: usize = 2;
    pub const DAMPING: usize = 3;
    pub const LOW_CUT: usize = 4;
    pub const HIGH_CUT: usize = 5;
    pub const WIDTH: usize = 6;
    pub const DRY: usize = 7;
    pub const WET: usize = 8;
}

impl Default for HallReverb {
    fn default() -> Self {
        Self {
            size: 0.8,
            pre_delay: 0.0,
            damping: 0.2,
            low_cut: 60.0,
            high_cut: 8_000.0,
            width: 1.0,
            dry: 1.0,
            wet: 0.25,
        }
    }
}

struct HallVoice(Hall);

impl ModuleSpec for HallReverb {
    fn name(&self) -> &'static str {
        "effects/serum/hall reverb"
    }

    fn short_name(&self) -> &'static str {
        "hall"
    }

    /// The combs feed back 0.97 times the size and read 0.395 plus 0.582 times it of their
    /// lines. The damping is how much of its last value each comb's low pass keeps. The cuts are
    /// two one-poles each on what goes into the room: a low cut at half the rate hears nothing, a
    /// high cut there everything. A width of 0 gives both sides the same, 1 each its own combs.
    ///
    /// Serum's knobs k, each from 0 to 1, in these units: the size is 1 - (1 - k)^6, the
    /// pre-delay 0.25 k^2 seconds (its Decay knob), the damping 0.95 k^2 (its Spin Rate), the
    /// width its Spin Depth as it is; the import turns Serum's cut knobs into the hertz whose pole
    /// at 44.1 kHz is Serum's 1 + 1.6 x^2 - 3.6 x of x = k^2.
    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("size", self.size, Combines::Adds).range(0.0, 1.0),
            Input::parameter("pre-delay", self.pre_delay, Combines::Adds)
                .unit("seconds")
                .range(0.0, LONGEST_PRE_DELAY.into())
                .depth(0.0, 0.05),
            Input::parameter("damping", self.damping, Combines::Adds).range(0.0, 1.0),
            Input::parameter("low cut", self.low_cut, Combines::Adds).unit("Hz").range(0.0, 22_050.0),
            Input::parameter("high cut", self.high_cut, Combines::Adds).unit("Hz").range(0.0, 22_050.0),
            Input::parameter("width", self.width, Combines::Adds).range(0.0, 1.0),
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
        Each::<HallVoice>::memory(voices) + voices * Hall::bytes(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || HallVoice(Hall::new(config.sample_rate)))
    }
}

impl Voice for HallVoice {
    /// A voice let go, or heard again after standing still, forgets its tail.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(HallReverb::AUDIO);
        let [size, pre, damping, low, high, width, dry, wet] = [
            HallReverb::SIZE,
            HallReverb::PRE_DELAY,
            HallReverb::DAMPING,
            HallReverb::LOW_CUT,
            HallReverb::HIGH_CUT,
            HallReverb::WIDTH,
            HallReverb::DRY,
            HallReverb::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            let settings = HallSettings {
                size: size[at],
                pre_delay: pre[at],
                damping: damping[at],
                low_cut: low[at],
                high_cut: high[at],
                width: width[at],
            };
            let out = self.0.next(x, &settings);
            left[at] = dry[at] * x[0] + wet[at] * out[0];
            right[at] = dry[at] * x[1] + wet[at] * out[1];
        }
    }
}
