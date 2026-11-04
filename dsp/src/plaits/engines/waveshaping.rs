//! Plaits' waveshaping engine (engine/waveshaping_engine.cc), Surge's "Waveshaper": a slope wave
//! (its symmetry by morph) through a waveshaper blended across five 16-bit curves by harmonics,
//! then a wavefolder whose gain is timbre, each tamed where the note is high enough to alias. AUX
//! is a sine of the triangle crossfaded into a second folder.

use crate::plaits::oscillators::{Oscillator, shape};
use crate::plaits::resources::{
    LUT_FOLD, LUT_FOLD_2, LUT_SINE, LUT_WS_BUMP, LUT_WS_DOUBLE_BUMP, LUT_WS_INVERSE_SIN, LUT_WS_INVERSE_TAN,
    LUT_WS_LINEAR,
};
use crate::plaits::stmlib::{Interpolator, constrain, integral_fractional, interpolate_hermite, interpolate_wrap};
use crate::plaits::{Engine, EngineParameters, note_to_frequency};

/// lookup_table_i16_table: the five curves, the last twice.
static SHAPES: [&[i16; 257]; 6] =
    [&LUT_WS_INVERSE_TAN, &LUT_WS_INVERSE_SIN, &LUT_WS_LINEAR, &LUT_WS_BUMP, &LUT_WS_DOUBLE_BUMP, &LUT_WS_DOUBLE_BUMP];

#[derive(Default)]
pub struct WaveshapingEngine {
    slope: Oscillator,
    triangle: Oscillator,
    previous_shape: f32,
    previous_wavefolder_gain: f32,
    previous_overtone_gain: f32,
}

fn tame(f0: f32, harmonics: f32, order: f32) -> f32 {
    let f0 = f0 * harmonics;
    let max_f = 0.5 / order;
    let max_amount = constrain(1.0 - (f0 - max_f) / (0.5 - max_f), 0.0, 1.0);
    max_amount * max_amount * max_amount
}

impl WaveshapingEngine {
    pub fn new() -> Self {
        let mut e = Self::default();
        e.slope.init();
        e.triangle.init();
        e
    }
}

impl Engine for WaveshapingEngine {
    fn init(&mut self) {
        *self = Self::new();
    }

    fn reset(&mut self) {}

    fn render(&mut self, p: &EngineParameters, out: &mut [f32], aux: &mut [f32], _: &mut bool) {
        let size = out.len();
        let f0 = note_to_frequency(p.note);
        let pw = p.morph * 0.45 + 0.5;
        self.slope.render::<{ shape::SLOPE }>(f0, pw, out);
        self.triangle.render::<{ shape::SLOPE }>(f0, 0.5, aux);

        let slope = 3.0 + (p.morph - 0.5).abs() * 5.0;
        let shape_amount = (p.harmonics - 0.5).abs() * 2.0;
        let shape_amount_attenuation = tame(f0, slope, 16.0);
        let wavefolder_gain = p.timbre;
        let wavefolder_gain_attenuation =
            tame(f0, slope * (3.0 + shape_amount * shape_amount_attenuation * 5.0), 12.0);

        let mut shape_mod =
            Interpolator::new(self.previous_shape, 0.5 + (p.harmonics - 0.5) * shape_amount_attenuation, size);
        let mut wf_gain_mod = Interpolator::new(
            self.previous_wavefolder_gain,
            0.03 + 0.46 * wavefolder_gain * wavefolder_gain_attenuation,
            size,
        );
        let overtone_gain = p.timbre * (2.0 - p.timbre);
        let mut overtone_mod =
            Interpolator::new(self.previous_overtone_gain, overtone_gain * (2.0 - overtone_gain), size);

        for i in 0..size {
            let (si, sf) = integral_fractional(shape_mod.next() * 3.9999);
            let si = si.clamp(0, 4) as usize;
            let shape_1 = SHAPES[si];
            let shape_2 = SHAPES[si + 1];
            let (wi, wf) = integral_fractional(127.0 * out[i] + 128.0);
            let wi = (wi & 255) as usize;
            let x0 = f32::from(shape_1[wi]) / 32768.0;
            let x1 = f32::from(shape_1[wi + 1]) / 32768.0;
            let x = x0 + (x1 - x0) * wf;
            let y0 = f32::from(shape_2[wi]) / 32768.0;
            let y1 = f32::from(shape_2[wi + 1]) / 32768.0;
            let y = y0 + (y1 - y0) * wf;
            let mix = x + (y - x) * sf;
            let index = mix * wf_gain_mod.next() + 0.5;
            let fold = interpolate_hermite(&LUT_FOLD, 1, index, 512.0);
            let fold_2 = -interpolate_hermite(&LUT_FOLD_2, 1, index, 512.0);
            let sine = interpolate_wrap(&LUT_SINE, aux[i] * 0.25 + 0.5, 1024.0);
            out[i] = fold;
            aux[i] = sine + (fold_2 - sine) * overtone_mod.next();
        }
        self.previous_shape = shape_mod.value;
        self.previous_wavefolder_gain = wf_gain_mod.value;
        self.previous_overtone_gain = overtone_mod.value;
    }
}
