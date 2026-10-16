//! The binaural pan: a sound placed at an angle around a head as each ear hears it, by time and
//! tone rather than by level. The far ear hears it later, by the time round the head, and duller,
//! in the head's shadow; the near ear brighter. Brown and Duda's structural model in the
//! horizontal plane, whose delay and shadow are calmsynth_dsp::binaural's, with the arithmetic
//! there. Without the pinna a sound in front and its mirror behind reach the ears alike, so the
//! angle stops at the sides, -90 to 90 degrees.
//!
//! Each side of the sound is heard by its own ear, the left by the left, so a mono sound is placed
//! whole and a stereo one keeps its sides; each ear follows its own channel of the angle. Each
//! ear's delay may drift, by a wander of its own (calmsynth_dsp::drift), so the placing meanders a
//! little as it would through analog gear; each voice wanders apart, seeded by its number. Its
//! voicing follows its inputs, and it offers tempo sync by its drift and drift rate.
//!
//! Summed to mono, the two ears' delays comb as any delay between the sides does: the binaural pan
//! is for placing, and the imager (imager.rs) for widening that keeps mono.
//!
//! Tested in dsp/src/binaural.rs (Woodworth's time between the ears; the shelf against the analog
//! one) and testing/tests/stereo.rs: in front with no drift, both sides alike to the bit; at 90
//! degrees with no shadow, the left 31 or 32 samples behind the right at 48 kHz; the far ear's
//! highs under 0.3 of no shadow's and the near ear's above 1.5 times; a drift of 0.5 ms moving the
//! time between the ears within 25 samples.
//!
//! Open: elevation, by Brown and Duda's pinna echoes, and front from back with them; distance, by
//! level, air's absorption, and the nearness of a sound close to the head; two binaural pans on one
//! voice wander alike, as their wanders are seeded by the voice's number alone; whether the drift
//! should rest at a little (0.1 ms, or 0.4 ms at 0.6 Hz), which keeps a still source from sounding
//! fixed inside the head, is a matter of taste not yet settled.

use calmsynth_dsp::binaural::{self, Shadow};
use calmsynth_dsp::drift::Drift;
use calmsynth_dsp::line::Line;

use crate::modules::random::seed;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};

/// A sound placed at an angle around a head, as each ear hears it. A new one is in front, with an
/// average head, the full shadow, and no drift.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BinauralPan {
    /// Degrees: -90 fully left, 0 in front, 90 fully right.
    pub angle: f32,
    /// The head's radius, in centimetres.
    pub head: f32,
    /// A multiplier of the model's shadow: 1 as a head has it, 0 for none, the placing by time
    /// alone.
    pub shadow: f32,
    /// How far each ear's delay wanders, in milliseconds.
    pub drift: f32,
    /// About how often the wander turns, in hertz.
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

/// The longest either ear is delayed, in seconds: round the largest head, and the most drift;
/// 3.75 ms and 1 ms.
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
                // Each ear wanders from 0 to the drift, apart from the other, so a sound in front
                // moves about the middle by up to the drift between the ears. The pitch it bends
                // moves at most 3 times the drift times the rate: 0.16 cents at 0.1 ms and 0.3 Hz,
                // too little to hear as pitch; what is heard is the place swimming.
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
