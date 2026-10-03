//! The multiband compressor: the band splitter's bands, each through the compressor's curves,
//! upward and down, and added up again; OTT's way of working, with as many bands as the splitter.

use std::sync::Arc;

use calmsynth_dsp::crossover::Split;

use super::dynamics::{FollowerVoice, compressed, raised, seconds_input};
use super::splitter::{
    LATENCY, LEAST_LATENCY, MOST_BANDS, MOST_LATENCY, SPLITS, Splitting, late_by,
};
use crate::document::EditError;
use crate::module::{
    CHUNK, Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output,
    Voice, VoiceInputs, VoiceOutputs, Voicing, lasting,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// One band's rests: where it begins, in hertz, unused for the first, which begins at nothing;
/// its threshold and upward threshold, in dB; and its gain, in dB, on what is compressed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MultibandBand {
    pub from: f32,
    pub threshold: f32,
    pub upward_threshold: f32,
    pub gain: f32,
}

/// A multiband compressor (Rory, 4 October 2026, as OTT, with as many bands as the splitter): the
/// sound, raised by the input gain, is split as the band splitter splits it, and each band is
/// compressed as the compressor compresses, down above its threshold by the ratio and up below
/// its upward threshold by the upward ratio, raised by no more than the upward limit, both sides
/// alike, the attack, release, and knee shared; then raised by its own gain. The depth mixes each
/// compressed band with the band as it was, so that at 0 the bands add up to what the split adds
/// up to, and at 1 to the compressed bands alone; then the output gain.
///
/// The ports go band by band, so that a band added or taken away is one at the end: after the
/// shared inputs, band 1's threshold, upward threshold, and gain, and every later band's from
/// before its own three, each under the category of its band.
#[derive(Clone, Debug, PartialEq)]
pub struct Multiband {
    pub split: Split,
    pub latency: f64,
    pub bands: Vec<MultibandBand>,
    pub input_gain: f32,
    pub output_gain: f32,
    pub depth: f32,
    pub ratio: f32,
    pub upward_ratio: f32,
    pub upward_limit: f32,
    pub attack: f32,
    pub release: f32,
    pub knee: f32,
}

impl Multiband {
    pub const AUDIO: usize = 0;
    pub const INPUT_GAIN: usize = 1;
    pub const OUTPUT_GAIN: usize = 2;
    pub const DEPTH: usize = 3;
    pub const RATIO: usize = 4;
    pub const UPWARD_RATIO: usize = 5;
    pub const UPWARD_LIMIT: usize = 6;
    pub const ATTACK: usize = 7;
    pub const RELEASE: usize = 8;
    pub const KNEE: usize = 9;
    const SHARED: usize = 10;

    /// The first input of band `band`, from 0: its from, or for the first its threshold.
    pub const fn band(band: usize) -> usize {
        if band == 0 { Self::SHARED } else { Self::SHARED + 3 + 4 * (band - 1) }
    }

    /// The inputs of band `band`'s threshold, upward threshold, and gain.
    pub const fn threshold(band: usize) -> usize {
        Self::band(band) + if band == 0 { 0 } else { 1 }
    }

    /// Three bands, split at 88 and 2500 Hz as OTT's are, Linkwitz-Riley.
    pub fn three() -> Self {
        let band = |from| MultibandBand {
            from,
            threshold: -30.0,
            upward_threshold: -42.0,
            gain: 0.0,
        };
        Self {
            split: Split::LinkwitzRiley,
            latency: LATENCY,
            bands: vec![band(0.0), band(88.0), band(2500.0)],
            input_gain: 0.0,
            output_gain: 0.0,
            depth: 1.0,
            ratio: 20.0,
            upward_ratio: 4.0,
            upward_limit: 24.0,
            attack: 0.1,
            release: 1.0,
            knee: 6.0,
        }
    }
}

impl Default for Multiband {
    fn default() -> Self {
        Self::three()
    }
}

struct MultibandVoice {
    bands: usize,
    splitting: Splitting,
    followers: Box<[FollowerVoice]>,
    /// A chunk of every band for each channel, channel by channel, band by band.
    split: Box<[f32]>,
}

