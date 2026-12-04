//! The spread phaser: Serum's phaser as its code builds it (serum-notes/serum-chorus.md, section 4),
//! the arithmetic in calmsynth_dsp::spread_phaser: eight first-order allpass stages in four pairs,
//! each pair at its own multiple of the frequency, their frequencies swept up and back by a
//! triangle, with feedback from the last stage to the first, mixed with the sound. The right
//! channel's sweep runs ahead of the left's by the stereo input. Its voicing follows its inputs.
//! The Serum import makes Serum's phaser with it. A new one is Serum's as it starts, half wet. Its
//! short name is "spread".
//!
//! Tested in dsp/src/spread_phaser.rs: with no feedback and only the wet, sines at 100 Hz, 1 kHz,
//! and 8 kHz come out at their level; dry and wet alike cut a notch keeping under 1 percent of the
//! power; finite at every input's most. testing/tests/kinds.rs and allocation.rs hold it to the
//! same bits in any blocks and to allocating nothing. Measured against Serum on one saw voice:
//! held still, the harmonics' levels through it match a model of Serum's code to 0.01 dB, and
//! Serum's to within 1 dB; moving at 2.6 Hz, the model run over Serum's own dry sound gives
//! Serum's phased sound 35 dB under it, once its sweep is started where Serum's was.
//!
//! Open: Serum's sweep runs free while its effects are awake, and stops while they sleep after a
//! silence; here it starts at the bottom when the module is made. A comparison with serum-host
//! finds Serum's sweep where the first note's length and release left it (frac(rate * 1.58 s) for
//! PLUCK - Percussive held 1.5 s).

use calmsynth_dsp::spread_phaser::{PhaserSettings, SpreadPhaser};

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};

/// Serum's phaser: eight allpass stages in pairs at multiples of a frequency, swept up by a
/// triangle, the right's ahead by the stereo offset, with feedback, mixed by a dry and a wet gain.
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
        "spread phaser (Serum)"
    }

    fn short_name(&self) -> &'static str {
        "spread"
    }

    /// Serum's knobs k, each from 0 to 1, in these units: the rate is 20 k^4 Hz; the frequency
    /// 20 * 800^k Hz, held to 10 kHz (its display says 900^k), the pairs at 2.5, 1.5, 0.75, and
    /// 0.625 times it, Serum's spread of a half, which no knob of Serum's changes; the depth
    /// log2(1 + 8 pi' k^3) octaves, pi' Serum's 3.1419528, how far the stages sweep up at the
    /// triangle's top, nearly, where they are well below half the rate; the feedback 0.99 k; and
    /// the stereo, in cycles, Serum's knob as it is.
    fn own_inputs(&self) -> Vec<Input> {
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
