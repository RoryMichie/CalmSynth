//! The floaty delay: Surge XT's Floaty Delay, a stereo delay whose read head plays at another
//! rate, forwards or backwards, its time and an input filter warped by a sine and two smooth
//! noises, with filtered, soft-clipped feedback and a low cut. The arithmetic is
//! calmsynth_dsp::surge::floaty_delay; here are the module's ports. It is global when made, and not
//! late.
//!
//! For the importer, Surge's parameters (sst-effects' FloatyDelay.h, FloatyDelayEffect.cpp) map
//! so:
//!
//! * Time (`fld_time`, log2 of seconds, about -5.64 to 3): the time input in seconds, 2^x.
//! * Playrate (-5 to 5), Feedback, Resonance, Width (`fld_warp_width`), Pitch Depth, Filter
//!   Depth, Mix (0 to 1): the same numbers.
//! * Cutoff and Low Cut (semitones from 440 Hz): hertz, 440 2^(x / 12).
//! * Rate (`fld_warp_rate`, log2 of hertz, -3 to 4): the warp rate input in hertz, 2^x. Surge does
//!   not sync it to the tempo, and neither does this.
//!
//! Where it differs from Surge: its LFOs' noise is drawn from a stream of the module's own (Surge
//! seeds its from the clock, so no two loads of a patch wander alike); SimpleLFO's fast sine and the
//! Cytomic filter's fast tangent are exact here; its playrate, feedback, and mix start where they
//! are set rather than rising from 0 over its first block; tempo sync is the whole module's.
//!
//! Tested in dsp/src/surge/floaty_delay.rs (an impulse returns after the time; the Cytomic filter
//! passes and stops; every playrate finite and heard) and testing/tests/surge_modulation.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::floaty_delay;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// Surge XT's Floaty Delay.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SurgeFloatyDelay {
    pub controls: floaty_delay::Controls,
}

impl SurgeFloatyDelay {
    pub const AUDIO: usize = 0;
    pub const TIME: usize = 1;
    pub const PLAYRATE: usize = 2;
    pub const FEEDBACK: usize = 3;
    pub const CUTOFF: usize = 4;
    pub const RESONANCE: usize = 5;
    pub const WARP_RATE: usize = 6;
    pub const WARP_WIDTH: usize = 7;
    pub const PITCH_DEPTH: usize = 8;
    pub const FILTER_DEPTH: usize = 9;
    pub const LOW_CUT: usize = 10;
    pub const MIX: usize = 11;
}

struct FloatyVoice(Box<floaty_delay::FloatyDelay>);

impl ModuleSpec for SurgeFloatyDelay {
    fn name(&self) -> &'static str {
        "effects/surge xt/floaty delay"
    }

    fn short_name(&self) -> &'static str {
        "floaty delay"
    }

    fn settings(&self) -> Vec<Setting> {
        Vec::new()
    }

    fn with_setting(&self, _: &str, _: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        Err(EditError::NoSuchSetting)
    }

    fn own_inputs(&self) -> Vec<Input> {
        let c = &self.controls;
        vec![
            Input::audio("audio"),
            Input::parameter("time", c.time, Combines::Adds)
                .unit("seconds")
                .range(0.02, 8.0)
                .depth(0.0, 0.05)
                .nudged_by(0.01),
            Input::parameter("playrate", c.playrate, Combines::Adds).range(-5.0, 5.0).nudged_by(0.25),
            Input::parameter("feedback", c.feedback, Combines::Adds),
            Input::parameter("cutoff", c.cutoff, Combines::Multiplies).unit("Hz").range(20.0, 20_000.0).pitched(),
            Input::parameter("resonance", c.resonance, Combines::Adds),
            Input::parameter("warp rate", c.warp_rate, Combines::Multiplies).unit("Hz").range(0.125, 16.0).pitched(),
            Input::parameter("warp width", c.warp_width, Combines::Adds),
            Input::parameter("pitch depth", c.pitch_depth, Combines::Adds),
            Input::parameter("filter depth", c.filter_depth, Combines::Adds),
            Input::parameter("low cut", c.low_cut, Combines::Multiplies).unit("Hz").range(13.75, 20_000.0).pitched(),
            Input::parameter("mix", c.mix, Combines::Adds),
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
        Each::<FloatyVoice>::memory(voices)
            + voices
                * (size_of::<floaty_delay::FloatyDelay>() + floaty_delay::FloatyDelay::storage() * size_of::<f32>())
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || FloatyVoice(Box::new(floaty_delay::FloatyDelay::new(config.sample_rate))))
    }
}

impl Voice for FloatyVoice {
    /// A voice let go, or heard again after standing still, forgets its echoes.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type F = SurgeFloatyDelay;
        let sound = inputs.stereo(F::AUDIO);
        let [time, playrate, feedback, cutoff, resonance, warp_rate, warp_width, pitch, filter, low, mix] = [
            F::TIME,
            F::PLAYRATE,
            F::FEEDBACK,
            F::CUTOFF,
            F::RESONANCE,
            F::WARP_RATE,
            F::WARP_WIDTH,
            F::PITCH_DEPTH,
            F::FILTER_DEPTH,
            F::LOW_CUT,
            F::MIX,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let controls = floaty_delay::Controls {
                time: time[at],
                playrate: playrate[at],
                feedback: feedback[at],
                cutoff: cutoff[at],
                resonance: resonance[at],
                warp_rate: warp_rate[at],
                warp_width: warp_width[at],
                pitch_depth: pitch[at],
                filter_depth: filter[at],
                low_cut: low[at],
                mix: mix[at],
            };
            [left[at], right[at]] = self.0.next([sound[0][at], sound[1][at]], &controls);
        }
    }
}
