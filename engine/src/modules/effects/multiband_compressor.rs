//! The multiband compressor, short name "multiband": OTT's way of working, with as many bands as
//! the band splitter. The sound, raised by the input gain, is split as the splitter splits it
//! (crate::modules::filters::splitter, with its sums and latency), and each band is compressed
//! down above its threshold and up below its upward threshold by the compressor's curves
//! (super::compressor), raised by its own gain, and the bands added up again. Its rests, three
//! bands, are fitted to OTT at its defaults. Heavy multiband compression of this kind is also the
//! cure for a wavetable resampled over and over until it is tinny. It follows what feeds it; it is
//! late only with the linear phase sum, by its latency, which the plan pads the rest of the patch
//! by.
//!
//! Unlike the compressor, which smooths its gain, each band follows its level and reads its gain
//! from the curves there, as OTT was measured to: a note out of silence is raised only while its
//! level is rising, for a few milliseconds, and a level that falls is recovered from in a straight
//! line in dB.
//!
//! Measured against two recordings of OTT at its defaults: a saw of the wavetable oscillator (16
//! voices of unison at random phase, Serum's Basic Shapes at frame 0.1429, C4); and for each of
//! 60 Hz, 1 kHz, and 8 kHz a sine climbing from -66 to 0 dB in steps of 6 a second each, then out
//! of a second of silence -30, -6, and -30 dB. OTT holds every band near -18 dB out (-22 at 8 kHz)
//! above about -36 dB in; below about -42 it raises 1 dB in 4, by 28 to 32 dB at -66 dB in. A note
//! out of silence is raised by only about 3 dB for some 15 ms at 1 kHz, and a falling level is
//! recovered from at about 100 dB a second. On the saw, every harmonic from the 2nd to the 16th is
//! within 1.5 dB of OTT's, most within 1, the third octaves within 2 dB; the onset's peak 2 dB
//! further above the body than OTT's; the whole 3.7 dB under OTT, which may be the level the saw
//! went in at, not known. Following power instead of amplitude comes no closer in level, and the
//! onsets further, 2.19 dB.
//!
//! Cost, one voice, Linkwitz-Riley, without the Hilbert transformers: 3 bands 6.0 ms a second,
//! 41.9 ns a band a sample (9.0 ms with log10 and powf for the dB); 32 bands 52.0 ms, the
//! splitter's allpasses growing as the square of the bands.
//!
//! Tested in testing/tests/effects.rs: exact bands of no depth add up to the sound, to 1e-5; a
//! 200 Hz sine held to the curves, amounts, and gains within a tenth of a dB; a note out of silence
//! followed as OTT does; bands coming and going at the end of its ports.
//!
//! Open: OTT's insides are not known; its curves and times here are a fit, and the crossovers are
//! taken as Linkwitz-Riley at 88 and 2500 Hz, which may not be OTT's; a sweep through OTT would
//! say. No outputs of each band or its gain change. Its cost with the Hilbert transformers is not
//! measured, nor a sidechain's, which is a second split and nothing else.
//!
//! With its sidechain on, each band is compressed down by the level of that band of the sidechain
//! input, split as the sound is by a splitter of its own, and so as late as the sound where the
//! sum is linear phase; the input gain is the sound's and not the sidechain's (Rory, 10 December
//! 2026). A band is still brought up by its own level: brought up by the sidechain's, it would be
//! raised by the whole upward limit whenever the sidechain fell silent. So each band then follows
//! two levels, the sidechain's and its own.

use std::sync::Arc;

use calmsynth_dsp::crossover::Split;
use calmsynth_dsp::hilbert::Shifter as Hilbert;

use super::compressor::{compressed, raised};
use crate::document::EditError;
use crate::module::{
    CHUNK, Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing, lasting,
};
use crate::modules::dynamics::{FollowerVoice, seconds_input};
use crate::modules::filters::splitter::{LATENCY, LEAST_LATENCY, MOST_BANDS, MOST_LATENCY, SPLITS, Splitting, late_by};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// One band's rests: where it begins, in hertz, unused for the first, which begins at nothing;
/// its threshold and ratio, and upward threshold and ratio, in dB and plain; its attack and
/// release, time constants in seconds; and its gain, in dB, on what is compressed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MultibandBand {
    pub from: f32,
    pub threshold: f32,
    pub ratio: f32,
    pub upward_threshold: f32,
    pub upward_ratio: f32,
    pub attack: f32,
    pub release: f32,
    pub gain: f32,
}

