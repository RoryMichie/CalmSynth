//! Clouds' spectral mode (clouds/dsp/pvoc): a phase vocoder of 4096 points hopping 1024, whose
//! magnitudes are stored into a few textures and replayed, warped, shifted, quantized, glitched,
//! and given phases advanced by the pitch and randomized.
//!
//! The transform is ours, laid out as Clouds' ShyFFT lays out de Soras's FFTReal: the real parts
//! of bins 0 to N/2 in the first half, the imaginary parts of bins 1 to N/2 - 1 after them; the
//! inverse unscaled.

use super::Parameters;
use super::util::{Random, clip16, fast_atan2r, interpolate, semitones_to_ratio, tables};
use crate::fft::{Complex, ComplexFft, Direction};

const FFT_BITS: u32 = 12;
pub(crate) const FFT_SIZE: usize = 1 << FFT_BITS;
const HOP: usize = FFT_SIZE / 4;
const BUFFER: usize = FFT_SIZE + HOP;
pub(crate) const MAX_TEXTURES: usize = 7;
const TRUNCATION: usize = 16;
/// Bins kept: half the transform less the top 16.
pub(crate) const BINS: usize = FFT_SIZE / 2 - TRUNCATION;

/// How many textures, the last for phases, Clouds' memory leaves room for with so many
/// channels: its allocator's arithmetic over the 64k each channel has in stereo or the 116k one
/// has in mono.
pub(crate) fn textures_for(channels: usize) -> usize {
    let fft = FFT_SIZE * size_of::<f32>();
    let analysis = (FFT_SIZE + FFT_SIZE / 2) * 2 * size_of::<i16>();
    let texture = size_of::<f32>() * BINS;
    let free = if channels == 1 {
        super::LARGE - 2 * fft - analysis
    } else {
        super::SMALL - fft - analysis
    };
    (free / texture).min(MAX_TEXTURES)
}

/// A channel's analysis and synthesis.
struct Stft {
    analysis: Box<[i16]>,
    synthesis: Box<[i16]>,
    buffer_ptr: usize,
    process_ptr: usize,
    block_size: usize,
    ready: usize,
    done: usize,
}

impl Stft {
    fn new() -> Self {
        Self {
            analysis: vec![0; BUFFER].into_boxed_slice(),
            synthesis: vec![0; BUFFER].into_boxed_slice(),
            buffer_ptr: 0,
            process_ptr: 0,
            block_size: 0,
            ready: 0,
            done: 0,
        }
    }

    fn reset(&mut self) {
        self.buffer_ptr = 0;
        self.process_ptr = (2 * HOP) % BUFFER;
        self.block_size = 0;
        self.analysis.fill(0);
        self.synthesis.fill(0);
        self.ready = 0;
        self.done = 0;
    }

    fn process(&mut self, input: &[f32], output: &mut [f32], size: usize, stride: usize) {
        let (mut i_at, mut size) = (0, size);
        while size > 0 {
            let processed = size.min(HOP - self.block_size);
            for i in 0..processed {
                let sample = (input[i_at] * 32768.0) as i32;
                self.analysis[self.buffer_ptr + i] = clip16(sample) as i16;
                output[i_at] = f32::from(self.synthesis[self.buffer_ptr + i]) / 16384.0;
                i_at += stride;
            }
            self.block_size += processed;
            size -= processed;
            self.buffer_ptr += processed;
            if self.buffer_ptr >= BUFFER {
                self.buffer_ptr -= BUFFER;
            }
            if self.block_size >= HOP {
                self.block_size -= HOP;
                self.ready += 1;
            }
        }
    }
}

/// A channel's textures and phases.
struct Transformation {
    textures: Box<[f32]>,
    num_textures: usize,
    phases: Box<[u16]>,
    phases_delta: Box<[u16]>,
    synthesis_phases: Box<[u32]>,
    temp: Box<[f32]>,
    glitch_algorithm: i32,
}

