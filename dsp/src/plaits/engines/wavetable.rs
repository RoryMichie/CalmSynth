//! Plaits' wavetable engine (engine/wavetable_engine.cc, oscillator/wavetable_oscillator.h),
//! Surge's "Wavetable": four banks of 8 x 8 integrated waves, read by Hermite interpolation and
//! differentiated, morph X by timbre and Y by morph, the bank by harmonics, its last two banks the
//! first two read in reverse and a fourth that scrambles the waves; the further harmonics goes past
//! the middle, the more the controls snap to whole waves. AUX is the same wave at 5 bits.
//!
//! The wavetable oscillator the chords engine uses is here too.

use crate::plaits::oscillators::MAX_FREQUENCY;
use crate::plaits::resources::WAV_INTEGRATED_WAVES;
use crate::plaits::stmlib::{Interpolator, constrain, integral_fractional, one_pole};
use crate::plaits::{A0, Engine, EngineParameters, note_to_frequency};

/// Plaits' Differentiator: a difference through a one pole.
#[derive(Clone, Copy, Debug, Default)]
pub struct Differentiator {
    lp: f32,
    previous: f32,
}

impl Differentiator {
    #[inline(always)]
    pub fn process(&mut self, coefficient: f32, s: f32) -> f32 {
        one_pole(&mut self.lp, s - self.previous, coefficient);
        self.previous = s;
        self.lp
    }
}

#[inline(always)]
fn wave_at(table: &[i16], i: i32) -> f32 {
    f32::from(table[(i.max(0) as usize).min(table.len() - 1)])
}

/// InterpolateWave: `table` read at `integral + fractional`, in a line.
#[inline(always)]
pub fn interpolate_wave(table: &[i16], integral: i32, fractional: f32) -> f32 {
    let a = wave_at(table, integral);
    let b = wave_at(table, integral + 1);
    a + (b - a) * fractional
}

/// InterpolateWaveHermite: the four points from `integral`, the second being the one read at.
#[inline(always)]
pub fn interpolate_wave_hermite(table: &[i16], integral: i32, fractional: f32) -> f32 {
    let xm1 = wave_at(table, integral);
    let x0 = wave_at(table, integral + 1);
    let x1 = wave_at(table, integral + 2);
    let x2 = wave_at(table, integral + 3);
    let c = (x1 - xm1) * 0.5;
    let v = x0 - x1;
    let w = c + v;
    let a = w + v + (x2 - x0) * 0.5;
    let b_neg = w + a;
    let f = fractional;
    (((a * f) - b_neg) * f + c) * f + x0
}

/// Plaits' WavetableOscillator<wavetable_size, num_waves, approximate_scale>.
#[derive(Clone, Copy, Debug, Default)]
pub struct WavetableOscillator<const SIZE: usize, const WAVES: usize, const APPROXIMATE: bool> {
    phase: f32,
    frequency: f32,
    amplitude: f32,
    waveform: f32,
    lp: f32,
    differentiator: Differentiator,
}

impl<const SIZE: usize, const WAVES: usize, const APPROXIMATE: bool> WavetableOscillator<SIZE, WAVES, APPROXIMATE> {
    /// Adds the wave to `out`. `wavetable` holds the waves, each `SIZE` + 4 long from where
    /// `offsets` says it starts.
    pub fn render(
        &mut self,
        mut frequency: f32,
        mut amplitude: f32,
        waveform: f32,
        wavetable: &[i16],
        offsets: &[usize; WAVES],
        out: &mut [f32],
    ) {
        if frequency >= MAX_FREQUENCY {
            frequency = MAX_FREQUENCY;
        }
        amplitude *= 1.0 - 2.0 * frequency;
        if APPROXIMATE {
            amplitude *= 1.0 / (frequency * 131_072.0) * (0.95 - frequency);
        }
        let size = out.len();
        let mut fm = Interpolator::new(self.frequency, frequency, size);
        let mut am = Interpolator::new(self.amplitude, amplitude, size);
        let mut wm = Interpolator::new(self.waveform, waveform * (WAVES as f32 - 1.0001), size);
        let mut lp = self.lp;
        let mut phase = self.phase;
        for o in out.iter_mut() {
            let f0 = fm.next();
            let cutoff = (SIZE as f32 * f0).min(1.0);
            let scale = if APPROXIMATE { 1.0 } else { 1.0 / (f0 * 131_072.0) * (0.95 - f0) };
            phase += f0;
            if phase >= 1.0 {
                phase -= 1.0;
            }
            let (wi, wf) = integral_fractional(wm.next());
            let wi = wi.clamp(0, WAVES as i32 - 2) as usize;
            let (pi, pf) = integral_fractional(phase * SIZE as f32);
            let x0 = interpolate_wave(&wavetable[offsets[wi]..], pi, pf);
            let x1 = interpolate_wave(&wavetable[offsets[wi + 1]..], pi, pf);
            let s = self.differentiator.process(cutoff, x0 + (x1 - x0) * wf);
            one_pole(&mut lp, s * scale, cutoff * 0.5);
            *o += am.next() * lp;
        }
        self.lp = lp;
        self.phase = phase;
        self.frequency = fm.value;
        self.amplitude = am.value;
        self.waveform = wm.value;
    }
}

const TABLE_SIZE: usize = 256;
const TABLE_SIZE_F: f32 = TABLE_SIZE as f32;

