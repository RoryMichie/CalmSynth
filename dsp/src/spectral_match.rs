//! Spectral match: a sound, b, brought towards the spectrum of another, a, frame by frame, its
//! phases kept (Rory, 9 November 2026).
//!
//! Both are cut into windows of N samples, a new one every hop of N / 4, each weighed by a periodic
//! Hann window and transformed. b is transformed in stereo, its left as the real part and its right
//! as the imaginary; the mids of a and b together, a as the real part and b as the imaginary, and
//! found from it by its symmetry. Every bin's gain, in dB,
//!
//! ```text
//! g[k] = amount * (level_a[k] - level_b[k]),   held between -cut and +boost
//! ```
//!
//! is real and the same at k and N - k, so it changes both of b's channels alike. The changed
//! spectrum is transformed back, weighed by the window again, and the windows added up: the square
//! of a periodic Hann window, overlapped four times, adds to 3/2 at every sample, which is divided
//! out, so with a and b alike the sound comes out as it went in, late by N - 1 samples.
//!
//! The levels are taken one of two ways:
//!
//! * **Bins:** each bin's power averaged over a band `width` octaves wide about it, by a running
//!   sum, then in time by the smoothing; the level is its dB. Narrow, b takes on a's every partial,
//!   as a vocoder does; wide, only a's broad tone.
//! * **Cepstral:** the log of each spectrum's size transformed, its first `detail` coefficients
//!   kept and those after faded out over a quarter as many again (liftering), and transformed back:
//!   the spectral envelope, its formants without its harmonics; then smoothed in time. b keeps its
//!   own harmonics and takes on a's envelope.
//!
//! A bin of b under -100 dB is never raised, being silence and not a sound to bring up.
//!
//! The smoothing in time is a one-pole on each bin's level, of the time given. While frozen, a's
//! levels are not taken up, so b is matched to a's spectrum as it was.

use core::f64::consts::TAU;

use crate::fft::{Complex, ComplexFft, Direction};

/// Below this, a bin of b is not raised.
const FLOOR_DB: f32 = -100.0;
const LN_TO_DB: f32 = 20.0 / core::f32::consts::LN_10;

/// How the levels are taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchMode {
    Bins,
    Cepstral,
}

/// What a window is matched by, taken as the window is in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MatchParams {
    /// From 0, none, to 1, all the way.
    pub amount: f32,
    /// Seconds, for the levels' smoothing in time.
    pub smoothing: f32,
    /// Octaves, in bins mode.
    pub width: f32,
    /// Coefficients kept, in cepstral mode.
    pub detail: f32,
    /// The most a bin is raised and lowered, in dB.
    pub boost: f32,
    pub cut: f32,
    /// Whether a's levels are held as they are.
    pub frozen: bool,
}

/// A spectral match. Its buffers are made with it.
pub struct SpectralMatch {
    mode: MatchMode,
    hop: usize,
    rate: f32,
    forward: ComplexFft,
    inverse: ComplexFft,
    window: Box<[f32]>,
    /// The latest N samples of b's two channels and a's mid, oldest first from `at`.
    b: Box<[[f32; 2]]>,
    a: Box<[f32]>,
    at: usize,
    until: usize,
    /// The windows added up, as many samples ahead as a window is long.
    out: Box<[[f32; 2]]>,
    stereo: Box<[Complex]>,
    mids: Box<[Complex]>,
    spare: Box<[Complex]>,
    /// Each side's smoothed level, in dB, for the bins up to N / 2; and whether any is yet.
    level_a: Box<[f32]>,
    level_b: Box<[f32]>,
    started: bool,
    /// Scratch: each side's level this window, and a running sum.
    now_a: Box<[f32]>,
    now_b: Box<[f32]>,
    sums: Box<[f64]>,
}

