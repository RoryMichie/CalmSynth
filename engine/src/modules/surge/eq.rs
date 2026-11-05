//! The EQ XT and the graphic EQ: Surge XT's EQ (three parametric bands, a gain, a mix) and
//! Graphic EQ (eleven fixed bands and a gain). The arithmetic is
//! calmsynth_dsp::surge::parametric_eq; here are the modules' ports. Both are global when made,
//! and not late. This file also holds what the other ports of Surge's EQ and tone effects share:
//! inputs in Surge's decibels, hertz, octaves, and percentages.
//!
//! For the importer, Surge's EQ parameters map so:
//!
//! * Gain 1 to 3 (`eq3_gain1`..., -48 to 48 dB): the band's gain input in dB, the same number.
//!   A band Surge has deactivated is the band's switch setting off.
//! * Frequency 1 to 3 (semitones from 440 Hz, -60 to 70): the frequency input in hertz,
//!   440 * 2^(v / 12).
//! * Bandwidth 1 to 3 (octaves, 0 to 5): the bandwidth input, the same number.
//! * Gain (-48 to 48 dB): the gain input, the same number. Mix (-100 to 100%): the mix input,
//!   -1 to 1.
//!
//! And the Graphic EQ's: each band's gain (-24 to 24 dB, deactivatable) is the band's input in
//! dB and its switch setting; Gain is the gain input.
//!
//! Where they differ from Surge: frequencies in hertz rather than semitones from 440, read
//! exactly rather than through Surge's table of 2^(n / 12); they always run, where Surge stops an
//! effect some blocks after its input falls silent.
//!
//! Tested in dsp/src/surge/parametric_eq.rs and dsp/src/surge/fx.rs (a band's gain at its
//! centre, a band off or flat passing the sound, the table of decibels) and
//! testing/tests/surge_eq_tone.rs (the same whatever the blocks with its inputs moved; heard).

use std::sync::Arc;

use calmsynth_dsp::surge::parametric_eq::{Band, EqControls, GraphicEq, ParametricEq};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// An input in Surge's decibels, the number Surge shows, from `lowest` to `highest`, adding.
pub(crate) fn surge_db(name: &'static str, rest: f32, lowest: f32, highest: f32) -> Input {
    Input::parameter(name, rest, Combines::Adds).unit("dB").range(lowest, highest).depth(-6.0, 6.0).nudged_by(1.0)
}

/// A frequency in hertz over Surge's audible range, 13.75 Hz to 25,087.71 Hz (-60 to 70
/// semitones from 440 Hz), multiplying.
pub(crate) fn surge_hertz(name: &'static str, rest: f32) -> Input {
    Input::parameter(name, rest, Combines::Multiplies).unit("Hz").range(13.75, 25_088.0)
}

/// The hertz of so many semitones from 440 Hz, as Surge's frequencies are stored.
pub(crate) fn hertz_of(semitones: f32) -> f32 {
    440.0 * libm::exp2f(semitones / 12.0)
}

/// A bipolar amount, -1 to 1: Surge's -100 to 100%.
pub(crate) fn bipolar(name: &'static str, rest: f32) -> Input {
    Input::parameter(name, rest, Combines::Adds).range(-1.0, 1.0)
}

/// An amount from 0 to 1: Surge's 0 to 100%.
pub(crate) fn percent(name: &'static str, rest: f32) -> Input {
    Input::parameter(name, rest, Combines::Adds).range(0.0, 1.0)
}

/// Surge XT's EQ: three peaking bands, each of which may be switched off, a gain, and a mix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeEq {
    /// Which bands are on: Surge's deactivation of each band's gain, inverted.
    pub on: [bool; 3],
    pub bands: [Band; 3],
    pub gain: f32,
    pub mix: f32,
}

impl SurgeEq {
    pub const AUDIO: usize = 0;
    /// Band n's gain, frequency, and bandwidth are at `band(n)`, `band(n) + 1`, `band(n) + 2`.
    pub const fn band(n: usize) -> usize {
        1 + 3 * n
    }
    pub const GAIN: usize = 10;
    pub const MIX: usize = 11;
}

impl Default for SurgeEq {
    /// Surge's EQ as it comes when chosen, its Init snapshot (configuration.xml): each band flat,
    /// at -27.25, 6, and 54.96 semitones from 440 Hz, two octaves wide but the third, 2.22; the
    /// gain at 0 dB, all of the EQ heard.
    fn default() -> Self {
        let band = |st: f32, bandwidth: f32| Band { frequency: hertz_of(st), bandwidth, gain: 0.0 };
        Self {
            on: [true; 3],
            bands: [band(-27.251785, 2.0), band(6.0, 2.0), band(54.964317, 2.223215)],
            gain: 0.0,
            mix: 1.0,
        }
    }
}

const BAND_SWITCHES: [&str; 3] = ["band 1", "band 2", "band 3"];
const BAND_INPUTS: [[&str; 3]; 3] = [
    ["gain 1", "frequency 1", "bandwidth 1"],
    ["gain 2", "frequency 2", "bandwidth 2"],
    ["gain 3", "frequency 3", "bandwidth 3"],
];