#[inline(always)]
fn clamp(x: f32, amount: f32) -> f32 {
    constrain((x - 0.5) * amount, -0.5, 0.5) + 0.5
}

#[inline(always)]
fn read_wave(x: i32, y: i32, z: i32, randomize: i32, pi: i32, pf: f32) -> f32 {
    let wave = (((x + y * 8 + z * 64) * randomize) % 192).max(0) as usize;
    interpolate_wave_hermite(&WAV_INTEGRATED_WAVES[wave * (TABLE_SIZE + 4)..], pi, pf)
}

#[derive(Default)]
pub struct WavetableEngine {
    phase: f32,
    x_pre_lp: f32,
    y_pre_lp: f32,
    z_pre_lp: f32,
    x_lp: f32,
    y_lp: f32,
    z_lp: f32,
    previous_x: f32,
    previous_y: f32,
    previous_z: f32,
    previous_f0: f32,
    diff_out: Differentiator,
}

impl WavetableEngine {
    pub fn new() -> Self {
        Self { previous_f0: A0, ..Self::default() }
    }
}

impl Engine for WavetableEngine {
    fn init(&mut self) {
        *self = Self::new();
    }

    fn reset(&mut self) {}

    fn render(&mut self, p: &EngineParameters, out: &mut [f32], aux: &mut [f32], _: &mut bool) {
        let size = out.len();
        let f0 = note_to_frequency(p.note);
        one_pole(&mut self.x_pre_lp, p.timbre * 6.9999, 0.2);
        one_pole(&mut self.y_pre_lp, p.morph * 6.9999, 0.2);
        one_pole(&mut self.z_pre_lp, p.harmonics * 6.9999, 0.05);
        let (x, y, z) = (self.x_pre_lp, self.y_pre_lp, self.z_pre_lp);
        let quantization = (z - 3.0).max(0.0).min(1.0);
        let lp_coefficient = (2.0 * f0 * (4.0 - 3.0 * quantization)).max(0.01).min(0.1);
        let (xi, mut xf) = integral_fractional(x);
        let (yi, mut yf) = integral_fractional(y);
        let (zi, mut zf) = integral_fractional(z);
        xf += quantization * (clamp(xf, 16.0) - xf);
        yf += quantization * (clamp(yf, 16.0) - yf);
        zf += quantization * (clamp(zf, 16.0) - zf);
        let mut xm = Interpolator::new(self.previous_x, xi as f32 + xf, size);
        let mut ym = Interpolator::new(self.previous_y, yi as f32 + yf, size);
        let mut zm = Interpolator::new(self.previous_z, zi as f32 + zf, size);
        let mut f0m = Interpolator::new(self.previous_f0, f0, size);
        for i in 0..size {
            let f0 = f0m.next();
            let gain = (1.0 / (f0 * 131_072.0)) * (0.95 - f0);
            let cutoff = (TABLE_SIZE_F * f0).min(1.0);
            one_pole(&mut self.x_lp, xm.next(), lp_coefficient);
            one_pole(&mut self.y_lp, ym.next(), lp_coefficient);
            one_pole(&mut self.z_lp, zm.next(), lp_coefficient);
            let (xi, xf) = integral_fractional(self.x_lp);
            let (yi, yf) = integral_fractional(self.y_lp);
            let (zi, zf) = integral_fractional(self.z_lp);
            self.phase += f0;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            let (pi, pf) = integral_fractional(self.phase * TABLE_SIZE_F);
            let (x0, x1, y0, y1) = (xi, xi + 1, yi, yi + 1);
            let mut z0 = zi;
            let mut z1 = zi + 1;
            if z0 >= 4 {
                z0 = 7 - z0;
            }
            if z1 >= 4 {
                z1 = 7 - z1;
            }
            let r0 = if z0 == 3 { 101 } else { 1 };
            let r1 = if z1 == 3 { 101 } else { 1 };
            let x0y0z0 = read_wave(x0, y0, z0, r0, pi, pf);
            let x1y0z0 = read_wave(x1, y0, z0, r0, pi, pf);
            let xy0z0 = x0y0z0 + (x1y0z0 - x0y0z0) * xf;
            let x0y1z0 = read_wave(x0, y1, z0, r0, pi, pf);
            let x1y1z0 = read_wave(x1, y1, z0, r0, pi, pf);
            let xy1z0 = x0y1z0 + (x1y1z0 - x0y1z0) * xf;
            let xyz0 = xy0z0 + (xy1z0 - xy0z0) * yf;
            let x0y0z1 = read_wave(x0, y0, z1, r1, pi, pf);
            let x1y0z1 = read_wave(x1, y0, z1, r1, pi, pf);
            let xy0z1 = x0y0z1 + (x1y0z1 - x0y0z1) * xf;
            let x0y1z1 = read_wave(x0, y1, z1, r1, pi, pf);
            let x1y1z1 = read_wave(x1, y1, z1, r1, pi, pf);
            let xy1z1 = x0y1z1 + (x1y1z1 - x0y1z1) * xf;
            let xyz1 = xy0z1 + (xy1z1 - xy0z1) * yf;
            let mut mix = xyz0 + (xyz1 - xyz0) * zf;
            mix = self.diff_out.process(cutoff, mix) * gain;
            out[i] = mix;
            aux[i] = (mix * 32.0) as i32 as f32 / 32.0;
        }
        self.previous_x = xm.value;
        self.previous_y = ym.value;
        self.previous_z = zm.value;
        self.previous_f0 = f0m.value;
    }
}
