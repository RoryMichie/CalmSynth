//! What Plaits takes from stmlib (Emilie Gillet, MIT licence; CREDITS.md, section 4): its
//! interpolation of tables, its soft limit and clip, its semitones as a ratio by two tables, its
//! parameter interpolator, its band-limited steps (polyblep.h), its filters (filter.h: the
//! state-variable filter, the naive one, the one pole, the DC blocker), its hysteresis quantizer,
//! its limiter, its random numbers, and its Carmack inverse square root.
//!
//! stmlib's random numbers are one stream for the whole program; here each Plaits voice has its
//! own ([`Random`]), seeded apart, so that a voice's sound does not hang on what the others drew.
//! Where stmlib reads a table past its end (it never checks), these read its last point instead.

use super::resources::{LUT_PITCH_RATIO_HIGH, LUT_PITCH_RATIO_LOW};

/// stmlib's MAKE_INTEGRAL_FRACTIONAL: the whole part as C truncates it, and what is left.
#[inline(always)]
pub fn integral_fractional(x: f32) -> (i32, f32) {
    let i = x as i32;
    (i, x - i as f32)
}

#[inline(always)]
fn at(table: &[f32], i: i32) -> f32 {
    table[(i.max(0) as usize).min(table.len() - 1)]
}

/// stmlib's Interpolate: `table` read at `index` times `size`, in a line.
#[inline(always)]
pub fn interpolate(table: &[f32], index: f32, size: f32) -> f32 {
    let (i, f) = integral_fractional(index * size);
    let a = at(table, i);
    let b = at(table, i + 1);
    a + (b - a) * f
}

/// stmlib's InterpolateHermite, of the table that starts `base` entries into `table` (Plaits
/// passes `lut_fold + 1`, and reads the entry before).
#[inline(always)]
pub fn interpolate_hermite(table: &[f32], base: i32, index: f32, size: f32) -> f32 {
    let (i, f) = integral_fractional(index * size);
    let i = i + base;
    let xm1 = at(table, i - 1);
    let x0 = at(table, i);
    let x1 = at(table, i + 1);
    let x2 = at(table, i + 2);
    let c = (x1 - xm1) * 0.5;
    let v = x0 - x1;
    let w = c + v;
    let a = w + v + (x2 - x0) * 0.5;
    let b_neg = w + a;
    (((a * f) - b_neg) * f + c) * f + x0
}

/// stmlib's InterpolateWrap: `index` taken modulo 1 first.
#[inline(always)]
pub fn interpolate_wrap(table: &[f32], index: f32, size: f32) -> f32 {
    let index = index - (index as i32) as f32;
    interpolate(table, index, size)
}

/// stmlib's CONSTRAIN: below `min` is `min`, else above `max` is `max`, in that order, so that a
/// `min` above `max` gives what C gives rather than a panic. NaN stays NaN.
#[inline(always)]
pub fn constrain(x: f32, min: f32, max: f32) -> f32 {
    if x < min {
        min
    } else if x > max {
        max
    } else {
        x
    }
}

#[inline(always)]
pub fn crossfade(a: f32, b: f32, fade: f32) -> f32 {
    a + (b - a) * fade
}