impl ModuleSpec for Multiband {
    fn name(&self) -> &'static str {
        "multiband compressor"
    }

    fn short_name(&self) -> &'static str {
        "multiband"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![
            Setting {
                category: "",
                name: "bands",
                value: SettingValue::Whole {
                    value: self.bands.len() as i64,
                    least: 2,
                    most: MOST_BANDS as i64,
                },
            },
            Setting {
                category: "",
                name: "sum",
                value: SettingValue::Choice {
                    chosen: SPLITS.iter().position(|&s| s == self.split).unwrap_or(0),
                    options: options::SPLITS,
                },
            },
        ];
        if self.split == Split::LinearPhase {
            settings.push(Setting {
                category: "",
                name: "latency",
                value: SettingValue::Number {
                    value: self.latency,
                    unit: "seconds",
                },
            });
        }
        settings
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "bands" => {
                let bands = change.whole(2, MOST_BANDS as i64)? as usize;
                // A new band begins two octaves above the one below it, and is compressed as
                // that one is, with no gain of its own.
                changed.bands.truncate(bands);
                while changed.bands.len() < bands {
                    let below = *changed.bands.last().expect("at least two bands");
                    changed.bands.push(MultibandBand {
                        from: (below.from.max(250.0 / 4.0) * 4.0).min(20_000.0),
                        gain: 0.0,
                        ..below
                    });
                }
            }
            "sum" => changed.split = SPLITS[change.choice(options::SPLITS)?],
            "latency" => changed.latency = change.number()?.clamp(LEAST_LATENCY, MOST_LATENCY),
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        let decibels = |name, rest| {
            Input::parameter(name, rest, Combines::Adds)
                .unit("dB")
                .depth(-6.0, 6.0)
                .nudged_by(1.0)
        };
        let ratio = |name, rest| {
            Input::parameter(name, rest, Combines::Adds)
                .range(1.0, 100.0)
                .depth(0.0, 2.0)
                .nudged_by(0.5)
        };
        let mut inputs = vec![
            Input::audio("audio"),
            decibels("input gain", self.input_gain),
            decibels("output gain", self.output_gain),
            Input::parameter("depth", self.depth, Combines::Adds),
            ratio("ratio", self.ratio),
            ratio("upward ratio", self.upward_ratio),
            decibels("upward limit", self.upward_limit),
            seconds_input("attack", self.attack, 0.001),
            seconds_input("release", self.release, 0.01),
            decibels("knee", self.knee),
        ];
        for (k, band) in self.bands.iter().enumerate() {
            let category = lasting(&format!("band {}", k + 1));
            let named = |what: &str| lasting(&format!("band {} {what}", k + 1));
            if k > 0 {
                inputs.push(
                    Input::parameter(named("from"), band.from, Combines::Adds)
                        .unit("Hz")
                        .depth(0.0, 1000.0)
                        .nudged_by(50.0)
                        .in_category(category),
                );
            }
            inputs.push(decibels(named("threshold"), band.threshold).in_category(category));
            inputs.push(
                decibels(named("upward threshold"), band.upward_threshold).in_category(category),
            );
            inputs.push(decibels(named("gain"), band.gain).in_category(category));
        }
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, config: &EngineConfig) -> usize {
        match self.split {
            Split::LinearPhase => late_by(self.latency, config),
            _ => 0,
        }
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let bands = self.bands.len();
        let splitting = Splitting::memory(self.split, bands, late_by(self.latency, config));
        let followers = bands * size_of::<FollowerVoice>();
        let split = 2 * bands * CHUNK * size_of::<f32>();
        Each::<MultibandVoice>::memory(voices) + voices * (splitting + followers + split)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (m, bands) = (late_by(self.latency, config), self.bands.len());
        // Where each band but the last ends: where the next begins.
        let tops = || self.bands[1..].iter().map(|band| band.from);
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, || MultibandVoice {
            bands,
            splitting: Splitting::new(self.split, tops(), m, config),
            followers: (0..bands).map(|_| FollowerVoice::new(rate)).collect(),
            split: vec![0.0; 2 * bands * CHUNK].into_boxed_slice(),
        })
    }
}

/// dB in a factor of two: 20 log10(2).
const DB_PER_OCTAVE: f32 = 6.020_6;

/// The size's dB, by libm's base-2 logarithm, cheaper than its base 10.
#[inline(always)]
fn decibels(size: f32) -> f32 {
    if size > 1e-10 && size.is_finite() { DB_PER_OCTAVE * libm::log2f(size) } else { -200.0 }
}

/// The factor of so many dB, by libm's power of two, cheaper than its power.
#[inline(always)]
fn factor(db: f32) -> f32 {
    libm::exp2f(db / DB_PER_OCTAVE)
}

impl Voice for MultibandVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let bands = self.bands;
        let span = inputs.span();
        let sound = inputs.stereo(Multiband::AUDIO);
        let input_gain = inputs.mono(Multiband::INPUT_GAIN);
        for channel in 0..2 {
            for at in 0..span {
                let x = sound[channel][at] * factor(input_gain[at]);
                let from = |k: usize| inputs.mono(Multiband::band(k + 1))[at];
                let here = self.splitting.split(channel, x, from);
                for (band, &value) in here.iter().enumerate() {
                    self.split[(channel * bands + band) * CHUNK + at] = value;
                }
            }
        }
        let [output_gain, depth, ratio, up_ratio, up_limit, attack, release, knee] = [
            Multiband::OUTPUT_GAIN,
            Multiband::DEPTH,
            Multiband::RATIO,
            Multiband::UPWARD_RATIO,
            Multiband::UPWARD_LIMIT,
            Multiband::ATTACK,
            Multiband::RELEASE,
            Multiband::KNEE,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..span {
            let d = depth[at].clamp(0.0, 1.0);
            let k = knee[at].max(0.0);
            let mut sum = [0.0f32; 2];
            for (band, follower) in self.followers.iter_mut().enumerate() {
                let first = Multiband::threshold(band);
                let threshold = inputs.mono(first)[at];
                let up_threshold = inputs.mono(first + 1)[at];
                let gain = inputs.mono(first + 2)[at];
                let (l, r) = (
                    self.split[band * CHUNK + at],
                    self.split[(bands + band) * CHUNK + at],
                );
                let x = decibels(l.abs().max(r.abs()));
                let target = x - compressed(x, threshold, ratio[at], k)
                    - raised(x, up_threshold, up_ratio[at], k, up_limit[at]);
                let reduced = follower.follow(target, attack[at], release[at]);
                // The band as it was, less the depth, and compressed and raised by its gain, by it.
                let scale = (1.0 - d) + d * factor(gain - reduced);
                sum[0] += l * scale;
                sum[1] += r * scale;
            }
            let out = factor(output_gain[at]);
            left[at] = sum[0] * out;
            right[at] = sum[1] * out;
        }
    }
}