/// A multiband compressor. The downward and upward, from 0 to 1, are how much of each curve is
/// used, as OTT's knobs; the time multiplies every band's attack and release, as OTT's time knob.
/// The depth mixes each compressed band with the band as it was, so that at 0 the bands add up to
/// what the split adds up to, and at 1 to the compressed bands alone; then the output gain.
///
/// The ports go band by band, so that a band added or taken away is ports at the end: after the
/// shared inputs, band 1's seven, and every later band's from before its own seven, each under
/// the category of its band.
#[derive(Clone, Debug, PartialEq)]
pub struct Multiband {
    pub split: Split,
    pub latency: f64,
    pub bands: Vec<MultibandBand>,
    pub input_gain: f32,
    pub output_gain: f32,
    pub depth: f32,
    pub time: f32,
    pub downward: f32,
    pub upward: f32,
    pub upward_limit: f32,
    pub knee: f32,
    /// Whether each band follows that band of the sidechain input and not of the sound.
    pub sidechain: bool,
}

impl Multiband {
    pub const AUDIO: usize = 0;
    pub const INPUT_GAIN: usize = 1;
    pub const OUTPUT_GAIN: usize = 2;
    pub const DEPTH: usize = 3;
    pub const TIME: usize = 4;
    pub const DOWNWARD: usize = 5;
    pub const UPWARD: usize = 6;
    pub const UPWARD_LIMIT: usize = 7;
    pub const KNEE: usize = 8;
    pub const SIDECHAIN: usize = 9;
    const SHARED: usize = 10;
    /// A band's own inputs, after its from.
    const OWN: usize = 7;

    /// The first input of band `band`, from 0: its from, or for the first its threshold.
    pub const fn band(band: usize) -> usize {
        if band == 0 { Self::SHARED } else { Self::SHARED + Self::OWN + (Self::OWN + 1) * (band - 1) }
    }

    /// The input of band `band`'s threshold; its ratio, upward threshold, upward ratio, attack,
    /// release, and gain follow it.
    pub const fn threshold(band: usize) -> usize {
        Self::band(band) + if band == 0 { 0 } else { 1 }
    }

    /// Three bands, split at 88 and 2500 Hz as OTT's are, Linkwitz-Riley, each set as a fit of
    /// this module, its crossovers and all, to OTT at its defaults makes it.
    ///
    /// The fit renders the sines of the module's header at 44.1 kHz and compares every band's
    /// envelope with OTT's every 2 ms, the first 60 ms after each change counted three times, by
    /// Nelder and Mead's method a band at a time in two rounds: from 3.3, 2.8, and 1.7 dB apart to
    /// 0.56, 0.50, and 0.31. The crossovers matter: a 60 Hz sine is -15 dB in the middle band,
    /// which raises it. A followed level fitted to the sines alone comes within 0.66 dB of OTT at
    /// 1 kHz and 0.73 at 8 kHz, where a smoothed gain comes 1.14 and 0.95, unable to have both
    /// OTT's edge out of silence and its overshoot on a jump.
    pub fn three() -> Self {
        let band = |from, threshold, ratio, upward_threshold, upward_ratio, attack, release, gain| MultibandBand {
            from,
            threshold,
            ratio,
            upward_threshold,
            upward_ratio,
            attack,
            release,
            gain,
        };
        Self {
            split: Split::LinkwitzRiley,
            latency: LATENCY,
            bands: vec![
                band(0.0, -38.5, 44.0, -45.9, 3.7, 0.00036, 0.043, 14.7),
                band(88.0, -33.3, 56.0, -49.2, 11.2, 0.0041, 0.048, 9.0),
                band(2500.0, -39.3, 39.0, -44.6, 4.3, 0.0049, 0.023, 13.8),
            ],
            input_gain: 0.0,
            output_gain: 0.0,
            depth: 1.0,
            time: 1.0,
            downward: 1.0,
            upward: 1.0,
            upward_limit: 36.0,
            knee: 12.0,
            sidechain: false,
        }
    }
}

