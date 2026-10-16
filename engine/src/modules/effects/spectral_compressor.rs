//! The spectral compressor: a compressor on every bin of the sound's spectrum, upward and
//! downward; Robbert van der Helm's Spectral Compressor, from NIH-plug, as CREDITS.md says.

use std::sync::Arc;

use calmsynth_dsp::spectral_compressor::{Mode, Params, SpectralCompressor as Core, Way};

use crate::modules::dynamics::seconds_input;
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The windows a spectral compressor may have, in samples, and its overlaps.
const WINDOWS: &[&str] = &["64", "128", "256", "512", "1024", "2048", "4096", "8192", "16384", "32768"];
const OVERLAPS: &[&str] = &["4", "8", "16", "32"];
const MODES: &[&str] = &["curve", "sidechain match", "sidechain compress"];
const MODES_IN_ORDER: [Mode; 3] = [Mode::Curve, Mode::SidechainMatch, Mode::SidechainCompress];
/// The slope a new compressor's curve has where the curve alone sets the thresholds, the slope of
/// pink noise; and where a sidechain does, none, so that the sound is brought to the sidechain's
/// own spectrum.
const PINK: f32 = -3.0;

/// One way of compressing's rests.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpectralWay {
    pub threshold: f32,
    pub ratio: f32,
    pub rolloff: f32,
    pub knee: f32,
}

/// A spectral compressor (Rory, 4 October 2026, ported from NIH-plug's Spectral Compressor): a
/// compressor on each of the thousands of bins of a short-time Fourier transform, downward above
/// a threshold and upward below one, as OTT is on three bands; each bin's thresholds are a curve
/// over frequency, its level, in dB, at a centre, a slope in dB an octave, and a curve in dB an
/// octave squared, and each way's threshold is in dB from the curve. With the curve sloping as
/// pink noise does, heavy compression brings anything toward pink noise. With a sidechain, either
/// the sidechain's spectrum lifts the thresholds, bringing the sound toward that spectrum, or the
/// sidechain's levels are followed instead of the sound's, ducking it bin by bin.
/// calmsynth_dsp::spectral_compressor has how; it is late by its window and a hop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpectralCompressor {
    /// The window, as bits, and how many times the windows overlap.
    pub bits: u32,
    pub overlap: usize,
    pub mode: Mode,
    pub threshold: f32,
    pub centre: f32,
    pub slope: f32,
    pub curve: f32,
    pub attack: f32,
    pub release: f32,
    pub output_gain: f32,
    pub mix: f32,
    pub link: f32,
    pub upward_from: f32,
    pub downward: SpectralWay,
    pub upward: SpectralWay,
}

impl SpectralCompressor {
    pub const AUDIO: usize = 0;
    pub const SIDECHAIN: usize = 1;
    pub const THRESHOLD: usize = 2;
    pub const CENTRE: usize = 3;
    pub const SLOPE: usize = 4;
    pub const CURVE: usize = 5;
    pub const ATTACK: usize = 6;
    pub const RELEASE: usize = 7;
    pub const OUTPUT_GAIN: usize = 8;
    pub const MIX: usize = 9;
    pub const LINK: usize = 10;
    pub const UPWARD_FROM: usize = 11;
    pub const DOWNWARD_THRESHOLD: usize = 12;
    pub const DOWNWARD_RATIO: usize = 13;
    pub const DOWNWARD_ROLLOFF: usize = 14;
    pub const DOWNWARD_KNEE: usize = 15;
    pub const UPWARD_THRESHOLD: usize = 16;
    pub const UPWARD_RATIO: usize = 17;
    pub const UPWARD_ROLLOFF: usize = 18;
    pub const UPWARD_KNEE: usize = 19;
}

impl Default for SpectralCompressor {
    /// NIH-plug's defaults, its times as times to go 60 dB of the way and rounded, 150 and 300
    /// ms being 1.04 and 2.07 seconds so; and its ratios of 1, which do nothing, made 2 either
    /// way, so that a new one is heard.
    fn default() -> Self {
        Self {
            bits: 11,
            overlap: 16,
            mode: Mode::Curve,
            threshold: 0.0,
            centre: 420.0,
            slope: PINK,
            curve: 0.0,
            attack: 1.0,
            release: 2.0,
            output_gain: 0.0,
            mix: 1.0,
            link: 0.8,
            upward_from: 20.0,
            downward: SpectralWay {
                threshold: 0.0,
                ratio: 2.0,
                rolloff: 0.0,
                knee: 6.0,
            },
            upward: SpectralWay {
                threshold: 0.0,
                ratio: 2.0,
                rolloff: 0.75,
                knee: 6.0,
            },
        }
    }
}

struct SpectralVoice {
    core: Core,
}

