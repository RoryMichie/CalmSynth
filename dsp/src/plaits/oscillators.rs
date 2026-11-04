//! Plaits' band-limited oscillators (oscillator/oscillator.h, sine_oscillator.h,
//! variable_shape_oscillator.h, variable_saw_oscillator.h): the polyblep saw, triangle, slope and
//! squares, the table sine and the fast recursive sine, the variable waveshape oscillator with its
//! hard sync, and the variable saw with its notch.

use super::resources::LUT_SINE;
use super::stmlib::{
    Interpolator, constrain, fast_rsqrt_carmack, interpolate, next_blep, next_integrated_blep, this_blep,
    this_integrated_blep,
};

pub const MAX_FREQUENCY: f32 = 0.25;
pub const MIN_FREQUENCY: f32 = 0.000001;

/// The shapes of [`Oscillator`], in Plaits' order.
pub mod shape {
    pub const IMPULSE_TRAIN: u8 = 0;
    pub const SAW: u8 = 1;
    pub const TRIANGLE: u8 = 2;
    pub const SLOPE: u8 = 3;
    pub const SQUARE: u8 = 4;
    pub const SQUARE_BRIGHT: u8 = 5;
    pub const SQUARE_DARK: u8 = 6;
    pub const SQUARE_TRIANGLE: u8 = 7;
}

/// Plaits' Oscillator.
#[derive(Clone, Copy, Debug, Default)]
pub struct Oscillator {
    phase: f32,
    next_sample: f32,
    lp_state: f32,
    hp_state: f32,
    high: bool,
    frequency: f32,
    pw: f32,
}

impl Oscillator {
    pub fn init(&mut self) {
        self.phase = 0.5;
        self.next_sample = 0.0;
        self.lp_state = 1.0;
        self.hp_state = 0.0;
        self.high = true;
        self.frequency = 0.001;
        self.pw = 0.5;
    }

    /// Render<shape> without external FM.
    pub fn render<const SHAPE: u8>(&mut self, frequency: f32, pw: f32, out: &mut [f32]) {
        self.render_full::<SHAPE, false, false>(frequency, pw, None, out);
    }

    /// Render<shape> with an external FM, through zero.
    pub fn render_fm<const SHAPE: u8>(&mut self, frequency: f32, pw: f32, fm: Option<&[f32]>, out: &mut [f32]) {
        match fm {
            None => self.render_full::<SHAPE, false, false>(frequency, pw, None, out),
            Some(fm) => self.render_full::<SHAPE, true, true>(frequency, pw, Some(fm), out),
        }
    }

