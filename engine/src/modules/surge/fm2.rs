//! The FM2 oscillator: Surge XT's FM2, a sine carrier bent by two sine modulators at whole
//! ratios of it, offset apart, with feedback. The arithmetic is calmsynth_dsp::surge::fm2; here
//! are the module's ports.
//!
//! It runs at twice the host's rate and is brought down by Surge's halfband, its controls taken
//! every 32 samples from the note, and its FM input raised by the halfband, as the SXT classic
//! oscillator does (classic.rs says why). Both sides are the same, as Surge's are. How each
//! port maps to Surge's parameter:
//!
//! * M1 amount, M2 amount, M1/2 phase: as Surge's, 0 to 1 for 0 to 100 %;
//! * M1/2 offset: Surge's value in the hertz it shows, -10 to 10, its extended range reached by
//!   going on to -1000 and 1000 (Surge's value times 100 where extended);
//! * feedback: -1 to 1 for -100 % to 100 %, on to -4 and 4 for the extended range;
//! * FM depth: Surge's scene FM depth as a gain, 10^(dB / 20);
//! * M1 ratio, M2 ratio, and feedback type: settings, as Surge's ratios are never modulated.
//!
//! Tested in dsp/src/surge/fm2.rs (a sine unmodulated, Bessel sidebands, extremes bounded) and
//! testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};
use calmsynth_dsp::surge::fm2::{Controls, Fm2, Setup};
use calmsynth_dsp::surge::note_of;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::ports::FEEDBACK_TYPES;

/// Surge XT's FM2 oscillator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeFm2 {
    pub pitch: f32,
    pub tracking: f64,
    pub m1_amount: f32,
    pub m2_amount: f32,
    /// Surge's hertz.
    pub offset: f32,
    pub phase: f32,
    pub feedback: f32,
    pub drift: f32,
    pub fm_depth: f32,
    pub m1_ratio: u32,
    pub m2_ratio: u32,
    pub vintage: bool,
    pub retrigger: bool,
}

impl SurgeFm2 {
    pub const PITCH: usize = 0;
    pub const M1_AMOUNT: usize = 3;
    pub const M2_AMOUNT: usize = 4;
    pub const OFFSET: usize = 5;
    pub const PHASE: usize = 6;
    pub const FEEDBACK: usize = 7;
    pub const DRIFT: usize = 8;
    pub const FM: usize = 9;
    pub const FM_DEPTH: usize = 10;
}

impl Default for SurgeFm2 {
    /// Surge's defaults: no modulation, both ratios 1, the wave begun at a random place.
    fn default() -> Self {
        Self {
            pitch: 0.0,
            tracking: 1.0,
            m1_amount: 0.0,
            m2_amount: 0.0,
            offset: 0.0,
            phase: 0.0,
            feedback: 0.0,
            drift: 0.0,
            fm_depth: 0.0,
            m1_ratio: 1,
            m2_ratio: 1,
            vintage: false,
            retrigger: false,
        }
    }
}

struct Fm2Voice {
    /// What is left of Surge's twice the rate: one within a flow at 2x (super::twice).
    factor: Factor,
    osc: Fm2,
    raiser: Raiser,
    lowerer: Lowerer,
    begin: bool,
}

impl ModuleSpec for SurgeFm2 {
    fn name(&self) -> &'static str {
        "FM2 (Surge XT)"
    }

    fn short_name(&self) -> &'static str {
        "FM2 osc"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "M1 ratio",
                value: SettingValue::Whole { value: i64::from(self.m1_ratio), least: 1, most: 32 },
            },
            Setting {
                category: "",
                name: "M2 ratio",
                value: SettingValue::Whole { value: i64::from(self.m2_ratio), least: 1, most: 32 },
            },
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
            "M1 ratio" => changed.m1_ratio = change.whole(1, 32)? as u32,
            "M2 ratio" => changed.m2_ratio = change.whole(1, 32)? as u32,
            "feedback type" => changed.vintage = change.choice(FEEDBACK_TYPES)? == 1,
            "retrigger" => changed.retrigger = change.switch()?,
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::pitch("pitch", self.pitch, self.tracking),
            crate::tuned::ratio(crate::Signal::Stereo),
            crate::tuned::linear(crate::Signal::Stereo, true),
            Input::parameter("M1 amount", self.m1_amount, Combines::Adds),
            Input::parameter("M2 amount", self.m2_amount, Combines::Adds),
            Input::parameter("M1/2 offset", self.offset, Combines::Adds)
                .unit("hertz")
                .range(-10.0, 10.0)
                .depth(-1.0, 1.0)
                .nudged_by(0.1),
            Input::parameter("M1/2 phase", self.phase, Combines::Adds),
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
        Each::<Fm2Voice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (factor, rate) = super::twice(config);
        let setup = Setup {
            m1_ratio: self.m1_ratio,
            m2_ratio: self.m2_ratio,
            vintage: self.vintage,
            retrigger: self.retrigger,
        };
        // Each voice seeded by the patch's number for it, so a patch split among shards seeds
        // its voices as one that is not (docs/engine/planning.md, section 7).
        let mut own = 0;
        Each::build(numbering.count, || {
            let voice = numbering.number(own) as u64 + 1;
            own += 1;
            Fm2Voice {
                osc: Fm2::new(setup, rate, voice),
                factor,
                raiser: Raiser::default(),
                lowerer: Lowerer::default(),
                begin: true,
            }
        })
    }
}

fn controls(inputs: &VoiceInputs<'_>, at: usize) -> Controls {
    type C = SurgeFm2;
    Controls {
        m1_amount: inputs.mono(C::M1_AMOUNT)[at],
        m2_amount: inputs.mono(C::M2_AMOUNT)[at],
        offset: inputs.mono(C::OFFSET)[at],
        phase: inputs.mono(C::PHASE)[at],
        feedback: inputs.mono(C::FEEDBACK)[at],
        drift: inputs.mono(C::DRIFT)[at],
        fm_depth: inputs.mono(C::FM_DEPTH)[at],
    }
}

impl Voice for Fm2Voice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let pitch = inputs.stereo(SurgeFm2::PITCH)[0];
        let fm = inputs.mono(SurgeFm2::FM);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            if self.begin {
                self.osc.init(controls(&inputs, at));
                self.begin = false;
            }
            let mut raised = [0.0f32; 2];
            self.raiser.raise(self.factor, fm[at], &mut raised);
            let mut high = [0.0f32; 2];
            for (k, &fm) in raised[..self.factor.times()].iter().enumerate() {
                if self.osc.at_block_start() {
                    self.osc.begin_block(note_of(pitch[at]), controls(&inputs, at));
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
