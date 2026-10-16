//! The DC blocker.

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};

/// A DC blocker (Rory, 5 October 2026): a one-pole high pass, y[n] = x[n] - x[n-1] + R y[n-1],
/// R = exp(-2 pi f / rate), whose frequency is 3 dB down. It takes out a constant offset, which
/// is no sound but takes headroom, steps at a note's ends, and moves what a compressor or a
/// shaper does. First order, so a step dies away with no overshoot, in 1 / (2 pi f) seconds, 32
/// ms at 5 Hz, where 30 Hz loses 0.15 dB. Its state is kept in double precision, R being within
/// a thousandth of 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DcBlocker {
    pub frequency: f32,
}

impl DcBlocker {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
}

struct DcBlockerVoice {
    /// The last input and output of each side.
    last_in: [f64; 2],
    last_out: [f64; 2],
    period: f64,
}

impl ModuleSpec for DcBlocker {
    fn name(&self) -> &'static str {
        "DC blocker"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("frequency", self.frequency, Combines::Multiplies)
                .unit("Hz")
                .range(0.5, 40.0)
                .nudged_by(1.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<DcBlockerVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DcBlockerVoice {
            last_in: [0.0; 2],
            last_out: [0.0; 2],
            period: 1.0 / config.sample_rate,
        })
    }
}

impl Voice for DcBlockerVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(DcBlocker::AUDIO);
        let frequency = inputs.mono(DcBlocker::FREQUENCY);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let f = f64::from(frequency[at]);
            let f = if f.is_finite() { f.max(0.0) } else { 0.0 };
            let r = libm::exp(-std::f64::consts::TAU * f * self.period);
            for side in 0..2 {
                let x = f64::from(sound[side][at]);
                let x = if x.is_finite() { x } else { 0.0 };
                let y = x - self.last_in[side] + r * self.last_out[side];
                self.last_in[side] = x;
                self.last_out[side] = y;
                let out = if side == 0 { &mut left[at] } else { &mut right[at] };
                *out = y as f32;
            }
        }
    }

    fn ended(&mut self) {
        self.last_in = [0.0; 2];
        self.last_out = [0.0; 2];
    }
}