const WARP_POLYNOMIALS: [[f32; 4]; 6] = [
    [10.5882, -14.8824, 5.29412, 0.0],
    [-7.3333, 9.0, -1.79167, 0.125],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.5, 0.5, 0.0],
    [-7.3333, 9.5, -2.416667, 0.25],
    [-7.3333, 9.5, -2.416667, 0.25],
];

impl Transformation {
    fn new() -> Self {
        Self {
            textures: vec![0.0; MAX_TEXTURES * BINS].into_boxed_slice(),
            num_textures: 1,
            phases: vec![0; BINS].into_boxed_slice(),
            phases_delta: vec![0; BINS].into_boxed_slice(),
            synthesis_phases: vec![0; BINS].into_boxed_slice(),
            temp: vec![0.0; BINS + 2].into_boxed_slice(),
            glitch_algorithm: 0,
        }
    }

    /// With `textures` in all, the last for phases, as Clouds keeps them.
    fn init(&mut self, textures: usize) {
        self.num_textures = textures.max(2) - 1;
        self.phases.fill(0);
        self.phases_delta.fill(0);
        self.glitch_algorithm = 0;
        self.textures[..self.num_textures * BINS].fill(0.0);
    }

    fn texture(&self, i: usize) -> &[f32] {
        &self.textures[i * BINS..(i + 1) * BINS]
    }

    fn process(&mut self, p: &Parameters, random: &mut Random, fft_out: &mut [f32], ifft_in: &mut [f32]) {
        let half = FFT_SIZE / 2;
        fft_out[0] = 0.0;
        fft_out[half] = 0.0;
        let freeze = p.freeze;
        let glitch = p.gate;
        let pitch_ratio = semitones_to_ratio(p.pitch);
        if !freeze {
            for i in 1..BINS {
                let (angle, magnitude) = fast_atan2r(fft_out[half + i], fft_out[i]);
                fft_out[i] = magnitude;
                self.phases_delta[i] = angle.wrapping_sub(self.phases[i]);
                self.phases[i] = angle;
            }
            self.store_magnitudes(&fft_out[..BINS], p.position, p.spectral.refresh_rate, random);
        }
        self.replay_magnitudes(&mut ifft_in[..BINS], p.position);
        // Warped from what was replayed into the forward transform's half, then shifted back.
        self.warp_magnitudes(ifft_in, fft_out, p.spectral.warp);
        self.shift_magnitudes(&fft_out[..BINS], ifft_in, pitch_ratio);
        if glitch {
            self.add_glitch(&mut ifft_in[..BINS], random);
        }
        quantize_magnitudes(&mut ifft_in[..BINS], p.spectral.quantization);
        self.set_phases(p.spectral.phase_randomization, pitch_ratio, random);
        let sin = &tables().sin;
        for i in 1..BINS {
            let angle = (self.synthesis_phases[i] as u16 >> 6) as usize;
            let magnitude = ifft_in[i];
            ifft_in[i] = magnitude * sin[angle + 256];
            ifft_in[half + i] = magnitude * sin[angle];
        }
        for i in BINS..half {
            ifft_in[i] = 0.0;
            ifft_in[half + i] = 0.0;
        }
        if !glitch {
            self.glitch_algorithm = i32::from(random.sample()) & 3;
        }
        ifft_in[0] = 0.0;
        ifft_in[half] = 0.0;
    }

    fn set_phases(&mut self, phase_randomization: f32, pitch_ratio: f32, random: &mut Random) {
        for i in 0..BINS {
            self.synthesis_phases[i] = u32::from(self.phases[i]);
            let advance = (f32::from(self.phases_delta[i]) * pitch_ratio) as i64 as u16;
            self.phases[i] = self.phases[i].wrapping_add(advance);
        }
        let r = ((phase_randomization - 0.05) * 1.06).clamp(0.0, 1.0);
        let amount = (r * r * 32768.0) as i32;
        for i in 0..BINS {
            let added = (i32::from(random.sample()) * amount) >> 14;
            self.synthesis_phases[i] = self.synthesis_phases[i].wrapping_add(added as u32);
        }
    }

