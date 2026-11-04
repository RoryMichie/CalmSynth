//! A voice of one of Surge XT's filter units, as the OB-Xd, warp, tri-pole, and Cytomic SVF
//! modules play them: each channel a calmsynth_dsp::surge::filter_unit::Runner, at twice the
//! host's rate with its coefficients made once a block of 32 host samples, counted from the
//! voice's start, so that it is the same whatever the host's blocks.
//!
//! Their inputs are laid out alike, as the SXT filter's are: the sound; the cutoff, a pitch in
//! semitones from 440 Hz, Surge's cutoff exactly, what is connected adding semitones as Surge's
//! modulation does, and following the keys by the key tracking setting, Surge's keytrack (it
//! reaches the voice as hertz); in two channels, so the sides may differ, each side its own
//! coefficients; the resonance from 0 to 1; and for some one more, the unit's `extra`, read
//! through the module's own mapping.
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

use calmsynth_dsp::surge::filter_unit::{Controls, Runner, Unit};

use super::tracking_setting;
use crate::module::{Combines, EngineConfig, Input, Note, Voice, VoiceInputs, VoiceOutputs};
use crate::settings::Setting;

pub(super) const AUDIO: usize = 0;
pub(super) const CUTOFF: usize = 1;
pub(super) const RESONANCE: usize = 2;
pub(super) const EXTRA: usize = 3;

/// The inputs every one has: the sound, the cutoff as a pitch in semitones from 440 Hz, and the
/// resonance; as the SXT filter's.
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

pub(super) struct UnitVoice<U: Unit> {
    setup: U::Setup,
    /// How the extra input becomes the unit's `extra`, or nothing where the module has none.
    extra: Option<fn(f32) -> f32>,
    channels: [Runner<U>; 2],
}

impl<U: Unit> UnitVoice<U> {
    /// Within an oversampled flow it raises and lowers only what the flow has not
    /// (docs/engine/flows.md, section 9.4).
    pub(super) fn new(setup: U::Setup, extra: Option<fn(f32) -> f32>, config: &EngineConfig) -> Self {
        Self { setup, extra, channels: [Runner::within(config.host_rate(), config.oversampled); 2] }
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

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(AUDIO);
        let cutoff = inputs.stereo(CUTOFF);
        let resonance = inputs.mono(RESONANCE);
        let extra = self.extra.map(|map| (map, inputs.mono(EXTRA)));
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let runner = &mut self.channels[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                let controls = Controls {
                    hertz: cutoff[channel][at],
                    resonance: resonance[at],
                    extra: extra.map_or(0.0, |(map, extra)| map(extra[at])),
                };
                *out = runner.next(&self.setup, audio[channel][at], controls);
            }
        }
    }
}
