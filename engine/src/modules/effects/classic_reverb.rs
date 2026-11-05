//! The classic reverb: Surge XT's Reverb 1, which Surge calls its classic. Sixteen delay lines fed
//! back through a Householder matrix, four room shapes, a size, an EQ on what comes out (a low
//! cut, a peaking band two octaves wide, a high cut), and a width. The name is "classic reverb"
//! because a kind's name may not end in a digit (modules are numbered after it). It is global when
//! made, and not late.
//!
//! Ported from sst-effects' Reverb1.h and sst-filters' BiquadFilter.h (GPL-3.0-or-later;
//! CREDITS.md): calmsynth_dsp::reverb1 has how. Its controls are in natural units, resting where
//! Surge's defaults sound. Where it differs from Surge:
//!
//! * Surge's lengths are samples at whatever the rate is, so its rooms grow smaller at higher
//!   rates; here they are taken as samples at 48 kHz, where they are Surge's to the 256th of a
//!   sample, and scaled to other rates. (They were taken at 44.1 kHz until 5 November 2026, which
//!   at 48 kHz made every line 8.8 percent longer than Surge's and moved every room's resonances;
//!   a small room with a long decay, as Bell Tower's, rang at other partials than Surge's.)
//! * Surge's pre-delay line is 32,768 samples, so that at 48 kHz a pre-delay past 0.68 s reads
//!   it round again; here it reaches a second.
//! * Every control is in natural units: decays and pre-delays in seconds, not Surge's powers of
//!   two; the damping's coefficient c as the frequency f with c = exp(-2 pi f / rate); filters in
//!   hertz, not semitones from 440; the width a multiplier of the side, Surge's 0 dB being 1.
//! * The shape and size are settings, where Surge's size moves as it plays, because they set the
//!   lines kept.
//! * Not ported: tempo sync of the pre-delay, and Surge's two-block mix fade; a mix moved in a step
//!   here moves in a sample.
//!
//! On a saw note with every default, the tail falls 60 dB in 2.15 s at a decay of 2.
//!
//! Tested in dsp/src/reverb1.rs (it falls 60 dB in its decay in every shape, within 12 percent at
//! 0.5 and 2 s; a band of 12 dB boosts 12 dB at its centre within 0.1, and one of 0 dB is no
//! filter) and testing/tests/surge_reverbs.rs
//! (`the_classic_reverb_is_the_same_whatever_the_blocks`, with the decay, band gain, damping, and
//! width moved as it plays; finite, heard, and falling).

use std::sync::Arc;

use calmsynth_dsp::reverb1;

use super::surge::{hertz, mixed_past, seconds};
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The room shapes' names, Surge's.
const SHAPES: &[&str] = &["type 1", "type 2", "type 3", "type 4"];

/// Surge XT's Reverb 1. The decay is seconds to fall 60 dB; the damping is where each line's
/// one-pole low pass is; a low cut at 0 or below and a high cut past half the rate are none; the
/// width multiplies the wet sound's side, 0 being mono.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reverb1 {
    /// Which room shape, from 0, and the size, a multiplier of its lengths from 0 to 2:
    /// settings, as they set the lines kept.
    pub shape: usize,
    pub size: f64,
    pub pre_delay: f32,
    pub decay: f32,
    pub damping: f32,
    pub low_cut: f32,
    pub peak_frequency: f32,
    pub peak_gain: f32,
    pub high_cut: f32,
    pub width: f32,
    pub mix: f32,
}

impl Reverb1 {
    pub const AUDIO: usize = 0;
    pub const PRE_DELAY: usize = 1;
    pub const DECAY: usize = 2;
    pub const DAMPING: usize = 3;
    pub const LOW_CUT: usize = 4;
    pub const PEAK_FREQUENCY: usize = 5;
    pub const PEAK_GAIN: usize = 6;
    pub const HIGH_CUT: usize = 7;
    pub const WIDTH: usize = 8;
    pub const MIX: usize = 9;
}

impl Default for Reverb1 {
    /// Surge's defaults: a pre-delay of 2^-4 seconds, a decay of 2, damping of 20 percent, the
    /// low cut at 110 Hz, the band flat at 440, the high cut at 72 semitones over 440 Hz, past
    /// what 48 kHz holds, and half mixed.
    fn default() -> Self {
        Self {
            shape: 0,
            size: 1.0,
            pre_delay: 0.0625,
            decay: 2.0,
            damping: 12_000.0,
            low_cut: 110.0,
            peak_frequency: 440.0,
            peak_gain: 0.0,
            high_cut: 28_000.0,
            width: 1.0,
            mix: 0.5,
        }
    }
}

struct Reverb1Voice(reverb1::Reverb1);

impl ModuleSpec for Reverb1 {
    fn name(&self) -> &'static str {
        "effects/surge xt/classic reverb"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "shape",
                value: SettingValue::Choice { chosen: self.shape.min(SHAPES.len() - 1), options: SHAPES },
            },
            Setting { category: "", name: "size", value: SettingValue::Number { value: self.size, unit: "" } },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "shape" => changed.shape = change.choice(SHAPES)?,
            "size" => match change.number()? {
                size if (reverb1::LEAST_SIZE..=reverb1::MOST_SIZE).contains(&size) => changed.size = size,
                _ => return Err(EditError::OutOfRange),
            },
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            seconds("pre-delay", self.pre_delay, 0.005).depth(0.0, 0.05),
            seconds("decay", self.decay, 0.1),
            hertz("damping", self.damping, 100.0, 30_000.0),
            hertz("low cut", self.low_cut, 0.0, 20_000.0),
            hertz("peak frequency", self.peak_frequency, 20.0, 20_000.0),
            Input::parameter("peak gain", self.peak_gain, Combines::Adds).unit("dB").range(-48.0, 48.0).nudged_by(1.0),
            hertz("high cut", self.high_cut, 20.0, 30_000.0),
            Input::parameter("width", self.width, Combines::Multiplies).range(0.0, 4.0),
            Input::parameter("mix", self.mix, Combines::Adds),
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<Reverb1Voice>::memory(voices)
            + voices * reverb1::Reverb1::storage(self.shape, self.size, config.sample_rate) * size_of::<f32>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || Reverb1Voice(reverb1::Reverb1::new(self.shape, self.size, config.sample_rate)))
    }
}

impl Voice for Reverb1Voice {
    /// A voice let go, or heard again after standing still, forgets its tail.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type R = Reverb1;
        let sound = inputs.stereo(R::AUDIO);
        let [pre, decay, damping, low, peak_frequency, peak_gain, high, width, mix] = [
            R::PRE_DELAY,
            R::DECAY,
            R::DAMPING,
            R::LOW_CUT,
            R::PEAK_FREQUENCY,
            R::PEAK_GAIN,
            R::HIGH_CUT,
            R::WIDTH,
            R::MIX,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            let settings = reverb1::Settings {
                pre_delay: pre[at],
                decay: decay[at],
                damping: damping[at],
                low_cut: low[at],
                peak_frequency: peak_frequency[at],
                peak_gain: peak_gain[at],
                high_cut: high[at],
                width: width[at],
            };
            let wet = self.0.next(x, &settings);
            left[at] = mixed_past(x[0], wet[0], mix[at]);
            right[at] = mixed_past(x[1], wet[1], mix[at]);
        }
    }
}