#[inline(always)]
pub fn soft_limit(x: f32) -> f32 {
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

#[inline(always)]
pub fn soft_clip(x: f32) -> f32 {
    if x < -3.0 {
        -1.0
    } else if x > 3.0 {
        1.0
    } else {
        soft_limit(x)
    }
}

#[inline(always)]
pub fn clip16(x: i32) -> i32 {
    x.clamp(-32768, 32767)
}

/// C's float to int32 conversion, which truncates; out of range or NaN gives what x86 gives,
/// the most negative number.
#[inline(always)]
pub fn to_i32(x: f32) -> i32 {
    if x.is_finite() && x > -2_147_483_648.0 && x < 2_147_483_648.0 { x as i32 } else { i32::MIN }
}

/// stmlib's SemitonesToRatio, by its two tables.
#[inline(always)]
pub fn semitones_to_ratio(semitones: f32) -> f32 {
    let (i, f) = integral_fractional(semitones + 128.0);
    let high = LUT_PITCH_RATIO_HIGH[(i.max(0) as usize).min(255)];
    let low = LUT_PITCH_RATIO_LOW[((f * 256.0) as i32).clamp(0, 255) as usize];
    high * low
}

/// `ONE_POLE(out, in, coefficient)`.
#[inline(always)]
pub fn one_pole(out: &mut f32, input: f32, coefficient: f32) {
    *out += coefficient * (input - *out);
}

/// `SLOPE(out, in, positive, negative)`.
#[inline(always)]
pub fn slope(out: &mut f32, input: f32, positive: f32, negative: f32) {
    let error = input - *out;
    *out += (if error > 0.0 { positive } else { negative }) * error;
}

/// `SLEW(out, in, delta)`.
#[inline(always)]
pub fn slew(out: &mut f32, input: f32, delta: f32) {
    let error = (input - *out).clamp(-delta, delta);
    *out += error;
}

/// stmlib's ParameterInterpolator: a value moved in a line from where it was to a new one over a
/// block. The owner writes [`Interpolator::value`] back into its state when the block is done, as
/// the C++ destructor does.
#[derive(Clone, Copy, Debug)]
pub struct Interpolator {
    pub value: f32,
    increment: f32,
}

impl Interpolator {
    #[inline(always)]
    pub fn new(state: f32, new_value: f32, size: usize) -> Self {
        Self { value: state, increment: (new_value - state) / size as f32 }
    }

    /// The constructor taking a step rather than a size.
    #[inline(always)]
    pub fn with_step(state: f32, new_value: f32, step: f32) -> Self {
        Self { value: state, increment: (new_value - state) * step }
    }

    #[inline(always)]
    pub fn next(&mut self) -> f32 {
        self.value += self.increment;
        self.value
    }

    #[inline(always)]
    pub fn subsample(&self, t: f32) -> f32 {
        self.value + self.increment * t
    }
}

#[inline(always)]
pub fn this_blep(t: f32) -> f32 {
    0.5 * t * t
}

#[inline(always)]
pub fn next_blep(t: f32) -> f32 {
    let t = 1.0 - t;
    -0.5 * t * t
}

#[inline(always)]
pub fn next_integrated_blep(t: f32) -> f32 {
    let t1 = 0.5 * t;
    let t2 = t1 * t1;
    let t4 = t2 * t2;
    0.1875 - t1 + 1.5 * t2 - t4
}

#[inline(always)]
pub fn this_integrated_blep(t: f32) -> f32 {
    next_integrated_blep(1.0 - t)
}

/// The frequency approximations of filter.h's `tan`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Approx {
    Exact,
    Accurate,
    Fast,
    Dirty,
}

const PI_F: f32 = std::f32::consts::PI;
const PI2: f64 = std::f64::consts::PI * std::f64::consts::PI;
const PI3: f64 = PI2 * std::f64::consts::PI;
const PI5: f64 = PI3 * PI2;
const PI7: f64 = PI5 * PI2;
const PI9: f64 = PI7 * PI2;
const PI11: f64 = PI9 * PI2;

/// OnePole::tan<approximation>: tan(pi f), exactly or by a polynomial.
#[inline(always)]
pub fn tan(approx: Approx, f: f32) -> f32 {
    match approx {
        Approx::Exact => {
            let f = if f < 0.497 { f } else { 0.497 };
            libm::tan(std::f64::consts::PI * f64::from(f)) as f32
        }
        Approx::Dirty => {
            let a = (3.736e-01 * PI3) as f32;
            f * (PI_F + a * f * f)
        }
        Approx::Fast => {
            let a = (3.260e-01 * PI3) as f32;
            let b = (1.823e-01 * PI5) as f32;
            let f2 = f * f;
            f * (PI_F + f2 * (a + b * f2))
        }
        Approx::Accurate => {
            let a = (3.333314036e-01 * PI3) as f32;
            let b = (1.333923995e-01 * PI5) as f32;
            let c = (5.33740603e-02 * PI7) as f32;
            let d = (2.900525e-03 * PI9) as f32;
            let e = (9.5168091e-03 * PI11) as f32;
            let f2 = f * f;
            f * (PI_F + f2 * (a + f2 * (b + f2 * (c + f2 * (d + f2 * e)))))
        }
    }
}

/// stmlib's DCBlocker.
#[derive(Clone, Copy, Debug, Default)]
pub struct DcBlocker {
    pole: f32,
    x: f32,
    y: f32,
}

impl DcBlocker {
    pub fn init(&mut self, pole: f32) {
        self.x = 0.0;
        self.y = 0.0;
        self.pole = pole;
    }

