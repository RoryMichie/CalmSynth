//! The filter wheel (Rory's idea, 3 November 2026): filters of one kind in lockstep, spaced evenly
//! around a wheel in log frequency, each faded in and out as it goes round, so that the wheel turns
//! for ever, rising or falling, and a filter jumps from one end of its span to the other only when
//! it is silent. It is the Shepard tone's illusion, Risset's endless glissando, made of filters
//! rather than partials: the barber-pole phaser and flanger are two of it.
//!
//! The wheel turns at rate, in hertz: how many filters a second enter at the bottom of the span,
//! rising, or at the top, falling, below 0. The wheel is the same to the ear each time one does,
//! a 1/n turn, so rate is the rhythm of it, whatever the count of filters and the span; it is in
//! hertz so that tempo sync takes it, and a span's sweep is n / rate seconds. Position, and the
//! right channel's stereo offset, are in the same steps, 1 a filter's entry, so that position
//! driven by a ramp from 0 to 1 at r Hz is a rate of r. Rate spread turns each channel's wheel at
//! its own rate, the left at rate - spread / 2 and the right at rate + spread / 2. With n filters,
//! the k-th from 0, in a channel whose wheel has turned phase turns, sits at
//!
//! ```text
//! phase moves rate_channel / n turns a second, wrapping at 1
//! place_k = frac(phase + (position + offset_channel + k) / n)
//! frequency_k = frequency * 2 ^ (span * (place_k - 1/2))     the frequency in the middle
//! weight_k = (1 - cos(2 pi place_k)) / n
//! out = sum over k of weight_k * filter_k(sound)
//! ```
//!
//! The frequency is a pitch, not a time: tempo sync moves the rate and the rate spread and leaves
//! it where it is set (`Input::pitched`).
//!
//! The weights are Hann windows offset by 1 / n, which for any n from 2 sum to 1 at every place,
//! so the filters are mixed at equal gain, as the same sound through filters at nearly one
//! frequency should be; at a span of 0 the wheel is one filter. Each window is 0 at a filter's
//! ends, where it wraps from one end of the span to the other, and its square is small near them,
//! (pi place)^2 at place, so the wrap is heard as nothing. A filter's state is kept through the
//! jump, unheard while it settles at its new frequency. Position jumped by hand is heard as the
//! jump it is, each filter moved at once.
//!
//! Its kinds are the core filter's state-variable responses (dsp/src/svf.rs, its tick), the
//! feedback comb's plain loop (dsp/src/feedback_comb.rs) with its feedback positive or negative,
//! and Serum's Formant-I (dsp/src/formant.rs) at a voice of 0.5, where frequency chooses the vowel
//! as the vowel filter's does: its note over 128 is the place along the vowels, so it wants a span
//! of five octaves or more to go through many. Resonance, 0 to 1, is the kind's own:
//!
//! ```text
//! state variable: Q = 0.7071 * (25 / 0.7071) ^ resonance, 0.7071 to 25
//! comb: feedback = 0.99 * resonance, negative for the negative comb
//! vowel: resonance as the vowel filter's
//! ```
//!
//! Frequency follows the keyboard by key tracking as the core filter's cutoff does. The wheel's
//! phase is the voice's own, from 0 at its start. Its voicing follows its inputs.
//!
//! Tested in testing/tests/specials.rs (the weights sum to 1, so a wheel of all-passing filters
//! passes the sound; a wheel of low passes turning makes no click, its output's steps no larger
//! than a still one's), testing/tests/kinds.rs, and testing/tests/allocation.rs.

use std::f64::consts::TAU as TAU64;
use std::sync::Arc;

use calmsynth_dsp::feedback_comb::{CombLoop, CombSettings, FeedbackComb};
use calmsynth_dsp::formant::{Formant, FormantSettings, FormantTable};
use calmsynth_dsp::svf::{Svf, fast_tan};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};
use crate::modules::filters::{tracked, tracking_setting};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// The kinds of filter a wheel is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelKind {
    LowPass,
    BandPass,
    HighPass,
    Notch,
    Peak,
    Comb,
    NegativeComb,
    Vowel,
}

impl WheelKind {
    /// In the order of `options::WHEEL_KINDS`.
    const ALL: [Self; 8] = [
        Self::LowPass,
        Self::BandPass,
        Self::HighPass,
        Self::Notch,
        Self::Peak,
        Self::Comb,
        Self::NegativeComb,
        Self::Vowel,
    ];

    fn is_comb(self) -> bool {
        matches!(self, Self::Comb | Self::NegativeComb)
    }
}