impl Default for Multiband {
    fn default() -> Self {
        Self::three()
    }
}

struct Key {
    splitting: Splitting,
    split: Box<[f32]>,
    followers: Box<[FollowerVoice]>,
    hilberts: Box<[[Hilbert; 2]]>,
}

struct MultibandVoice {
    bands: usize,
    splitting: Splitting,
    followers: Box<[FollowerVoice]>,
    /// Each band's two sides' Hilbert transformers.
    hilberts: Box<[[Hilbert; 2]]>,
    /// A chunk of every band for each channel, channel by channel, band by band.
    split: Box<[f32]>,
    /// Where the sidechain is on: its split, its chunk of every band, and each band's follower
    /// and transformers on it.
    key: Option<Key>,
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
                value: SettingValue::Whole { value: self.bands.len() as i64, least: 2, most: MOST_BANDS as i64 },
            },
            Setting { category: "", name: "sidechain", value: SettingValue::Switch(self.sidechain) },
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
                value: SettingValue::Number { value: self.latency, unit: "seconds" },
            });
        }
        settings
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "bands" => {
                let bands = change.whole(2, MOST_BANDS as i64)? as usize;
                // A new band begins two octaves above the one below it, and is compressed as
                // that one is.
                changed.bands.truncate(bands);
                while changed.bands.len() < bands {
                    let below = *changed.bands.last().expect("at least two bands");
                    changed
                        .bands
                        .push(MultibandBand { from: (below.from.max(250.0 / 4.0) * 4.0).min(20_000.0), ..below });
                }
            }
            "sidechain" => changed.sidechain = change.switch()?,
            "sum" => changed.split = SPLITS[change.choice(options::SPLITS)?],
            "latency" => changed.latency = change.number()?.clamp(LEAST_LATENCY, MOST_LATENCY),
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let decibels =
            |name, rest| Input::parameter(name, rest, Combines::Adds).unit("dB").depth(-6.0, 6.0).nudged_by(1.0);
        let ratio =
            |name, rest| Input::parameter(name, rest, Combines::Adds).range(1.0, 100.0).depth(0.0, 2.0).nudged_by(0.5);
        let mut inputs = vec![
            Input::audio("audio"),
            decibels("input gain", self.input_gain),
            decibels("output gain", self.output_gain),
            Input::parameter("depth", self.depth, Combines::Adds),
            Input::parameter("time", self.time, Combines::Multiplies).range(0.1, 10.0).nudged_by(0.1),
            Input::parameter("downward", self.downward, Combines::Adds),
            Input::parameter("upward", self.upward, Combines::Adds),
            decibels("upward limit", self.upward_limit).range(0.0, 60.0),
            decibels("knee", self.knee),
            Input::audio("sidechain").used(self.sidechain),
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
            inputs.push(ratio(named("ratio"), band.ratio).in_category(category));
            inputs.push(decibels(named("upward threshold"), band.upward_threshold).in_category(category));
            inputs.push(ratio(named("upward ratio"), band.upward_ratio).in_category(category));
            inputs.push(seconds_input(named("attack"), band.attack, 0.0002).in_category(category));
            inputs.push(seconds_input(named("release"), band.release, 0.005).in_category(category));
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
        let followers = bands * (size_of::<FollowerVoice>() + size_of::<[Hilbert; 2]>());
        let split = 2 * bands * CHUNK * size_of::<f32>();
        let key = if self.sidechain { splitting + split + followers } else { 0 };
        Each::<MultibandVoice>::memory(voices) + voices * (splitting + followers + split + key)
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
            hilberts: (0..bands).map(|_| [Hilbert::new(), Hilbert::new()]).collect(),
            split: vec![0.0; 2 * bands * CHUNK].into_boxed_slice(),
            key: self.sidechain.then(|| Key {
                splitting: Splitting::new(self.split, tops(), m, config),
                split: vec![0.0; 2 * bands * CHUNK].into_boxed_slice(),
                followers: (0..bands).map(|_| FollowerVoice::new(rate)).collect(),
                hilberts: (0..bands).map(|_| [Hilbert::new(), Hilbert::new()]).collect(),
            }),
        })
    }
}

