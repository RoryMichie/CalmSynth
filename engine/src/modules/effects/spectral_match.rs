//! The spectral match: a sound, b, brought towards the spectrum of a reference, a, frame by frame,
//! by bins smoothed over a width or by cepstral envelopes (calmsynth_dsp::spectral_match), with up
//! to three bands of noise mixed into b first and a follower matching b's level to a's after (Rory,
//! 9 November 2026: "spectral match ... just an fft morph with various options", cepstral matching,
//! bandpassed noise "to help emphasize sibilance", and a follow switch with attack, hold and
//! release).
//!
//! * **Noise:** each band is white noise through a band pass (RBJ's, 0 dB at its peak) at its
//!   frequency, its width in octaves, at its gain, -150 dB unless set; the two channels' noise apart.
//!   It is mixed into b before the match, so the match has something to shape where b has nothing:
//!   a's sibilance comes through on b only where b has energy there, and the noise gives it some.
//!   The bands' filters are worked out again every 32 samples, counted from the start.
//! * **Follow:** on, a peak follower on a's mid, as late as the match, and one on the match's mid,
//!   each rising over the attack, held over the hold, and falling over the release, and the match
//!   turned by their ratio, held between -cut and +boost: a's level, fast, on what the match made.
//!
//! The dry is b as it came, as late as the match. Global when made, as a heavy effect is.
//!
//! Tested in testing/tests/spectral_match.rs.

use std::sync::Arc;

use calmsynth_dsp::spectral_match::{MatchMode, MatchParams, SpectralMatch as Core};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::modules::dynamics::seconds_input;
use crate::settings::{Setting, SettingChange, SettingValue};

const MODES: &[&str] = &["bins", "cepstral"];
const SWITCH: &[&str] = &["off", "on"];
/// The noise bands' frequencies when made.
const NOISE_AT: [f32; 3] = [3000.0, 6000.0, 10_000.0];
/// How often the noise bands' filters and the followers' times are worked out again.
const EVERY: u32 = 32;

/// A spectral match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpectralMatch {
    pub cepstral: bool,
    pub follow: bool,
}

impl Default for SpectralMatch {
    fn default() -> Self {
        Self { cepstral: false, follow: false }
    }
}

impl SpectralMatch {
    pub const AUDIO: usize = 0;
    pub const REFERENCE: usize = 1;
    pub const AMOUNT: usize = 2;
    pub const SMOOTHING: usize = 3;
    pub const WIDTH: usize = 4;
    pub const DETAIL: usize = 5;
    pub const BOOST: usize = 6;
    pub const CUT: usize = 7;
    pub const FREEZE: usize = 8;
    pub const MIX: usize = 9;
    pub const ATTACK: usize = 10;
    pub const HOLD: usize = 11;
    pub const RELEASE: usize = 12;
    /// Noise band k's frequency, width, and gain, k from 0.
    pub const fn noise(k: usize) -> [usize; 3] {
        [13 + 3 * k, 14 + 3 * k, 15 + 3 * k]
    }
}

