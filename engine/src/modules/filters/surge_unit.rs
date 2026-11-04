//! A voice of one of Surge XT's filter units, as the OB-Xd, warp, tri-pole, and Cytomic SVF
//! modules play them: each channel a calmsynth_dsp::surge::filter_unit::Runner, at twice the
//! host's rate with its coefficients made once a block of 32 host samples, counted from the
//! voice's start, so that it is the same whatever the host's blocks.
//!
//! Their inputs are laid out alike: the sound, the cutoff in hertz (two channels, so the sides may
//! differ, each side its own coefficients), the resonance from 0 to 1, and for some one more, the
//! unit's `extra`, read through the module's own mapping. The cutoff follows the keys by the
//! filters' one law (super::tracked).
//!
//! Where it differs from Surge: Surge's oscillators hand its filters their sound at twice the rate,
//! harmonics above half the host's rate and all; here the sound comes at the host's rate and is
//! raised by the halfband, so there are none. A linear filter cannot tell; a strongly nonlinear
//! one can, and against Surge XT itself the tri-pole's high-pass modes show more below the
//! fundamental in Surge, most likely the difference tones of those harmonics.

use calmsynth_dsp::surge::filter_unit::{Controls, Runner, Unit};

use super::tracked;
use crate::module::{Note, Voice, VoiceInputs, VoiceOutputs};

pub(super) const AUDIO: usize = 0;
pub(super) const CUTOFF: usize = 1;
pub(super) const RESONANCE: usize = 2;
pub(super) const EXTRA: usize = 3;

pub(super) struct UnitVoice<U: Unit> {
    setup: U::Setup,
    tracking: f64,
    /// How the extra input becomes the unit's `extra`, or nothing where the module has none.
    extra: Option<fn(f32) -> f32>,
    channels: [Runner<U>; 2],
}

impl<U: Unit> UnitVoice<U> {
    pub(super) fn new(setup: U::Setup, tracking: f64, extra: Option<fn(f32) -> f32>, sample_rate: f64) -> Self {
        Self { setup, tracking, extra, channels: [Runner::new(sample_rate); 2] }
    }
}

impl<U: Unit + Send + 'static> Voice for UnitVoice<U>
where
    U::Setup: Send,
{
    /// A voice let go, or heard again after standing still, begins again as a new voice of
    /// Surge's does: its stages empty, its coefficients taken at once, its block from here.
    fn ended(&mut self) {
        for channel in &mut self.channels {
            channel.reset();
        }
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(AUDIO);
        let cutoff = inputs.stereo(CUTOFF);
        let resonance = inputs.mono(RESONANCE);
        let extra = self.extra.map(|map| (map, inputs.mono(EXTRA)));
        let scale = tracked(note, self.tracking);
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let runner = &mut self.channels[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                let controls = Controls {
                    hertz: cutoff[channel][at] * scale,
                    resonance: resonance[at],
                    extra: extra.map_or(0.0, |(map, extra)| map(extra[at])),
                };
                *out = runner.next(&self.setup, audio[channel][at], controls);
            }
        }
    }
}