impl SpectralMatch {
    /// A match of windows of 2^bits samples at `rate`.
    pub fn new(bits: u32, mode: MatchMode, rate: f32) -> Self {
        let n = 1usize << bits;
        let half = n / 2 + 1;
        let window = (0..n).map(|j| (0.5 - 0.5 * libm::cos(TAU * j as f64 / n as f64)) as f32).collect();
        Self {
            mode,
            hop: n / 4,
            rate,
            forward: ComplexFft::new(bits, Direction::Forward),
            inverse: ComplexFft::new(bits, Direction::Inverse),
            window,
            b: vec![[0.0; 2]; n].into(),
            a: vec![0.0; n].into(),
            at: 0,
            until: n / 4,
            out: vec![[0.0; 2]; n].into(),
            stereo: vec![Complex::ZERO; n].into(),
            mids: vec![Complex::ZERO; n].into(),
            spare: vec![Complex::ZERO; n].into(),
            level_a: vec![FLOOR_DB; half].into(),
            level_b: vec![FLOOR_DB; half].into(),
            started: false,
            now_a: vec![0.0; half].into(),
            now_b: vec![0.0; half].into(),
            sums: vec![0.0; half + 1].into(),
        }
    }

    /// The window's bits for a sample rate: 2048 samples at 44.1 or 48 kHz, as long in time at
    /// higher rates.
    pub fn bits_for(rate: f64) -> u32 {
        if rate <= 50_000.0 {
            11
        } else if rate <= 100_000.0 {
            12
        } else {
            13
        }
    }

    /// How late what comes out is, in samples.
    pub fn latency(bits: u32) -> usize {
        (1 << bits) - 1
    }

    /// What one made with windows of 2^bits samples takes, beyond its own size.
    pub fn memory(bits: u32) -> usize {
        let n = 1usize << bits;
        let half = n / 2 + 1;
        2 * ComplexFft::memory(bits)
            + n * size_of::<f32>()
            + 2 * n * size_of::<[f32; 2]>()
            + n * size_of::<f32>()
            + 3 * n * size_of::<Complex>()
            + 4 * half * size_of::<f32>()
            + (half + 1) * size_of::<f64>()
    }

    /// Forgets everything heard.
    pub fn clear(&mut self) {
        self.b.fill([0.0; 2]);
        self.a.fill(0.0);
        self.out.fill([0.0; 2]);
        self.level_a.fill(FLOOR_DB);
        self.level_b.fill(FLOOR_DB);
        self.started = false;
        self.at = 0;
        self.until = self.hop;
    }

    /// Hears a sample of b, in stereo, and of a's mid, and gives b matched, and b as it came,
    /// both as late as each other.
    pub fn next(&mut self, b: [f32; 2], a: f32, params: &MatchParams) -> ([f32; 2], [f32; 2]) {
        let n = self.b.len();
        self.b[self.at] = b;
        self.a[self.at] = a;
        self.at = (self.at + 1) % n;
        // The oldest sample kept, N - 1 behind, is the dry, as late as the wet.
        let dry = self.b[self.at];
        self.until -= 1;
        if self.until == 0 {
            self.until = self.hop;
            self.window_in(params);
        }
        // The output ring's slot `at` is the sample N - 1 behind the latest.
        let wet = self.out[self.at];
        self.out[self.at] = [0.0; 2];
        (wet, dry)
    }

