//! The vocoder: a channel vocoder. The modulator, a voice or a drum, heard as one channel, is
//! split into bands spread evenly in octaves from low to high, the lowest and highest bands'
//! centres, and how loud each band is is followed; the carrier, a saw or a chord, in two channels,
//! is split into the same bands, and each is turned up and down by the modulator's. It follows
//! what feeds it, and is not late.
//!
//! Each band is as wide as the spacing, so neighbours meet at their -3 dB points and the bands
//! together are flat; many bands are therefore narrow and ring. A band's Q is about 1.44 over its
//! width in octaves, and it rings for about Q / (pi f) seconds: at 1024 bands from 100 Hz to 8 kHz
//! each is about 0.006 of an octave wide, a Q near 230, ringing for most of a second at the
//! bottom. The filters are Simper's state-variable filter, calmsynth_dsp::svf, its band pass
//! scaled by k to be unity at its centre.
//!
//! With L a band's level brought up to its peak, pi / 2 of the mean size followed, the band of
//! the carrier is turned by
//!
//! ```text
//! gain = L^depth      where L is at the gate or over, or the gate is at its lowest
//!      = 0            otherwise
//! ```
//!
//! The depth, from 0 to 2, is how much of the modulator's shape the carrier takes: at 1 the gain
//! is the level, a vocoder; at 0 it is 1, the carrier through the bands as it is; at 2 the level
//! squared, where only the modulator's peaks are heard. Ableton's vocoder has it, to 200 percent.
//! The gate is a threshold of every band, in dB with a sine at full scale in a band's middle at 0:
//! a band under it is silent, one over it as it would be, with no fade but the level's own attack
//! and release. At its lowest, -120 dB, there is no gate. One sound into both carrier and
//! modulator, gated, is that sound with each band there only while it is loud: noise sputters.
//! A depth of 1 costs no power function, nor do 0 and 2.
//!
//! Tested in testing/tests/effects.rs (`a_vocoder_is_silent_where_its_modulator_is`): a saw carrier
//! is silent to the bit with no modulator and heard under a square, at 16 bands and at 1024; at
//! 1024 still finite and sounding. `a_vocoder_has_a_depth_and_a_gate`: under a 1 kHz sine, noise
//! at a depth of 0 is as loud about 6 kHz as about 1 kHz, at 1 11 dB quieter there, and at 2 18;
//! a sine at -20 dB as its own carrier is heard under a gate of -30 dB, quieter than with none,
//! and silent to the bit under one of -10 dB.
//!
//! Open: a width of its own, so that many bands could stay broad.

use std::sync::Arc;

use calmsynth_dsp::svf::{Svf, fast_tan};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::modules::dynamics::left_each_sample;
use crate::settings::{Setting, SettingChange, SettingValue};

/// A vocoder of so many bands, 4 to 1024, a setting; the most is a guard against a slip of the
/// keyboard, as the band splitter's is. Each band's filters and level are boxed with the voice and
/// declared in its memory. The attack and release are time constants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vocoder {
    pub bands: usize,
    pub low: f32,
    pub high: f32,
    pub attack: f32,
    pub release: f32,
    /// In dB; at [`Vocoder::NO_GATE`], none.
    pub gate: f32,
    pub depth: f32,
}

impl Vocoder {
    pub const CARRIER: usize = 0;
    pub const MODULATOR: usize = 1;
    pub const LOW: usize = 2;
    pub const HIGH: usize = 3;
    pub const ATTACK: usize = 4;
    pub const RELEASE: usize = 5;
    pub const GATE: usize = 6;
    pub const DEPTH: usize = 7;
    pub const MOST_BANDS: usize = 1024;
    /// The gate's lowest, in dB, at which nothing is gated.
    pub const NO_GATE: f32 = -120.0;
    /// As a gain, with room for the rounding of the dB to it.
    const NO_GATE_GAIN: f32 = 1.5e-6;
}

impl Default for Vocoder {
    fn default() -> Self {
        Self { bands: 16, low: 100.0, high: 8000.0, attack: 0.0015, release: 0.015, gate: Self::NO_GATE, depth: 1.0 }
    }
}

struct VocoderVoice {
    bands: usize,
    /// Each band's modulator filter, its carrier filters, a channel each, and its level.
    each: Box<[VocoderBand]>,
    period: f32,
    rate: f32,
}

