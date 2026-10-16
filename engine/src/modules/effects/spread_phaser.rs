//! The spread phaser.

use calmsynth_dsp::spread_phaser::{PhaserSettings, SpreadPhaser};

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};

/// Serum's phaser, as its code builds it (dsp/src/spread_phaser.rs): eight allpass stages in pairs
/// at multiples of a frequency, swept up by a triangle, the right's ahead by the stereo offset, with
/// feedback, mixed by a dry and a wet gain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpreadPhaserEffect {
    pub rate: f32,
    pub frequency: f32,
    pub depth: f32,
    pub feedback: f32,
    pub stereo: f32,
    pub dry: f32,
    pub wet: f32,
}

impl Default for SpreadPhaserEffect {
    /// Serum's phaser as it starts, half wet.
    fn default() -> Self {
        Self { rate: 0.078, frequency: 565.69, depth: 2.05, feedback: 0.792, stereo: 0.5, dry: 0.75, wet: 0.5 }
    }
}

impl SpreadPhaserEffect {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const FREQUENCY: usize = 2;
    pub const DEPTH: usize = 3;
    pub const FEEDBACK: usize = 4;
    pub const STEREO: usize = 5;
    pub const DRY: usize = 6;
    pub const WET: usize = 7;
}

impl ModuleSpec for SpreadPhaserEffect {
    fn name(&self) -> &'static str {
        "spread phaser"
    }

    fn short_name(&self) -> &'static str {
        "spread"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("rate", self.rate, Combines::Multiplies).unit("Hz").range(0.0, 20.0),
            Input::parameter("frequency", self.frequency, Combines::Adds).unit("Hz").range(20.0, 10_000.0),
            Input::parameter("depth", self.depth, Combines::Adds).unit("octaves").range(0.0, 5.0).nudged_by(0.25),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-0.99, 0.99),
            Input::parameter("stereo", self.stereo, Combines::Adds).unit("cycles").range(0.0, 1.0),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<SpreadVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || SpreadVoice(SpreadPhaser::new(config.sample_rate)))
    }
}

struct SpreadVoice(SpreadPhaser);

impl Voice for SpreadVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(SpreadPhaserEffect::AUDIO);
        let [rate, frequency, depth, feedback, stereo, dry, wet] = [
            SpreadPhaserEffect::RATE,
            SpreadPhaserEffect::FREQUENCY,
            SpreadPhaserEffect::DEPTH,
            SpreadPhaserEffect::FEEDBACK,
            SpreadPhaserEffect::STEREO,
            SpreadPhaserEffect::DRY,
            SpreadPhaserEffect::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let s = PhaserSettings {
                rate: f64::from(rate[at]),
                frequency: frequency[at],
                depth: depth[at],
                feedback: feedback[at],
                stereo: f64::from(stereo[at]),
                dry: dry[at],
                wet: wet[at],
            };
            let [l, r] = self.0.next([sound[0][at], sound[1][at]], &s);
            left[at] = l;
            right[at] = r;
        }
    }

    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.0.clear();
    }
}
