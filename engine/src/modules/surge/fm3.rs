//! The FM3 oscillator: Surge XT's FM3, a sine carrier bent by three sine modulators, two at
//! a ratio of it or at fixed frequencies, the third always at a fixed frequency, with feedback.
//! The arithmetic is calmsynth_dsp::surge::fm3; here are the module's ports, in natural units
//! where Surge's are not.
//!
//! It runs at twice the host's rate and is brought down by Surge's halfband, its controls taken
//! every 32 samples from the note, and its FM input raised by the halfband, as the SXT classic
//! oscillator does (classic.rs says why). Both sides are the same, as Surge's are. How each
//! port maps to Surge's parameter:
//!
//! * M1, M2, M3 amount: as Surge's, 0 to 1 for 0 to 100 %;
//! * M1 ratio, M2 ratio: the ratio itself. Surge's value v is the ratio where its range is not
//!   extended; where it is, the ratio is (v - 16) * 31 / 16 + 1 above 16 and one over
//!   (16 - v) * 31 / 16 + 1 at or below it, 1/32 to 32;
//! * M1 frequency, M2 frequency, with their settings on (Surge's absolute): hertz,
//!   8.1758 * 2^(n / 12) for the note n = 69 + 69 (v - 16) / 16 of Surge's value;
//! * M3 frequency: hertz, 261.63 * 2^(v / 12) of Surge's v;
//! * feedback: -1 to 1 for -100 % to 100 %, on to -4 and 4 for the extended range;
//! * FM depth: Surge's scene FM depth as a gain, 10^(dB / 20).
//!
//! Tested in dsp/src/surge/fm3.rs (Bessel sidebands, modulator 3 fixed, a negative ratio
//! inverted, extremes bounded) and testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};
use calmsynth_dsp::surge::fm3::{Controls, Fm3, Setup};
use calmsynth_dsp::surge::note_of;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::ports::FEEDBACK_TYPES;

/// Surge XT's FM3 oscillator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeFm3 {
    pub pitch: f32,
    pub tracking: f64,
    pub m1_amount: f32,
    pub m1_ratio: f32,
    /// Hertz.
    pub m1_frequency: f32,
    pub m2_amount: f32,
    pub m2_ratio: f32,
    pub m2_frequency: f32,
    pub m3_amount: f32,
    pub m3_frequency: f32,
    pub feedback: f32,
    pub drift: f32,
    pub fm_depth: f32,
    pub m1_absolute: bool,
    pub m2_absolute: bool,
    pub vintage: bool,
    pub retrigger: bool,
}

impl SurgeFm3 {
    pub const PITCH: usize = 0;
    pub const M1_AMOUNT: usize = 3;
    pub const M1_RATIO: usize = 4;
    pub const M1_FREQUENCY: usize = 5;
    pub const M2_AMOUNT: usize = 6;
    pub const M2_RATIO: usize = 7;
    pub const M2_FREQUENCY: usize = 8;
    pub const M3_AMOUNT: usize = 9;
    pub const M3_FREQUENCY: usize = 10;
    pub const FEEDBACK: usize = 11;
    pub const DRIFT: usize = 12;
    pub const FM: usize = 13;
    pub const FM_DEPTH: usize = 14;
}

/// Middle C, where Surge's M3 Frequency rests.
const MIDDLE_C: f32 = 261.625_58;

impl Default for SurgeFm3 {
    /// Surge's defaults: no modulation, both ratios 1 (or 440 Hz where absolute), modulator 3 at
    /// middle C, the wave begun at a random place.
    fn default() -> Self {
        Self {
            pitch: 0.0,
            tracking: 1.0,
            m1_amount: 0.0,
            m1_ratio: 1.0,
            m1_frequency: 440.0,
            m2_amount: 0.0,
            m2_ratio: 1.0,
            m2_frequency: 440.0,
            m3_amount: 0.0,
            m3_frequency: MIDDLE_C,
            feedback: 0.0,
            drift: 0.0,
            fm_depth: 0.0,
            m1_absolute: false,
            m2_absolute: false,
            vintage: false,
            retrigger: false,
        }
    }
}

struct Fm3Voice {
    /// What is left of Surge's twice the rate: one within a flow at 2x (super::twice).
    factor: Factor,
    osc: Fm3,
    raiser: Raiser,
    lowerer: Lowerer,
    m1_absolute: bool,
    m2_absolute: bool,
    begin: bool,
}

fn frequency_input(name: &'static str, rest: f32, lowest: f32, highest: f32) -> Input {
    Input::parameter(name, rest, Combines::Adds)
        .unit("Hz")
        .pitched()
        .range(lowest, highest)
        .depth(0.0, 100.0)
        .nudged_by(10.0)
}