/// The filter wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilterWheel {
    pub kind: WheelKind,
    /// How many filters go round, from 2 to [`FilterWheel::MOST_FILTERS`].
    pub filters: usize,
    /// How far frequency follows the keyboard, as the core filter's cutoff.
    pub tracking: f64,
    /// The frequency in the middle of the span, in hertz.
    pub frequency: f32,
    /// How far each filter goes, in octaves, before it wraps.
    pub span: f32,
    /// How many filters a second enter, falling below 0.
    pub rate: f32,
    /// How much faster the right channel's wheel turns than the left's, in hertz, half each way.
    pub rate_spread: f32,
    /// Filters' entries added to the wheel's own.
    pub position: f32,
    /// How far the right channel's wheel is ahead of the left's, in filters' entries.
    pub stereo_offset: f32,
    /// 0 to 1, the kind's own.
    pub resonance: f32,
}

impl Default for FilterWheel {
    fn default() -> Self {
        Self {
            kind: WheelKind::BandPass,
            filters: 2,
            tracking: 0.0,
            frequency: 1000.0,
            span: 4.0,
            rate: 0.5,
            rate_spread: 0.0,
            position: 0.0,
            stereo_offset: 0.0,
            resonance: 0.5,
        }
    }
}

impl FilterWheel {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
    pub const SPAN: usize = 2;
    pub const RATE: usize = 3;
    pub const RATE_SPREAD: usize = 4;
    pub const POSITION: usize = 5;
    pub const STEREO_OFFSET: usize = 6;
    pub const RESONANCE: usize = 7;
    pub const MOST_FILTERS: usize = 8;
    /// The widest span, in octaves.
    pub const WIDEST: f32 = 10.0;
}

struct WheelVoice {
    kind: WheelKind,
    count: usize,
    tracking: f64,
    sample_rate: f32,
    /// Each channel's wheel's own turn, from 0 to 1.
    phase: [f64; 2],
    svfs: [[Svf; 2]; FilterWheel::MOST_FILTERS],
    vowels: [[Formant; 2]; FilterWheel::MOST_FILTERS],
    /// Two to a filter, left and right, for a comb's wheel only.
    combs: Vec<FeedbackComb>,
}

impl ModuleSpec for FilterWheel {
    fn name(&self) -> &'static str {
        "rory's specials/filter wheel"
    }

    fn short_name(&self) -> &'static str {
        "wheel"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "kind",
                value: SettingValue::Choice {
                    chosen: WheelKind::ALL.iter().position(|&k| k == self.kind).unwrap_or(0),
                    options: options::WHEEL_KINDS,
                },
            },
            Setting {
                category: "",
                name: "filters",
                value: SettingValue::Whole {
                    value: self.filters as i64,
                    least: 2,
                    most: Self::MOST_FILTERS as i64,
                },
            },
            tracking_setting(self.tracking),
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "kind" => changed.kind = WheelKind::ALL[change.choice(options::WHEEL_KINDS)?],
            "filters" => changed.filters = change.whole(2, Self::MOST_FILTERS as i64)? as usize,
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("frequency", self.frequency, Combines::Adds)
                .unit("Hz")
                .pitched()
                .range(20.0, 20_000.0)
                .depth(0.0, 1000.0)
                .nudged_by(50.0),
            Input::parameter("span", self.span, Combines::Adds)
                .unit("octaves")
                .range(0.0, Self::WIDEST)
                .depth(0.0, 1.0)
                .nudged_by(0.5),
            Input::parameter("rate", self.rate, Combines::Adds)
                .unit("Hz")
                .range(-20.0, 20.0)
                .depth(0.0, 1.0)
                .nudged_by(0.1),
            Input::parameter("rate spread", self.rate_spread, Combines::Adds)
                .unit("Hz")
                .range(-20.0, 20.0)
                .depth(0.0, 1.0)
                .nudged_by(0.1),
            Input::parameter("position", self.position, Combines::Adds).range(0.0, 1.0).nudged_by(0.05),
            Input::parameter("stereo offset", self.stereo_offset, Combines::Adds).range(0.0, 1.0).nudged_by(0.05),
            Input::parameter("resonance", self.resonance, Combines::Adds).range(0.0, 1.0).nudged_by(0.05),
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let combs = if self.kind.is_comb() {
            voices * 2 * self.filters * (size_of::<FeedbackComb>() + FeedbackComb::bytes(config.sample_rate))
        } else {
            0
        };
        Each::<WheelVoice>::memory(voices) + combs
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (kind, count, tracking) = (self.kind, self.filters, self.tracking);
        let rate = config.sample_rate;
        Each::build(numbering.count, || WheelVoice {
            kind,
            count,
            tracking,
            sample_rate: rate as f32,
            phase: [0.0; 2],
            svfs: [[Svf::new(); 2]; FilterWheel::MOST_FILTERS],
            vowels: [[Formant::new(); 2]; FilterWheel::MOST_FILTERS],
            combs: if kind.is_comb() { (0..2 * count).map(|_| FeedbackComb::new(rate)).collect() } else { Vec::new() },
        })
    }
}

