//! The Lorenz attractor, run in real time: three outputs that wander smoothly without ever
//! repeating and without ever running away. Slow, it is an LFO that never loops, for drift; fast, a
//! chaotic buzzing tone. Global to begin with; per voice, every voice wanders its own way. Notes do
//! not restart it. Stacked by an autostack, each copy wanders its own way too. x swings between two sides, lingering on each before crossing; y moves much
//! like x, a little ahead; z rises and falls in loops without crossing sides.
//!
//! It is followed by Heun's method in 64 bits, one step a sample: dt = min(max(speed, 0) / rate,
//! 0.01), k1 = f(s), k2 = f(s + dt k1), s = s + dt (k1 + k2) / 2. Speeds past 0.01 times the
//! sample rate (480 at 48 kHz) are capped there, and should the state ever stop being finite it
//! starts again where it began.
//!
//! Tested in testing/tests/modulators.rs: over ten seconds at speed 4 each output stays within 1.3,
//! covers most of its range, and x crosses lobes more than ten times at irregular gaps; at speed 0
//! it stands still; per voice, two voices wander apart. The stress patches run it as the depth of
//! every modulation in the modulation tower, and with its speed swept by a million (docs/testing.md).

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};

/// Lorenz's system, with his values: sigma 10, rho 28, beta 8/3.
const SIGMA: f64 = 10.0;
const RHO: f64 = 28.0;
const BETA: f64 = 8.0 / 3.0;

/// What x, y, and z are divided by, and z moved by, to swing from -1 to 1: on the attractor x
/// stays within about 20 of nothing, y within about 27, and z between about 0 and 50.
const X_SCALE: f64 = 20.0;
const Y_SCALE: f64 = 27.0;
const Z_MIDDLE: f64 = 25.0;
const Z_SCALE: f64 = 25.0;

/// The longest step taken in the system's own time, whatever the speed: beyond it Heun's method
/// is no longer close enough to stay on the attractor.
const LONGEST_STEP: f64 = 0.01;

/// The Lorenz attractor, followed through time: three outputs, x, y, and z, that wander without
/// ever repeating and without ever running away, each brought to swing from about -1 to 1. Its
/// speed is how many of the system's units of time pass each second; at 1 it swings from one lobe
/// to the other about once a second, never quite regularly. It is followed by Heun's method,
/// one step a sample, and each voice starts a hair apart from the next, so that per voice every
/// voice wanders its own way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lorenz {
    /// Where the speed rests.
    pub speed: f32,
}

impl Lorenz {
    pub const SPEED: usize = 0;
    pub const X: usize = 0;
    pub const Y: usize = 1;
    pub const Z: usize = 2;
}

struct LorenzVoice {
    state: [f64; 3],
    start: [f64; 3],
    period: f64,
}

fn slope([x, y, z]: [f64; 3]) -> [f64; 3] {
    [SIGMA * (y - x), x * (RHO - z) - y, x * y - BETA * z]
}

impl ModuleSpec for Lorenz {
    fn name(&self) -> &'static str {
        "Lorenz"
    }

    fn own_inputs(&self) -> Vec<Input> {
        // What is connected multiplies the speed, so a modulation scales how fast it wanders.
        vec![Input::parameter("speed", self.speed, Combines::Multiplies).range(0.0, 10.0)]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![
            Output::mono("x", -1.0, 1.0).sound(),
            Output::mono("y", -1.0, 1.0).sound(),
            Output::mono("z", -1.0, 1.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<LorenzVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        let mut voice = 0;
        Each::build(voices, || {
            // Near the attractor, and a hundredth apart from voice to voice, which chaos soon
            // makes as far apart as anything; and each copy of one stacked (engine/src/grouped.rs)
            // three tenths from the last, still within the attractor at the sixty-fourth.
            let start = [-8.0 + 0.01 * numbering.number(voice) as f64 + 0.3 * numbering.copy as f64, 8.0, 27.0];
            voice += 1;
            LorenzVoice { state: start, start, period: 1.0 / config.sample_rate }
        })
    }
}

impl Voice for LorenzVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let speed = inputs.mono(Lorenz::SPEED);
        let [x, y, z] = outputs.mono_three(Lorenz::X, Lorenz::Y, Lorenz::Z);
        for (at, &speed) in speed.iter().enumerate() {
            // Backwards in time it runs away, so it goes forwards or stands still.
            let dt = (f64::from(speed).max(0.0) * self.period).min(LONGEST_STEP);
            let s = self.state;
            let k1 = slope(s);
            let guess = std::array::from_fn(|i| s[i] + dt * k1[i]);
            let k2 = slope(guess);
            self.state = std::array::from_fn(|i| s[i] + dt * (k1[i] + k2[i]) / 2.0);
            if !self.state.iter().all(|v| v.is_finite()) {
                self.state = self.start;
            }
            let [sx, sy, sz] = self.state;
            x[at] = (sx / X_SCALE) as f32;
            y[at] = (sy / Y_SCALE) as f32;
            z[at] = ((sz - Z_MIDDLE) / Z_SCALE) as f32;
        }
    }
}