    fn window_in(&mut self, params: &MatchParams) {
        let n = self.b.len();
        let half = n / 2;
        // The latest window, oldest first, which begins at `at`.
        for j in 0..n {
            let k = (self.at + j) % n;
            let w = self.window[j];
            let [left, right] = self.b[k];
            self.stereo[j] = Complex::new(left * w, right * w);
            self.mids[j] = Complex::new(self.a[k] * w, 0.5 * (left + right) * w);
        }
        self.forward.run(&mut self.stereo);
        self.forward.run(&mut self.mids);
        // Each side's power in each bin, apart by the symmetry: A = (Z[k] + conj Z[N - k]) / 2,
        // B = (Z[k] - conj Z[N - k]) / 2i.
        let norm = 1.0 / (0.375 * n as f32);
        for k in 0..=half {
            let z = self.mids[k];
            let m = self.mids[(n - k) % n].conj();
            let a = (z + m).scale(0.5);
            let b = (z - m).scale(0.5);
            self.now_a[k] = (a.re * a.re + a.im * a.im) * norm;
            self.now_b[k] = (b.re * b.re + b.im * b.im) * norm;
        }
        match self.mode {
            MatchMode::Bins => {
                let width = params.width.clamp(0.0, 4.0);
                smooth_over_octaves(&mut self.now_a, &mut self.sums, width);
                smooth_over_octaves(&mut self.now_b, &mut self.sums, width);
                for k in 0..=half {
                    self.now_a[k] = decibels_of_power(self.now_a[k]);
                    self.now_b[k] = decibels_of_power(self.now_b[k]);
                }
            }
            MatchMode::Cepstral => self.envelopes(params.detail),
        }
        // Smoothed in time.
        let hop_seconds = self.hop as f32 / self.rate;
        let keep = if params.smoothing > 0.0 { libm::expf(-hop_seconds / params.smoothing) } else { 0.0 };
        let keep = if self.started { keep } else { 0.0 };
        self.started = true;
        for k in 0..=half {
            if !params.frozen {
                self.level_a[k] = keep * self.level_a[k] + (1.0 - keep) * self.now_a[k];
            }
            self.level_b[k] = keep * self.level_b[k] + (1.0 - keep) * self.now_b[k];
        }
        // The gains, laid on b's stereo spectrum alike at k and N - k.
        let amount = params.amount.clamp(0.0, 1.0);
        let (boost, cut) = (params.boost.max(0.0), params.cut.max(0.0));
        for k in 0..=half {
            let mut gain = amount * (self.level_a[k] - self.level_b[k]);
            if self.now_b_floor(k) {
                gain = gain.min(0.0);
            }
            let gain = libm::powf(10.0, gain.clamp(-cut, boost) / 20.0);
            self.stereo[k] = self.stereo[k].scale(gain);
            if k != 0 && k != half {
                self.stereo[n - k] = self.stereo[n - k].scale(gain);
            }
        }
        self.inverse.run(&mut self.stereo);
        // Weighed again and added up, divided by N for the transform and by 3/2 for the windows.
        let scale = 1.0 / (n as f32 * 1.5);
        for j in 0..n {
            let w = self.window[j] * scale;
            let slot = &mut self.out[(self.at + j) % n];
            slot[0] += self.stereo[j].re * w;
            slot[1] += self.stereo[j].im * w;
        }
    }

    /// Whether b's level in bin `k` is under the floor, where it is not raised.
    fn now_b_floor(&self, k: usize) -> bool {
        self.level_b[k] < FLOOR_DB
    }

    /// Each side's spectral envelope in dB, by liftering its cepstrum, into `now_a` and `now_b`.
    fn envelopes(&mut self, detail: f32) {
        let n = self.b.len();
        let half = n / 2;
        // log |A| and log |B| as one complex spectrum, each real and even.
        for k in 0..=half {
            let la = 0.5 * libm::logf(self.now_a[k].max(1e-20));
            let lb = 0.5 * libm::logf(self.now_b[k].max(1e-20));
            self.spare[k] = Complex::new(la, lb);
            if k != 0 && k != half {
                self.spare[n - k] = Complex::new(la, lb);
            }
        }
        self.inverse.run(&mut self.spare);
        // The cepstra, real and even, each one part; kept below `detail`, faded out over a
        // quarter as many again, and gone beyond.
        let kept = detail.clamp(1.0, (half / 2) as f32);
        let fade = (kept / 4.0).max(1.0);
        let scale = 1.0 / n as f32;
        for q in 0..n {
            let quefrency = q.min(n - q) as f32;
            let lifter = if quefrency <= kept {
                1.0
            } else if quefrency < kept + fade {
                0.5 + 0.5 * libm::cosf(core::f32::consts::PI * (quefrency - kept) / fade)
            } else {
                0.0
            };
            self.spare[q] = self.spare[q].scale(lifter * scale);
        }
        self.forward.run(&mut self.spare);
        for k in 0..=half {
            self.now_a[k] = self.spare[k].re * LN_TO_DB;
            self.now_b[k] = self.spare[k].im * LN_TO_DB;
        }
    }
}

fn decibels_of_power(power: f32) -> f32 {
    10.0 * libm::log10f(power.max(1e-20))
}

