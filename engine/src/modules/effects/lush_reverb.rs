//! The lush reverb: Surge XT's Reverb 2. The sound is diffused by allpasses, then goes round a
//! loop of four blocks, each allpasses, damping, and a slowly swinging delay. It is global when
//! made, and not late.
//!
//! Ported from sst-effects' Reverb2.h and sst-basic-blocks' quadrature oscillator
//! (GPL-3.0-or-later; CREDITS.md): calmsynth_dsp::reverb2 has how. Its controls are in natural
//! units, resting where Surge's defaults sound: the size a multiplier of every length (Surge's
//! room size of -100 to 100 percent is 2^-1 to 2^1), moving as it plays; the diffusion and
//! buildup the input and loop allpasses' strengths, 0.7 times each their coefficient; the
//! modulation the delays' swing in seconds. Where it differs from Surge:
//!
//! * Surge's decay counts only the loop's delays, so it rings about 1.67 times as long as it says;
//!   here the decay is the true time to fall 60 dB, the loop's length counting its eight allpasses
//!   beside its delays, an allpass's group delay being its length on average over frequency.
//! * Surge never moves its low damping's smoothed value from the first it was given, an
//!   oversight; here it follows its input.
//! * Its allpasses read their lengths' samples ago exactly as the size moves, where Surge's
//!   circular buffers jump.
//! * Not ported: tempo sync of the pre-delay, and the two-block mix fade.
//!
//! It falls within 6 percent of its decay at 2 and 4 seconds, whatever the diffusion and buildup
//! from a quarter up. On a saw note with every default, the tail falls 60 dB in 2.25 s at a decay
//! of 2.8: its damping, high and low, shortens a broad tail.
//!
//! Tested in dsp/src/reverb2.rs (it falls 60 dB in its decay, within 15 percent at 2 and 4 s; its
//! sides differ and a width of nothing is mono) and testing/tests/surge_reverbs.rs
//! (`the_lush_reverb_is_the_same_whatever_the_blocks`, with the size, decay, modulation, and low
//! damping moved as it plays; finite, heard, and falling).

use calmsynth_dsp::reverb2;

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use super::surge::{hertz, mixed, seconds};

/// Surge XT's Reverb 2. The decay is seconds to fall 60 dB; the damping and low damping are the
/// loop's one-pole low and high passes; the width multiplies the wet sound's side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reverb2 {
    pub pre_delay: f32,
    pub size: f32,
    pub decay: f32,
    pub diffusion: f32,
    pub buildup: f32,
    pub modulation: f32,
    pub damping: f32,
    pub low_damping: f32,
    pub width: f32,
    pub mix: f32,
}

impl Reverb2 {
    pub const AUDIO: usize = 0;
    pub const PRE_DELAY: usize = 1;
    pub const SIZE: usize = 2;
    pub const DECAY: usize = 3;
    pub const DIFFUSION: usize = 4;
    pub const BUILDUP: usize = 5;
    pub const MODULATION: usize = 6;
    pub const DAMPING: usize = 7;
    pub const LOW_DAMPING: usize = 8;
    pub const WIDTH: usize = 9;
    pub const MIX: usize = 10;
}

impl Default for Reverb2 {
    /// Surge's defaults: a pre-delay of 2^-4 seconds; its decay of 2^0.75 seconds, which rings
    /// for 2.8 counted truly; full diffusion and buildup; half modulation, 2.5 ms; damping of
    /// 20 percent each, 14 kHz and 300 Hz; and a third mixed.
    fn default() -> Self {
        Self {
            pre_delay: 0.0625,
            size: 1.0,
            decay: 2.8,
            diffusion: 1.0,
            buildup: 1.0,
            modulation: 0.0025,
            damping: 14_000.0,
            low_damping: 300.0,
            width: 1.0,
            mix: 0.33,
        }
    }
}

struct Reverb2Voice(Box<reverb2::Reverb2>);

impl ModuleSpec for Reverb2 {
    fn name(&self) -> &'static str {
        "lush reverb"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            seconds("pre-delay", self.pre_delay, 0.005).depth(0.0, 0.05),
            Input::parameter("size", self.size, Combines::Multiplies)
                .range(reverb2::LEAST_SIZE, reverb2::MOST_SIZE),
            seconds("decay", self.decay, 0.1),
            Input::parameter("diffusion", self.diffusion, Combines::Adds),
            Input::parameter("buildup", self.buildup, Combines::Adds),
            Input::parameter("modulation", self.modulation, Combines::Adds)
                .unit("seconds")
                .range(0.0, reverb2::MOST_SWING as f32)
                .depth(0.0, 0.0025)
                .nudged_by(0.0005),
            hertz("damping", self.damping, 100.0, 30_000.0),
            hertz("low damping", self.low_damping, 10.0, 2_000.0),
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
        Each::<Reverb2Voice>::memory(voices)
            + voices
                * (size_of::<reverb2::Reverb2>()
                    + reverb2::Reverb2::storage(config.sample_rate) * size_of::<f32>())
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || {
            Reverb2Voice(Box::new(reverb2::Reverb2::new(config.sample_rate)))
        })
    }
}

impl Voice for Reverb2Voice {
    /// A voice let go, or heard again after standing still, forgets its tail.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type R = Reverb2;
        let sound = inputs.stereo(R::AUDIO);
        let [pre, size, decay, diffusion, buildup, modulation, damping, low, width, mix] = [
            R::PRE_DELAY,
            R::SIZE,
            R::DECAY,
            R::DIFFUSION,
            R::BUILDUP,
            R::MODULATION,
            R::DAMPING,
            R::LOW_DAMPING,
            R::WIDTH,
            R::MIX,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            let settings = reverb2::Settings {
                pre_delay: pre[at],
                size: size[at],
                decay: decay[at],
                diffusion: diffusion[at],
                buildup: buildup[at],
                modulation: modulation[at],
                damping: damping[at],
                low_damping: low[at],
                width: width[at],
            };
            let wet = self.0.next(x, &settings);
            left[at] = mixed(x[0], wet[0], mix[at]);
            right[at] = mixed(x[1], wet[1], mix[at]);
        }
    }
}
