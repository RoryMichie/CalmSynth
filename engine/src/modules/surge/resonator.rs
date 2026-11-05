//! The resonator XT: Surge XT's Resonator, three resonant filters in parallel after an
//! asymmetric waveshaper, run at twice the rate (calmsynth_dsp::surge::effects::resonator has
//! how). Global when made, and not late.
//!
//! Its controls, and how a Surge patch's stored values become them:
//!
//! * frequency 1, 2, 3: hertz, `440 * 2^(v / 12)` of Surge's semitones. Each is held, modulation
//!   and all, to its band's range, band 1 to 60-300 Hz, band 2 to 300-1500 Hz, band 3 to
//!   1500-7500 Hz, as Surge holds them; with "frequency N extended" on (Surge's extended range),
//!   every band reaches from 60 Hz to 7.5 kHz.
//! * resonance 1, 2, 3: Surge's 0 to 1 as it is, held there, modulation and all, unless
//!   "resonance N extended" is on (Surge's extended range), where it is taken as it comes.
//! * gain 1, 2, 3: a multiplier, Surge's amplitude cubed (its default 0.7937 is 0.5, -6 dB).
//! * the extended switches default to on, as this module had every band before it heeded
//!   Surge's flags; the importer sets each from Surge's.
//! * gain: dB as Surge's, -48 to 48.
//! * mix: Surge's percent as 0 to 1.
//! * mode (a setting): Surge's Mode, low pass, band pass, band pass + notch, high pass, in its
//!   order (0 to 3).
//!
//! Where it differs from Surge: nothing but rounding (the dsp file's header).
//!
//! Tested in calmsynth_dsp::surge::effects::resonator and testing/tests/surge_effects_filters.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::effects::resonator::{Extended, MODES, Resonator, Settings};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Surge XT's Resonator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeResonator {
    pub mode: usize,
    pub frequency: [f32; 3],
    pub resonance: [f32; 3],
    pub band_gain: [f32; 3],
    pub gain: f32,
    pub mix: f32,
    pub extended: Extended,
}

/// The extended switches' names: each band's frequency, then each band's resonance.
const EXTENDED: [[&str; 3]; 2] = [
    ["frequency 1 extended", "frequency 2 extended", "frequency 3 extended"],
    ["resonance 1 extended", "resonance 2 extended", "resonance 3 extended"],
];

impl SurgeResonator {
    pub const AUDIO: usize = 0;
    /// Band i's frequency, resonance, and gain are FREQUENCY + 3 i, RESONANCE + 3 i, BAND_GAIN + 3 i.
    pub const FREQUENCY: usize = 1;
    pub const RESONANCE: usize = 2;
    pub const BAND_GAIN: usize = 3;
    pub const GAIN: usize = 10;
    pub const MIX: usize = 11;
}

impl Default for SurgeResonator {
    /// Surge's defaults: band pass, 150, 700, and 3,500 Hz, resonance 0.75, each band at -6 dB,
    /// all wet.
    fn default() -> Self {
        Self {
            mode: 1,
            frequency: [150.0, 700.0, 3_500.0],
            resonance: [0.75; 3],
            band_gain: [0.5; 3],
            gain: 0.0,
            mix: 1.0,
            extended: Extended::default(),
        }
    }
}

struct ResonatorVoice(Resonator);

impl ModuleSpec for SurgeResonator {
    fn name(&self) -> &'static str {
        "resonator XT"
    }

    fn short_name(&self) -> &'static str {
        "resonator XT"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![Setting {
            category: "",
            name: "mode",
            value: SettingValue::Choice { chosen: self.mode.min(MODES.len() - 1), options: MODES },
        }];
        for (names, on) in EXTENDED.iter().zip([self.extended.frequency, self.extended.resonance]) {
            for (name, on) in names.iter().zip(on) {
                settings.push(Setting { category: "", name, value: SettingValue::Switch(on) });
            }
        }
        settings
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        if name == "mode" {
            changed.mode = change.choice(MODES)?;
        } else if let Some(i) = EXTENDED[0].iter().position(|&n| n == name) {
            changed.extended.frequency[i] = change.switch()?;
        } else if let Some(i) = EXTENDED[1].iter().position(|&n| n == name) {
            changed.extended.resonance[i] = change.switch()?;
        } else {
            return Err(EditError::NoSuchSetting);
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        const NAMES: [[&str; 3]; 3] = [
            ["frequency 1", "resonance 1", "gain 1"],
            ["frequency 2", "resonance 2", "gain 2"],
            ["frequency 3", "resonance 3", "gain 3"],
        ];
        let mut inputs = vec![Input::audio("audio")];
        for (i, [frequency, resonance, gain]) in NAMES.into_iter().enumerate() {
            inputs.push(
                Input::parameter(frequency, self.frequency[i], Combines::Multiplies).unit("Hz").range(60.0, 7_500.0),
            );
            inputs.push(Input::parameter(resonance, self.resonance[i], Combines::Adds));
            inputs.push(Input::parameter(gain, self.band_gain[i], Combines::Multiplies));
        }
        inputs.push(Input::parameter("gain", self.gain, Combines::Adds).unit("dB").range(-48.0, 48.0).nudged_by(1.0));
        inputs.push(Input::parameter("mix", self.mix, Combines::Adds));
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
        Each::<ResonatorVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || ResonatorVoice(Resonator::new(self.mode, self.extended, config.sample_rate)))
    }
}

impl Voice for ResonatorVoice {
    /// A voice let go, or heard again after standing still, forgets what rings.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type R = SurgeResonator;
        let sound = inputs.stereo(R::AUDIO);
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            let settings = if self.0.at_block_start() {
                let band = |port: usize| [0, 1, 2].map(|i| inputs.mono(port + 3 * i)[at]);
                Settings {
                    frequency: band(R::FREQUENCY),
                    resonance: band(R::RESONANCE),
                    band_gain: band(R::BAND_GAIN),
                    gain: inputs.mono(R::GAIN)[at],
                    mix: inputs.mono(R::MIX)[at],
                }
            } else {
                Settings { frequency: [0.0; 3], resonance: [0.0; 3], band_gain: [0.0; 3], gain: 0.0, mix: 0.0 }
            };
            let [l, r] = self.0.next(x, &settings);
            left[at] = l;
            right[at] = r;
        }
    }
}