    pub fn process(&mut self, in_out: &mut [f32]) {
        for s in in_out {
            let old_x = self.x;
            self.x = *s;
            self.y = self.y * self.pole + self.x - old_x;
            *s = self.y;
        }
    }
}

/// stmlib's OnePole.
#[derive(Clone, Copy, Debug, Default)]
pub struct OnePole {
    g: f32,
    gi: f32,
    state: f32,
}

impl OnePole {
    pub fn init(&mut self) {
        self.set_f(Approx::Dirty, 0.01);
        self.reset();
    }

    pub fn reset(&mut self) {
        self.state = 0.0;
    }

    #[inline(always)]
    pub fn set_f(&mut self, approx: Approx, f: f32) {
        self.g = tan(approx, f);
        self.gi = 1.0 / (1.0 + self.g);
    }

    #[inline(always)]
    pub fn low_pass(&mut self, input: f32) -> f32 {
        let lp = (self.g * input + self.state) * self.gi;
        self.state = self.g * (input - lp) + lp;
        lp
    }

    #[inline(always)]
    pub fn high_pass(&mut self, input: f32) -> f32 {
        input - self.low_pass(input)
    }
}

/// The modes of filter.h.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    LowPass,
    BandPass,
    BandPassNormalized,
    HighPass,
}

/// stmlib's state-variable filter, Andrew Simper's trapezoidal one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Svf {
    g: f32,
    r: f32,
    h: f32,
    state_1: f32,
    state_2: f32,
}

impl Svf {
    pub fn init(&mut self) {
        self.set_f_q(Approx::Dirty, 0.01, 100.0);
        self.reset();
    }

    pub fn reset(&mut self) {
        self.state_1 = 0.0;
        self.state_2 = 0.0;
    }

    pub fn set(&mut self, other: &Svf) {
        (self.g, self.r, self.h) = (other.g, other.r, other.h);
    }

    #[inline(always)]
    pub fn set_g_r_h(&mut self, g: f32, r: f32, h: f32) {
        (self.g, self.r, self.h) = (g, r, h);
    }

    #[inline(always)]
    pub fn set_g_r(&mut self, g: f32, r: f32) {
        self.g = g;
        self.r = r;
        self.h = 1.0 / (1.0 + r * g + g * g);
    }

    #[inline(always)]
    pub fn set_g_q(&mut self, g: f32, resonance: f32) {
        self.g = g;
        self.r = 1.0 / resonance;
        self.h = 1.0 / (1.0 + self.r * g + g * g);
    }

    #[inline(always)]
    pub fn set_f_q(&mut self, approx: Approx, f: f32, resonance: f32) {
        self.g = tan(approx, f);
        self.r = 1.0 / resonance;
        self.h = 1.0 / (1.0 + self.r * self.g + self.g * self.g);
    }

    pub fn g(&self) -> f32 {
        self.g
    }

    pub fn r(&self) -> f32 {
        self.r
    }

    pub fn h(&self) -> f32 {
        self.h
    }

    /// One step: high, band, and low pass.
    #[inline(always)]
    pub fn step(&mut self, input: f32) -> (f32, f32, f32) {
        let hp = (input - self.r * self.state_1 - self.g * self.state_1 - self.state_2) * self.h;
        let bp = self.g * hp + self.state_1;
        self.state_1 = self.g * hp + bp;
        let lp = self.g * bp + self.state_2;
        self.state_2 = self.g * bp + lp;
        (hp, bp, lp)
    }

    #[inline(always)]
    pub fn process(&mut self, mode: Mode, input: f32) -> f32 {
        let (hp, bp, lp) = self.step(input);
        match mode {
            Mode::LowPass => lp,
            Mode::BandPass => bp,
            Mode::BandPassNormalized => bp * self.r,
            Mode::HighPass => hp,
        }
    }

    /// ProcessMultimodeLPtoHP's gains at `mode`, applied to one step.
    #[inline(always)]
    pub fn multimode_lp_to_hp(&mut self, input: f32, mode: f32) -> f32 {
        let hp_gain = (-mode * 2.0 + 1.0).min(0.0);
        let bp_gain = 1.0 - 2.0 * (mode - 0.5).abs();
        let lp_gain = (1.0 - mode * 2.0).max(0.0);
        let (hp, bp, lp) = self.step(input);
        hp_gain * hp + bp_gain * bp + lp_gain * lp
    }
}