impl ModuleSpec for SpectralMatch {
    fn name(&self) -> &'static str {
        "effects/spectral match"
    }

    fn settings(&self) -> Vec<Setting> {
        let choice =
            |name, chosen, options| Setting { category: "", name, value: SettingValue::Choice { chosen, options } };
        vec![choice("mode", usize::from(self.cepstral), MODES), choice("follow", usize::from(self.follow), SWITCH)]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "mode" => changed.cepstral = change.choice(MODES)? == 1,
            "follow" => changed.follow = change.choice(SWITCH)? == 1,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let decibels =
            |name, rest| Input::parameter(name, rest, Combines::Adds).unit("dB").depth(-6.0, 6.0).nudged_by(1.0);
        let mut inputs = vec![
            Input::audio("audio"),
            Input::audio("reference"),
            Input::parameter("amount", 1.0, Combines::Adds).range(0.0, 1.0),
            seconds_input("smoothing", 0.1, 0.001),
            Input::parameter("width", 0.33, Combines::Adds).unit("octaves").range(0.0, 4.0).used(!self.cepstral),
            Input::parameter("detail", 30.0, Combines::Adds).range(1.0, 200.0).nudged_by(1.0).used(self.cepstral),
            decibels("boost", 24.0).range(0.0, 60.0),
            decibels("cut", 48.0).range(0.0, 120.0),
            Input::gate("freeze", 0.0, Combines::Adds),
            Input::parameter("mix", 1.0, Combines::Adds).range(0.0, 1.0),
            seconds_input("attack", 0.005, 0.0001).in_category("follow").used(self.follow),
            seconds_input("hold", 0.02, 0.0).in_category("follow").used(self.follow),
            seconds_input("release", 0.1, 0.001).in_category("follow").used(self.follow),
        ];
        for (k, frequency) in NOISE_AT.into_iter().enumerate() {
            let [f, w, g] = [
                ["noise 1 frequency", "noise 1 width", "noise 1 gain"],
                ["noise 2 frequency", "noise 2 width", "noise 2 gain"],
                ["noise 3 frequency", "noise 3 width", "noise 3 gain"],
            ][k];
            inputs.push(Input::frequency(f, frequency).range(20.0, 20_000.0).in_category("noise"));
            inputs.push(Input::parameter(w, 1.0, Combines::Adds).unit("octaves").range(0.05, 6.0).in_category("noise"));
            inputs.push(Input::decibels(g, -150.0).range(-150.0, 24.0).in_category("noise"));
        }
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, config: &EngineConfig) -> usize {
        Core::latency(Core::bits_for(config.sample_rate))
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let bits = Core::bits_for(config.sample_rate);
        Each::<MatchVoice>::memory(voices)
            + voices * (Core::memory(bits) + size_of::<Core>() + Core::latency(bits) * size_of::<[f32; 3]>())
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate;
        let bits = Core::bits_for(rate);
        let mode = if self.cepstral { MatchMode::Cepstral } else { MatchMode::Bins };
        let follow = self.follow;
        let mut made = 0u32;
        Each::build(numbering.count, || {
            made += 1;
            MatchVoice {
                core: Box::new(Core::new(bits, mode, rate as f32)),
                rate: rate as f32,
                follow,
                late: vec![[0.0; 3]; Core::latency(bits)].into(),
                at: 0,
                count: 0,
                bands: [Band::default(); 3],
                seeds: [0x9E37_79B9 ^ made, 0x85EB_CA6B ^ made.rotate_left(16)],
                first_seeds: [0x9E37_79B9 ^ made, 0x85EB_CA6B ^ made.rotate_left(16)],
                coefficients: [1.0; 3],
                heard: Follower::default(),
                made_level: Follower::default(),
            }
        })
    }
}

/// A band pass's coefficients, b1 being 0 and b2 -b0, and its state, for each channel.
#[derive(Clone, Copy, Debug, Default)]
struct Band {
    b0: f32,
    a1: f32,
    a2: f32,
    state: [[f32; 2]; 2],
}

impl Band {
    /// RBJ's band pass of 0 dB at its peak, at `frequency`, `octaves` wide.
    fn tune(&mut self, frequency: f32, octaves: f32, rate: f32) {
        let w = core::f32::consts::TAU * frequency.clamp(10.0, 0.49 * rate) / rate;
        let (sin, cos) = (libm::sinf(w), libm::cosf(w));
        let alpha = sin * libm::sinhf(core::f32::consts::LN_2 / 2.0 * octaves.max(0.01) * w / sin);
        let a0 = 1.0 + alpha;
        (self.b0, self.a1, self.a2) = (alpha / a0, -2.0 * cos / a0, (1.0 - alpha) / a0);
    }

    /// Transposed direct form II.
    fn tick(&mut self, x: f32, side: usize) -> f32 {
        let [z1, z2] = &mut self.state[side];
        let y = self.b0 * x + *z1;
        *z1 = -self.a1 * y + *z2;
        *z2 = -self.b0 * x - self.a2 * y;
        y
    }
}

/// A peak follower with a hold.
#[derive(Clone, Copy, Debug, Default)]
struct Follower {
    level: f32,
    held: u32,
}

impl Follower {
    fn hear(&mut self, x: f32, rise: f32, hold: u32, fall: f32) -> f32 {
        if x >= self.level {
            self.level = x + (self.level - x) * rise;
            self.held = hold;
        } else if self.held > 0 {
            self.held -= 1;
        } else {
            self.level = x + (self.level - x) * fall;
        }
        self.level
    }
}

