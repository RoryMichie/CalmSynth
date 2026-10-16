//! The spring reverb: Surge XT's, Jatin Chowdhury's (ChowDSP). Each side is a loop of chirping
//! allpasses and a delay, with early reflections, chaos that makes the delay wander, and a knock,
//! the sound of the tank being struck as the knock gate opens. It is global when made, and not
//! late. Its random draws come from the module's own seeded stream, so a patch plays the same
//! every time.
//!
//! Ported from Surge's src/common/dsp/effects/chowdsp (SpringReverbProc, SchroederAllpass,
//! ReflectionNetwork, the delay line with Lagrange and Thiran interpolation, and the shelf), with
//! sst-basic-blocks' fasttanh (GPL-3.0-or-later; CREDITS.md): calmsynth_dsp::spring has how. Its
//! controls are in natural units where they are quantities, resting where Surge's defaults sound;
//! the size grows the delay, the allpasses, the reflections, and the knock, and the spin sets the
//! allpasses' coefficient. Where it differs from Surge:
//!
//! * Surge's decay counts only the delay, so with sixty-four allpass delays a trip it rings about
//!   2.7 times as long as it says, and its decay changes with the size; here the decay is the true
//!   time to fall 60 dB, a trip round the whole loop, allpasses included. The reflections fall in
//!   Surge's own decay figure, worked back from the true one, so they sound as Surge's.
//! * Surge's damping is 0 to 1; here it is hertz, 4 kHz times 4.5 to the power of one less
//!   Surge's.
//! * Surge seeds its draws from the machine; here from the module's stream.
//! * Surge's chaos draws a fresh target every block and restarts its ramp each time, so its delay
//!   never reaches one and moves by a fraction of a percent. Here each target is reached, so the
//!   chaos spans its full 7 percent: at a chaos of 1 and a size of 0.5 a segment moves the delay by
//!   up to 4.8 ms in 50 ms, a bend of up to about 3 semitones at its steepest; chaos^3 keeps the
//!   lower half of the control subtle.
//! * Surge reads the knock gate once a block; here every sample, so a gate of any length knocks.
//! * The loop's least delay of 1000 samples is taken as at 48 kHz.
//! * The Pade tanh is held to plus or minus 5, past which Surge's turns back.
//! * Its delays are read at 2 samples at least, as chowdsp's Lagrange reads a stale sample below
//!   that.
//!
//! On a saw note with every default, the tail falls 60 dB in 1.46 s at a decay of 1.2.
//!
//! Tested in dsp/src/spring.rs (an impulse dies away in about its decay; a knock rings it, one
//! shorter than a control step too; the same seed plays the same with chaos; the chaos reaches
//! across its range) and testing/tests/surge_reverbs.rs (the same to the bit in any blocks at a
//! chaos of a half, knocked, the spin and size moved; a knock alone rings the spring).
//!
//! Open: how the full chaos sounds against Surge's is not yet heard.

use calmsynth_dsp::spring;

use crate::modules::random::seed;
use crate::module::{
    Combines, Each, EngineConfig, Gate, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use super::surge::{hertz, mixed, seconds};

/// Surge XT's spring reverb. The decay is seconds to fall 60 dB; the damping, held from 4 to
/// 18 kHz, is the low pass on the output; the reflections, from 0 to 1, how much of the early
/// reflections; the chaos, from 0 to 1, how far the delay wanders.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpringReverb {
    pub size: f32,
    pub decay: f32,
    pub reflections: f32,
    pub spin: f32,
    pub damping: f32,
    pub chaos: f32,
    pub knock: f32,
    pub mix: f32,
}

impl SpringReverb {
    pub const AUDIO: usize = 0;
    pub const SIZE: usize = 1;
    pub const DECAY: usize = 2;
    pub const REFLECTIONS: usize = 3;
    pub const SPIN: usize = 4;
    pub const DAMPING: usize = 5;
    pub const CHAOS: usize = 6;
    pub const KNOCK: usize = 7;
    pub const MIX: usize = 8;
}

impl Default for SpringReverb {
    /// Surge's defaults: half size, half decay, which rings for 1.2 seconds counted truly, all
    /// the reflections, half spin, half damping, 8.5 kHz, no chaos, and half mixed.
    fn default() -> Self {
        Self {
            size: 0.5,
            decay: 1.2,
            reflections: 1.0,
            spin: 0.5,
            damping: 8_500.0,
            chaos: 0.0,
            knock: 0.0,
            mix: 0.5,
        }
    }
}

struct SpringVoice {
    spring: spring::Spring,
    knock: Gate,
}

impl ModuleSpec for SpringReverb {
    fn name(&self) -> &'static str {
        "spring reverb"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("size", self.size, Combines::Adds),
            seconds("decay", self.decay, 0.1),
            Input::parameter("reflections", self.reflections, Combines::Adds),
            Input::parameter("spin", self.spin, Combines::Adds),
            hertz("damping", self.damping, spring::DAMPING_LOW, spring::DAMPING_HIGH),
            Input::parameter("chaos", self.chaos, Combines::Adds),
            Input::gate("knock", self.knock, Combines::Adds),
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
        Each::<SpringVoice>::memory(voices)
            + voices * spring::Spring::storage(config.sample_rate) * size_of::<f32>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let mut voice = 0;
        Each::build(numbering.count, || {
            voice += 1;
            SpringVoice {
                spring: spring::Spring::new(config.sample_rate, seed(numbering.number(voice - 1))),
                knock: Gate::default(),
            }
        })
    }
}

impl Voice for SpringVoice {
    /// A voice let go, or heard again after standing still, forgets its tail.
    fn ended(&mut self) {
        self.spring.clear();
        self.knock = Gate::default();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type S = SpringReverb;
        let sound = inputs.stereo(S::AUDIO);
        let [size, decay, reflections, spin, damping, chaos, knock, mix] = [
            S::SIZE,
            S::DECAY,
            S::REFLECTIONS,
            S::SPIN,
            S::DAMPING,
            S::CHAOS,
            S::KNOCK,
            S::MIX,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            self.knock.hear(knock[at]);
            let settings = spring::Settings {
                size: size[at],
                decay: decay[at],
                reflections: reflections[at],
                spin: spin[at],
                damping: damping[at],
                chaos: chaos[at],
                knock: self.knock.open,
            };
            let wet = self.spring.next(x, &settings);
            left[at] = mixed(x[0], wet[0], mix[at]);
            right[at] = mixed(x[1], wet[1], mix[at]);
        }
    }
}