    pub fn render_full<const SHAPE: u8, const EXTERNAL_FM: bool, const THROUGH_ZERO: bool>(
        &mut self,
        mut frequency: f32,
        mut pw: f32,
        external_fm: Option<&[f32]>,
        out: &mut [f32],
    ) {
        use shape::*;
        let size = out.len();
        if !EXTERNAL_FM {
            frequency = if !THROUGH_ZERO {
                frequency.clamp(MIN_FREQUENCY, MAX_FREQUENCY)
            } else {
                frequency.clamp(-MAX_FREQUENCY, MAX_FREQUENCY)
            };
            pw = constrain(pw, frequency.abs() * 2.0, 1.0 - 2.0 * frequency.abs());
        }
        let mut fm = Interpolator::new(self.frequency, frequency, size);
        let mut pwm = Interpolator::new(self.pw, pw, size);
        let mut next_sample = self.next_sample;
        for (k, o) in out.iter_mut().enumerate() {
            let mut this_sample = next_sample;
            next_sample = 0.0;
            let mut frequency = fm.next();
            if EXTERNAL_FM {
                frequency *= 1.0 + external_fm.map_or(0.0, |x| x[k]);
                frequency = if !THROUGH_ZERO {
                    frequency.clamp(MIN_FREQUENCY, MAX_FREQUENCY)
                } else {
                    frequency.clamp(-MAX_FREQUENCY, MAX_FREQUENCY)
                };
            }
            let mut pw = if SHAPE == SQUARE_TRIANGLE || SHAPE == TRIANGLE { 0.5 } else { pwm.next() };
            if EXTERNAL_FM {
                pw = constrain(pw, frequency.abs() * 2.0, 1.0 - 2.0 * frequency.abs());
            }
            self.phase += frequency;
            if SHAPE <= SAW {
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                    let t = self.phase / frequency;
                    this_sample -= this_blep(t);
                    next_sample -= next_blep(t);
                } else if THROUGH_ZERO && self.phase < 0.0 {
                    let t = self.phase / frequency;
                    self.phase += 1.0;
                    this_sample += this_blep(t);
                    next_sample += next_blep(t);
                }
                next_sample += self.phase;
                if SHAPE == SAW {
                    *o = 2.0 * this_sample - 1.0;
                } else {
                    self.lp_state += 0.25 * ((self.hp_state - this_sample) - self.lp_state);
                    *o = 4.0 * self.lp_state;
                    self.hp_state = this_sample;
                }
            } else if SHAPE <= SLOPE {
                let (mut slope_up, mut slope_down) = (2.0f32, 2.0f32);
                if SHAPE == SLOPE {
                    slope_up = 1.0 / pw;
                    slope_down = 1.0 / (1.0 - pw);
                }
                if self.high ^ (self.phase < pw) {
                    let t = (self.phase - pw) / frequency;
                    let mut discontinuity = (slope_up + slope_down) * frequency;
                    if THROUGH_ZERO && frequency < 0.0 {
                        discontinuity = -discontinuity;
                    }
                    this_sample -= this_integrated_blep(t) * discontinuity;
                    next_sample -= next_integrated_blep(t) * discontinuity;
                    self.high = self.phase < pw;
                }
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                    let t = self.phase / frequency;
                    let discontinuity = (slope_up + slope_down) * frequency;
                    this_sample += this_integrated_blep(t) * discontinuity;
                    next_sample += next_integrated_blep(t) * discontinuity;
                    self.high = true;
                } else if THROUGH_ZERO && self.phase < 0.0 {
                    let t = self.phase / frequency;
                    self.phase += 1.0;
                    let discontinuity = (slope_up + slope_down) * frequency;
                    this_sample -= this_integrated_blep(t) * discontinuity;
                    next_sample -= next_integrated_blep(t) * discontinuity;
                    self.high = false;
                }
                next_sample += if self.high { self.phase * slope_up } else { 1.0 - (self.phase - pw) * slope_down };
                *o = 2.0 * this_sample - 1.0;
            } else {
                if self.high ^ (self.phase >= pw) {
                    let t = (self.phase - pw) / frequency;
                    let mut discontinuity = 1.0;
                    if THROUGH_ZERO && frequency < 0.0 {
                        discontinuity = -discontinuity;
                    }
                    this_sample += this_blep(t) * discontinuity;
                    next_sample += next_blep(t) * discontinuity;
                    self.high = self.phase >= pw;
                }
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                    let t = self.phase / frequency;
                    this_sample -= this_blep(t);
                    next_sample -= next_blep(t);
                    self.high = false;
                } else if THROUGH_ZERO && self.phase < 0.0 {
                    let t = self.phase / frequency;
                    self.phase += 1.0;
                    this_sample += this_blep(t);
                    next_sample += next_blep(t);
                    self.high = true;
                }
                next_sample += if self.phase < pw { 0.0 } else { 1.0 };
                if SHAPE == SQUARE_TRIANGLE {
                    let c = frequency * 0.0625;
                    this_sample = 128.0 * (this_sample - 0.5);
                    self.lp_state += c * (this_sample - self.lp_state);
                    *o = self.lp_state;
                } else if SHAPE == SQUARE_DARK {
                    let c = frequency * 2.0;
                    this_sample = 4.0 * (this_sample - 0.5);
                    self.lp_state += c * (this_sample - self.lp_state);
                    *o = self.lp_state;
                } else if SHAPE == SQUARE_BRIGHT {
                    let c = frequency * 2.0;
                    this_sample = 2.0 * this_sample - 1.0;
                    self.lp_state += c * (this_sample - self.lp_state);
                    *o = (this_sample - self.lp_state) * 0.5;
                } else {
                    *o = 2.0 * this_sample - 1.0;
                }
            }
        }
        self.next_sample = next_sample;
        self.frequency = fm.value;
        self.pw = pwm.value;
    }
}

/// Plaits' SineOscillator, read from the sine table.
#[derive(Clone, Copy, Debug, Default)]
pub struct SineOscillator {
    phase: f32,
    frequency: f32,
    amplitude: f32,
}

