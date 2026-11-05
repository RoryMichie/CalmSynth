//! The low cut: Surge XT's scene high pass, on a scene's output after its voices are summed,
//! one to four biquad high passes at Q 0.4. The arithmetic is calmsynth_dsp::surge::low_cut; here
//! are the module's ports. It runs at the host's rate and globally, as Surge's does, taking its
//! frequency once every 32 samples counted from the start.
//!
//! For the importer, Surge's parameters map so:
//!
//! * Highpass (`lowcut`, semitones from 440 Hz, -72 to 15, 6.88 Hz to 1046.5 Hz): "frequency" in
//!   hertz, `440 * 2^(v / 12)`. Surge's modulation adds to the semitones.
//! * Highpass's deform type (the slope, 0 to 3): the slope setting of the same index, 12, 24, 36,
//!   or 48 dB an octave.
//! * Highpass deactivated: no module.
//!
//! Tested in dsp/src/surge/low_cut.rs and testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::low_cut::{LowCut, STAGES};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const SLOPES: &[&str] = &["12 dB/oct", "24 dB/oct", "36 dB/oct", "48 dB/oct"];

/// The lowest and highest of Surge's Highpass, in hertz.
const LOWEST: f32 = 6.875;
const HIGHEST: f32 = 1046.502;

/// Surge XT's scene low cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeLowCut {
    /// 0 to 3: one stage more than this.
    pub slope: usize,
    /// Where the frequency rests, in hertz.
    pub frequency: f32,
}

impl SurgeLowCut {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
}

impl Default for SurgeLowCut {
    /// 12 dB an octave at 6.88 Hz, Surge's defaults.
    fn default() -> Self {
        Self { slope: 0, frequency: LOWEST }
    }
}

struct LowCutVoice {
    cut: LowCut,
}

impl ModuleSpec for SurgeLowCut {
    fn name(&self) -> &'static str {
        "filters/surge xt/low cut"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "slope",
            value: SettingValue::Choice { chosen: self.slope.min(STAGES - 1), options: SLOPES },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "slope" => changed.slope = change.choice(SLOPES)?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("frequency", self.frequency, Combines::Multiplies).unit("Hz").range(LOWEST, HIGHEST),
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
        Each::<LowCutVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || LowCutVoice { cut: LowCut::new(self.slope, config.sample_rate) })
    }
}

impl Voice for LowCutVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(SurgeLowCut::AUDIO);
        let frequency = inputs.mono(SurgeLowCut::FREQUENCY);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            if self.cut.at_block_start() {
                self.cut.begin_block(frequency[at]);
            }
            let [l, r] = self.cut.next([sound[0][at], sound[1][at]]);
            left[at] = l;
            right[at] = r;
        }
    }

    /// Heard again after standing still, it begins afresh.
    fn ended(&mut self) {
        self.cut.reset();
    }
}
