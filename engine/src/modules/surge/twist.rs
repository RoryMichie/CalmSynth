//! The twist oscillator: Surge XT's Twist, Mutable Instruments' Plaits with its sixteen
//! engines. The arithmetic is calmsynth_dsp::surge::twist and calmsynth_dsp::plaits; here are the
//! module's ports.
//!
//! It runs at twice the host's rate and is brought down by Surge's halfband, its controls taken
//! every 32 samples from the note, as the classic oscillator does (classic.rs says why). It is
//! stereo where aux mix pans, else the same on both sides. How each port maps to Surge's
//! parameter:
//!
//! * harmonics, timbre, morph, aux mix: 0 to 1 for Surge's -100 % to 100 % (Surge shows the
//!   unipolar ones as 0 to 100 %, which is this); the importer takes (value + 1) / 2;
//! * LPG response, LPG decay: as Surge's, 0 to 1 for 0 to 100 %;
//! * drift: as Surge's, 0 to 1;
//! * FM depth: Surge's scene FM depth as a gain, 10^(dB / 20);
//! * engine: a setting, Surge's Engine menu in its order;
//! * LPG: a setting, on where Surge's LPG Response is not deactivated;
//! * aux mode: a setting, "mix" or "pan", Surge's Aux Mix with its extended range off or on, which
//!   changes what the control means rather than how far it goes;
//! * FM routed: a setting, on where Surge's scene routes FM to this oscillator; Plaits then runs a
//!   sample at a time and its note follows the FM input, which it does not otherwise;
//! * retrigger and character: as the other SXT oscillators have them.
//!
//! Tested in dsp/src/surge/twist.rs and testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};
use calmsynth_dsp::plaits::engines::NAMES;
use calmsynth_dsp::surge::common::Character;
use calmsynth_dsp::surge::note_of;
use calmsynth_dsp::surge::twist::{Controls, Setup, Twist};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::{CHARACTERS, character_choice, character_of};

const AUX_MODES: &[&str] = &["mix", "pan"];

/// Surge XT's Twist oscillator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeTwist {
    pub pitch: f32,
    pub tracking: f64,
    pub harmonics: f32,
    pub timbre: f32,
    pub morph: f32,
    pub aux_mix: f32,
    pub lpg_response: f32,
    pub lpg_decay: f32,
    pub drift: f32,
    pub fm_depth: f32,
    pub engine: usize,
    pub lpg: bool,
    pub pan: bool,
    pub fm: bool,
    pub retrigger: bool,
    pub character: Character,
}

impl SurgeTwist {
    pub const PITCH: usize = 0;
    pub const HARMONICS: usize = 1;
    pub const TIMBRE: usize = 2;
    pub const MORPH: usize = 3;
    pub const AUX_MIX: usize = 4;
    pub const LPG_RESPONSE: usize = 5;
    pub const LPG_DECAY: usize = 6;
    pub const DRIFT: usize = 7;
    pub const FM: usize = 8;
    pub const FM_DEPTH: usize = 9;
}

impl Default for SurgeTwist {
    /// Surge's defaults: the Waveforms engine, every control at its middle, all OUT, the LPG off.
    fn default() -> Self {
        Self {
            pitch: 0.0,
            tracking: 1.0,
            harmonics: 0.5,
            timbre: 0.5,
            morph: 0.5,
            aux_mix: 0.0,
            lpg_response: 0.0,
            lpg_decay: 0.0,
            drift: 0.0,
            fm_depth: 0.0,
            engine: 0,
            lpg: false,
            pan: false,
            fm: false,
            retrigger: false,
            character: Character::Neutral,
        }
    }
}

struct TwistVoice {
    /// What is left of Surge's twice the rate: one within a flow at 2x (super::twice).
    factor: Factor,
    osc: Twist,
    raiser: Raiser,
    lowerer: [Lowerer; 2],
    begin: bool,
}

impl SurgeTwist {
    fn setup(&self) -> Setup {
        Setup {
            engine: self.engine,
            lpg: self.lpg,
            pan: self.pan,
            fm: self.fm,
            retrigger: self.retrigger,
            character: self.character,
        }
    }
}