impl ModuleSpec for SurgeFm3 {
    fn name(&self) -> &'static str {
        "FM3 (Surge XT)"
    }

    fn short_name(&self) -> &'static str {
        "FM3 osc"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting { category: "", name: "M1 fixed frequency", value: SettingValue::Switch(self.m1_absolute) },
            Setting { category: "", name: "M2 fixed frequency", value: SettingValue::Switch(self.m2_absolute) },
            Setting {
                category: "",
                name: "feedback type",
                value: SettingValue::Choice { chosen: usize::from(self.vintage), options: FEEDBACK_TYPES },
            },
            Setting { category: "", name: "retrigger", value: SettingValue::Switch(self.retrigger) },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Number { value: self.tracking, unit: "" },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "M1 fixed frequency" => changed.m1_absolute = change.switch()?,
            "M2 fixed frequency" => changed.m2_absolute = change.switch()?,
            "feedback type" => changed.vintage = change.choice(FEEDBACK_TYPES)? == 1,
            "retrigger" => changed.retrigger = change.switch()?,
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let ratio =
            |name, rest| Input::parameter(name, rest, Combines::Adds).range(0.0, 32.0).depth(0.0, 1.0).nudged_by(0.5);
        vec![
            Input::pitch("pitch", self.pitch, self.tracking),
            crate::tuned::ratio(crate::Signal::Stereo),
            crate::tuned::linear(crate::Signal::Stereo, true),
            Input::parameter("M1 amount", self.m1_amount, Combines::Adds),
            ratio("M1 ratio", self.m1_ratio).used(!self.m1_absolute),
            frequency_input("M1 frequency", self.m1_frequency, 8.18, 23_679.6).used(self.m1_absolute),
            Input::parameter("M2 amount", self.m2_amount, Combines::Adds),
            ratio("M2 ratio", self.m2_ratio).used(!self.m2_absolute),
            frequency_input("M2 frequency", self.m2_frequency, 8.18, 23_679.6).used(self.m2_absolute),
            Input::parameter("M3 amount", self.m3_amount, Combines::Adds),
            frequency_input("M3 frequency", self.m3_frequency, 8.18, 14_917.24),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("drift", self.drift, Combines::Adds),
            Input::mono_audio("FM"),
            Input::parameter("FM depth", self.fm_depth, Combines::Adds).range(0.0, 16.0).depth(0.0, 1.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<Fm3Voice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (factor, rate) = super::twice(config);
        let setup = Setup {
            m1_absolute: self.m1_absolute,
            m2_absolute: self.m2_absolute,
            vintage: self.vintage,
            retrigger: self.retrigger,
        };
        // Each voice seeded by the patch's number for it, so a patch split among shards seeds
        // its voices as one that is not (docs/engine/planning.md, section 7).
        let mut own = 0;
        Each::build(numbering.count, || {
            let voice = numbering.number(own) as u64 + 1;
            own += 1;
            Fm3Voice {
                osc: Fm3::new(setup, rate, voice),
                factor,
                raiser: Raiser::default(),
                lowerer: Lowerer::default(),
                m1_absolute: self.m1_absolute,
                m2_absolute: self.m2_absolute,
                begin: true,
            }
        })
    }
}

impl Fm3Voice {
    fn controls(&self, inputs: &VoiceInputs<'_>, at: usize) -> Controls {
        type C = SurgeFm3;
        let modulator = |absolute: bool, ratio: usize, frequency: usize| {
            if absolute { note_of(inputs.mono(frequency)[at]) } else { inputs.mono(ratio)[at] }
        };
        Controls {
            m1_amount: inputs.mono(C::M1_AMOUNT)[at],
            m2_amount: inputs.mono(C::M2_AMOUNT)[at],
            m3_amount: inputs.mono(C::M3_AMOUNT)[at],
            m1: modulator(self.m1_absolute, C::M1_RATIO, C::M1_FREQUENCY),
            m2: modulator(self.m2_absolute, C::M2_RATIO, C::M2_FREQUENCY),
            m3_note: note_of(inputs.mono(C::M3_FREQUENCY)[at]),
            feedback: inputs.mono(C::FEEDBACK)[at],
            drift: inputs.mono(C::DRIFT)[at],
            fm_depth: inputs.mono(C::FM_DEPTH)[at],
        }
    }
}

impl Voice for Fm3Voice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let pitch = inputs.stereo(SurgeFm3::PITCH)[0];
        let fm = inputs.mono(SurgeFm3::FM);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            if self.begin {
                self.osc.init();
                self.begin = false;
            }
            let mut raised = [0.0f32; 2];
            self.raiser.raise(self.factor, fm[at], &mut raised);
            let mut high = [0.0f32; 2];
            for (k, &fm) in raised[..self.factor.times()].iter().enumerate() {
                if self.osc.at_block_start() {
                    self.osc.begin_block(note_of(pitch[at]), self.controls(&inputs, at));
                }
                high[k] = self.osc.next(fm);
            }
            left[at] = self.lowerer.lower(self.factor, &mut high);
            right[at] = left[at];
        }
    }

    fn note_on(&mut self, _: bool) {
        self.begin = true;
    }

    fn restart(&mut self) {
        self.begin = true;
    }

    fn ended(&mut self) {
        self.begin = true;
        self.raiser = Raiser::default();
        self.lowerer = Lowerer::default();
    }
}
