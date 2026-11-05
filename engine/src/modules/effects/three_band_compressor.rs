//! The three-band compressor, short name "3band": Serum's compressor in its multiband mode, as its
//! code builds it (reference/serum-compressor.md, sections 2 to 4). The sound is split at 128.3 Hz
//! and 2.5 kHz, each band turned down above its threshold and brought up 4:1 below a second
//! threshold a fixed distance under it, both sides heard together, and the bands summed with the
//! low and high 4.6 dB up. The Serum import makes Serum's multiband compressor with it. The
//! multiband compressor (super::multiband_compressor) is CalmSynth's own, OTT's way; this one is
//! Serum's. It is global.
//!
//! The arithmetic is calmsynth_dsp::three_band. Each band is brought up below its threshold less
//! 7, 11.6, and 5.3 dB, and never turned down by more than 40 dB; the low band's attack is 2.13392
//! times as long and the high's 0.6026785, the high band's release 0.468 times; the gain glides to
//! a change by a hundredth a sample; the bands are held to -2 and 2 before the mix. Each band's
//! level is kept linear rather than in dB as Serum keeps it, the same to rounding; the crossover is
//! single precision and the bands double, as Serum's. The DC blocker, level, and smoothed mix after
//! Serum's are not part of the module: the import makes the level a gain after it and sets the dry
//! and wet directly.
//!
//! Tested in dsp/src/three_band.rs: silence stays silent; a loud mid sine is brought down and a
//! quiet one up; far below every threshold a low and a high sine come out 4.6 dB over a mid one,
//! which is lifted 36 dB; finite and held to 2 at every extreme. Measured against Serum through
//! the import, 60 presets with Serum's multiband on come within a median of 5.1 dB heard, 25 closer
//! and 5 further than with the multiband compressor fitted on a pluck in its place (5.6); BS Donk -
//! Glossy 7.6 at C2 and 7.4 at C3, against 11.1 and 14.2.
//!
//! Open: whether Serum's crossover and times follow the host's rate is checked only at 44.1 kHz;
//! this module follows the rate.

use calmsynth_dsp::three_band::{ThreeBand, ThreeBandSettings};

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::modules::dynamics::seconds_input;

/// Serum's multiband compressor. A new one has every threshold at -30 dB, a ratio of 4, 10 ms
/// attack and 100 ms release, all wet.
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
        "effects/serum/three-band compressor"
    }

    fn short_name(&self) -> &'static str {
        "3band"
    }

    fn own_inputs(&self) -> Vec<Input> {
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
