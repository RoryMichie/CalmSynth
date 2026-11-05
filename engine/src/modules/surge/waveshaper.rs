//! The waveshaper: Surge XT's scene waveshaper, as a voice runs it between its filters, with
//! every shape of sst-waveshapers. The arithmetic is calmsynth_dsp::surge::scene_waveshaper and
//! calmsynth_dsp::surge::waveshapers; here are the module's ports.
//!
//! It runs at twice the host's rate, as Surge's scene does, raised and brought down by the
//! halfbands Surge brings its scene down by (calmsynth_dsp::oversample); heard alone it is Surge's
//! waveshaper with nothing before or after it but those. Surge takes its drive once every 32
//! samples, counted here from when the voice began (or from the start, played globally), and
//! slides it across the block, so it is the same whatever the host's blocks.
//!
//! For the importer, Surge's parameters map so:
//!
//! * Waveshaper Type (`ws_type`, its `WaveshaperType` index): the type setting's choice of the
//!   same index. Linear Fold and Sine Fold, the last two, are sst-waveshapers' but not Surge XT
//!   1.x's.
//! * Waveshaper Drive (`ws_drive`, -24 to 24 dB, extended -48 to 48): the drive input in dB, the
//!   same number (Surge's extended value is twice its slider's, as get_extended has it). The
//!   module is given the gain the dB are, Surge's db_to_linear.
//! * The filter configuration: smoothing on for Serial 1 to 3, Parallel, and Ring, where Surge
//!   averages each sample with the last before the shape; off for Stereo and Wide, where it does
//!   not. Surge's filter balance (Mix1) and the scene's output are the patch's, not the module's.
//!
//! Each voice begins afresh, its registers 0 and its drive where the voice begins, as each of
//! Surge's voices does.
//!
//! Tested in dsp/src/surge/waveshapers.rs (the curves against Surge's formulas, the tables, the
//! antiderivative steps), dsp/src/surge/scene_waveshaper.rs (the drive's slide, the smoothing,
//! each block's first step), and testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};
use calmsynth_dsp::surge::scene_waveshaper::SceneWaveshaper;
use calmsynth_dsp::surge::waveshapers::Shape;

use crate::document::EditError;
use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Surge's names for its shapes, in its order, as the type setting lists them.
pub const SHAPE_NAMES: &[&str] = &[
    "off",
    "soft",
    "hard",
    "asymmetric",
    "sine",
    "digital",
    "soft harmonic 2",
    "soft harmonic 3",
    "soft harmonic 4",
    "soft harmonic 5",
    "full wave",
    "half wave positive",
    "half wave negative",
    "soft rectifier",
    "single fold",
    "double fold",
    "west coast fold",
    "additive 1+2",
    "additive 1+3",
    "additive 1+4",
    "additive 1+5",
    "additive 12345",
    "additive saw 3",
    "additive square 3",
    "fuzz",
    "fuzz soft clip",
    "heavy fuzz",
    "fuzz center",
    "fuzz soft edge",
    "sin+x",
    "sin 2x + x",
    "sin 3x + x",
    "sin 7x + x",
    "sin 10x + x",
    "2 cycle",
    "7 cycle",
    "10 cycle",
    "2 cycle bound",
    "7 cycle bound",
    "10 cycle bound",
    "medium",
    "OJD",
    "soft single fold",
    "linear fold",
    "sine fold",
];

/// Surge XT's scene waveshaper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeWaveshaper {
    pub shape: Shape,
    /// Where the drive rests, in dB; what is connected adds in dB.
    pub drive: f32,
    /// The one-pole smoothing before the shape that Surge's serial, parallel, and ring
    /// configurations have.
    pub smoothing: bool,
}

impl SurgeWaveshaper {
    pub const AUDIO: usize = 0;
    pub const DRIVE: usize = 1;
}

impl Default for SurgeWaveshaper {
    /// Soft at 0 dB, smoothed: Surge's default drive, and the first shape that shapes.
    fn default() -> Self {
        Self { shape: Shape::Soft, drive: 0.0, smoothing: true }
    }
}

struct WaveshaperVoice {
    /// What is left of Surge's twice the rate: one within a flow at 2x.
    factor: Factor,
    shaper: SceneWaveshaper,
    raisers: [Raiser; 2],
    lowerers: [Lowerer; 2],
}

impl ModuleSpec for SurgeWaveshaper {
    fn name(&self) -> &'static str {
        "distortion/surge xt/waveshaper"
    }

    fn short_name(&self) -> &'static str {
        "waveshaper"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "type",
                value: SettingValue::Choice { chosen: self.shape.index(), options: SHAPE_NAMES },
            },
            Setting { category: "", name: "smoothing", value: SettingValue::Switch(self.smoothing) },
        ]
    }

    /// Off passes the sound as it is, never smoothed.
    fn unused_settings(&self) -> Vec<&'static str> {
        if self.shape == Shape::None { vec!["smoothing"] } else { Vec::new() }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "type" => changed.shape = Shape::of_index(change.choice(SHAPE_NAMES)?).ok_or(EditError::OutOfRange)?,
            "smoothing" => changed.smoothing = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::decibels("drive", self.drive).range(-48.0, 48.0).used(self.shape != Shape::None),
        ]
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
        Each::<WaveshaperVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let shaper = SceneWaveshaper::new(self.shape, self.smoothing);
        let factor = config.beyond(Factor::Two);
        Each::build(numbering.count, || WaveshaperVoice {
            shaper,
            factor,
            raisers: [Raiser::default(); 2],
            lowerers: [Lowerer::default(); 2],
        })
    }
}

impl Voice for WaveshaperVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(SurgeWaveshaper::AUDIO);
        let drive = inputs.mono(SurgeWaveshaper::DRIVE);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let mut raised = [[0.0f32; 2]; 2];
            for c in 0..2 {
                self.raisers[c].raise(self.factor, sound[c][at], &mut raised[c]);
            }
            let mut high = [[0.0f32; 2]; 2];
            for k in 0..self.factor.times() {
                if self.shaper.at_block_start() {
                    self.shaper.begin_block(drive[at]);
                }
                let [l, r] = self.shaper.next([raised[0][k], raised[1][k]]);
                high[0][k] = l;
                high[1][k] = r;
            }
            left[at] = self.lowerers[0].lower(self.factor, &mut high[0]);
            right[at] = self.lowerers[1].lower(self.factor, &mut high[1]);
        }
    }

    /// A voice let go, or heard again after standing still, begins afresh, as a new voice of
    /// Surge's does.
    fn ended(&mut self) {
        self.shaper.reset();
        self.raisers = [Raiser::default(); 2];
        self.lowerers = [Lowerer::default(); 2];
    }
}
