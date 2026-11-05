//! The waveshaper effect: Surge XT's WaveShaper effect, low and high cuts before and after
//! any of sst-waveshapers' shapes, driven and biased at twice the rate, then a gain and a mix. The
//! arithmetic is calmsynth_dsp::surge::waveshaper_effect; here are the module's ports. It is
//! global when made, and not late (its halfbands' few samples, not the same at every frequency,
//! are not declared, as Surge declares none). It is named apart from the waveshaper, which is
//! Surge's scene waveshaper.
//!
//! For the importer, Surge's parameters map so:
//!
//! * Shape (`ws_shaper`, its `WaveshaperType` index): the shape setting's choice of the same index.
//! * Pre and post Low Cut and High Cut (semitones from 440 Hz, deactivatable): the cut inputs in
//!   hertz, 440 * 2^(v / 12), and the switch settings of the same names off where deactivated.
//! * Bias (-100 to 100%): -1 to 1. Mix (0 to 100%): 0 to 1.
//! * Drive and Gain (-24 to 24 dB, extended -48 to 48): the inputs, the stored value times 2
//!   where extended, in Surge's dB of this effect (2^(3 dB / 18) and 2^(dB / 18)).
//!
//! Its rests are Surge's Init snapshot but for the shape, Soft rather than Off, as the SXT
//! waveshaper's are: the pre cuts off, the post cuts on at 13.75 Hz and 25,087.71 Hz.
//!
//! Where it differs from Surge: frequencies in hertz; the drive and gain heed what is connected,
//! where Surge reads them unmodulated.
//!
//! Tested in dsp/src/surge/waveshaper_effect.rs and testing/tests/surge_eq_tone.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::waveshaper_effect::{Controls, Cuts, WaveShaperEffect};
use calmsynth_dsp::surge::waveshapers::Shape;

use super::eq::{bipolar, hertz_of, percent, surge_db, surge_hertz};
use super::waveshaper::SHAPE_NAMES;
use crate::document::EditError;
use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Surge XT's WaveShaper effect.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeWaveshaperEffect {
    pub shape: Shape,
    /// Which cuts are on: pre low, pre high, post low, post high.
    pub cuts: Cuts,
    pub controls: Controls,
}

impl SurgeWaveshaperEffect {
    pub const AUDIO: usize = 0;
    pub const PRE_LOW_CUT: usize = 1;
    pub const PRE_HIGH_CUT: usize = 2;
    pub const BIAS: usize = 3;
    pub const DRIVE: usize = 4;
    pub const POST_LOW_CUT: usize = 5;
    pub const POST_HIGH_CUT: usize = 6;
    pub const GAIN: usize = 7;
    pub const MIX: usize = 8;
}

impl Default for SurgeWaveshaperEffect {
    fn default() -> Self {
        Self {
            shape: Shape::Soft,
            cuts: [false, false, true, true],
            controls: Controls {
                pre_low_cut: hertz_of(-60.0),
                pre_high_cut: hertz_of(70.0),
                bias: 0.0,
                drive: 0.0,
                post_low_cut: hertz_of(-60.0),
                post_high_cut: hertz_of(70.0),
                gain: 0.0,
                mix: 1.0,
            },
        }
    }
}

const CUT_NAMES: [&str; 4] = ["pre low cut", "pre high cut", "post low cut", "post high cut"];

struct WaveshaperEffectVoice(WaveShaperEffect);

impl ModuleSpec for SurgeWaveshaperEffect {
    fn name(&self) -> &'static str {
        "distortion/surge xt/waveshaper effect"
    }

    fn short_name(&self) -> &'static str {
        "waveshaper effect"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![Setting {
            category: "",
            name: "shape",
            value: SettingValue::Choice { chosen: self.shape.index(), options: SHAPE_NAMES },
        }];
        for (i, name) in CUT_NAMES.iter().enumerate() {
            settings.push(Setting { category: "", name, value: SettingValue::Switch(self.cuts[i]) });
        }
        settings
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        if name == "shape" {
            changed.shape = Shape::of_index(change.choice(SHAPE_NAMES)?).ok_or(EditError::OutOfRange)?;
        } else {
            let i = CUT_NAMES.iter().position(|&n| n == name).ok_or(EditError::NoSuchSetting)?;
            changed.cuts[i] = change.switch()?;
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let (c, on, shaping) = (self.controls, self.cuts, self.shape != Shape::None);
        vec![
            Input::audio("audio"),
            surge_hertz("pre low cut", c.pre_low_cut).used(on[0]),
            surge_hertz("pre high cut", c.pre_high_cut).used(on[1]),
            bipolar("bias", c.bias).used(shaping),
            surge_db("drive", c.drive, -48.0, 48.0).used(shaping),
            surge_hertz("post low cut", c.post_low_cut).used(on[2]),
            surge_hertz("post high cut", c.post_high_cut).used(on[3]),
            surge_db("gain", c.gain, -48.0, 48.0),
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
        Each::<WaveshaperEffectVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (shape, cuts, rate) = (self.shape, self.cuts, config.sample_rate);
        Each::build(numbering.count, move || WaveshaperEffectVoice(WaveShaperEffect::new(shape, cuts, rate)))
    }
}

impl Voice for WaveshaperEffectVoice {
    /// A voice let go, or heard again after standing still, begins afresh.
    fn ended(&mut self) {
        self.0 = self.0.fresh();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type W = SurgeWaveshaperEffect;
        let sound = inputs.stereo(W::AUDIO);
        let ports: [&[f32]; 8] = std::array::from_fn(|i| inputs.mono(W::PRE_LOW_CUT + i));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let v = |i: usize| ports[i][at];
            let c = Controls {
                pre_low_cut: v(0),
                pre_high_cut: v(1),
                bias: v(2),
                drive: v(3),
                post_low_cut: v(4),
                post_high_cut: v(5),
                gain: v(6),
                mix: v(7),
            };
            [left[at], right[at]] = self.0.next([sound[0][at], sound[1][at]], &c);
        }
    }
}