impl SineOscillator {
    pub fn init(&mut self) {
        *self = Self::default();
    }

    #[inline(always)]
    pub fn next(&mut self, frequency: f32) -> f32 {
        let frequency = if frequency >= 0.5 { 0.5 } else { frequency };
        self.phase += frequency;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        interpolate(&LUT_SINE, self.phase, 1024.0)
    }

    #[inline(always)]
    pub fn next_sin_cos(&mut self, frequency: f32, amplitude: f32) -> (f32, f32) {
        let frequency = if frequency >= 0.5 { 0.5 } else { frequency };
        self.phase += frequency;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        (
            amplitude * interpolate(&LUT_SINE, self.phase, 1024.0),
            amplitude * interpolate(&LUT_SINE[256..], self.phase, 1024.0),
        )
    }

    /// Render, added into `out` at `amplitude`.
    pub fn render_add(&mut self, frequency: f32, amplitude: f32, out: &mut [f32]) {
        self.render_internal::<true>(frequency, amplitude, out);
    }

    pub fn render(&mut self, frequency: f32, out: &mut [f32]) {
        self.render_internal::<false>(frequency, 1.0, out);
    }

    fn render_internal<const ADDITIVE: bool>(&mut self, frequency: f32, amplitude: f32, out: &mut [f32]) {
        let frequency = if frequency >= 0.5 { 0.5 } else { frequency };
        let size = out.len();
        let mut fm = Interpolator::new(self.frequency, frequency, size);
        let mut am = Interpolator::new(self.amplitude, amplitude, size);
        for o in out.iter_mut() {
            self.phase += fm.next();
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            let s = interpolate(&LUT_SINE, self.phase, 1024.0);
            if ADDITIVE {
                *o += am.next() * s;
            } else {
                *o = s;
            }
        }
        self.frequency = fm.value;
        self.amplitude = am.value;
    }
}

/// Plaits' FastSineOscillator: a rotation by a polynomial 2 sin(pi f).
#[derive(Clone, Copy, Debug, Default)]
pub struct FastSineOscillator {
    x: f32,
    y: f32,
    epsilon: f32,
    amplitude: f32,
}

impl FastSineOscillator {
    pub fn init(&mut self) {
        self.x = 1.0;
        self.y = 0.0;
        self.epsilon = 0.0;
        self.amplitude = 0.0;
    }

    #[inline(always)]
    pub fn fast_2_sin(f: f32) -> f32 {
        let f_pi = f * std::f32::consts::PI;
        f_pi * (2.0 - (2.0 * 0.96 / 6.0) * f_pi * f_pi)
    }

    pub fn render(&mut self, frequency: f32, out: &mut [f32]) {
        self.render_internal::<false>(frequency, 1.0, out);
    }

    pub fn render_add(&mut self, frequency: f32, amplitude: f32, out: &mut [f32]) {
        self.render_internal::<true>(frequency, amplitude, out);
    }

    fn render_internal<const ADDITIVE: bool>(&mut self, mut frequency: f32, mut amplitude: f32, out: &mut [f32]) {
        if frequency >= 0.25 {
            frequency = 0.25;
            amplitude = 0.0;
        } else {
            amplitude *= 1.0 - frequency * 4.0;
        }
        let size = out.len();
        let mut epsilon = Interpolator::new(self.epsilon, Self::fast_2_sin(frequency), size);
        let mut am = Interpolator::new(self.amplitude, amplitude, size);
        let (mut x, mut y) = (self.x, self.y);
        let norm = x * x + y * y;
        if norm <= 0.5 || norm >= 2.0 {
            let scale = fast_rsqrt_carmack(norm);
            x *= scale;
            y *= scale;
        }
        for o in out.iter_mut() {
            let e = epsilon.next();
            x += e * y;
            y -= e * x;
            if ADDITIVE {
                *o += am.next() * x;
            } else {
                *o = x;
            }
        }
        self.x = x;
        self.y = y;
        self.epsilon = epsilon.value;
        self.amplitude = am.value;
    }
}

/// Plaits' VariableShapeOscillator: saw, triangle and square blended, with hard sync.
#[derive(Clone, Copy, Debug, Default)]
pub struct VariableShapeOscillator {
    master_phase: f32,
    slave_phase: f32,
    next_sample: f32,
    previous_pw: f32,
    high: bool,
    master_frequency: f32,
    slave_frequency: f32,
    pw: f32,
    waveshape: f32,
}

