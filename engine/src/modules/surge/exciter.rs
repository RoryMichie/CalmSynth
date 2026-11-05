//! The exciter: Surge XT's Exciter, Jatin Chowdhury's, after the Aphex Aural Exciter: the top
//! of the sound, saturated and shaped by its own level, added back. The arithmetic is
//! calmsynth_dsp::surge::exciter; here are the module's ports. It is global when made, and not
//! late (its halfbands' few samples are not declared, as Surge declares none).
//!
//! For the importer, Surge's parameters map so:
//!
//! * Drive, Tone, Mix (0 to 100%): 0 to 1.
//! * Attack (stored v, from log2(5) / log2(100) to log2(20) / log2(100)): the attack input in
//!   seconds, 2^(log2(100) v) / 1000, 5 to 20 ms.
//! * Release (likewise): the release input in seconds, 10 * 2^(log2(100) v) / 1000, 50 to 200 ms.
//!
//! Surge holds the attack to 2.5 to 40 ms and the release to 25 to 400; so do the inputs.
//!
//! Tested in dsp/src/surge/exciter.rs (no drive or no mix passes the sound; a high sine gains
//! level, a low one hardly) and testing/tests/surge_eq_tone.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::exciter::{Controls, Exciter};

use super::eq::percent;
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// Surge XT's Exciter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeExciter {
    pub controls: Controls,
}

impl SurgeExciter {
    pub const AUDIO: usize = 0;
    pub const DRIVE: usize = 1;
    pub const TONE: usize = 2;
    pub const ATTACK: usize = 3;
    pub const RELEASE: usize = 4;
    pub const MIX: usize = 5;
}

impl Default for SurgeExciter {
    /// Surge's Init snapshot: every control at its middle, an attack of 10 ms and a release of
    /// 100 ms.
    fn default() -> Self {
        Self { controls: Controls { drive: 0.5, tone: 0.5, attack: 0.01, release: 0.1, mix: 0.5 } }
    }
}

struct ExciterVoice(Exciter);

impl ModuleSpec for SurgeExciter {
    fn name(&self) -> &'static str {
        "effects/surge xt/exciter"
    }

    fn settings(&self) -> Vec<Setting> {
        Vec::new()
    }

    fn with_setting(&self, _: &str, _: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        Err(EditError::NoSuchSetting)
    }

    fn own_inputs(&self) -> Vec<Input> {
        let c = self.controls;
        let seconds = |name, rest, lowest, highest| {
            Input::parameter(name, rest, Combines::Adds).unit("seconds").range(lowest, highest).depth(0.0, 0.01)
        };
        vec![
            Input::audio("audio"),
            percent("drive", c.drive),
            percent("tone", c.tone),
            seconds("attack", c.attack, 0.0025, 0.04),
            seconds("release", c.release, 0.025, 0.4),
            percent("mix", c.mix),
        ]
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
        Each::<ExciterVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate;
        Each::build(numbering.count, move || ExciterVoice(Exciter::new(rate)))
    }
}

impl Voice for ExciterVoice {
    /// A voice let go, or heard again after standing still, begins afresh.
    fn ended(&mut self) {
        self.0 = self.0.fresh();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type E = SurgeExciter;
        let sound = inputs.stereo(E::AUDIO);
        let [drive, tone, attack, release, mix] =
            [E::DRIVE, E::TONE, E::ATTACK, E::RELEASE, E::MIX].map(|p| inputs.mono(p));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let c =
                Controls { drive: drive[at], tone: tone[at], attack: attack[at], release: release[at], mix: mix[at] };
            [left[at], right[at]] = self.0.next([sound[0][at], sound[1][at]], &c);
        }
    }
}
