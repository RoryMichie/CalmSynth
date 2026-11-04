//! Plaits' physical models (physical_modelling/: delay_line.h, string.cc, string_voice.cc,
//! resonator.cc, modal_voice.cc; noise/dust.h): a Karplus-Strong string with a curved bridge or
//! dispersion, excited by filtered noise or dust; and a bank of 24 band-pass modes, stretched by
//! stiffness, excited by a filtered impulse or dust.

use super::SAMPLE_RATE;
use super::fx::CosineOscillator;
use super::resources::{LUT_STIFFNESS, LUT_SVF_SHIFT};
use super::stmlib::{
    Approx, DcBlocker, Interpolator, Mode, Random, Svf, constrain, crossfade, integral_fractional, interpolate,
    one_pole, semitones_to_ratio, tan,
};

/// Plaits' Dust: an impulse of a random height with probability `frequency`, else nothing.
#[inline]
pub fn dust(frequency: f32, rng: &mut Random) -> f32 {
    let inv_frequency = 1.0 / frequency;
    let u = rng.float();
    if u < frequency { u * inv_frequency } else { 0.0 }
}

/// Plaits' DelayLine<float, max_delay>: written backwards, read forwards from the write point.
pub struct DelayLine {
    line: Box<[f32]>,
    write_ptr: usize,
}

impl DelayLine {
    pub fn new(max_delay: usize) -> Self {
        Self { line: vec![0.0; max_delay].into_boxed_slice(), write_ptr: 0 }
    }

    pub fn reset(&mut self) {
        self.line.fill(0.0);
        self.write_ptr = 0;
    }

    #[inline(always)]
    fn len(&self) -> usize {
        self.line.len()
    }

    #[inline(always)]
    pub fn write(&mut self, sample: f32) {
        self.line[self.write_ptr] = sample;
        self.write_ptr = (self.write_ptr + self.len() - 1) % self.len();
    }

    #[inline(always)]
    pub fn allpass(&mut self, sample: f32, delay: usize, coefficient: f32) -> f32 {
        let read = self.line[(self.write_ptr + delay) % self.len()];
        let write = sample + coefficient * read;
        self.write(write);
        -write * coefficient + read
    }

    #[inline(always)]
    pub fn read(&self, delay: f32) -> f32 {
        let (i, f) = integral_fractional(delay);
        let i = i.max(0) as usize;
        let a = self.line[(self.write_ptr + i) % self.len()];
        let b = self.line[(self.write_ptr + i + 1) % self.len()];
        a + (b - a) * f
    }

    #[inline(always)]
    pub fn read_hermite(&self, delay: f32) -> f32 {
        let (i, f) = integral_fractional(delay);
        let n = self.len();
        let t = self.write_ptr + i.max(0) as usize + n;
        let xm1 = self.line[(t - 1) % n];
        let x0 = self.line[t % n];
        let x1 = self.line[(t + 1) % n];
        let x2 = self.line[(t + 2) % n];
        let c = (x1 - xm1) * 0.5;
        let v = x0 - x1;
        let w = c + v;
        let a = w + v + (x2 - x0) * 0.5;
        let b_neg = w + a;
        (((a * f) - b_neg) * f + c) * f + x0
    }
}

const DELAY_LINE_SIZE: usize = 1024;

/// Plaits' String.
pub struct KsString {
    string: DelayLine,
    stretch: DelayLine,
    iir_damping_filter: Svf,
    dc_blocker: DcBlocker,
    delay: f32,
    dispersion_noise: f32,
    curved_bridge: f32,
    src_phase: f32,
    out_sample: [f32; 2],
}

impl KsString {
    /// Bytes it allocates.
    pub const MEMORY: usize = (DELAY_LINE_SIZE + DELAY_LINE_SIZE / 4) * size_of::<f32>();