impl ModuleSpec for SurgeTwist {
    fn name(&self) -> &'static str {
        "oscillators/surge xt/twist"
    }

    fn short_name(&self) -> &'static str {
        "twist"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "engine",
                value: SettingValue::Choice { chosen: self.engine.min(NAMES.len() - 1), options: &NAMES },
            },
            Setting { category: "", name: "LPG", value: SettingValue::Switch(self.lpg) },
            Setting {
                category: "",
                name: "aux mode",
                value: SettingValue::Choice { chosen: usize::from(self.pan), options: AUX_MODES },
            },
            Setting { category: "", name: "FM routed", value: SettingValue::Switch(self.fm) },
            Setting { category: "", name: "retrigger", value: SettingValue::Switch(self.retrigger) },
            Setting {
                category: "",
                name: "character",
                value: SettingValue::Choice { chosen: character_choice(self.character), options: CHARACTERS },
            },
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
            "engine" => changed.engine = change.choice(&NAMES)?,
            "LPG" => changed.lpg = change.switch()?,
            "aux mode" => changed.pan = change.choice(AUX_MODES)? == 1,
            "FM routed" => changed.fm = change.switch()?,
            "retrigger" => changed.retrigger = change.switch()?,
            "character" => changed.character = character_of(change.choice(CHARACTERS)?),
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::pitch("pitch", self.pitch, self.tracking),
            Input::parameter("harmonics", self.harmonics, Combines::Adds),
            Input::parameter("timbre", self.timbre, Combines::Adds),
            Input::parameter("morph", self.morph, Combines::Adds),
            Input::parameter("aux mix", self.aux_mix, Combines::Adds),
            // Without the LPG Plaits is never triggered, and bypasses the gate and its decay.
            Input::parameter("LPG response", self.lpg_response, Combines::Adds).used(self.lpg),
            Input::parameter("LPG decay", self.lpg_decay, Combines::Adds).used(self.lpg),
            Input::parameter("drift", self.drift, Combines::Adds),
            // Unrouted, the FM input is never read into Plaits.
            Input::mono_audio("FM").used(self.fm),
            Input::parameter("FM depth", self.fm_depth, Combines::Adds).range(0.0, 16.0).depth(0.0, 1.0).used(self.fm),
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
        Each::<TwistVoice>::memory(voices) + voices * (Twist::memory(self.engine) - size_of::<Twist>())
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (factor, rate) = super::twice(config);
        let setup = self.setup();
        // Each voice seeded by the patch's number for it, so a patch split among shards seeds
        // its voices as one that is not (docs/engine/planning.md, section 7).
        let mut own = 0;
        Each::build(numbering.count, || {
            let voice = numbering.number(own) as u64 + 1;
            own += 1;
            TwistVoice {
                osc: Twist::new(setup, rate, voice),
                factor,
                raiser: Raiser::default(),
                lowerer: [Lowerer::default(), Lowerer::default()],
                begin: true,
            }
        })
    }
}

fn controls(inputs: &VoiceInputs<'_>, at: usize) -> Controls {
    type C = SurgeTwist;
    Controls {
        harmonics: inputs.mono(C::HARMONICS)[at],
        timbre: inputs.mono(C::TIMBRE)[at],
        morph: inputs.mono(C::MORPH)[at],
        aux_mix: inputs.mono(C::AUX_MIX)[at],
        lpg_response: inputs.mono(C::LPG_RESPONSE)[at],
        lpg_decay: inputs.mono(C::LPG_DECAY)[at],
        drift: inputs.mono(C::DRIFT)[at],
        fm_depth: inputs.mono(C::FM_DEPTH)[at],
    }
}

impl Voice for TwistVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let pitch = inputs.stereo(SurgeTwist::PITCH)[0];
        let fm = inputs.mono(SurgeTwist::FM);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            if self.begin {
                self.osc.init(note_of(pitch[at]), controls(&inputs, at), note.gate);
                self.begin = false;
            }
            let mut raised = [0.0f32; 2];
            self.raiser.raise(self.factor, fm[at], &mut raised);
            let mut high = [[0.0f32; 2]; 2];
            for (k, &fm) in raised[..self.factor.times()].iter().enumerate() {
                if self.osc.at_block_start() {
                    self.osc.begin_block(note_of(pitch[at]), controls(&inputs, at), note.gate);
                }
                self.osc.push_fm(fm);
                let [l, r] = self.osc.next();
                high[0][k] = l;
                high[1][k] = r;
            }
            left[at] = self.lowerer[0].lower(self.factor, &mut high[0]);
            right[at] = self.lowerer[1].lower(self.factor, &mut high[1]);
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
        self.lowerer = [Lowerer::default(), Lowerer::default()];
    }
}