#[derive(Clone, Copy, Default)]
struct VocoderBand {
    modulator: Svf,
    carriers: [Svf; 2],
    level: f32,
}

impl ModuleSpec for Vocoder {
    fn name(&self) -> &'static str {
        "vocoder"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "bands",
            value: SettingValue::Whole { value: self.bands as i64, least: 4, most: Self::MOST_BANDS as i64 },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "bands" => Ok(Arc::new(Self { bands: change.whole(4, Self::MOST_BANDS as i64)? as usize, ..*self })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        let seconds = |name, rest| {
            Input::parameter(name, rest, Combines::Adds).unit("seconds").depth(0.0, 0.02).nudged_by(0.0005)
        };
        vec![
            Input::audio("carrier"),
            Input::audio("modulator"),
            Input::parameter("low", self.low, Combines::Multiplies).unit("Hz").nudged_by(10.0),
            Input::parameter("high", self.high, Combines::Multiplies).unit("Hz").nudged_by(100.0),
            seconds("attack", self.attack),
            seconds("release", self.release),
            Input::decibels("gate", self.gate).range(Self::NO_GATE, 0.0),
            Input::parameter("depth", self.depth, Combines::Adds).range(0.0, 2.0).depth(0.0, 1.0).nudged_by(0.05),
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
        Each::<VocoderVoice>::memory(voices) + voices * self.bands * size_of::<VocoderBand>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || VocoderVoice {
            bands: self.bands,
            each: vec![VocoderBand::default(); self.bands].into_boxed_slice(),
            period: (1.0 / config.sample_rate) as f32,
            rate: config.sample_rate as f32,
        })
    }
}

impl Voice for VocoderVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let carrier = inputs.stereo(Vocoder::CARRIER);
        let [ml, mr] = inputs.stereo(Vocoder::MODULATOR);
        let [low, high, attack, release] =
            [Vocoder::LOW, Vocoder::HIGH, Vocoder::ATTACK, Vocoder::RELEASE].map(|port| inputs.mono(port));
        let [gate, depth] = [Vocoder::GATE, Vocoder::DEPTH].map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        let bands = self.bands;
        // Each band's level is a mean size, about 2 / pi of its peak: brought back up.
        let scale = std::f32::consts::FRAC_PI_2;
        let left_each = |seconds: f32| left_each_sample(seconds, self.rate);
        for at in 0..carrier[0].len() {
            let (lo, hi) = (low[at].max(10.0), high[at].max(20.0));
            // The bands' spacing, as a ratio: band b's centre is lo * step^b.
            let step = libm::powf(hi / lo, 1.0 / (bands - 1) as f32);
            // 1 / Q of a band as wide as the spacing: its -3 dB edges half a step either side.
            let k = step.sqrt() - 1.0 / step.sqrt();
            let (rise, fall) = (left_each(attack[at]), left_each(release[at]));
            let modulator = 0.5 * (ml[at] + mr[at]);
            // The depth not a number is 1; the gate not one, none.
            let power = if depth[at].is_finite() { depth[at].clamp(0.0, 2.0) } else { 1.0 };
            let threshold = if gate[at] > Vocoder::NO_GATE_GAIN { gate[at] } else { 0.0 };
            let mut out = [0.0f32; 2];
            let mut hertz = lo;
            for band in self.each.iter_mut() {
                // g = tan(pi f / rate), f held under half the rate.
                let g = fast_tan(std::f32::consts::PI * (hertz * self.period).clamp(0.0, 0.499));
                let (v1, _) = band.modulator.tick(modulator, g, k);
                let size = (k * v1).abs();
                let level = &mut band.level;
                let left = if size > *level { rise } else { fall };
                *level = size + (*level - size) * left;
                // What the sum is scaled by at the end is taken out of every gain but the level's own.
                let peak = *level * scale;
                let gain = if peak < threshold {
                    0.0
                } else if power == 1.0 {
                    *level
                } else if power == 0.0 {
                    1.0 / scale
                } else if power == 2.0 {
                    peak * *level
                } else {
                    libm::powf(peak.max(0.0), power) / scale
                };
                for (channel, out) in out.iter_mut().enumerate() {
                    let (c1, _) = band.carriers[channel].tick(carrier[channel][at], g, k);
                    *out += k * c1 * gain;
                }
                hertz *= step;
            }
            left[at] = out[0] * scale;
            right[at] = out[1] * scale;
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.each.fill(VocoderBand::default());
    }
}
