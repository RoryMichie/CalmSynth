//! The binaural pan.

use calmsynth_dsp::binaural::{self, Shadow};
use calmsynth_dsp::drift::Drift;
use calmsynth_dsp::line::Line;

use crate::modules::random::seed;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};

/// A sound placed at an angle around a head, as each ear hears it (calmsynth_dsp::binaural): the
/// far ear hears it later, by Woodworth's time round the head, and duller, in the head's shadow.
/// The angle is in degrees, 0 in front and 90 to the right; the head's radius in centimetres;
/// the shadow a multiplier of the model's, 1 as a head has it and 0 for none. Each ear's delay
/// wanders by up to the drift, in milliseconds, at about the drift rate, by a wander of its own,
/// so the sound meanders as it would through analog gear. Each side of the sound is heard by its
/// own ear, and each ear follows its own channel of the angle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BinauralPan {
    pub angle: f32,
    pub head: f32,
    pub shadow: f32,
    pub drift: f32,
    pub drift_rate: f32,
}

impl BinauralPan {
    pub const AUDIO: usize = 0;
    pub const ANGLE: usize = 1;
    pub const HEAD: usize = 2;
    pub const SHADOW: usize = 3;
    pub const DRIFT: usize = 4;
    pub const DRIFT_RATE: usize = 5;
    /// The smallest and largest head, in centimetres, and the most drift, in milliseconds.
    pub const SMALLEST_HEAD: f32 = 1.0;
    pub const LARGEST_HEAD: f32 = 50.0;
    pub const MOST_DRIFT: f32 = 1.0;
}

impl Default for BinauralPan {
    fn default() -> Self {
        Self {
            angle: 0.0,
            head: 8.75,
            shadow: 1.0,
            drift: 0.0,
            drift_rate: 0.3,
        }
    }
}

/// The longest either ear is delayed, in seconds: round the largest head, and the most drift.
fn longest_ear() -> f64 {
    binaural::delay(180.0, f64::from(BinauralPan::LARGEST_HEAD) / 100.0)
        + f64::from(BinauralPan::MOST_DRIFT) / 1000.0
}

/// Samples a line needs to keep the longest delay, with the sample the cubic reads ahead.
fn ear_samples(config: &EngineConfig) -> usize {
    (longest_ear() * config.sample_rate).ceil() as usize + 2
}

struct BinauralVoice {
    lines: [Line; 2],
    shadows: [Shadow; 2],
    drifts: [Drift; 2],
    /// The bits of each ear's angle, head, and shadow the shelf and delay were last set for, and
    /// the delay, in seconds.
    set_for: [[u32; 3]; 2],
    delays: [f64; 2],
    rate: f64,
    period: f64,
}

impl ModuleSpec for BinauralPan {
    fn name(&self) -> &'static str {
        "binaural pan"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("angle", self.angle, Combines::Adds)
                .unit("degrees")
                .range(-90.0, 90.0)
                .depth(-30.0, 30.0)
                .nudged_by(5.0),
            Input::parameter("head", self.head, Combines::Multiplies)
                .unit("centimetres")
                .range(Self::SMALLEST_HEAD, Self::LARGEST_HEAD),
            Input::parameter("shadow", self.shadow, Combines::Multiplies).range(0.0, 1.0),
            Input::parameter("drift", self.drift, Combines::Adds)
                .unit("milliseconds")
                .range(0.0, Self::MOST_DRIFT)
                .depth(0.0, 0.2)
                .nudged_by(0.05),
            Input::parameter("drift rate", self.drift_rate, Combines::Adds)
                .unit("Hz")
                .range(0.0, 10.0)
                .depth(0.0, 1.0)
                .nudged_by(0.1),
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
        Each::<BinauralVoice>::memory(voices)
            + voices * 2 * Line::storage_len(ear_samples(config)) * size_of::<f32>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let longest = ear_samples(config);
        let mut voice = 0;
        Each::build(numbering.count, || {
            let number = numbering.number(voice) + 1;
            voice += 1;
            BinauralVoice {
                lines: [Line::new(longest), Line::new(longest)],
                shadows: [Shadow::default(); 2],
                drifts: [Drift::new(seed(2 * number)), Drift::new(seed(2 * number + 1))],
                // No angle's bits, so that the first sample sets the shelf.
                set_for: [[u32::MAX; 3]; 2],
                delays: [0.0; 2],
                rate: config.sample_rate,
                period: 1.0 / config.sample_rate,
            }
        })
    }
}

impl Voice for BinauralVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(BinauralPan::AUDIO);
        let angle = inputs.stereo(BinauralPan::ANGLE);
        let head = inputs.mono(BinauralPan::HEAD);
        let shadow = inputs.mono(BinauralPan::SHADOW);
        let drift = inputs.mono(BinauralPan::DRIFT);
        let drift_rate = inputs.mono(BinauralPan::DRIFT_RATE);
        let heard = outputs.stereo(0);
        for (ear, heard) in heard.into_iter().enumerate() {
            for (at, out) in heard.iter_mut().enumerate() {
                let radius = f64::from(
                    head[at].clamp(BinauralPan::SMALLEST_HEAD, BinauralPan::LARGEST_HEAD),
                ) / 100.0;
                let shade = shadow[at].clamp(0.0, 1.0);
                let incidence = binaural::incidences(f64::from(angle[ear][at]))[ear];
                let bits = [angle[ear][at].to_bits(), head[at].to_bits(), shade.to_bits()];
                if bits != self.set_for[ear] {
                    let alpha = 1.0 + f64::from(shade) * (binaural::alpha(incidence) - 1.0);
                    self.shadows[ear].set(alpha, radius, self.rate);
                    self.delays[ear] = binaural::delay(incidence, radius);
                    self.set_for[ear] = bits;
                }
                let wander = self.drifts[ear].next(f64::from(drift_rate[at]) * self.period);
                let drifted = f64::from(drift[at].clamp(0.0, BinauralPan::MOST_DRIFT)) / 1000.0
                    * 0.5
                    * (1.0 + wander);
                let seconds = self.delays[ear] + drifted;
                let line = &mut self.lines[ear];
                line.push(sound[ear][at]);
                // A sample more, as the cubic reads one ahead of the delay.
                let delayed = line.read((seconds * self.rate) as f32 + 1.0);
                *out = self.shadows[ear].next(delayed);
            }
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        for line in &mut self.lines {
            line.clear();
        }
        self.shadows = [Shadow::default(); 2];
        self.set_for = [[u32::MAX; 3]; 2];
        self.delays = [0.0; 2];
    }
}