struct MatchVoice {
    core: Box<Core>,
    rate: f32,
    follow: bool,
    /// a's mid, for the follower, and b as it came, for the dry: as late as the match.
    late: Box<[[f32; 3]]>,
    at: usize,
    /// Samples since the start, for when the filters and times are worked out again.
    count: u32,
    bands: [Band; 3],
    seeds: [u32; 2],
    /// The seeds as made, for forgetting.
    first_seeds: [u32; 2],
    /// The followers' rise and fall per sample, and the hold in samples.
    coefficients: [f32; 3],
    heard: Follower,
    made_level: Follower,
}

impl MatchVoice {
    fn noise(&mut self, side: usize) -> f32 {
        let seed = &mut self.seeds[side];
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        2.0 * ((*seed >> 8) as f32 / (1u32 << 24) as f32) - 1.0
    }
}

impl Voice for MatchVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type S = SpectralMatch;
        let [b_left, b_right] = inputs.stereo(S::AUDIO);
        let [a_left, a_right] = inputs.stereo(S::REFERENCE);
        let at_each = |port| inputs.mono(port);
        let [amount, smoothing, width, detail, boost, cut, freeze, mix, attack, hold, release] = [
            S::AMOUNT,
            S::SMOOTHING,
            S::WIDTH,
            S::DETAIL,
            S::BOOST,
            S::CUT,
            S::FREEZE,
            S::MIX,
            S::ATTACK,
            S::HOLD,
            S::RELEASE,
        ]
        .map(at_each);
        let noise = [0, 1, 2].map(|k| S::noise(k).map(at_each));
        let [left, right] = outputs.stereo(0);
        for at in 0..b_left.len() {
            if self.count % EVERY == 0 {
                for (k, band) in self.bands.iter_mut().enumerate() {
                    band.tune(noise[k][0][at], noise[k][1][at], self.rate);
                }
                let per = |seconds: f32| libm::expf(-1.0 / (seconds.max(1e-5) * self.rate));
                self.coefficients = [per(attack[at]), (hold[at].max(0.0) * self.rate), per(release[at])];
            }
            self.count = self.count.wrapping_add(1);
            // Noise into b.
            let mut b = [b_left[at], b_right[at]];
            for side in 0..2 {
                let white = self.noise(side);
                for (k, band) in self.bands.iter_mut().enumerate() {
                    b[side] += band.tick(white, side) * noise[k][2][at];
                }
            }
            let a = 0.5 * (a_left[at] + a_right[at]);
            let params = MatchParams {
                amount: amount[at],
                smoothing: smoothing[at],
                width: width[at],
                detail: detail[at],
                boost: boost[at],
                cut: cut[at],
                frozen: freeze[at] >= crate::module::GATE_OPENS,
            };
            let (mut wet, _) = self.core.next(b, a, &params);
            // a and b as they came, as late: the core's dry has the noise in it.
            let [late_a, dry_left, dry_right] = self.late[self.at];
            self.late[self.at] = [a, b_left[at], b_right[at]];
            self.at = (self.at + 1) % self.late.len();
            if self.follow {
                let [rise, hold, fall] = self.coefficients;
                let wanted = self.heard.hear(late_a.abs(), rise, hold as u32, fall);
                let made = self.made_level.hear(0.5 * (wet[0] + wet[1]).abs(), rise, hold as u32, fall);
                let ratio = if made > 1e-9 { wanted / made } else { 1.0 };
                let (high, low) = (libm::powf(10.0, boost[at] / 20.0), libm::powf(10.0, -cut[at] / 20.0));
                let gain = ratio.clamp(low, high);
                wet = [wet[0] * gain, wet[1] * gain];
            }
            let dry = [dry_left, dry_right];
            let m = mix[at].clamp(0.0, 1.0);
            left[at] = dry[0] * (1.0 - m) + wet[0] * m;
            right[at] = dry[1] * (1.0 - m) + wet[1] * m;
        }
    }

    fn ended(&mut self) {
        // As it was when made.
        self.core.clear();
        self.late.fill([0.0; 3]);
        self.at = 0;
        self.count = 0;
        self.bands = [Band::default(); 3];
        self.seeds = self.first_seeds;
        self.coefficients = [1.0; 3];
        self.heard = Follower::default();
        self.made_level = Follower::default();
    }
}