/// Not a number taken as `otherwise`.
fn or(value: f32, otherwise: f32) -> f32 {
    if value.is_nan() { otherwise } else { value }
}

impl Voice for WheelVoice {
    fn ended(&mut self) {
        self.phase = [0.0; 2];
        self.svfs = [[Svf::new(); 2]; FilterWheel::MOST_FILTERS];
        self.vowels = [[Formant::new(); 2]; FilterWheel::MOST_FILTERS];
        self.combs.iter_mut().for_each(FeedbackComb::clear);
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(FilterWheel::AUDIO);
        let frequency = inputs.mono(FilterWheel::FREQUENCY);
        let span = inputs.mono(FilterWheel::SPAN);
        let rate = inputs.mono(FilterWheel::RATE);
        let spread = inputs.mono(FilterWheel::RATE_SPREAD);
        let position = inputs.mono(FilterWheel::POSITION);
        let offset = inputs.mono(FilterWheel::STEREO_OFFSET);
        let resonance = inputs.mono(FilterWheel::RESONANCE);
        let [left, right] = outputs.stereo(0);
        let out = [left, right];
        let scale = tracked(note, self.tracking);
        let n = self.count;
        let nyquist = 0.499 * self.sample_rate;
        for i in 0..out[0].len() {
            let span = or(span[i], 0.0).clamp(0.0, FilterWheel::WIDEST);
            let resonance = or(resonance[i], 0.0).clamp(0.0, 1.0);
            let middle = or(frequency[i] * scale, 0.0).max(0.0);
            let position = f64::from(or(position[i], 0.0));
            let offsets = [0.0, f64::from(or(offset[i], 0.0))];
            let mut sums = [0.0f32; 2];
            for k in 0..n {
                for c in 0..2 {
                    let steps = position + offsets[c] + k as f64;
                    let place = (self.phase[c] + steps / n as f64).rem_euclid(1.0);
                    let weight = ((1.0 - (TAU64 * place).cos()) / n as f64) as f32;
                    let hertz = middle * (span * (place as f32 - 0.5)).exp2();
                    let x = sound[c][i];
                    let y = match self.kind {
                        WheelKind::Comb | WheelKind::NegativeComb => {
                            let sign = if self.kind == WheelKind::Comb { 1.0 } else { -1.0 };
                            let s = CombSettings {
                                frequency: hertz,
                                feedback: sign * 0.99 * resonance,
                                filter: 0.0,
                                drive: 1.0,
                                dry: 0.0,
                                wet: 1.0,
                                phased: false,
                            };
                            self.combs[2 * k + c].next(x, &s, CombLoop::Plain, false)
                        }
                        WheelKind::Vowel => {
                            let s = FormantSettings {
                                frequency: hertz,
                                voice: 0.5,
                                resonance,
                                gain: 1.0,
                                dry: 0.0,
                                wet: 1.0,
                            };
                            self.vowels[k][c].next(x, &s, FormantTable::Sung, self.sample_rate)
                        }
                        svf => {
                            let g = fast_tan(std::f32::consts::PI * hertz.min(nyquist) / self.sample_rate);
                            let q = std::f32::consts::FRAC_1_SQRT_2
                                * (25.0 / std::f32::consts::FRAC_1_SQRT_2).powf(resonance);
                            let damping = 1.0 / q;
                            let (v1, v2) = self.svfs[k][c].tick(x, g, damping);
                            match svf {
                                WheelKind::LowPass => v2,
                                WheelKind::BandPass => damping * v1,
                                WheelKind::HighPass => x - damping * v1 - v2,
                                WheelKind::Notch => x - damping * v1,
                                _ => x - damping * v1 - 2.0 * v2,
                            }
                        }
                    };
                    sums[c] += weight * y;
                }
            }
            out[0][i] = sums[0];
            out[1][i] = sums[1];
            let (rate, half) = (f64::from(or(rate[i], 0.0)), f64::from(or(spread[i], 0.0)) / 2.0);
            for (phase, rate) in self.phase.iter_mut().zip([rate - half, rate + half]) {
                *phase = (*phase + rate / (n as f64 * f64::from(self.sample_rate))).rem_euclid(1.0);
            }
        }
    }
}