    pub fn new() -> Self {
        let mut s = Self {
            string: DelayLine::new(DELAY_LINE_SIZE),
            stretch: DelayLine::new(DELAY_LINE_SIZE / 4),
            iir_damping_filter: Svf::default(),
            dc_blocker: DcBlocker::default(),
            delay: 100.0,
            dispersion_noise: 0.0,
            curved_bridge: 0.0,
            src_phase: 0.0,
            out_sample: [0.0; 2],
        };
        s.init();
        s
    }

    pub fn init(&mut self) {
        self.delay = 100.0;
        self.reset();
    }

    pub fn reset(&mut self) {
        self.string.reset();
        self.stretch.reset();
        self.iir_damping_filter.init();
        self.dc_blocker.init(1.0 - 20.0 / SAMPLE_RATE);
        self.dispersion_noise = 0.0;
        self.curved_bridge = 0.0;
        self.out_sample = [0.0; 2];
        self.src_phase = 0.0;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn process(
        &mut self,
        f0: f32,
        non_linearity_amount: f32,
        brightness: f32,
        damping: f32,
        input: &[f32],
        out: &mut [f32],
        rng: &mut Random,
    ) {
        if non_linearity_amount <= 0.0 {
            self.process_internal::<false>(f0, -non_linearity_amount, brightness, damping, input, out, rng);
        } else {
            self.process_internal::<true>(f0, non_linearity_amount, brightness, damping, input, out, rng);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn process_internal<const DISPERSION: bool>(
        &mut self,
        f0: f32,
        non_linearity_amount: f32,
        mut brightness: f32,
        damping: f32,
        input: &[f32],
        out: &mut [f32],
        rng: &mut Random,
    ) {
        let size = out.len();
        let delay = constrain(1.0 / f0, 4.0, DELAY_LINE_SIZE as f32 - 4.0);
        let mut src_ratio = delay * f0;
        if src_ratio >= 0.9999 {
            self.src_phase = 1.0;
            src_ratio = 1.0;
        }
        let mut damping_cutoff = (12.0 + damping * damping * 60.0 + brightness * 24.0).min(84.0);
        let mut damping_f = (f0 * semitones_to_ratio(damping_cutoff)).min(0.499);
        if damping >= 0.95 {
            let to_infinite = 20.0 * (damping - 0.95);
            brightness += to_infinite * (1.0 - brightness);
            damping_f += to_infinite * (0.4999 - damping_f);
            damping_cutoff += to_infinite * (128.0 - damping_cutoff);
        }
        self.iir_damping_filter.set_f_q(Approx::Fast, damping_f, 0.5);
        let damping_compensation = interpolate(&LUT_SVF_SHIFT, damping_cutoff, 1.0);
        let mut delay_mod = Interpolator::new(self.delay, delay * damping_compensation, size);

        let stretch_point = non_linearity_amount * (2.0 - non_linearity_amount) * 0.225;
        let stretch_correction = constrain((160.0 / SAMPLE_RATE) * delay, 1.0, 2.1);
        let noise_amount_sqrt = if non_linearity_amount > 0.75 { 4.0 * (non_linearity_amount - 0.75) } else { 0.0 };
        let noise_amount = noise_amount_sqrt * noise_amount_sqrt * 0.1;
        let noise_filter = 0.06 + 0.94 * brightness * brightness;
        let bridge_curving_sqrt = non_linearity_amount;
        let bridge_curving = bridge_curving_sqrt * bridge_curving_sqrt * 0.01;
        let ap_gain = -0.618 * non_linearity_amount / (0.15 + non_linearity_amount.abs());

        for i in 0..size {
            self.src_phase += src_ratio;
            if self.src_phase > 1.0 {
                self.src_phase -= 1.0;
                let mut delay = delay_mod.next();
                let mut s;
                if DISPERSION {
                    let noise = rng.float() - 0.5;
                    one_pole(&mut self.dispersion_noise, noise, noise_filter);
                    delay *= 1.0 + self.dispersion_noise * noise_amount;
                } else {
                    delay *= 1.0 - self.curved_bridge * bridge_curving;
                }
                if DISPERSION {
                    let ap_delay = delay * stretch_point;
                    let main_delay = delay - ap_delay * (0.408 - stretch_point * 0.308) * stretch_correction;
                    if ap_delay >= 4.0 && main_delay >= 4.0 {
                        s = self.string.read(main_delay);
                        s = self.stretch.allpass(s, ap_delay as usize, ap_gain);
                    } else {
                        s = self.string.read_hermite(delay);
                    }
                } else {
                    s = self.string.read_hermite(delay);
                }
                if !DISPERSION {
                    let value = s.abs() - 0.025;
                    let sign = if s > 0.0 { 1.0 } else { -1.5 };
                    self.curved_bridge = (value.abs() + value) * sign;
                }
                s += input[i];
                s = constrain(s, -20.0, 20.0);
                let mut one = [s];
                self.dc_blocker.process(&mut one);
                s = self.iir_damping_filter.process(Mode::LowPass, one[0]);
                self.string.write(s);
                self.out_sample[1] = self.out_sample[0];
                self.out_sample[0] = s;
            }
            out[i] += crossfade(self.out_sample[1], self.out_sample[0], self.src_phase);
        }
        self.delay = delay_mod.value;
    }
}

/// Plaits' StringVoice.
pub struct StringVoice {
    excitation_filter: Svf,
    string: KsString,
    remaining_noise_samples: usize,
}

impl StringVoice {
    pub const MEMORY: usize = KsString::MEMORY;

    pub fn new() -> Self {
        let mut v = Self { excitation_filter: Svf::default(), string: KsString::new(), remaining_noise_samples: 0 };
        v.init();
        v
    }

    pub fn init(&mut self) {
        self.excitation_filter.init();
        self.string.init();
        self.remaining_noise_samples = 0;
    }

    pub fn reset(&mut self) {
        self.string.reset();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        sustain: bool,
        trigger: bool,
        accent: f32,
        f0: f32,
        structure: f32,
        mut brightness: f32,
        mut damping: f32,
        temp: &mut [f32],
        out: &mut [f32],
        aux: &mut [f32],
        rng: &mut Random,
    ) {
        let size = out.len();
        let density = brightness * brightness;
        brightness += 0.25 * accent * (1.0 - brightness);
        damping += 0.25 * accent * (1.0 - damping);
        if trigger || sustain {
            const RANGE: f32 = 72.0;
            let f = 4.0 * f0;
            let cutoff = (f * semitones_to_ratio((brightness * (2.0 - brightness) - 0.5) * RANGE)).min(0.499);
            let q = if sustain { 1.0 } else { 0.5 };
            let samples = 1.0 / f0;
            self.remaining_noise_samples = if samples > 0.0 && samples.is_finite() { samples as usize } else { 0 };
            self.excitation_filter.set_f_q(Approx::Dirty, cutoff, q);
        }
        if sustain {
            let dust_f = 0.00005 + 0.99995 * density * density;
            for t in temp.iter_mut() {
                *t = dust(dust_f, rng) * (8.0 - dust_f * 6.0) * accent;
            }
        } else if self.remaining_noise_samples != 0 {
            let noise_samples = self.remaining_noise_samples.min(size);
            self.remaining_noise_samples -= noise_samples;
            for (k, t) in temp.iter_mut().enumerate() {
                *t = if k < noise_samples { 2.0 * rng.float() - 1.0 } else { 0.0 };
            }
        } else {
            temp.fill(0.0);
        }
        for t in temp.iter_mut() {
            *t = self.excitation_filter.process(Mode::LowPass, *t);
        }
        for i in 0..size {
            aux[i] += temp[i];
        }
        let non_linearity = if structure < 0.24 {
            (structure - 0.24) * 4.166
        } else if structure > 0.26 {
            (structure - 0.26) * 1.35135
        } else {
            0.0
        };
        self.string.process(f0, non_linearity, brightness, damping, temp, out, rng);
    }
}

const MAX_NUM_MODES: usize = 24;
const MODE_BATCH_SIZE: usize = 4;

/// Plaits' ResonatorSvf<batch_size>: band passes in parallel, summed.
#[derive(Clone, Copy, Debug)]
pub struct ResonatorSvf<const N: usize> {
    state_1: [f32; N],
    state_2: [f32; N],
}

impl<const N: usize> Default for ResonatorSvf<N> {
    fn default() -> Self {
        Self { state_1: [0.0; N], state_2: [0.0; N] }
    }
}

impl<const N: usize> ResonatorSvf<N> {
    pub fn init(&mut self) {
        *self = Self::default();
    }

    /// Process<mode, add>: low pass where `low_pass`, else band pass; added into `out` where
    /// `add`, else written.
    #[allow(clippy::too_many_arguments)]
    pub fn process(
        &mut self,
        low_pass: bool,
        add: bool,
        f: &[f32; N],
        q: &[f32; N],
        gain: &[f32; N],
        input: &[f32],
        out: &mut [f32],
    ) {
        let mut g = [0.0f32; N];
        let mut h = [0.0f32; N];
        let mut r_plus_g = [0.0f32; N];
        for i in 0..N {
            g[i] = tan(Approx::Fast, f[i]);
            let r = 1.0 / q[i];
            h[i] = 1.0 / (1.0 + r * g[i] + g[i] * g[i]);
            r_plus_g[i] = r + g[i];
        }
        let mut s1 = self.state_1;
        let mut s2 = self.state_2;
        for (k, o) in out.iter_mut().enumerate() {
            let s_in = input[k];
            let mut s_out = 0.0;
            for i in 0..N {
                let hp = (s_in - r_plus_g[i] * s1[i] - s2[i]) * h[i];
                let bp = g[i] * hp + s1[i];
                s1[i] = g[i] * hp + bp;
                let lp = g[i] * bp + s2[i];
                s2[i] = g[i] * bp + lp;
                s_out += gain[i] * if low_pass { lp } else { bp };
            }
            if add {
                *o += s_out;
            } else {
                *o = s_out;
            }
        }
        self.state_1 = s1;
        self.state_2 = s2;
    }
}

/// Plaits' Resonator: 24 modes.
#[derive(Clone, Copy, Debug)]
pub struct Resonator {
    resolution: usize,
    mode_amplitude: [f32; MAX_NUM_MODES],
    mode_filters: [ResonatorSvf<MODE_BATCH_SIZE>; MAX_NUM_MODES / MODE_BATCH_SIZE],
}

impl Default for Resonator {
    fn default() -> Self {
        Self {
            resolution: MAX_NUM_MODES,
            mode_amplitude: [0.0; MAX_NUM_MODES],
            mode_filters: [ResonatorSvf::default(); MAX_NUM_MODES / MODE_BATCH_SIZE],
        }
    }
}

fn nth_harmonic_compensation(n: usize, mut stiffness: f32) -> f32 {
    let mut stretch_factor = 1.0;
    for _ in 0..n.saturating_sub(1) {
        stretch_factor += stiffness;
        if stiffness < 0.0 {
            stiffness *= 0.93;
        } else {
            stiffness *= 0.98;
        }
    }
    1.0 / stretch_factor
}

impl Resonator {
    pub fn init(&mut self, position: f32, resolution: usize) {
        self.resolution = resolution.min(MAX_NUM_MODES);
        let mut amplitudes = CosineOscillator::default();
        amplitudes.init_approximate(position);
        for a in self.mode_amplitude.iter_mut().take(self.resolution) {
            *a = amplitudes.next() * 0.25;
        }
        for f in &mut self.mode_filters {
            f.init();
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn process(
        &mut self,
        f0: f32,
        structure: f32,
        mut brightness: f32,
        damping: f32,
        input: &[f32],
        out: &mut [f32],
    ) {
        let mut stiffness = interpolate(&LUT_STIFFNESS, structure, 64.0);
        let f0 = f0 * nth_harmonic_compensation(3, stiffness);
        let mut harmonic = f0;
        let mut stretch_factor = 1.0;
        let q_sqrt = semitones_to_ratio(damping * 79.7);
        let mut q = 500.0 * q_sqrt * q_sqrt;
        brightness *= 1.0 - structure * 0.3;
        brightness *= 1.0 - damping * 0.3;
        let q_loss = brightness * (2.0 - brightness) * 0.85 + 0.15;
        let mut mode_q = [0.0f32; MODE_BATCH_SIZE];
        let mut mode_f = [0.0f32; MODE_BATCH_SIZE];
        let mut mode_a = [0.0f32; MODE_BATCH_SIZE];
        let mut batch_counter = 0;
        let mut batch = 0;
        for i in 0..self.resolution {
            let mut mode_frequency = harmonic * stretch_factor;
            if mode_frequency >= 0.499 {
                mode_frequency = 0.499;
            }
            let mode_attenuation = 1.0 - mode_frequency * 2.0;
            mode_f[batch_counter] = mode_frequency;
            mode_q[batch_counter] = 1.0 + mode_frequency * q;
            mode_a[batch_counter] = self.mode_amplitude[i] * mode_attenuation;
            batch_counter += 1;
            if batch_counter == MODE_BATCH_SIZE {
                batch_counter = 0;
                self.mode_filters[batch].process(false, true, &mode_f, &mode_q, &mode_a, input, out);
                batch += 1;
            }
            stretch_factor += stiffness;
            if stiffness < 0.0 {
                stiffness *= 0.93;
            } else {
                stiffness *= 0.98;
            }
            harmonic += f0;
            q *= q_loss;
        }
    }
}

/// Plaits' ModalVoice.
#[derive(Clone, Copy, Debug, Default)]
pub struct ModalVoice {
    excitation_filter: ResonatorSvf<1>,
    resonator: Resonator,
}

impl ModalVoice {
    pub fn init(&mut self) {
        self.excitation_filter.init();
        self.resonator.init(0.015, MAX_NUM_MODES);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        sustain: bool,
        trigger: bool,
        accent: f32,
        f0: f32,
        structure: f32,
        mut brightness: f32,
        mut damping: f32,
        temp: &mut [f32],
        out: &mut [f32],
        aux: &mut [f32],
        rng: &mut Random,
    ) {
        let density = brightness * brightness;
        brightness += 0.25 * accent * (1.0 - brightness);
        damping += 0.25 * accent * (1.0 - damping);
        let range = if sustain { 36.0 } else { 60.0 };
        let f = if sustain { 4.0 * f0 } else { 2.0 * f0 };
        let cutoff = (f * semitones_to_ratio((brightness * (2.0 - brightness) - 0.5) * range)).min(0.499);
        let q = if sustain { 0.7 } else { 1.5 };
        if sustain {
            let dust_f = 0.00005 + 0.99995 * density * density;
            for t in temp.iter_mut() {
                *t = dust(dust_f, rng) * (4.0 - dust_f * 3.0) * accent;
            }
        } else {
            temp.fill(0.0);
            if trigger {
                let attenuation = 1.0 - damping * 0.5;
                let amplitude = (0.12 + 0.08 * accent) * attenuation;
                temp[0] = amplitude * semitones_to_ratio(cutoff * cutoff * 24.0) / cutoff;
            }
        }
        let mut filtered = [0.0f32; super::MAX_BLOCK_SIZE];
        let filtered = &mut filtered[..temp.len()];
        self.excitation_filter.process(true, false, &[cutoff], &[q], &[1.0], temp, filtered);
        temp.copy_from_slice(filtered);
        for i in 0..out.len() {
            aux[i] += temp[i];
        }
        self.resonator.process(f0, structure, brightness, damping, temp, out);
    }
}
