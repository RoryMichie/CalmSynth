//! Serum's multiband compressor, over dsp/src/three_band.rs.

use calmsynth_dsp::three_band::{ThreeBand, ThreeBandSettings};

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::modules::dynamics::seconds_input;

/// Serum's multiband compressor as its code builds it: three bands at 128.3 Hz and 2.5 kHz, each
/// squashed above its threshold and lifted 4:1 from a fixed distance below it, summed with the
/// low and high 4.6 dB up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreeBandCompressor {
    pub thresholds: [f32; 3],
    pub ratio: f32,
    pub attack: f32,
    pub release: f32,
    pub gain: f32,
    pub dry: f32,
    pub wet: f32,
}

impl ThreeBandCompressor {
    pub const AUDIO: usize = 0;
    pub const LOW: usize = 1;
    pub const MID: usize = 2;
    pub const HIGH: usize = 3;
    pub const RATIO: usize = 4;
    pub const ATTACK: usize = 5;
    pub const RELEASE: usize = 6;
    pub const GAIN: usize = 7;
    pub const DRY: usize = 8;
    pub const WET: usize = 9;
}

impl Default for ThreeBandCompressor {
    fn default() -> Self {
        Self { thresholds: [-30.0; 3], ratio: 4.0, attack: 0.01, release: 0.1, gain: 0.0, dry: 0.0, wet: 1.0 }
    }
}

struct ThreeBandVoice(ThreeBand);

impl ModuleSpec for ThreeBandCompressor {
    fn name(&self) -> &'static str {
        "three-band compressor"
    }

    fn short_name(&self) -> &'static str {
        "3band"
    }

    fn inputs(&self) -> Vec<Input> {
        let threshold = |name, rest| {
            Input::parameter(name, rest, Combines::Adds).unit("dB").range(-300.0, 24.0).depth(-6.0, 6.0).nudged_by(1.0)
        };
        vec![
            Input::audio("audio"),
            threshold("low threshold", self.thresholds[0]),
            threshold("mid threshold", self.thresholds[1]),
            threshold("high threshold", self.thresholds[2]),
            Input::parameter("ratio", self.ratio, Combines::Adds).range(1.0, 100_000.0).depth(0.0, 2.0).nudged_by(0.5),
            seconds_input("attack", self.attack, 0.001).range(0.0, 1.0),
            seconds_input("release", self.release, 0.01).range(0.0, 1.0),
            Input::decibels("gain", self.gain),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ThreeBandVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || ThreeBandVoice(ThreeBand::new(config.sample_rate)))
    }
}

impl Voice for ThreeBandVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(ThreeBandCompressor::AUDIO);
        let [low, mid, high, ratio, attack, release, gain, dry, wet] = [
            ThreeBandCompressor::LOW,
            ThreeBandCompressor::MID,
            ThreeBandCompressor::HIGH,
            ThreeBandCompressor::RATIO,
            ThreeBandCompressor::ATTACK,
            ThreeBandCompressor::RELEASE,
            ThreeBandCompressor::GAIN,
            ThreeBandCompressor::DRY,
            ThreeBandCompressor::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            let settings = ThreeBandSettings {
                thresholds: [low[at], mid[at], high[at]].map(f64::from),
                ratio: f64::from(ratio[at]),
                attack: f64::from(attack[at]),
                release: f64::from(release[at]),
                gain: f64::from(gain[at]),
            };
            let out = self.0.next(x, &settings);
            left[at] = dry[at] * x[0] + wet[at] * out[0];
            right[at] = dry[at] * x[1] + wet[at] * out[1];
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.0.clear();
    }
}
