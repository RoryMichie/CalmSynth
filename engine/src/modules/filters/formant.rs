//! The formant filter: five band passes in parallel at a vowel's formants, so that a bright sound
//! through it, a saw for one, speaks. The vowel is an input that glides from a through e, i, and o
//! to u; the shift moves every formant, for a smaller or larger throat. Each band is the
//! state-variable filter's band pass, 0 dB at its centre, its coefficients worked out every
//! sample. Beside it, the vowel filter (engine/src/modules/filters/vowel_filter.rs) is Serum's.
//!
//! Tested in testing/tests/effects.rs: through the vowel a, a sine at 650 Hz comes out at full
//! level within 0.05, and one at 1800 Hz under a tenth of that.

use calmsynth_dsp::svf::{Svf, fast_tan};

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};

/// A tenor's five formants for each vowel, a, e, i, o, u: hertz, bandwidth in hertz, and level in
/// dB, from the tables commonly given for formant synthesis.
const VOWELS: [[(f32, f32, f32); 5]; 5] = [
    [(650.0, 80.0, 0.0), (1080.0, 90.0, -6.0), (2650.0, 120.0, -7.0), (2900.0, 130.0, -8.0), (3250.0, 140.0, -22.0)],
    [(400.0, 70.0, 0.0), (1700.0, 80.0, -14.0), (2600.0, 100.0, -12.0), (3200.0, 120.0, -14.0), (3580.0, 120.0, -20.0)],
    [(290.0, 40.0, 0.0), (1870.0, 90.0, -15.0), (2800.0, 100.0, -18.0), (3250.0, 120.0, -20.0), (3540.0, 120.0, -30.0)],
    [(400.0, 40.0, 0.0), (800.0, 80.0, -10.0), (2600.0, 100.0, -12.0), (2800.0, 120.0, -12.0), (3000.0, 120.0, -26.0)],
    [(350.0, 40.0, 0.0), (600.0, 60.0, -20.0), (2700.0, 100.0, -17.0), (2900.0, 120.0, -14.0), (3300.0, 120.0, -26.0)],
];

/// A formant filter; a new one is the vowel a, unshifted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Formant {
    pub vowel: f32,
    pub shift: f32,
}

impl Formant {
    pub const AUDIO: usize = 0;
    pub const VOWEL: usize = 1;
    pub const SHIFT: usize = 2;
}

struct FormantVoice {
    bands: [[Svf; 5]; 2],
    period: f32,
}

impl ModuleSpec for Formant {
    fn name(&self) -> &'static str {
        "formant filter"
    }

    fn short_name(&self) -> &'static str {
        "formant"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            // 0 (a), 1 (e), 2 (i), 3 (o), 4 (u), and between.
            Input::parameter("vowel", self.vowel, Combines::Adds)
                .range(0.0, 4.0)
                .depth(0.0, 1.0)
                .nudged_by(0.25),
            Input::parameter("shift", self.shift, Combines::Adds)
                .unit("semitones")
                .depth(-1.0, 1.0)
                .nudged_by(1.0),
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
        Each::<FormantVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || FormantVoice {
            bands: [[Svf::new(); 5]; 2],
            period: (1.0 / config.sample_rate) as f32,
        })
    }
}

/// The five formants between vowels, as hertz, damping, and level, moved by `shift` semitones.
/// Between two vowels, at t of the way, each formant's frequency moves in octaves, its bandwidth
/// and its level in dB in straight lines; the shift scales frequency and bandwidth alike.
fn formants(vowel: f32, shift: f32) -> [(f32, f32, f32); 5] {
    let vowel = if vowel.is_finite() { vowel.clamp(0.0, 4.0) } else { 0.0 };
    let (from, t) = ((vowel.floor() as usize).min(3), vowel - (vowel.floor()).min(3.0));
    let scale = libm::exp2f(if shift.is_finite() { shift.clamp(-48.0, 48.0) } else { 0.0 } / 12.0);
    std::array::from_fn(|k| {
        let (f0, b0, l0) = VOWELS[from][k];
        let (f1, b1, l1) = VOWELS[from + 1][k];
        let hertz = f0 * libm::powf(f1 / f0, t) * scale;
        let width = (b0 + (b1 - b0) * t) * scale;
        let level = libm::powf(10.0, (l0 + (l1 - l0) * t) / 20.0);
        (hertz, width / hertz, level)
    })
}

impl Voice for FormantVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Formant::AUDIO);
        let vowel = inputs.mono(Formant::VOWEL);
        let shift = inputs.mono(Formant::SHIFT);
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let bands = formants(vowel[at], shift[at]);
            let mut out = [0.0f32; 2];
            for (channel, out) in out.iter_mut().enumerate() {
                for (svf, &(hertz, k, level)) in self.bands[channel].iter_mut().zip(&bands) {
                    let g = fast_tan(std::f32::consts::PI * (hertz * self.period).clamp(0.0, 0.499));
                    let (v1, _) = svf.tick(sound[channel][at], g, k.clamp(0.002, 10.0));
                    // The band pass, 0 dB at its centre.
                    *out += level * k * v1;
                }
            }
            left[at] = out[0];
            right[at] = out[1];
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.bands = [[Svf::new(); 5]; 2];
    }
}