impl VariableShapeOscillator {
    pub fn init(&mut self) {
        self.master_phase = 0.0;
        self.slave_phase = 0.0;
        self.next_sample = 0.0;
        self.previous_pw = 0.5;
        self.high = false;
        self.master_frequency = 0.0;
        self.slave_frequency = 0.01;
        self.pw = 0.5;
        self.waveshape = 0.0;
    }

    #[inline(always)]
    fn naive(phase: f32, pw: f32, slope_up: f32, slope_down: f32, triangle_amount: f32, square_amount: f32) -> f32 {
        let mut saw = phase;
        let square = if phase < pw { 0.0 } else { 1.0 };
        let triangle = if phase < pw { phase * slope_up } else { 1.0 - (phase - pw) * slope_down };
        saw += (square - saw) * square_amount;
        saw += (triangle - saw) * triangle_amount;
        saw
    }

    pub fn render<const SYNC: bool>(
        &mut self,
        mut master_frequency: f32,
        mut frequency: f32,
        mut pw: f32,
        waveshape: f32,
        out: &mut [f32],
    ) {
        if master_frequency >= MAX_FREQUENCY {
            master_frequency = MAX_FREQUENCY;
        }
        if frequency >= MAX_FREQUENCY {
            frequency = MAX_FREQUENCY;
        }
        if frequency >= 0.25 {
            pw = 0.5;
        } else {
            pw = constrain(pw, frequency * 2.0, 1.0 - 2.0 * frequency);
        }
        let size = out.len();
        let mut master_fm = Interpolator::new(self.master_frequency, master_frequency, size);
        let mut fm = Interpolator::new(self.slave_frequency, frequency, size);
        let mut pwm = Interpolator::new(self.pw, pw, size);
        let mut wsm = Interpolator::new(self.waveshape, waveshape, size);
        let mut next_sample = self.next_sample;
        for o in out.iter_mut() {
            let mut reset = false;
            let mut transition_during_reset = false;
            let mut reset_time = 0.0;
            let mut this_sample = next_sample;
            next_sample = 0.0;
            let master_frequency = master_fm.next();
            let slave_frequency = fm.next();
            let pw = pwm.next();
            let waveshape = wsm.next();
            let square_amount = (waveshape - 0.5).max(0.0) * 2.0;
            let triangle_amount = (1.0 - waveshape * 2.0).max(0.0);
            let slope_up = 1.0 / pw;
            let slope_down = 1.0 / (1.0 - pw);
            if SYNC {
                self.master_phase += master_frequency;
                if self.master_phase >= 1.0 {
                    self.master_phase -= 1.0;
                    reset_time = self.master_phase / master_frequency;
                    let mut at_reset = self.slave_phase + (1.0 - reset_time) * slave_frequency;
                    reset = true;
                    if at_reset >= 1.0 {
                        at_reset -= 1.0;
                        transition_during_reset = true;
                    }
                    if !self.high && at_reset >= pw {
                        transition_during_reset = true;
                    }
                    let value = Self::naive(at_reset, pw, slope_up, slope_down, triangle_amount, square_amount);
                    this_sample -= value * this_blep(reset_time);
                    next_sample -= value * next_blep(reset_time);
                }
            }
            self.slave_phase += slave_frequency;
            let mut guard = 0;
            while transition_during_reset || !reset {
                guard += 1;
                if guard > 64 {
                    break;
                }
                if !self.high {
                    if self.slave_phase < pw {
                        break;
                    }
                    let t = (self.slave_phase - pw) / (self.previous_pw - pw + slave_frequency);
                    let triangle_step = (slope_up + slope_down) * slave_frequency * triangle_amount;
                    this_sample += square_amount * this_blep(t);
                    next_sample += square_amount * next_blep(t);
                    this_sample -= triangle_step * this_integrated_blep(t);
                    next_sample -= triangle_step * next_integrated_blep(t);
                    self.high = true;
                }
                if self.high {
                    if self.slave_phase < 1.0 {
                        break;
                    }
                    self.slave_phase -= 1.0;
                    let t = self.slave_phase / slave_frequency;
                    let triangle_step = (slope_up + slope_down) * slave_frequency * triangle_amount;
                    this_sample -= (1.0 - triangle_amount) * this_blep(t);
                    next_sample -= (1.0 - triangle_amount) * next_blep(t);
                    this_sample += triangle_step * this_integrated_blep(t);
                    next_sample += triangle_step * next_integrated_blep(t);
                    self.high = false;
                }
            }
            if SYNC && reset {
                self.slave_phase = reset_time * slave_frequency;
                self.high = false;
            }
            next_sample += Self::naive(self.slave_phase, pw, slope_up, slope_down, triangle_amount, square_amount);
            self.previous_pw = pw;
            *o = 2.0 * this_sample - 1.0;
        }
        self.next_sample = next_sample;
        self.master_frequency = master_fm.value;
        self.slave_frequency = fm.value;
        self.pw = pwm.value;
        self.waveshape = wsm.value;
    }
}