impl ModuleSpec for SpectralCompressor {
    fn name(&self) -> &'static str {
        "spectral compressor"
    }

    fn short_name(&self) -> &'static str {
        "spectral"
    }

    fn settings(&self) -> Vec<Setting> {
        let choice = |name, chosen, options| Setting {
            category: "",
            name,
            value: SettingValue::Choice { chosen, options },
        };
        vec![
            choice("window", (self.bits - 6) as usize, WINDOWS),
            choice("overlap", self.overlap.trailing_zeros() as usize - 2, OVERLAPS),
            choice(
                "mode",
                MODES_IN_ORDER.iter().position(|&m| m == self.mode).unwrap_or(0),
                MODES,
            ),
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "window" => changed.bits = change.choice(WINDOWS)? as u32 + 6,
            "overlap" => changed.overlap = 4 << change.choice(OVERLAPS)?,
            "mode" => {
                changed.mode = MODES_IN_ORDER[change.choice(MODES)?];
                // A slope still where a new one rests moves to where one rests in the new mode.
                let rests = |mode: Mode| if mode.sidechain() { 0.0 } else { PINK };
                if self.slope == rests(self.mode) {
                    changed.slope = rests(changed.mode);
                }
            }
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
        let share = |name, rest| Input::parameter(name, rest, Combines::Adds);
        let sidechain = self.mode.sidechain();
        let (down, up) = (self.downward, self.upward);
        vec![
            Input::audio("audio"),
            Input::audio("sidechain").used(sidechain),
            decibels("threshold", self.threshold),
            Input::parameter("centre", self.centre, Combines::Multiplies)
                .unit("Hz")
                .range(20.0, 20_000.0),
            Input::parameter("slope", self.slope, Combines::Adds)
                .unit("dB an octave")
                .range(-36.0, 36.0)
                .depth(-3.0, 3.0)
                .nudged_by(0.5),
            Input::parameter("curve", self.curve, Combines::Adds)
                .unit("dB an octave squared")
                .range(-24.0, 24.0)
                .depth(-1.0, 1.0)
                .nudged_by(0.25),
            seconds_input("attack", self.attack, 0.01),
            seconds_input("release", self.release, 0.01),
            decibels("output gain", self.output_gain),
            share("mix", self.mix).range(-1.0, 1.0),
            share("link", self.link).used(sidechain),
            Input::parameter("upward from", self.upward_from, Combines::Multiplies)
                .unit("Hz")
                .range(0.0, 500.0)
                .in_category("upward"),
            decibels("downward threshold", down.threshold).in_category("downward"),
            ratio("downward ratio", down.ratio).in_category("downward"),
            share("downward rolloff", down.rolloff).in_category("downward"),
            decibels("downward knee", down.knee).in_category("downward"),
            decibels("upward threshold", up.threshold).in_category("upward"),
            ratio("upward ratio", up.ratio).in_category("upward"),
            share("upward rolloff", up.rolloff).in_category("upward"),
            decibels("upward knee", up.knee).in_category("upward"),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        Core::latency(self.bits, self.overlap)
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<SpectralVoice>::memory(voices)
            + voices * Core::memory(self.bits, self.overlap, self.mode)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || SpectralVoice {
            core: Core::new(self.bits, self.overlap, self.mode, config.sample_rate as f32),
        })
    }
}

impl Voice for SpectralVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type S = SpectralCompressor;
        let sound = inputs.stereo(S::AUDIO);
        let side = inputs.stereo(S::SIDECHAIN);
        let at_each = |port| inputs.mono(port);
        let [threshold, centre, slope, curve, attack, release, output_gain, mix, link, from] = [
            S::THRESHOLD,
            S::CENTRE,
            S::SLOPE,
            S::CURVE,
            S::ATTACK,
            S::RELEASE,
            S::OUTPUT_GAIN,
            S::MIX,
            S::LINK,
            S::UPWARD_FROM,
        ]
        .map(at_each);
        let [down_threshold, down_ratio, down_rolloff, down_knee] = [
            S::DOWNWARD_THRESHOLD,
            S::DOWNWARD_RATIO,
            S::DOWNWARD_ROLLOFF,
            S::DOWNWARD_KNEE,
        ]
        .map(at_each);
        let [up_threshold, up_ratio, up_rolloff, up_knee] = [
            S::UPWARD_THRESHOLD,
            S::UPWARD_RATIO,
            S::UPWARD_ROLLOFF,
            S::UPWARD_KNEE,
        ]
        .map(at_each);
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let params = Params {
                threshold: threshold[at],
                centre: centre[at],
                slope: slope[at],
                curve: curve[at],
                downward: Way {
                    threshold: down_threshold[at],
                    ratio: down_ratio[at],
                    rolloff: down_rolloff[at],
                    knee: down_knee[at],
                },
                upward: Way {
                    threshold: up_threshold[at],
                    ratio: up_ratio[at],
                    rolloff: up_rolloff[at],
                    knee: up_knee[at],
                },
                upward_from: from[at],
                attack: attack[at],
                release: release[at],
                link: link[at],
            };
            let (wet, dry) = self.core.next(
                [sound[0][at], sound[1][at]],
                [side[0][at], side[1][at]],
                &params,
            );
            // From 0 to 1 a mix of the two; from 0 to -1 the compressed taken away from the
            // sound, all of it at -1.
            let m = mix[at].clamp(-1.0, 1.0);
            let g = libm::powf(10.0, output_gain[at] / 20.0) * m;
            let kept = if m < 0.0 { 1.0 } else { 1.0 - m };
            left[at] = dry[0] * kept + wet[0] * g;
            right[at] = dry[1] * kept + wet[1] * g;
        }
    }

    fn ended(&mut self) {
        self.core.clear();
    }
}
