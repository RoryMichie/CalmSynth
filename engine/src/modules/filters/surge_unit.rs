//! A voice of one of Surge XT's filters, as every Surge filter module plays them (the SXT filter,
//! comb, and sample and hold, the legacy and vintage ladders, the OB-Xd, warp, tri-pole, and
//! Cytomic SVF modules): each channel a calmsynth_dsp::surge::filter_types::FilterUnit, which
//! holds any of Surge's types, stepped at twice the host's rate with its coefficients made once a
//! block of 32 host samples, counted from the voice's start, so that it is the same whatever the
//! host's blocks. The sound is raised to that rate and brought down here, at the module's edge, by
//! the halfband Surge's scene comes down by (calmsynth_dsp::oversample).
//!
//! Their inputs are laid out alike: the sound; the cutoff, a pitch in semitones from 440 Hz,
//! Surge's cutoff exactly, what is connected adding semitones as Surge's modulation does, and
//! following the keys by the key tracking setting, Surge's keytrack (it reaches the voice as
//! hertz); in two channels, so the sides may differ, each side its own coefficients; the
//! resonance from 0 to 1; and for some one more, the unit's `extra`, read through the module's
//! own mapping.
//!
//! For the importer: the cutoff's rest is Surge's cutoff in semitones as stored, whether or not
//! Surge's extended range is on (the input's span is the filter's whole, not Surge's -60 to 70);
//! Surge counts key tracking from its keytrack root key (middle C unless changed), so an importer
//! adds keytrack * (69 - root) semitones to the rest; the resonance is Surge's 0% to 100%.
//!
//! Where it differs from Surge: Surge's oscillators hand its filters their sound at twice the rate,
//! harmonics above half the host's rate and all; here the sound comes at the host's rate and is
//! raised by the halfband, so there are none. A linear filter cannot tell; a strongly nonlinear
//! one can, and against Surge XT itself the tri-pole's high-pass modes show more below the
//! fundamental in Surge, most likely the difference tones of those harmonics.

use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};
use calmsynth_dsp::surge::filter_types::{FilterUnit, Model};
use calmsynth_dsp::surge::filter_unit::Controls;

use super::tracking_setting;
use crate::module::{Combines, Each, EngineConfig, Input, Note, Voice, VoiceInputs, VoiceOutputs};
use crate::settings::Setting;

pub(super) const AUDIO: usize = 0;
pub(super) const CUTOFF: usize = 1;
pub(super) const RESONANCE: usize = 2;
pub(super) const EXTRA: usize = 3;

/// The inputs every one has: the sound, the cutoff as a pitch in semitones from 440 Hz, and the
/// resonance.
pub(super) fn unit_inputs(cutoff: f32, resonance: f32, tracking: f64) -> Vec<Input> {
    vec![
        Input::audio("audio"),
        Input::pitch("cutoff", cutoff, tracking).range(-60.0, 70.0).depth(-24.0, 24.0).nudged_by(1.0),
        Input::parameter("resonance", resonance, Combines::Adds).depth(0.0, 0.25).nudged_by(0.05),
    ]
}

/// The key tracking setting: Surge's keytrack, -1 to 1.
pub(super) fn unit_tracking(tracking: f64) -> Setting {
    tracking_setting(tracking)
}

pub(super) struct UnitVoice {
    /// How the extra input becomes the unit's `extra`, or nothing where the module has none.
    extra: Option<fn(f32) -> f32>,
    channels: [FilterUnit; 2],
    /// What is left of Surge's twice the rate: one within a flow at 2x, which raises and lowers
    /// nothing, the unit running once a sample at the flow's rate with its blocks counted there
    /// (docs/engine/flows.md, section 9.4).
    factor: Factor,
    raisers: [Raiser; 2],
    lowerers: [Lowerer; 2],
}

impl UnitVoice {
    /// A voice of `model`, built at `config`. Allocates [`UnitVoice::memory`] bytes a voice
    /// beyond itself.
    pub(super) fn new(model: Model, extra: Option<fn(f32) -> f32>, config: &EngineConfig) -> Self {
        let factor = config.beyond(Factor::Two);
        let rate = (config.sample_rate * factor.times() as f64) as f32;
        Self {
            extra,
            channels: [FilterUnit::new(Some(model), rate), FilterUnit::new(Some(model), rate)],
            factor,
            raisers: [Raiser::default(); 2],
            lowerers: [Lowerer::default(); 2],
        }
    }

    /// Bytes `voices` voices of `model` allocate.
    pub(super) const fn memory(model: Model, voices: usize) -> usize {
        Each::<UnitVoice>::memory(voices) + voices * 2 * FilterUnit::memory(Some(model))
    }
}

impl Voice for UnitVoice {
    /// A voice let go, or heard again after standing still, begins again as a new voice of
    /// Surge's does: its stages empty, its coefficients taken at once, its block from here.
    fn ended(&mut self) {
        for channel in &mut self.channels {
            channel.reset();
        }
        self.raisers = [Raiser::default(); 2];
        self.lowerers = [Lowerer::default(); 2];
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(AUDIO);
        let cutoff = inputs.stereo(CUTOFF);
        let resonance = inputs.mono(RESONANCE);
        let extra = self.extra.map(|map| (map, inputs.mono(EXTRA)));
        let heard = outputs.stereo(0);
        let (factor, times) = (self.factor, self.factor.times());
        for (side, heard) in heard.into_iter().enumerate() {
            let unit = &mut self.channels[side];
            for (at, out) in heard.iter_mut().enumerate() {
                let controls = Controls {
                    hertz: cutoff[side][at],
                    resonance: resonance[at],
                    extra: extra.map_or(0.0, |(map, extra)| map(extra[at])),
                };
                let mut high = [0.0f32; 2];
                self.raisers[side].raise(factor, audio[side][at], &mut high);
                for x in &mut high[..times] {
                    *x = unit.next(*x, controls);
                }
                *out = self.lowerers[side].lower(factor, &mut high);
            }
        }
    }
}