/// stmlib's NaiveSvf, the Chamberlin filter.
#[derive(Clone, Copy, Debug, Default)]
pub struct NaiveSvf {
    f: f32,
    damp: f32,
    lp: f32,
    bp: f32,
}

impl NaiveSvf {
    pub fn init(&mut self) {
        self.set_f_q(Approx::Dirty, 0.01, 100.0);
        self.reset();
    }

    pub fn reset(&mut self) {
        self.lp = 0.0;
        self.bp = 0.0;
    }

    #[inline(always)]
    pub fn set_f_q(&mut self, approx: Approx, f: f32, resonance: f32) {
        let f = if f < 0.497 { f } else { 0.497 };
        self.f = if approx == Approx::Exact { 2.0 * libm::sinf(PI_F * f) } else { 2.0 * PI_F * f };
        self.damp = 1.0 / resonance;
    }

    #[inline(always)]
    pub fn process(&mut self, mode: Mode, input: f32) -> f32 {
        let bp_normalized = self.bp * self.damp;
        let notch = input - bp_normalized;
        self.lp += self.f * self.bp;
        let hp = notch - self.lp;
        self.bp += self.f * hp;
        match mode {
            Mode::LowPass => self.lp,
            Mode::BandPass => self.bp,
            Mode::BandPassNormalized => bp_normalized,
            Mode::HighPass => hp,
        }
    }

    pub fn lp(&self) -> f32 {
        self.lp
    }

    pub fn bp(&self) -> f32 {
        self.bp
    }
}

/// stmlib's HysteresisQuantizer.
#[derive(Clone, Copy, Debug, Default)]
pub struct HysteresisQuantizer {
    quantized: i32,
}

impl HysteresisQuantizer {
    pub fn init(&mut self) {
        self.quantized = 0;
    }

    #[inline(always)]
    pub fn process(&mut self, base: i32, value: f32, num_steps: i32, hysteresis: f32) -> i32 {
        let value = value * (num_steps - 1) as f32 + base as f32;
        let feedback = if value > self.quantized as f32 { -hysteresis } else { hysteresis };
        let q = to_i32(value + feedback + 0.5).clamp(0, num_steps - 1);
        self.quantized = q;
        q
    }

    #[inline(always)]
    pub fn process_simple(&mut self, value: f32, num_steps: i32) -> i32 {
        self.process(0, value, num_steps, 0.25)
    }
}

/// stmlib's Limiter.
#[derive(Clone, Copy, Debug, Default)]
pub struct Limiter {
    peak: f32,
}

impl Limiter {
    pub fn init(&mut self) {
        self.peak = 0.5;
    }

    pub fn process(&mut self, pre_gain: f32, in_out: &mut [f32]) {
        for x in in_out {
            let s = *x * pre_gain;
            slope(&mut self.peak, s.abs(), 0.05, 0.00002);
            let gain = if self.peak <= 1.0 { 1.0 } else { 1.0 / self.peak };
            *x = s * gain * 0.8;
        }
    }
}

/// stmlib's Random: a linear congruential stream.
#[derive(Clone, Copy, Debug)]
pub struct Random(pub u32);

impl Random {
    #[inline(always)]
    pub fn word(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0
    }

    #[inline(always)]
    pub fn sample(&mut self) -> i16 {
        (self.word() >> 16) as i16
    }

    #[inline(always)]
    pub fn float(&mut self) -> f32 {
        self.word() as f32 / 4_294_967_296.0
    }
}

/// stmlib's fast_rsqrt_carmack.
#[inline(always)]
pub fn fast_rsqrt_carmack(x: f32) -> f32 {
    let i = 0x5f37_59df_u32.wrapping_sub(x.to_bits() >> 1);
    let y = f32::from_bits(i);
    y * (1.5 - (x * 0.5 * y * y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semitones_make_octaves() {
        assert!((semitones_to_ratio(12.0) - 2.0).abs() < 1e-5);
        assert!((semitones_to_ratio(-12.0) - 0.5).abs() < 1e-6);
        assert!((semitones_to_ratio(7.0) - 1.498_307).abs() < 1e-4);
    }

    #[test]
    fn the_svf_low_pass_passes_dc() {
        let mut f = Svf::default();
        f.init();
        f.set_f_q(Approx::Fast, 0.05, 0.707);
        let mut y = 0.0;
        for _ in 0..2000 {
            y = f.process(Mode::LowPass, 1.0);
        }
        assert!((y - 1.0).abs() < 1e-4);
    }
}