/// The level read is never more than 15 dB under the size as it is: at an onset the follower,
/// rising from silence, leaves the first half millisecond 10 to 15 dB over OTT. Of 6, 10, 13, 15,
/// 17, and 20 dB, 15 comes closest over the first 16 ms of every onset: 1.76 dB on average, where
/// 6 gives 4.06 and 20 gives 2.31.
const BEHIND_AT_MOST: f32 = 0.177_827_94;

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
        // The sidechain split the same way, band for band.
        if let Some(key) = self.key.as_mut() {
            let heard = inputs.stereo(Multiband::SIDECHAIN);
            for channel in 0..2 {
                for at in 0..span {
                    let from = |k: usize| inputs.mono(Multiband::band(k + 1))[at];
                    let here = key.splitting.split(channel, heard[channel][at], from);
                    for (band, &value) in here.iter().enumerate() {
                        key.split[(channel * bands + band) * CHUNK + at] = value;
                    }
                }
            }
        }
        let [output_gain, depth, time, downward, upward, up_limit, knee] = [
            Multiband::OUTPUT_GAIN,
            Multiband::DEPTH,
            Multiband::TIME,
            Multiband::DOWNWARD,
            Multiband::UPWARD,
            Multiband::UPWARD_LIMIT,
            Multiband::KNEE,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..span {
            let d = depth[at].clamp(0.0, 1.0);
            let k = knee[at].max(0.0);
            let time = time[at].max(0.0);
            let mut sum = [0.0f32; 2];
            for (band, (follower, hilberts)) in self.followers.iter_mut().zip(self.hilberts.iter_mut()).enumerate() {
                let first = Multiband::threshold(band);
                let own = |n: usize| inputs.mono(first + n)[at];
                let (threshold, ratio, up_threshold, up_ratio) = (own(0), own(1), own(2), own(3));
                let (attack, release, gain) = (own(4) * time, own(5) * time, own(6));
                let (l, r) = (self.split[band * CHUNK + at], self.split[(bands + band) * CHUNK + at]);
                // The band's level followed, and its gain read from the curves there.
                // The amplitude, sqrt(i^2 + q^2), so that a sine reads as its amplitude and not
                // its size from moment to moment (followed as its size it reads nearer its mean,
                // and the module comes out 2 to 4 dB loud); and never less than the size as it
                // is: the transformer's quarter-cycle twin is a few milliseconds behind at an
                // onset, and a level read as nothing while the band sounds would raise it by the
                // whole limit.
                let amplitude = |hilbert: &mut Hilbert, x: f32| {
                    let (i, q) = hilbert.quadrature(x);
                    (libm::sqrt(i * i + q * q) as f32).max(x.abs())
                };
                let size = amplitude(&mut hilberts[0], l).max(amplitude(&mut hilberts[1], r));
                let followed = follower.follow(size, attack, release);
                let level = decibels(followed.max(size * BEHIND_AT_MOST));
                // What turns it down: the sidechain's band where it is on, and its own otherwise.
                let pressing = match self.key.as_mut() {
                    Some(key) => {
                        let (kl, kr) = (key.split[band * CHUNK + at], key.split[(bands + band) * CHUNK + at]);
                        let size = amplitude(&mut key.hilberts[band][0], kl).max(amplitude(&mut key.hilberts[band][1], kr));
                        let followed = key.followers[band].follow(size, attack, release);
                        decibels(followed.max(size * BEHIND_AT_MOST))
                    }
                    None => level,
                };
                let change = upward[at] * raised(level, up_threshold, up_ratio, k, up_limit[at])
                    - downward[at] * (pressing - compressed(pressing, threshold, ratio, k));
                // The band as it was, less the depth, and compressed and raised by its gain, by it.
                let scale = (1.0 - d) + d * factor(gain + change);
                sum[0] += l * scale;
                sum[1] += r * scale;
            }
            let out = factor(output_gain[at]);
            left[at] = sum[0] * out;
            right[at] = sum[1] * out;
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.splitting.clear();
        if let Some(key) = self.key.as_mut() {
            key.splitting.clear();
            for follower in key.followers.iter_mut() {
                follower.ended();
            }
            key.hilberts.fill([Hilbert::new(), Hilbert::new()]);
        }
        for follower in self.followers.iter_mut() {
            follower.ended();
        }
        self.hilberts.fill([Hilbert::new(), Hilbert::new()]);
    }
}
