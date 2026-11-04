//! Plaits' additive engine (engine/additive_engine.cc, oscillator/harmonic_oscillator.h), Surge's
//! "Harmonic": 24 harmonics on OUT, and 8 of them in the drawbar organ's ratios on AUX, their
//! levels a peak centred on timbre, as wide as morph makes it, with bumps from harmonics; each
//! bank summed by the Chebyshev recursion from one table sine.

use crate::plaits::resources::LUT_SINE;
use crate::plaits::stmlib::{Interpolator, interpolate, interpolate_wrap, one_pole};
use crate::plaits::{Engine, EngineParameters, note_to_frequency};

const BATCH: usize = 12;
const NUM_HARMONICS: usize = 36;

/// Plaits' HarmonicOscillator of twelve harmonics.
#[derive(Clone, Copy, Debug, Default)]
pub struct HarmonicOscillator {
    phase: f32,
    frequency: f32,
    amplitude: [f32; BATCH],
}

impl HarmonicOscillator {
    /// Render<first_harmonic_index>: written to `out` if the first harmonic is 1, else added.
    pub fn render(&mut self, first: usize, frequency: f32, amplitudes: &[f32], out: &mut [f32]) {
        let frequency = if frequency >= 0.5 { 0.5 } else { frequency };
        let size = out.len();
        let mut am: [Interpolator; BATCH] = std::array::from_fn(|i| {
            let f = frequency * (first + i) as f32;
            let f = if f >= 0.5 { 0.5 } else { f };
            Interpolator::new(self.amplitude[i], amplitudes[i] * (1.0 - f * 2.0), size)
        });
        let mut fm = Interpolator::new(self.frequency, frequency, size);
        for o in out.iter_mut() {
            self.phase += fm.next();
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            let two_x = 2.0 * interpolate(&LUT_SINE, self.phase, 1024.0);
            let (mut previous, mut current);
            if first == 1 {
                previous = 1.0;
                current = two_x * 0.5;
            } else {
                let k = first as f32;
                previous = interpolate_wrap(&LUT_SINE, self.phase * (k - 1.0) + 0.25, 1024.0);
                current = interpolate_wrap(&LUT_SINE, self.phase * k, 1024.0);
            }
            let mut sum = 0.0;
            for a in am.iter_mut() {
                sum += a.next() * current;
                let temp = current;
                current = two_x * current - previous;
                previous = temp;
            }
            if first == 1 {
                *o = sum;
            } else {
                *o += sum;
            }
        }
        self.frequency = fm.value;
        for (state, a) in self.amplitude.iter_mut().zip(am.iter()) {
            *state = a.value;
        }
    }
}

const INTEGER_HARMONICS: [usize; 24] =
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23];
const ORGAN_HARMONICS: [usize; 8] = [0, 1, 2, 3, 5, 7, 9, 11];

pub struct AdditiveEngine {
    harmonic_oscillator: [HarmonicOscillator; 3],
    amplitudes: [f32; NUM_HARMONICS],
}

fn update_amplitudes(centroid: f32, slope: f32, bumps: f32, amplitudes: &mut [f32], indices: &[usize]) {
    let n = indices.len() as f32 - 1.0;
    let margin = (1.0 / slope - 1.0) / (1.0 + bumps);
    let center = centroid * (n + margin) - 0.5 * margin;
    let mut sum = 0.001;
    for (i, &j) in indices.iter().enumerate() {
        let order = (i as f32 - center).abs() * slope;
        let mut gain = 1.0 - order;
        gain += gain.abs();
        gain *= gain;
        let b = 0.25 + order * bumps;
        let bump_factor = 1.0 + interpolate_wrap(&LUT_SINE, b, 1024.0);
        gain *= bump_factor;
        gain *= gain;
        gain *= gain;
        one_pole(&mut amplitudes[j], gain, 0.001);
        sum += amplitudes[j];
    }
    let sum = 1.0 / sum;
    for &j in indices {
        amplitudes[j] *= sum;
    }
}

impl AdditiveEngine {
    pub fn new() -> Self {
        Self { harmonic_oscillator: Default::default(), amplitudes: [0.0; NUM_HARMONICS] }
    }
}

impl Engine for AdditiveEngine {
    fn init(&mut self) {
        *self = Self::new();
    }

    fn reset(&mut self) {}

    fn render(&mut self, p: &EngineParameters, out: &mut [f32], aux: &mut [f32], _: &mut bool) {
        let f0 = note_to_frequency(p.note);
        let centroid = p.timbre;
        let raw_bumps = p.harmonics;
        let raw_slope = (1.0 - 0.6 * raw_bumps) * p.morph;
        let slope = 0.01 + 1.99 * raw_slope * raw_slope * raw_slope;
        let bumps = 16.0 * raw_bumps * raw_bumps;
        update_amplitudes(centroid, slope, bumps, &mut self.amplitudes[0..24], &INTEGER_HARMONICS);
        self.harmonic_oscillator[0].render(1, f0, &self.amplitudes[0..12], out);
        self.harmonic_oscillator[1].render(13, f0, &self.amplitudes[12..24], out);
        update_amplitudes(centroid, slope, bumps, &mut self.amplitudes[24..36], &ORGAN_HARMONICS);
        self.harmonic_oscillator[2].render(1, f0, &self.amplitudes[24..36], aux);
    }
}