const NOTCH_DEPTH: f32 = 0.2;

/// Plaits' VariableSawOscillator: a saw with a notch, blended into a triangle.
#[derive(Clone, Copy, Debug, Default)]
pub struct VariableSawOscillator {
    phase: f32,
    next_sample: f32,
    previous_pw: f32,
    high: bool,
    frequency: f32,
    pw: f32,
    waveshape: f32,
}

impl VariableSawOscillator {
    pub fn init(&mut self) {
        self.phase = 0.0;
        self.next_sample = 0.0;
        self.previous_pw = 0.5;
        self.high = false;
        self.frequency = 0.01;
        self.pw = 0.5;
        self.waveshape = 0.0;
    }

    pub fn render(&mut self, mut frequency: f32, mut pw: f32, waveshape: f32, out: &mut [f32]) {
        if frequency >= MAX_FREQUENCY {
            frequency = MAX_FREQUENCY;
        }
        if frequency >= 0.25 {
            pw = 0.5;
        } else {
            pw = constrain(pw, frequency * 2.0, 1.0 - 2.0 * frequency);
        }
        let size = out.len();
        let mut fm = Interpolator::new(self.frequency, frequency, size);
        let mut pwm = Interpolator::new(self.pw, pw, size);
        let mut wsm = Interpolator::new(self.waveshape, waveshape, size);
        let mut next_sample = self.next_sample;
        for o in out.iter_mut() {
            let mut this_sample = next_sample;
            next_sample = 0.0;
            let frequency = fm.next();
            let pw = pwm.next();
            let waveshape = wsm.next();
            let triangle_amount = waveshape;
            let notch_amount = 1.0 - waveshape;
            let slope_up = 1.0 / pw;
            let slope_down = 1.0 / (1.0 - pw);
            self.phase += frequency;
            if !self.high && self.phase >= pw {
                let triangle_step = (slope_up + slope_down) * frequency * triangle_amount;
                let notch = (NOTCH_DEPTH + 1.0 - pw) * notch_amount;
                let t = (self.phase - pw) / (self.previous_pw - pw + frequency);
                this_sample += notch * this_blep(t);
                next_sample += notch * next_blep(t);
                this_sample -= triangle_step * this_integrated_blep(t);
                next_sample -= triangle_step * next_integrated_blep(t);
                self.high = true;
            } else if self.phase >= 1.0 {
                self.phase -= 1.0;
                let triangle_step = (slope_up + slope_down) * frequency * triangle_amount;
                let notch = (NOTCH_DEPTH + 1.0) * notch_amount;
                let t = self.phase / frequency;
                this_sample -= notch * this_blep(t);
                next_sample -= notch * next_blep(t);
                this_sample += triangle_step * this_integrated_blep(t);
                next_sample += triangle_step * next_integrated_blep(t);
                self.high = false;
            }
            let notch_saw = if self.phase < pw { self.phase } else { 1.0 + NOTCH_DEPTH };
            let triangle = if self.phase < pw { self.phase * slope_up } else { 1.0 - (self.phase - pw) * slope_down };
            next_sample += notch_saw * notch_amount + triangle * triangle_amount;
            self.previous_pw = pw;
            *o = (2.0 * this_sample - 1.0) / (1.0 + NOTCH_DEPTH);
        }
        self.next_sample = next_sample;
        self.frequency = fm.value;
        self.pw = pwm.value;
        self.waveshape = wsm.value;
    }
}
