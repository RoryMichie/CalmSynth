//! Nimbus (Rory, 5 October 2026): Surge XT's wrapping of Mutable Instruments' Clouds, over
//! dsp's port of it. For all voices, as the reverbs are.

use std::sync::Arc;

use calmsynth_dsp::clouds::{self, Mode};

use crate::modules::random::seed;
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Gate, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The modes' names, Surge's, in Clouds' order.
const MODES: &[&str] = &["granularizer", "pitch shifter", "looping delay", "spectral madness"];
const MODES_IN_ORDER: [Mode; 4] = [Mode::Granular, Mode::Stretch, Mode::LoopingDelay, Mode::Spectral];
/// The qualities' names, Surge's.
const QUALITIES: &[&str] = &["32k 16-bit stereo", "32k 16-bit mono", "16k 8-bit stereo", "16k 8-bit mono"];

/// Nimbus: a mode and a quality, settings, and Surge's controls as inputs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nimbus {
    pub mode: Mode,
    pub quality: u32,
    pub position: f32,
    pub size: f32,
    pub pitch: f32,
    pub density: f32,
    pub texture: f32,
    pub spread: f32,
    pub feedback: f32,
    pub reverb: f32,
    pub freeze: f32,
    pub trigger: f32,
    pub mix: f32,
}

impl Nimbus {
    pub const AUDIO: usize = 0;
    pub const POSITION: usize = 1;
    pub const SIZE: usize = 2;
    pub const PITCH: usize = 3;
    pub const DENSITY: usize = 4;
    pub const TEXTURE: usize = 5;
    pub const SPREAD: usize = 6;
    pub const FEEDBACK: usize = 7;
    pub const REVERB: usize = 8;
    pub const FREEZE: usize = 9;
    pub const TRIGGER: usize = 10;
    pub const MIX: usize = 11;
}

impl Default for Nimbus {
    /// Surge's defaults: the granularizer at its best quality, every control at nothing, and
    /// half mixed.
    fn default() -> Self {
        Self {
            mode: Mode::Granular,
            quality: 0,
            position: 0.0,
            size: 0.0,
            pitch: 0.0,
            density: 0.0,
            texture: 0.0,
            spread: 0.0,
            feedback: 0.0,
            reverb: 0.0,
            freeze: 0.0,
            trigger: 0.0,
            mix: 0.5,
        }
    }
}

struct NimbusVoice {
    nimbus: clouds::Nimbus,
    mode: Mode,
    quality: u32,
    freeze: Gate,
    trigger: Gate,
}

impl ModuleSpec for Nimbus {
    fn name(&self) -> &'static str {
        "nimbus"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "mode",
                value: SettingValue::Choice {
                    chosen: MODES_IN_ORDER.iter().position(|&m| m == self.mode).unwrap_or(0),
                    options: MODES,
                },
            },
            Setting {
                category: "",
                name: "quality",
                value: SettingValue::Choice {
                    chosen: (self.quality as usize).min(QUALITIES.len() - 1),
                    options: QUALITIES,
                },
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "mode" => changed.mode = MODES_IN_ORDER[change.choice(MODES)?],
            "quality" => changed.quality = change.choice(QUALITIES)? as u32,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        let unit = |name, rest| Input::parameter(name, rest, Combines::Adds);
        let bipolar = |name, rest| Input::parameter(name, rest, Combines::Adds).range(-1.0, 1.0).depth(-1.0, 1.0);
        vec![
            Input::audio("audio"),
            unit("position", self.position),
            unit("size", self.size),
            Input::parameter("pitch", self.pitch, Combines::Adds)
                .unit("semitones")
                .range(-48.0, 48.0)
                .depth(-12.0, 12.0)
                .nudged_by(1.0),
            bipolar("density", self.density),
            bipolar("texture", self.texture),
            unit("spread", self.spread).used(self.mode == Mode::Granular),
            unit("feedback", self.feedback),
            unit("reverb", self.reverb),
            Input::gate("freeze", self.freeze, Combines::Adds),
            Input::gate("trigger", self.trigger, Combines::Adds).used(self.mode != Mode::Spectral),
            unit("mix", self.mix),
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
        Each::<NimbusVoice>::memory(voices) + voices * clouds::Nimbus::memory()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let mut voice = 0;
        Each::build(numbering.count, || {
            voice += 1;
            NimbusVoice {
                nimbus: clouds::Nimbus::new(config.sample_rate, seed(numbering.number(voice - 1)) as u32),
                mode: self.mode,
                quality: self.quality,
                freeze: Gate::default(),
                trigger: Gate::default(),
            }
        })
    }
}

impl Voice for NimbusVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type N = Nimbus;
        let sound = inputs.stereo(N::AUDIO);
        let [position, size, pitch, density, texture, spread, feedback, reverb, freeze, trigger, mix] = [
            N::POSITION,
            N::SIZE,
            N::PITCH,
            N::DENSITY,
            N::TEXTURE,
            N::SPREAD,
            N::FEEDBACK,
            N::REVERB,
            N::FREEZE,
            N::TRIGGER,
            N::MIX,
        ]
        .map(|port| inputs.mono(port));
        let (mode, quality) = (self.mode, self.quality);
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            self.freeze.hear(freeze[at]);
            self.trigger.hear(trigger[at]);
            let settings = clouds::Settings {
                mode,
                quality,
                position: position[at],
                size: size[at],
                pitch: pitch[at],
                density: density[at],
                texture: texture[at],
                spread: spread[at],
                feedback: feedback[at],
                reverb: reverb[at],
                freeze: self.freeze.open,
                trigger: self.trigger.open,
            };
            let wet = self.nimbus.next(x, &settings);
            let m = if mix[at].is_finite() { mix[at].clamp(0.0, 1.0) } else { 0.0 };
            left[at] = x[0] * (1.0 - m) + wet[0] * m;
            right[at] = x[1] * (1.0 - m) + wet[1] * m;
        }
    }
}
