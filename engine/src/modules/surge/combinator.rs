//! The combinator: Surge XT's ring modulators between a scene's oscillators (Ring Modulation
//! 1x2 and 2x3), with every combinator mode Surge has. The arithmetic is
//! calmsynth_dsp::surge::combinator; here are the module's ports.
//!
//! Surge combines its oscillators at twice the host's rate, where their products do not fold back;
//! so the module raises both sounds to twice the rate, combines them, and brings the result down,
//! with the halfbands Surge brings its scene down by (calmsynth_dsp::oversample). The raising and
//! lowering are at the module's edge, the combinator itself a step at twice the rate. Surge takes
//! the level once every 64 samples at twice the rate, counted here from when the voice began, so it
//! is the same whatever the host's blocks.
//!
//! For the importer, Surge's parameters map so:
//!
//! * Oscillator 1 and 2 (for Ring Modulation 1x2) or 2 and 3 (for 2x3): "audio 1" and "audio 2",
//!   in that order (the modes other than ring are not symmetric). Surge combines its oscillators'
//!   own outputs before their levels, so they come from the oscillators, not the mixer's gains.
//! * The volume (`level_ring_12` / `level_ring_23`, Surge's amplitude from 0 to 1, shown in dB):
//!   "level", a multiplier, the amplitude cubed (Surge's amp_to_linear), so 1 is 0 dB and 0.5 of
//!   Surge's is 0.125. Surge's modulation adds to the amplitude before it is cubed.
//! * The volume's deform type (the combinator mode, Surge's CombinatorMode 0 to 12): the mode
//!   setting's choice of the same index: ring, continuous XOR, SILM 4 gradients modes 1 to 6
//!   (Surge's legacy 3 and 4 are modes 3 and 4, its corrected ones 5 and 6), and SILM 9 gradients
//!   modes 1 to 5.
//! * Mute, solo, and route are the mixer's.
//!
//! Each voice begins afresh, its first level where the voice begins, as Surge's voices do.
//!
//! Tested in dsp/src/surge/combinator.rs (each mode against CXOR.h) and testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};
use calmsynth_dsp::surge::combinator::{Combinator, Mode};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Surge's names for its modes, in its order, as the mode setting lists them.
pub const MODE_NAMES: &[&str] = &[
    "ring modulation",
    "continuous XOR",
    "4 gradients mode 1",
    "4 gradients mode 2",
    "4 gradients mode 3",
    "4 gradients mode 4",
    "4 gradients mode 5",
    "4 gradients mode 6",
    "9 gradients mode 1",
    "9 gradients mode 2",
    "9 gradients mode 3",
    "9 gradients mode 4",
    "9 gradients mode 5",
];

/// Surge XT's combinator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeCombinator {
    pub mode: Mode,
    /// Where the level rests, a multiplier.
    pub level: f32,
}

impl SurgeCombinator {
    pub const AUDIO_1: usize = 0;
    pub const AUDIO_2: usize = 1;
    pub const LEVEL: usize = 2;
}

impl Default for SurgeCombinator {
    /// Ring modulation at full level, Surge's defaults.
    fn default() -> Self {
        Self { mode: Mode::Ring, level: 1.0 }
    }
}

struct CombinatorVoice {
    /// What is left of Surge's twice the rate: one within a flow at 2x (docs/engine/flows.md,
    /// section 9.4).
    factor: Factor,
    combinator: Combinator,
    /// Each side of each sound raised, and each side brought down.
    raisers: [[Raiser; 2]; 2],
    lowerers: [Lowerer; 2],
}

impl ModuleSpec for SurgeCombinator {
    fn name(&self) -> &'static str {
        "mixing/surge xt/combinator"
    }

    fn short_name(&self) -> &'static str {
        "combinator"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "mode",
            value: SettingValue::Choice { chosen: self.mode.index(), options: MODE_NAMES },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "mode" => changed.mode = Mode::of_index(change.choice(MODE_NAMES)?).ok_or(EditError::OutOfRange)?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio 1"),
            Input::audio("audio 2"),
            Input::parameter("level", self.level, Combines::Multiplies).range(0.0, 1.0),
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
        Each::<CombinatorVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let combinator = Combinator::new(self.mode);
        let factor = config.beyond(Factor::Two);
        Each::build(numbering.count, || CombinatorVoice {
            combinator,
            factor,
            raisers: [[Raiser::default(); 2]; 2],
            lowerers: [Lowerer::default(); 2],
        })
    }
}

impl Voice for CombinatorVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let a = inputs.stereo(SurgeCombinator::AUDIO_1);
        let b = inputs.stereo(SurgeCombinator::AUDIO_2);
        let level = inputs.mono(SurgeCombinator::LEVEL);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            // Up: [sound][side][sample at twice the rate].
            let mut raised = [[[0.0f32; 2]; 2]; 2];
            for (s, sound) in [a, b].iter().enumerate() {
                for c in 0..2 {
                    self.raisers[s][c].raise(self.factor, sound[c][at], &mut raised[s][c]);
                }
            }
            let mut high = [[0.0f32; 2]; 2];
            for k in 0..self.factor.times() {
                if self.combinator.at_block_start() {
                    self.combinator.begin_block(level[at]);
                }
                let [l, r] = self.combinator.next(
                    [raised[0][0][k], raised[0][1][k]],
                    [raised[1][0][k], raised[1][1][k]],
                );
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
        self.combinator.reset();
        self.raisers = [[Raiser::default(); 2]; 2];
        self.lowerers = [Lowerer::default(); 2];
    }
}
