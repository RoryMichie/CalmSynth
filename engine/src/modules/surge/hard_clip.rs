//! The hard clip: Surge XT's scene and master hard clips (sst-basic-blocks' `hardclip_block8`
//! and `hardclip_block`, called in Surge's SurgeSynthesizer.cpp; GPL-3.0-or-later, CREDITS.md,
//! section 1): each sample held within ±8 (+18 dBFS) or ±1 (0 dBFS), nothing else done to it.
//! CalmSynth's hard clipper is antialiased and has no gain after its curve, so it cannot be this.
//!
//! For the importer: the scene's Hard Clip mode (`sceneHardclipMode`) and the master's
//! (`hardclipMode`) are the level setting, +18 dBFS or 0 dBFS; bypassed is no module. Surge clips
//! a scene twice, at twice the rate before bringing it down and again after its low cut; an
//! imported scene clips once, after the low cut, as its voices are summed at the host's rate.
//!
//! Tested in testing/tests/surge.rs.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const LEVELS: &[&str] = &["+18 dBFS", "0 dBFS"];

/// Surge XT's hard clip.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct SurgeHardClip {
    /// At 0 dBFS (±1), rather than +18 (±8).
    pub zero_dbfs: bool,
}

impl SurgeHardClip {
    pub const AUDIO: usize = 0;

    fn limit(self) -> f32 {
        if self.zero_dbfs { 1.0 } else { 8.0 }
    }
}

struct HardClipVoice {
    limit: f32,
}

impl ModuleSpec for SurgeHardClip {
    fn name(&self) -> &'static str {
        "distortion/surge xt/hard clip"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "level",
            value: SettingValue::Choice { chosen: usize::from(self.zero_dbfs), options: LEVELS },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "level" => Ok(Arc::new(Self { zero_dbfs: change.choice(LEVELS)? == 1 })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![Input::audio("audio")]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<HardClipVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let limit = self.limit();
        Each::build(numbering.count, || HardClipVoice { limit })
    }
}

impl Voice for HardClipVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(SurgeHardClip::AUDIO);
        let heard = outputs.stereo(0);
        for (c, out) in heard.into_iter().enumerate() {
            for (o, &x) in out.iter_mut().zip(sound[c]) {
                // Min then max, as Surge's SSE does: a sample that is not a number comes out as the limit.
                *o = x.min(self.limit).max(-self.limit);
            }
        }
    }
}