    fn add_glitch(&mut self, x: &mut [f32], random: &mut Random) {
        match self.glitch_algorithm {
            0 => {
                // Spectral hold and blow.
                let mut held = 0.0f32;
                for v in x.iter_mut() {
                    if random.sample() & 15 == 0 {
                        held = *v;
                    }
                    *v = held;
                    held *= 1.01;
                }
            }
            1 => {
                // Shifted up, with aliasing.
                let factor = 1.0 + f32::from(random.sample() & 7) / 4.0;
                let mut source = 0.0f32;
                for i in 0..BINS {
                    source += factor;
                    if source >= BINS as f32 {
                        source = 0.0;
                    }
                    x[i] = x[source as usize];
                }
            }
            2 => {
                // The loudest harmonic killed and the second boosted.
                let loudest = |x: &[f32]| {
                    let mut at = 0;
                    for i in 1..x.len() {
                        if x[i] > x[at] {
                            at = i;
                        }
                    }
                    at
                };
                let first = loudest(x);
                x[first] = 0.0;
                let second = loudest(x);
                x[second] *= 8.0;
            }
            _ => {
                // A nasty high pass.
                for (i, v) in x.iter_mut().enumerate() {
                    if random.sample() & 15 == 0 {
                        *v *= i as f32 / 16.0;
                    }
                }
            }
        }
    }

    fn warp_magnitudes(&self, source: &[f32], xf_polar: &mut [f32], amount: f32) {
        let bin_width = 1.0 / BINS as f32;
        let mut f = 0.0f32;
        let amount = amount * 4.0;
        let integral = (amount as i32).clamp(0, 4) as usize;
        let fractional = amount - amount as i32 as f32;
        let c: [f32; 4] = std::array::from_fn(|i| {
            let (a, b) = (WARP_POLYNOMIALS[integral][i], WARP_POLYNOMIALS[integral + 1][i]);
            a + (b - a) * fractional
        });
        // Read within what was replayed, nothing beyond it.
        let read = |index: f32| {
            let integral = index as i32;
            let share = index - integral as f32;
            let at = |k: i32| if (0..BINS as i32).contains(&k) { source[k as usize] } else { 0.0 };
            let (a, b) = (at(integral), at(integral + 1));
            a + (b - a) * share
        };
        for i in 1..BINS {
            f += bin_width;
            let wf = (c[3] + f * (c[2] + f * (c[1] + c[0] * f))) * BINS as f32;
            xf_polar[i] = read(wf);
        }
    }

    fn shift_magnitudes(&mut self, source: &[f32], destination: &mut [f32], pitch_ratio: f32) {
        let temp = &mut self.temp;
        if pitch_ratio == 1.0 {
            temp[..BINS].copy_from_slice(&source[..BINS]);
        } else if pitch_ratio > 1.0 {
            temp[0] = 0.0;
            let mut index = 1.0f32;
            let increment = 1.0 / pitch_ratio;
            for i in 1..BINS {
                temp[i] = interpolate(source, index, 1.0);
                index += increment;
            }
        } else {
            temp.fill(0.0);
            let mut index = 1.0f32;
            for &s in &source[1..BINS] {
                let integral = index as usize;
                let fractional = index - integral as f32;
                temp[integral] += (1.0 - fractional) * s;
                temp[integral + 1] += fractional * s;
                index += pitch_ratio;
            }
        }
        destination[..BINS].copy_from_slice(&temp[..BINS]);
    }