/// Each bin's power made the mean over a band `width` octaves wide about it, by a running sum;
/// bin 0 left.
fn smooth_over_octaves(power: &mut [f32], sums: &mut [f64], width: f32) {
    let bins = power.len();
    sums[0] = 0.0;
    for k in 0..bins {
        sums[k + 1] = sums[k] + f64::from(power[k]);
    }
    let spread = libm::exp2f(width / 2.0);
    for k in 1..bins {
        let low = ((k as f32 / spread).floor() as usize).clamp(1, k);
        let high = ((k as f32 * spread).ceil() as usize).clamp(k, bins - 1);
        power[k] = ((sums[high + 1] - sums[low]) / (high + 1 - low) as f64) as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn noise(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (*seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5
    }

    fn params(amount: f32) -> MatchParams {
        MatchParams { amount, smoothing: 0.05, width: 0.33, detail: 30.0, boost: 24.0, cut: 48.0, frozen: false }
    }

    #[test]
    fn at_no_amount_the_sound_comes_out_as_it_went_in_late() {
        for mode in [MatchMode::Bins, MatchMode::Cepstral] {
            let mut matched = SpectralMatch::new(11, mode, RATE);
            let latency = SpectralMatch::latency(11);
            let mut seed = 3;
            let input: Vec<[f32; 2]> = (0..20_000).map(|_| [noise(&mut seed), noise(&mut seed)]).collect();
            let out: Vec<([f32; 2], [f32; 2])> = input.iter().map(|&b| matched.next(b, 0.0, &params(0.0))).collect();
            for t in latency + 2048..input.len() {
                for side in 0..2 {
                    assert!((out[t].0[side] - input[t - latency][side]).abs() < 1e-4, "{mode:?} at {t}");
                    assert_eq!(out[t].1[side], input[t - latency][side]);
                }
            }
        }
    }

    /// The mean power of `sound`'s bins in a band, in dB, by a plain DFT over its last 4096 samples.
    fn band_level(sound: &[f32], from: f32, to: f32) -> f32 {
        let tail = &sound[sound.len() - 4096..];
        let mut power = 0.0f64;
        let (k0, k1) = ((from / RATE * 4096.0) as usize, (to / RATE * 4096.0) as usize);
        for k in k0..=k1 {
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (j, &x) in tail.iter().enumerate() {
                let angle = TAU * (k * j) as f64 / 4096.0;
                re += f64::from(x) * libm::cos(angle);
                im -= f64::from(x) * libm::sin(angle);
            }
            power += re * re + im * im;
        }
        (10.0 * libm::log10((power / (k1 + 1 - k0) as f64).max(1e-30))) as f32
    }

    #[test]
    fn white_noise_matched_to_a_darker_noise_takes_on_its_tilt_in_both_modes() {
        // a: white noise through a one-pole low pass at 500 Hz, so its highs fall away; b: white.
        for mode in [MatchMode::Bins, MatchMode::Cepstral] {
            let mut matched = SpectralMatch::new(11, mode, RATE);
            let mut seed = 11;
            let pole = libm::expf(-core::f32::consts::TAU * 500.0 / RATE);
            let mut low = 0.0f32;
            let (mut a_sound, mut out) = (Vec::new(), Vec::new());
            for _ in 0..48_000 {
                low = pole * low + (1.0 - pole) * noise(&mut seed);
                let b = noise(&mut seed);
                a_sound.push(low);
                out.push(matched.next([b, b], low, &params(1.0)).0[0]);
            }
            let latency = SpectralMatch::latency(11);
            let a_late = &a_sound[..a_sound.len() - latency];
            // The difference between low and high bands, a's and the match's, within 3 dB.
            let tilt = |s: &[f32]| band_level(s, 200.0, 400.0) - band_level(s, 6000.0, 8000.0);
            let (wanted, got) = (tilt(a_late), tilt(&out));
            assert!(wanted > 20.0, "{wanted}");
            assert!((wanted - got).abs() < 3.0, "{mode:?}: a {wanted}, matched {got}");
        }
    }
}
