//! The noise XT: Surge XT's scene noise, the noise source in a scene's mixer, with both its
//! generators, legacy and tilt. The arithmetic is calmsynth_dsp::surge::noise; here are the
//! module's ports.
//!
//! It runs at twice the host's rate, as Surge's voices do, and is brought down by the halfbands
//! Surge brings its scene down by (calmsynth_dsp::oversample), the lowering at the module's edge and
//! the noise itself a step at twice the rate. Surge takes the colour and level once every 64 samples
//! at twice the rate, counted here from the note, so it is the same whatever the host's blocks.
//! Each voice draws from a random stream of its own, seeded by the voice, so a render is the same
//! every time.
//!
//! For the importer, Surge's parameters map so:
//!
//! * Noise Color (`noisecol`, -1 to 1): "colour", the same number.
//! * Noise Volume (`level_noise`, Surge's amplitude from 0 to 1, shown in dB): "level", a
//!   multiplier, the amplitude cubed (Surge's amp_to_linear), so 1 is 0 dB. Surge's modulation adds
//!   to the amplitude before it is cubed.
//! * Noise Color's deform type: bit 2 (value 2) is the generator setting, legacy when clear and tilt
//!   when set; bit 1 (value 1) is mono when set and stereo when clear, but Surge draws the sides
//!   apart only in its Wide filter configuration, so "stereo" is on only where the configuration is
//!   Wide and bit 1 is clear.
//! * Mute, solo, and route are the mixer's.
//!
//! Tested in dsp/src/surge/noise.rs and testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Lowerer};
use calmsynth_dsp::surge::noise::{Generator, SceneNoise};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const GENERATORS: &[&str] = &["legacy", "tilt"];

/// Surge XT's scene noise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeNoise {
    pub generator: Generator,
    pub stereo: bool,
    /// Where the colour rests, -1 (red) to 1 (violet).
    pub colour: f32,
    /// Where the level rests, a multiplier.
    pub level: f32,
}

impl SurgeNoise {
    pub const COLOUR: usize = 0;
    pub const LEVEL: usize = 1;
}

impl Default for SurgeNoise {
    /// Surge's defaults: the legacy generator (the deform type 0), white, at full level, and mono
    /// (Surge's default is stereo, heard only in its Wide configuration).
    fn default() -> Self {
        Self { generator: Generator::Legacy, stereo: false, colour: 0.0, level: 1.0 }
    }
}

struct NoiseVoice {
    noise: SceneNoise,
    /// What is left of Surge's twice the rate: one within a flow at 2x (docs/engine/flows.md,
    /// section 9.4).
    factor: Factor,
    lowerers: [Lowerer; 2],
    /// Whether the next sample begins the note.
    begin: bool,
}

impl ModuleSpec for SurgeNoise {
    fn name(&self) -> &'static str {
        "oscillators/surge xt/noise"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn settings(&self) -> Vec<Setting> {
        let chosen = match self.generator {
            Generator::Legacy => 0,
            Generator::Tilt => 1,
        };
        vec![
            Setting { category: "", name: "generator", value: SettingValue::Choice { chosen, options: GENERATORS } },
            Setting { category: "", name: "stereo", value: SettingValue::Switch(self.stereo) },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "generator" => {
                changed.generator = [Generator::Legacy, Generator::Tilt][change.choice(GENERATORS)?];
            }
            "stereo" => changed.stereo = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::parameter("colour", self.colour, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("level", self.level, Combines::Multiplies).range(0.0, 1.0),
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
        Each::<NoiseVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (factor, rate) = super::twice(config);
        // Each voice seeded by the patch's number for it, so a patch split among shards seeds
        // its voices as one that is not (docs/engine/planning.md, section 7).
        let mut own = 0;
        Each::build(numbering.count, || {
            let voice = numbering.number(own) as u64 + 1;
            own += 1;
            NoiseVoice {
                noise: SceneNoise::new(self.generator, self.stereo, rate, 0x5EED_0000 + voice),
                factor,
                lowerers: [Lowerer::default(); 2],
                begin: true,
            }
        })
    }
}

impl Voice for NoiseVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let colour = inputs.mono(SurgeNoise::COLOUR);
        let level = inputs.mono(SurgeNoise::LEVEL);
        let stereo = self.noise.stereo;
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            if self.begin {
                self.noise.begin(colour[at]);
                self.begin = false;
            }
            let mut high = [[0.0f32; 2]; 2];
            for k in 0..self.factor.times() {
                if self.noise.at_block_start() {
                    self.noise.begin_block(colour[at], level[at]);
                }
                let [l, r] = self.noise.next();
                high[0][k] = l;
                high[1][k] = r;
            }
            left[at] = self.lowerers[0].lower(self.factor, &mut high[0]);
            right[at] = if stereo { self.lowerers[1].lower(self.factor, &mut high[1]) } else { left[at] };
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
        self.lowerers = [Lowerer::default(); 2];
    }
}