    fn store_magnitudes(&mut self, magnitudes: &[f32], position: f32, feedback: f32, random: &mut Random) {
        let index_float = position * (self.num_textures as f32 - 1.0);
        let index_int = (index_float as usize).min(self.num_textures - 1);
        let index_fractional = index_float - index_int as f32;
        let mut gain_a = 1.0 - index_fractional;
        let mut gain_b = index_fractional;
        let a_at = index_int * BINS;
        let b_at = (index_int + if position == 1.0 { 0 } else { 1 }).min(self.num_textures - 1) * BINS;
        let crossfade = |old: f32, new: f32, share: f32| old + (new - old) * share;
        if feedback >= 0.5 {
            let feedback = 2.0 * (feedback - 0.5);
            if feedback < 0.5 {
                gain_a *= 1.0 - feedback;
                gain_b *= 1.0 - feedback;
                for (i, &x) in magnitudes.iter().enumerate() {
                    self.textures[a_at + i] = crossfade(self.textures[a_at + i], x, gain_a);
                    self.textures[b_at + i] = crossfade(self.textures[b_at + i], x, gain_b);
                }
            } else {
                let t = (feedback - 0.5) * 0.7 + 0.5;
                let gain_new = t - 0.5;
                let gain_new = gain_new * gain_new * 2.0 + 0.5;
                let (gain_new_a, gain_new_b) = (gain_a * gain_new, gain_b * gain_new);
                let (gain_old_a, gain_old_b) = (1.0 - gain_a * (1.0 - t), 1.0 - gain_b * (1.0 - t));
                for (i, &x) in magnitudes.iter().enumerate() {
                    self.textures[a_at + i] = self.textures[a_at + i] * gain_old_a + x * gain_new_a;
                    self.textures[b_at + i] = self.textures[b_at + i] * gain_old_b + x * gain_new_b;
                }
            }
        } else {
            let feedback = feedback * 2.0;
            let feedback = feedback * feedback;
            let threshold = (feedback * 65535.0) as u16;
            for (i, &x) in magnitudes.iter().enumerate() {
                let gain = if random.sample() as u16 <= threshold { 1.0 } else { 0.0 };
                self.textures[a_at + i] = crossfade(self.textures[a_at + i], x, gain_a * gain);
                self.textures[b_at + i] = crossfade(self.textures[b_at + i], x, gain_b * gain);
            }
        }
    }

    fn replay_magnitudes(&self, out: &mut [f32], position: f32) {
        let index_float = position * (self.num_textures as f32 - 1.0);
        let index_int = (index_float as usize).min(self.num_textures - 1);
        let index_fractional = index_float - index_int as f32;
        let a = self.texture(index_int);
        let b = self.texture((index_int + if position == 1.0 { 0 } else { 1 }).min(self.num_textures - 1));
        for i in 0..BINS {
            out[i] = a[i] + (b[i] - a[i]) * index_fractional;
        }
    }
}

fn quantize_magnitudes(x: &mut [f32], amount: f32) {
    if amount <= 0.48 {
        let amount = amount * 2.0;
        let scale_down = 0.5 * semitones_to_ratio(-108.0 * (1.0 - amount * amount)) / FFT_SIZE as f32;
        let scale_up = 1.0 / scale_down;
        for v in x.iter_mut() {
            *v = scale_up * ((scale_down * *v) as i32) as f32;
        }
    } else if amount >= 0.52 {
        let amount = (amount - 0.52) * 2.0;
        let norm = x.iter().fold(f32::MIN, |m, &v| m.max(v));
        let inv_norm = 1.0 / (norm + 0.0001);
        for v in x.iter_mut().skip(1) {
            let y = *v * inv_norm;
            let warped = 4.0 * y * (1.0 - y) * (1.0 - y) * (1.0 - y);
            *v = (y + (warped - y) * amount) * norm;
        }
    }
}

/// Clouds' phase vocoder, of one or two channels.
pub(crate) struct PhaseVocoder {
    forward: ComplexFft,
    inverse: ComplexFft,
    work: Box<[Complex]>,
    fft_in: Box<[f32]>,
    fft_out: Box<[f32]>,
    ifft_in: Box<[f32]>,
    stft: [Stft; 2],
    transformation: [Transformation; 2],
    channels: usize,
}

