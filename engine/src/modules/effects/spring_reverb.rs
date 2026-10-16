//! The spring reverb.

use calmsynth_dsp::spring;

use crate::modules::random::seed;
use crate::module::{
    Combines, Each, EngineConfig, Gate, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use super::surge::{hertz, mixed, seconds};

/// Surge XT's spring reverb, ChowDSP's: a loop of chirping allpasses, early reflections, chaos,
/// and a knock.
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
