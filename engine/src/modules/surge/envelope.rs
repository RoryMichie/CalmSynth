//! The envelope XT: Surge XT's envelope, its digital and analog modes and its curves, worked out
//! once a block of 32 samples and moved in a line across each, as Surge's voice moves its gain.
//! The arithmetic is calmsynth_dsp::surge::envelope; here are the module's ports.
//!
//! Its times are in seconds, where Surge's are log2 of seconds: Surge's -8 to 5 is 1/256 s to
//! 32 s, and an attack of 1/256 s or less, Surge's shortest, is none at all. Modulated past those
//! ends, they are taken as they come, as Surge takes its own. It opens with the key
//! and its gate input together, as CalmSynth's own envelope does, and each opening begins its
//! blocks afresh; a closing is heard at the next block, as Surge hears a key let go.
//!
//! Its retrigger input begins it again where a gate opens there, as a Surge LFO's step sequencer
//! or MSEG retriggers its voice's envelopes (SurgeVoice, `retriggerFrom`): from nothing, or from
//! where it is ("retrigger from"), as Surge's does for a voice per key or a mono voice restarting
//! from its latest; not once released.
//!
//! Tested in dsp/src/surge/envelope.rs (a linear attack's timing, each decay curve reaching the
//! sustain, a cubic release, the analog mode's charge and discharge, a frozen release) and
//! testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::envelope::{Controls, SHORTEST, Setup, SurgeEnvelope};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Gate, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const ATTACK_SHAPES: &[&str] = &["convex", "linear", "concave"];
const STAGE_SHAPES: &[&str] = &["linear", "quadratic", "cubic"];
const MODES: &[&str] = &["digital", "analog"];
const RETRIGGER_FROM: &[&str] = &["nothing", "where it is"];

/// Surge XT's envelope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeEnvelopeModule {
    /// Seconds.
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub setup: Setup,
    /// A retrigger begins it from where it is, not from nothing.
    pub retrigger_from_level: bool,
}

impl SurgeEnvelopeModule {
    pub const GATE: usize = 0;
    pub const ATTACK: usize = 1;
    pub const DECAY: usize = 2;
    pub const SUSTAIN: usize = 3;
    pub const RELEASE: usize = 4;
    pub const RETRIGGER: usize = 5;
}

impl Default for SurgeEnvelopeModule {
    /// Surge's amp envelope as its init patch has it: no attack, a quarter-second decay, full
    /// sustain, a release of 1/32 s, linear attack and decay, cubic release, digital.
    fn default() -> Self {
        Self {
            attack: 2f32.powf(SHORTEST),
            decay: 0.25,
            sustain: 1.0,
            release: 2f32.powf(-5.0),
            setup: Setup::default(),
            retrigger_from_level: false,
        }
    }
}

struct EnvelopeVoice {
    envelope: SurgeEnvelope,
    heard: Gate,
    gate_was: bool,
    again: bool,
    retriggers: Gate,
    from_level: bool,
}

/// Seconds as Surge's log2 of seconds.
fn surge_time(seconds: f32) -> f32 {
    libm::log2f(seconds.max(1e-9))
}

impl ModuleSpec for SurgeEnvelopeModule {
    fn name(&self) -> &'static str {
        "modulators/surge xt/envelope"
    }

    fn settings(&self) -> Vec<Setting> {
        let choice = |chosen: usize, options: &'static [&'static str]| SettingValue::Choice { chosen, options };
        vec![
            Setting { category: "", name: "mode", value: choice(usize::from(self.setup.analog), MODES) },
            Setting { category: "", name: "attack shape", value: choice(self.setup.attack_shape, ATTACK_SHAPES) },
            Setting { category: "", name: "decay shape", value: choice(self.setup.decay_shape, STAGE_SHAPES) },
            Setting { category: "", name: "release shape", value: choice(self.setup.release_shape, STAGE_SHAPES) },
            Setting { category: "", name: "freeze release", value: SettingValue::Switch(self.setup.frozen_release) },
            Setting {
                category: "",
                name: "retrigger from",
                value: choice(usize::from(self.retrigger_from_level), RETRIGGER_FROM),
            },
        ]
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        // A frozen release holds its level, never shaping the fall.
        if self.setup.analog {
            vec!["attack shape", "decay shape", "release shape"]
        } else if self.setup.frozen_release {
            vec!["release shape"]
        } else {
            Vec::new()
        }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "mode" => changed.setup.analog = change.choice(MODES)? == 1,
            "attack shape" => changed.setup.attack_shape = change.choice(ATTACK_SHAPES)?,
            "decay shape" => changed.setup.decay_shape = change.choice(STAGE_SHAPES)?,
            "release shape" => changed.setup.release_shape = change.choice(STAGE_SHAPES)?,
            "freeze release" => changed.setup.frozen_release = change.switch()?,
            "retrigger from" => changed.retrigger_from_level = change.choice(RETRIGGER_FROM)? == 1,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let time = |name, rest: f32| {
            Input::parameter(name, rest, Combines::Adds)
                .unit("seconds")
                .range(0.0, 32.0)
                .depth(0.0, 0.1)
                .nudged_by(0.01)
        };
        vec![
            Input::gate("gate", 1.0, Combines::Multiplies),
            time("attack", self.attack),
            time("decay", self.decay),
            Input::parameter("sustain", self.sustain, Combines::Adds).depth(0.0, 0.25).nudged_by(0.05),
            time("release", self.release),
            Input::gate("retrigger", 0.0, Combines::Adds),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::mono("level", 0.0, 1.0).sound()]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<EnvelopeVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || EnvelopeVoice {
            envelope: SurgeEnvelope::new(self.setup, config.sample_rate),
            heard: Gate::default(),
            gate_was: false,
            again: false,
            retriggers: Gate::default(),
            from_level: self.retrigger_from_level,
        })
    }
}

impl EnvelopeVoice {
    fn controls(inputs: &VoiceInputs<'_>, at: usize) -> Controls {
        type E = SurgeEnvelopeModule;
        Controls {
            attack: surge_time(inputs.mono(E::ATTACK)[at]),
            decay: surge_time(inputs.mono(E::DECAY)[at]),
            sustain: inputs.mono(E::SUSTAIN)[at],
            release: surge_time(inputs.mono(E::RELEASE)[at]),
        }
    }
}

impl Voice for EnvelopeVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let heard = inputs.mono(SurgeEnvelopeModule::GATE);
        let retrigger = inputs.mono(SurgeEnvelopeModule::RETRIGGER);
        let level = outputs.mono(0);
        for at in 0..level.len() {
            self.heard.hear(heard[at]);
            let gate = note.gate && self.heard.open;
            if gate && (!self.gate_was || self.again) {
                self.envelope.attack(0.0, Self::controls(&inputs, at));
                self.again = false;
            } else if !gate && self.gate_was {
                self.envelope.release();
            }
            self.gate_was = gate;
            if self.retriggers.hear(retrigger[at]) && gate {
                let start = if self.from_level { self.envelope.level() } else { 0.0 };
                self.envelope.retrigger(start, Self::controls(&inputs, at));
            }
            if self.envelope.at_block_start() {
                self.envelope.begin_block(Self::controls(&inputs, at));
            }
            level[at] = self.envelope.next();
        }
    }

    /// A key pressed while the gate is open, as a voice taken for a new note is, begins it again.
    fn note_on(&mut self, _: bool) {
        self.again = true;
    }

    fn holds(&self) -> bool {
        !self.envelope.idle()
    }
}