impl PhaseVocoder {
    pub fn new() -> Self {
        Self {
            forward: ComplexFft::new(FFT_BITS, Direction::Forward),
            inverse: ComplexFft::new(FFT_BITS, Direction::Inverse),
            work: vec![Complex::ZERO; FFT_SIZE].into_boxed_slice(),
            fft_in: vec![0.0; FFT_SIZE].into_boxed_slice(),
            fft_out: vec![0.0; FFT_SIZE].into_boxed_slice(),
            ifft_in: vec![0.0; FFT_SIZE].into_boxed_slice(),
            stft: [Stft::new(), Stft::new()],
            transformation: [Transformation::new(), Transformation::new()],
            channels: 2,
        }
    }

    /// Bytes it allocates.
    pub const fn memory() -> usize {
        2 * ComplexFft::memory(FFT_BITS)
            + FFT_SIZE * size_of::<Complex>()
            + 3 * FFT_SIZE * size_of::<f32>()
            + 2 * 2 * BUFFER * size_of::<i16>()
            + 2 * (MAX_TEXTURES * BINS * size_of::<f32>()
                + 2 * BINS * size_of::<u16>()
                + BINS * size_of::<u32>()
                + (BINS + 2) * size_of::<f32>())
    }

    pub fn init(&mut self, channels: usize) {
        self.channels = channels;
        let textures = textures_for(channels);
        for i in 0..channels {
            self.stft[i].reset();
            self.transformation[i].init(textures);
        }
    }

    pub fn process(&mut self, input: &[f32], output: &mut [f32], size: usize) {
        for i in 0..self.channels {
            self.stft[i].process(&input[i..], &mut output[i..], size, 2);
        }
    }

    /// A frame of each channel, where a hop has come in since the last.
    pub fn buffer(&mut self, p: &Parameters, random: &mut Random) {
        for channel in 0..self.channels {
            let stft = &mut self.stft[channel];
            if stft.ready == stft.done {
                continue;
            }
            let window = &tables().sine_window;
            let mut source = stft.process_ptr;
            for i in 0..FFT_SIZE {
                self.fft_in[i] = window[i] * f32::from(stft.analysis[source]);
                source += 1;
                if source >= BUFFER {
                    source -= BUFFER;
                }
            }
            // Forward, laid out as FFTReal's.
            for (w, &x) in self.work.iter_mut().zip(self.fft_in.iter()) {
                *w = Complex::new(x, 0.0);
            }
            self.forward.run(&mut self.work);
            let half = FFT_SIZE / 2;
            for k in 0..=half {
                self.fft_out[k] = self.work[k].re;
            }
            for k in 1..half {
                self.fft_out[half + k] = self.work[k].im;
            }
            self.transformation[channel].process(p, random, &mut self.fft_out, &mut self.ifft_in);
            // Inverse, from FFTReal's layout, unscaled.
            self.work[0] = Complex::new(self.ifft_in[0], 0.0);
            self.work[half] = Complex::new(self.ifft_in[half], 0.0);
            for k in 1..half {
                let bin = Complex::new(self.ifft_in[k], self.ifft_in[half + k]);
                self.work[k] = bin;
                self.work[FFT_SIZE - k] = bin.conj();
            }
            self.inverse.run(&mut self.work);
            let inverse_window_size = 1.0 / (FFT_SIZE * FFT_SIZE / HOP >> 1) as f32;
            let mut destination = stft.process_ptr;
            for i in 0..FFT_SIZE {
                let s = self.work[i].re * window[i] * inverse_window_size;
                let mut x = s as i32;
                if i < FFT_SIZE - HOP {
                    x += i32::from(stft.synthesis[destination]);
                }
                stft.synthesis[destination] = clip16(x) as i16;
                destination += 1;
                if destination >= BUFFER {
                    destination -= BUFFER;
                }
            }
            stft.done += 1;
            stft.process_ptr += HOP;
            if stft.process_ptr >= BUFFER {
                stft.process_ptr -= BUFFER;
            }
        }
    }
}
