//! Plaits' virtual analogue engine (engine/virtual_analog_engine.cc, VA_VARIANT 2), Surge's
//! "Waveforms": a variable square (pulse width and self-sync by timbre) and a variable saw (shape
//! by morph) on OUT, detuned from each other by harmonics in steps of the intervals 0, 7, 12, 19,
//! 24 semitones; and on AUX two variable waveshapes, synced to their own masters by timbre and
//! subtracted.

use crate::plaits::oscillators::{VariableSawOscillator, VariableShapeOscillator};
use crate::plaits::stmlib::{Interpolator, constrain, integral_fractional};
use crate::plaits::{Engine, EngineParameters, MAX_BLOCK_SIZE, note_to_frequency};

const INTERVALS: [f32; 5] = [0.0, 7.0, 12.0, 19.0, 24.0];

#[derive(Default)]
pub struct VirtualAnalogEngine {
    primary: VariableShapeOscillator,
    auxiliary: VariableShapeOscillator,
    sync: VariableShapeOscillator,
    variable_saw: VariableSawOscillator,
    auxiliary_amount: f32,
    xmod_amount: f32,
    temp: [f32; MAX_BLOCK_SIZE],
}

impl VirtualAnalogEngine {
    pub fn new() -> Self {
        let mut e = Self::default();
        e.primary.init();
        e.auxiliary.init();
        e.sync.init();
        e.variable_saw.init();
        e
    }

    /// The detune of harmonics. At its very top Plaits reads one past its intervals; here that
    /// is the last interval.
    fn compute_detuning(detune: f32) -> f32 {
        let detune = constrain(2.0 * detune - 1.0, -1.0, 1.0);
        let sign = if detune < 0.0 { -1.0 } else { 1.0 };
        let (i, f) = integral_fractional(detune * sign * 4.0);
        let i = i.clamp(0, 4) as usize;
        let a = INTERVALS[i];
        let b = INTERVALS[(i + 1).min(4)];
        (a + (b - a) * f) * sign
    }
}

impl Engine for VirtualAnalogEngine {
    fn init(&mut self) {
        *self = Self::new();
    }

    fn reset(&mut self) {}

    fn render(&mut self, p: &EngineParameters, out: &mut [f32], aux: &mut [f32], _: &mut bool) {
        let size = out.len();
        let sync_amount = p.timbre * p.timbre;
        let auxiliary_detune = Self::compute_detuning(p.harmonics);
        let primary_f = note_to_frequency(p.note);
        let auxiliary_f = note_to_frequency(p.note + auxiliary_detune);
        let primary_sync_f = note_to_frequency(p.note + sync_amount * 48.0);
        let auxiliary_sync_f = note_to_frequency(p.note + auxiliary_detune + sync_amount * 48.0);

        let shape = constrain(p.morph * 1.5, 0.0, 1.0);
        let pw = constrain(0.5 + (p.morph - 0.66) * 1.46, 0.5, 0.995);

        self.primary.render::<true>(primary_f, primary_sync_f, pw, shape, out);
        self.auxiliary.render::<true>(auxiliary_f, auxiliary_sync_f, pw, shape, aux);
        for i in 0..size {
            aux[i] = (aux[i] - out[i]) * 0.5;
        }

        let square_pw = constrain(1.3 * p.timbre - 0.15, 0.005, 0.5);
        let square_sync_ratio =
            if p.timbre < 0.5 { 0.0 } else { (p.timbre - 0.5) * (p.timbre - 0.5) * 4.0 * 48.0 };
        let square_gain = (p.timbre * 8.0).min(1.0);

        let mut saw_pw = if p.morph < 0.5 { p.morph + 0.5 } else { 1.0 - (p.morph - 0.5) * 2.0 };
        saw_pw *= 1.1;
        let saw_pw = constrain(saw_pw, 0.005, 1.0);
        let saw_shape = constrain(10.0 - 21.0 * p.morph, 0.0, 1.0);
        let saw_gain = constrain(8.0 * (1.0 - p.morph), 0.02, 1.0);

        let square_sync_f = note_to_frequency(p.note + square_sync_ratio);
        let temp = &mut self.temp[..size];
        self.sync.render::<true>(primary_f, square_sync_f, square_pw, 1.0, temp);
        self.variable_saw.render(auxiliary_f, saw_pw, saw_shape, out);

        let norm = 1.0 / square_gain.max(saw_gain);
        let mut square_mod = Interpolator::new(self.auxiliary_amount, square_gain * 0.3 * norm, size);
        let mut saw_mod = Interpolator::new(self.xmod_amount, saw_gain * 0.5 * norm, size);
        for i in 0..size {
            out[i] = out[i] * saw_mod.next() + square_mod.next() * temp[i];
        }
        self.auxiliary_amount = square_mod.value;
        self.xmod_amount = saw_mod.value;
    }
}
