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
//! The width, from 0.25 to 32, is how wide each band is against the spacing: a band's -3 dB edges are
//! width / 2 steps either side of its centre, so 1 / Q = step^(width / 2) - step^(-width / 2). At 1
//! it is the vocoder as before, to the bit. Over 1 the bands overlap, each rings for less, and what
//! they add up to, about width times too much, is taken out, so many bands may stay broad: 192
//! bands at a width of 4 ring as 48 do. Under 1 they are narrower than their spacing, with gaps.
//!
//! The steepness, a setting from 1 to 4, is how many of the filters each band is, one after
//! another: 6 dB an octave either side for each, so 4 is 24, about what the vocoders of the
//! seventies had, and what lets as few as 16 bands tell vowels apart. Each filter is widened by
//! 1 / sqrt(2^(1 / n) - 1) so the n together still meet their neighbours at -3 dB. Neighbours at
//! their meeting are 2 n atan(sqrt(2^(1 / n) - 1)) apart, 90 degrees at 1 but 131 at 2, 162 at 3 and
//! 188 at 4, nearer opposite than alike: past 1 every other band is turned over, as those vocoders'
//! were.
//!
//! The hold, at a half or over, keeps every band's level where it is: the vowel frozen, to be
//! played as a pad.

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
    pub width: f32,
    pub hold: f32,
    pub steepness: usize,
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
    pub const WIDTH: usize = 8;
    pub const HOLD: usize = 9;
    pub const STEEPEST: usize = 4;
    pub const MOST_BANDS: usize = 1024;
    /// The gate's lowest, in dB, at which nothing is gated.
    pub const NO_GATE: f32 = -120.0;
    /// As a gain, with room for the rounding of the dB to it.
    const NO_GATE_GAIN: f32 = 1.5e-6;
}

impl Default for Vocoder {
    fn default() -> Self {
        Self { bands: 16, low: 100.0, high: 8000.0, attack: 0.0015, release: 0.015, gate: Self::NO_GATE, depth: 1.0, width: 1.0, hold: 0.0, steepness: 1 }
    }
}

struct VocoderVoice {
    bands: usize,
    steepness: usize,
    /// Each band's modulator filter, its carrier filters, a channel each, and its level.
    each: Box<[VocoderBand]>,
    period: f32,
    rate: f32,
}

#[derive(Clone, Copy, Default)]
struct VocoderBand {
    modulator: [Svf; Vocoder::STEEPEST],
    carriers: [[Svf; Vocoder::STEEPEST]; 2],
    level: f32,
}

impl ModuleSpec for Vocoder {
    fn name(&self) -> &'static str {
        "vocoder"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "bands",
                value: SettingValue::Whole { value: self.bands as i64, least: 4, most: Self::MOST_BANDS as i64 },
            },
            Setting {
                category: "",
                name: "steepness",
                value: SettingValue::Whole { value: self.steepness as i64, least: 1, most: Self::STEEPEST as i64 },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "bands" => Ok(Arc::new(Self { bands: change.whole(4, Self::MOST_BANDS as i64)? as usize, ..*self })),
            "steepness" => Ok(Arc::new(Self { steepness: change.whole(1, Self::STEEPEST as i64)? as usize, ..*self })),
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
            Input::parameter("width", self.width, Combines::Adds).range(0.25, 32.0).depth(0.0, 1.0).nudged_by(0.25),
            Input::parameter("hold", self.hold, Combines::Adds).range(0.0, 1.0).depth(0.0, 1.0).nudged_by(1.0),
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
            steepness: self.steepness,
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
        let [gate, depth, width] = [Vocoder::GATE, Vocoder::DEPTH, Vocoder::WIDTH].map(|port| inputs.mono(port));
        let hold = inputs.mono(Vocoder::HOLD);
        let stages = self.steepness.clamp(1, Vocoder::STEEPEST);
        // What widens each of the stages so that together they are -3 dB where one was.
        let widen = if stages == 1 { 1.0 } else { 1.0 / (libm::powf(2.0, 1.0 / stages as f32) - 1.0).sqrt() };
        // Past one stage neighbours meet more opposite than alike, 131 degrees apart at two and
        // 188 at four: every other band is turned over.
        let turns = stages > 1;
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
            // Wider or narrower than that by the width; at 1, and where it is not a number, as it was.
            let wide = if width[at].is_finite() { width[at].clamp(0.25, 32.0) } else { 1.0 };
            let (k, even) = if wide == 1.0 {
                (step.sqrt() - 1.0 / step.sqrt(), 1.0)
            } else {
                let half = libm::powf(step, 0.5 * wide);
                // Bands that overlap add up to about the width times the sound.
                (half - 1.0 / half, if wide > 1.0 { 1.0 / wide } else { 1.0 })
            };
            let k = k * widen;
            let held = hold[at] >= 0.5;
            let mut sign = 1.0f32;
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
                let mut heard = modulator;
                for stage in band.modulator[..stages].iter_mut() {
                    heard = k * stage.tick(heard, g, k).0;
                }
                let size = heard.abs();
                let level = &mut band.level;
                if !held {
                    let left = if size > *level { rise } else { fall };
                    *level = size + (*level - size) * left;
                }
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
                    let mut through = carrier[channel][at];
                    for stage in band.carriers[channel][..stages].iter_mut() {
                        through = k * stage.tick(through, g, k).0;
                    }
                    *out += through * gain * sign;
                }
                if turns {
                    sign = -sign;
                }
                hertz *= step;
            }
            left[at] = out[0] * scale * even;
            right[at] = out[1] * scale * even;
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.each.fill(VocoderBand::default());
    }
}