struct EqVoice(ParametricEq);

impl ModuleSpec for SurgeEq {
    fn name(&self) -> &'static str {
        "effects/surge xt/eq"
    }

    fn settings(&self) -> Vec<Setting> {
        (0..3)
            .map(|i| Setting { category: "", name: BAND_SWITCHES[i], value: SettingValue::Switch(self.on[i]) })
            .collect()
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        let i = BAND_SWITCHES.iter().position(|&n| n == name).ok_or(EditError::NoSuchSetting)?;
        changed.on[i] = change.switch()?;
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let mut inputs = vec![Input::audio("audio")];
        for (i, band) in self.bands.iter().enumerate() {
            let [gain, frequency, bandwidth] = BAND_INPUTS[i];
            inputs.push(surge_db(gain, band.gain, -48.0, 48.0).used(self.on[i]));
            inputs.push(surge_hertz(frequency, band.frequency).used(self.on[i]));
            inputs.push(
                Input::parameter(bandwidth, band.bandwidth, Combines::Adds)
                    .unit("octaves")
                    .range(0.0, 5.0)
                    .used(self.on[i]),
            );
        }
        inputs.push(surge_db("gain", self.gain, -48.0, 48.0));
        inputs.push(bipolar("mix", self.mix));
        inputs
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
        Each::<EqVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let on = self.on;
        let rate = config.sample_rate;
        Each::build(numbering.count, move || EqVoice(ParametricEq::new(on, rate)))
    }
}

impl Voice for EqVoice {
    /// A voice let go, or heard again after standing still, begins afresh, as Surge's effect
    /// does when it is suspended.
    fn ended(&mut self) {
        self.0 = self.0.fresh();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(SurgeEq::AUDIO);
        let bands: [[&[f32]; 3]; 3] =
            std::array::from_fn(|i| std::array::from_fn(|j| inputs.mono(SurgeEq::band(i) + j)));
        let gain = inputs.mono(SurgeEq::GAIN);
        let mix = inputs.mono(SurgeEq::MIX);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let c = EqControls {
                bands: std::array::from_fn(|i| Band {
                    gain: bands[i][0][at],
                    frequency: bands[i][1][at],
                    bandwidth: bands[i][2][at],
                }),
                gain: gain[at],
                mix: mix[at],
            };
            [left[at], right[at]] = self.0.next([sound[0][at], sound[1][at]], &c);
        }
    }
}

/// Surge XT's Graphic EQ: eleven bands at fixed frequencies, half an octave wide, each of which
/// may be switched off, and a gain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeGraphicEq {
    pub on: [bool; 11],
    pub gains: [f32; 11],
    pub gain: f32,
}

impl SurgeGraphicEq {
    pub const AUDIO: usize = 0;
    /// Band n's gain, from 0 for 30 Hz to 10 for 16 kHz.
    pub const fn band(n: usize) -> usize {
        1 + n
    }
    pub const GAIN: usize = 12;
}

impl Default for SurgeGraphicEq {
    /// Surge's defaults: every band on and flat.
    fn default() -> Self {
        Self { on: [true; 11], gains: [0.0; 11], gain: 0.0 }
    }
}

const GRAPHIC_NAMES: [&str; 11] =
    ["30 Hz", "60 Hz", "120 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "4 kHz", "8 kHz", "12 kHz", "16 kHz"];

struct GraphicVoice(GraphicEq);

impl ModuleSpec for SurgeGraphicEq {
    fn name(&self) -> &'static str {
        "effects/surge xt/graphic eq"
    }

    fn short_name(&self) -> &'static str {
        "graphic EQ"
    }

    fn settings(&self) -> Vec<Setting> {
        (0..11)
            .map(|i| Setting { category: "bands", name: GRAPHIC_NAMES[i], value: SettingValue::Switch(self.on[i]) })
            .collect()
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        let i = GRAPHIC_NAMES.iter().position(|&n| n == name).ok_or(EditError::NoSuchSetting)?;
        changed.on[i] = change.switch()?;
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let mut inputs = vec![Input::audio("audio")];
        for i in 0..11 {
            inputs.push(surge_db(GRAPHIC_NAMES[i], self.gains[i], -24.0, 24.0).used(self.on[i]));
        }
        inputs.push(surge_db("gain", self.gain, -48.0, 48.0));
        inputs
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
        Each::<GraphicVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let on = self.on;
        let rate = config.sample_rate;
        Each::build(numbering.count, move || GraphicVoice(GraphicEq::new(on, rate)))
    }
}

impl Voice for GraphicVoice {
    /// A voice let go, or heard again after standing still, begins afresh.
    fn ended(&mut self) {
        self.0 = self.0.fresh();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(SurgeGraphicEq::AUDIO);
        let bands: [&[f32]; 11] = std::array::from_fn(|i| inputs.mono(SurgeGraphicEq::band(i)));
        let gain = inputs.mono(SurgeGraphicEq::GAIN);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let gains = bands.map(|b| b[at]);
            [left[at], right[at]] = self.0.next([sound[0][at], sound[1][at]], &gains, gain[at]);
        }
    }
}
