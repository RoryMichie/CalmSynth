//! The quad chorus.

use calmsynth_dsp::quad_chorus::{QuadChorus, QuadSettings};

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};

/// Serum's chorus, as its code builds it (dsp/src/quad_chorus.rs): each channel into two delay
/// lines read where one phase's four quarters, folded into triangles, put them, with feedback,
/// low-passed, and mixed by a dry and a wet gain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuadChorusEffect {
    pub rate: f32,
    pub first: f32,
    pub second: f32,
    pub depth: f32,
    pub feedback: f32,
    pub filter: f32,
    pub dry: f32,
    pub wet: f32,
}

impl Default for QuadChorusEffect {
    /// Serum's chorus as it starts, half wet.
    fn default() -> Self {
        Self { rate: 0.078, first: 5.1, second: 0.1, depth: 31.25, feedback: 0.095, filter: 866.0, dry: 0.75, wet: 0.5 }
    }
}

impl QuadChorusEffect {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const FIRST: usize = 2;
    pub const SECOND: usize = 3;
    pub const DEPTH: usize = 4;
    pub const FEEDBACK: usize = 5;
    pub const FILTER: usize = 6;
    pub const DRY: usize = 7;
    pub const WET: usize = 8;
}

impl ModuleSpec for QuadChorusEffect {
    fn name(&self) -> &'static str {
        "quad chorus"
    }

    fn short_name(&self) -> &'static str {
        "quad"
    }

    fn inputs(&self) -> Vec<Input> {
        let ms = |name: &'static str, rest: f32, most: f32| Input::parameter(name, rest, Combines::Adds).unit("milliseconds").range(0.0, most).nudged_by(0.5);
        vec![
            Input::audio("audio"),
            Input::parameter("rate", self.rate, Combines::Multiplies).unit("Hz").range(0.0, 20.0),
            ms("first delay", self.first, 20.1),
            ms("second delay", self.second, 20.1),
            ms("depth", self.depth, 125.0),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-0.95, 0.95),
            Input::parameter("filter", self.filter, Combines::Adds).unit("Hz").range(50.0, 15_000.0),
            Input::parameter("dry", self.dry, Combines::Adds),
            Input::parameter("wet", self.wet, Combines::Adds),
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<QuadVoice>::memory(voices) + voices * QuadChorus::bytes(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || QuadVoice(QuadChorus::new(config.sample_rate)))
    }
}

struct QuadVoice(QuadChorus);

impl Voice for QuadVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(QuadChorusEffect::AUDIO);
        let [rate, first, second, depth, feedback, filter, dry, wet] = [
            QuadChorusEffect::RATE,
            QuadChorusEffect::FIRST,
            QuadChorusEffect::SECOND,
            QuadChorusEffect::DEPTH,
            QuadChorusEffect::FEEDBACK,
            QuadChorusEffect::FILTER,
            QuadChorusEffect::DRY,
            QuadChorusEffect::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let s = QuadSettings {
                rate: f64::from(rate[at]),
                first: f64::from(first[at]),
                second: f64::from(second[at]),
                depth: f64::from(depth[at]),
                feedback: feedback[at],
                cutoff: filter[at],
                dry: dry[at],
                wet: wet[at],
            };
            let [l, r] = self.0.next([sound[0][at], sound[1][at]], &s);
            left[at] = l;
            right[at] = r;
        }
    }

    /// A voice let go, or heard again after standing still, forgets what its lines hold.
    fn ended(&mut self) {
        self.0.clear();
    }
}
