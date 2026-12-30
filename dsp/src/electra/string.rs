//! Electra X's Phys Str filter type (its type 47), measured from a burst of noise through it,
//! the burst and what came out caught in one render, one filter bypassed on the right and this
//! one on the left (E:/pypy/electra-work/ps7.py to ps13.py, ana7.py, ana8.py).
//!
//! - A plucked string the sound goes into and rings on: v = x + G w, w = L(z^-D v), out
//!   c (v + w), L a one-pole lowpass (1 - p) / (1 - p / z). The loop's gain G is 0.999 (a loss
//!   of 0.0087 dB a pass) times 1 - a^2, a Electra's analog control, which takes the ringing
//!   away entirely at 1 (measured to 0.05 dB a pass from 0.05 to 0.5). The level c is
//!   (1 - r / 2) e^(2 (a^2 - 1)), r the resonance: e^-2 at no analog, 1 at full (measured
//!   0.1354 and 0.998), half of each at full resonance.
//! - Its pitch: 164.064 Hz times 2^(8.573 (cutoff - 1/2)) at full resonance, where every
//!   harmonic is exactly a multiple (measured from 8.4 Hz to 3.2 kHz to 0.0003 octaves), times
//!   RATIOS by the cutoff and resonance (0.991 to 1.011), the loop's delay D what is left of the
//!   period after L's own. Electra's key tracking moves it 1.0031 octaves an octave at full
//!   (measured from E1 to E7), which the import makes. A string this nearly lossless rings up
//!   from what is played into it only where the played harmonics land on its own, a cent out
//!   making decibels, so its pitch is a table.
//! - The resonance brightens it: p = e^(-beta f0), beta from BETAS by the resonance, so that each
//!   harmonic loses the same in a period at any pitch, from 0.887 at no resonance (near a sine)
//!   to none at full (every harmonic ringing alike).
//! - Electra reads its line between samples without loss, so this one does too, by an 8-point
//!   windowed sinc.
//!
//! Each harmonic's start and fall hold to within about 1 dB of Electra's at three cutoffs and
//! five resonances, and a steady saw played into it, at three levels, to within 1 dB.
//!
//! Tested below and in testing/tests/electra.rs.

use core::f32::consts::{PI, TAU};

/// The pitch at half the cutoff and full resonance, in Hz, and octaves per whole cutoff.
pub const MIDDLE: f32 = 164.064;
pub const OCTAVES: f32 = 8.573;
/// How far key tracking at full moves it, in octaves an octave.
pub const TRACKING: f32 = 1.0031;
/// The loss a pass, as a gain.
pub const LOSS: f32 = 0.999;
/// L's beta by the resonance at 0, 1/4, ... 1, for p = e^(-beta f0).
pub const BETAS: [f32; 5] = [0.000_73, 0.0023, 0.006, 0.0153, 0.06];
/// The pitch over that at full resonance, by the cutoff at 0, 0.1, ... 1 (rows) and the
/// resonance at 0, 1/8, ... 1.
pub const RATIOS: [[f32; 9]; 11] = [
    [0.99378, 0.99969, 1.00142, 1.00206, 1.00173, 1.00108, 0.99979, 1.00021, 1.00000],
    [0.99266, 0.99870, 1.00145, 1.00212, 1.00176, 1.00102, 1.00034, 1.00003, 1.00000],
    [0.99138, 0.99866, 1.00149, 1.00226, 1.00186, 1.00114, 1.00047, 1.00001, 1.00000],
    [0.99188, 0.99875, 1.00164, 1.00233, 1.00193, 1.00123, 1.00053, 1.00006, 1.00000],
    [0.99217, 0.99910, 1.00188, 1.00248, 1.00214, 1.00140, 1.00061, 1.00010, 1.00000],
    [0.99276, 0.99956, 1.00227, 1.00291, 1.00255, 1.00165, 1.00079, 1.00019, 1.00000],
    [0.99379, 1.00044, 1.00311, 1.00376, 1.00309, 1.00206, 1.00104, 1.00028, 1.00000],
    [0.99549, 1.00198, 1.00461, 1.00475, 1.00385, 1.00251, 1.00121, 1.00031, 1.00000],
    [0.99831, 1.00449, 1.00633, 1.00607, 1.00459, 1.00277, 1.00125, 1.00031, 1.00000],
    [1.00236, 1.00744, 1.00863, 1.00727, 1.00497, 1.00282, 1.00125, 1.00031, 1.00000],
    [1.00755, 1.01137, 1.01053, 1.00778, 1.00500, 1.00280, 1.00124, 1.00031, 1.00000],
];
const TAPS: usize = 8;

/// The pitch, in Hz, by the cutoff and resonance.
pub fn pitch(cut: f32, reso: f32) -> f32 {
    let (cut, reso) = (cut.clamp(0.0, 1.0), reso.clamp(0.0, 1.0));
    let (y, x) = (cut * 10.0, reso * 8.0);
    let (i, j) = ((y as usize).min(9), (x as usize).min(7));
    let (fy, fx) = (y - i as f32, x - j as f32);
    let row = |i: usize| RATIOS[i][j] + (RATIOS[i][j + 1] - RATIOS[i][j]) * fx;
    let ratio = row(i) + (row(i + 1) - row(i)) * fy;
    MIDDLE * libm::exp2f(OCTAVES * (cut - 0.5)) * ratio
}

/// L's p by the resonance at a pitch.
pub fn pole(reso: f32, hertz: f32) -> f32 {
    let at = reso.clamp(0.0, 1.0) * 4.0;
    let k = (at as usize).min(3);
    let f = at - k as f32;
    let beta = libm::expf(libm::logf(BETAS[k]) * (1.0 - f) + libm::logf(BETAS[k + 1]) * f);
    libm::expf(-beta * hertz)
}

fn length(rate: f32) -> usize {
    (rate / (MIDDLE * libm::exp2f(-0.5 * OCTAVES) * 0.99)) as usize + 2 * TAPS
}

/// What the string needs at a cutoff and resonance.
#[derive(Clone, Copy, Debug, Default)]
struct Settings {
    whole: usize,
    weights: [f32; TAPS],
    p: f32,
    gain: f32,
    level: f32,
}

/// One side's string.
#[derive(Clone, Debug)]
pub struct PhysString {
    rate: f32,
    /// Phys Flu: the loop half as long and turning the sound over, a pipe closed at one end,
    /// which rings at the odd harmonics alone.
    closed: bool,
    line: Vec<f32>,
    at: usize,
    lowpass: f32,
    was: (f32, f32, f32),
    settings: Settings,
}

impl PhysString {
    pub fn new(rate: f64) -> Self {
        let rate = rate as f32;
        Self {
            rate,
            closed: false,
            line: vec![0.0; length(rate)],
            at: 0,
            lowpass: 0.0,
            was: (f32::NAN, f32::NAN, f32::NAN),
            settings: Settings::default(),
        }
    }

    /// Phys Flu (Electra's type 48), measured as Phys Str's loop halved and turned over: its
    /// echoes every half period, each the last turned over (to 0.01 at analog 0, a half, and
    /// full), at the odd harmonics of Phys Str's pitch, the halved delay keeping what Phys Str's
    /// takes off for L's lag, so that at no resonance it is 2.7 percent flatter (measured 158.6
    /// Hz at cutoff 0.5, made 158.8).
    pub fn closed(rate: f64) -> Self {
        Self { closed: true, ..Self::new(rate) }
    }

    /// The bytes `new` takes from the heap.
    pub fn bytes(rate: f64) -> usize {
        4 * length(rate as f32)
    }

    pub fn reset(&mut self) {
        self.line.iter_mut().for_each(|s| *s = 0.0);
        self.lowpass = 0.0;
        self.at = 0;
    }

    fn settle(&mut self, cut: f32, reso: f32, analog: f32) {
        let hertz = pitch(cut, reso).min(0.4 * self.rate);
        let p = pole(reso, hertz);
        let w = TAU * hertz / self.rate;
        // L's own lag at the pitch, taken from the period.
        let lag = libm::atan2f(p * libm::sinf(w), 1.0 - p * libm::cosf(w)) / w;
        let share = if self.closed { 0.5 } else { 1.0 };
        let back = (share * (self.rate / hertz - lag)).clamp(TAPS as f32, (self.line.len() - TAPS) as f32);
        let whole = back.floor();
        let f = back - whole;
        let mut weights = [0.0; TAPS];
        let mut sum = 0.0;
        for (k, v) in weights.iter_mut().enumerate() {
            // Taps at back whole - 3 + k; the sound wanted at back whole + f.
            let x = k as f32 - 3.0 - f;
            let sinc = |x: f32| if x.abs() < 1e-6 { 1.0 } else { libm::sinf(PI * x) / (PI * x) };
            *v = sinc(x) * sinc(x / 4.0);
            sum += *v;
        }
        weights.iter_mut().for_each(|v| *v /= sum);
        let gain = LOSS * (1.0 - analog * analog) * if self.closed { -1.0 } else { 1.0 };
        // The window lets the read rise a little above 1 near the top at some fractions, which a
        // string that loses a tenth of a percent a pass cannot bear: the loop, read, lowpass, and
        // loss together, gives no frequency back louder.
        let mut most: f32 = 0.0;
        for j in 1..=96 {
            let w = PI * j as f32 / 96.0;
            let (mut re, mut im) = (0.0, 0.0);
            for (k, v) in weights.iter().enumerate() {
                re += v * libm::cosf(w * k as f32);
                im += v * libm::sinf(w * k as f32);
            }
            let lowpass = (1.0 - p) / libm::sqrtf(1.0 - 2.0 * p * libm::cosf(w) + p * p);
            most = most.max(gain.abs() * lowpass * libm::sqrtf(re * re + im * im));
        }
        if gain != 0.0 && most > 0.9995 {
            weights.iter_mut().for_each(|v| *v *= 0.9995 / most);
        }
        let level = (1.0 - 0.5 * reso) * libm::expf(2.0 * (analog * analog - 1.0));
        self.settings = Settings { whole: whole as usize - 3, weights, p, gain, level };
    }

    /// The next sample of `x` by the cutoff, resonance, and analog controls, 0 to 1.
    pub fn next(&mut self, x: f32, cut: f32, reso: f32, analog: f32) -> f32 {
        let (cut, reso, analog) = (cut.clamp(0.0, 1.0), reso.clamp(0.0, 1.0), analog.clamp(0.0, 1.0));
        if (cut, reso, analog) != self.was {
            self.settle(cut, reso, analog);
            self.was = (cut, reso, analog);
        }
        let s = self.settings;
        let n = self.line.len();
        let mut read = 0.0;
        for (k, w) in s.weights.iter().enumerate() {
            read += w * self.line[(self.at + 2 * n - s.whole - k) % n];
        }
        self.lowpass = (1.0 - s.p) * read + s.p * self.lowpass;
        let w = self.lowpass;
        let v = x + s.gain * w;
        self.line[self.at] = v;
        self.at = (self.at + 1) % n;
        let y = s.level * if self.closed { v - w } else { v + w };
        if y.is_finite() {
            y
        } else {
            self.reset();
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_rings_at_its_pitch_and_its_harmonics_fall_as_electras() {
        let sr = 48_000.0;
        let mut s = PhysString::new(sr);
        let n = 48_000;
        let y: Vec<f32> = (0..n).map(|i| s.next(if i == 0 { 1.0 } else { 0.0 }, 0.5, 0.5, 0.0)).collect();
        assert!((y[0] - 0.1015).abs() < 0.002, "{}", y[0]);
        // A harmonic's level over a stretch, by a plain DFT.
        let level = |k: f32, from: usize| {
            let f = k * pitch(0.5, 0.5);
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (i, v) in y[from..from + 12_000].iter().enumerate() {
                let a = TAU as f64 * f as f64 * (from + i) as f64 / sr;
                re += *v as f64 * a.cos();
                im += *v as f64 * a.sin();
            }
            10.0 * (re * re + im * im).log10()
        };
        // Measured falls, dB a second: the fundamental 1.7, the eighth harmonic 20.
        let fall = |k: f32| (level(k, 0) - level(k, 36_000)) / 0.75;
        assert!((fall(1.0) - 1.7).abs() < 1.0, "{}", fall(1.0));
        assert!((fall(8.0) - 20.0).abs() < 4.0, "{}", fall(8.0));
        // In tune.
        assert!(level(1.0, 12_000) > level(1.02, 12_000) + 10.0);
    }

    #[test]
    fn analog_takes_the_ringing_away_as_electras() {
        // Measured: each pass loses 20 log10(1 - a^2) dB more, and at full analog it is the
        // sound and one echo, alike.
        let mut s = PhysString::new(48_000.0);
        let y: Vec<f32> = (0..2000).map(|i| s.next(if i == 0 { 1.0 } else { 0.0 }, 0.5, 1.0, 1.0)).collect();
        let period = (48_000.0 / pitch(0.5, 1.0)) as usize;
        let echo: f32 = y[period - 6..period + 6].iter().sum();
        assert!((y[0] - 0.5).abs() < 0.01 && (echo - 0.5).abs() < 0.02, "{} {echo}", y[0]);
        assert!(y[2 * period - 6..2 * period + 6].iter().all(|v| v.abs() < 1e-4));
        let mut s = PhysString::new(48_000.0);
        let y: Vec<f32> = (0..2000).map(|i| s.next(if i == 0 { 1.0 } else { 0.0 }, 0.5, 1.0, 0.5)).collect();
        let sum = |k: usize| -> f32 { y[k * period - 20..k * period + 20].iter().sum() };
        assert!((sum(3) / sum(2) - 0.75 * LOSS).abs() < 0.01, "{}", sum(3) / sum(2));
    }

    #[test]
    fn it_is_at_electras_pitch() {
        // Measured: 49.979 Hz at cutoff 0.3 and full resonance, 162.876 at 0.5 and none.
        assert!((pitch(0.3, 1.0) / 49.979 - 1.0).abs() < 2e-4);
        assert!((pitch(0.5, 0.0) / 162.876 - 1.0).abs() < 2e-4);
    }

    #[test]
    fn the_closed_one_rings_at_odd_harmonics_echoing_turned_over() {
        // Measured at full analog: the sound, then its echo turned over a half period later.
        let mut s = PhysString::closed(48_000.0);
        let y: Vec<f32> = (0..2000).map(|i| s.next(if i == 0 { 1.0 } else { 0.0 }, 0.5, 1.0, 1.0)).collect();
        let half = (24_000.0 / pitch(0.5, 1.0)) as usize;
        let echo: f32 = y[half - 20..half + 20].iter().sum();
        assert!((y[0] - 0.5).abs() < 0.01 && (echo + 0.5).abs() < 0.02, "{} {echo}", y[0]);
        let mut s = PhysString::closed(48_000.0);
        let y: Vec<f32> = (0..2000).map(|i| s.next(if i == 0 { 1.0 } else { 0.0 }, 0.5, 1.0, 0.5)).collect();
        let sum = |k: usize| -> f32 { y[k * half - 20..k * half + 20].iter().sum() };
        assert!((sum(2) / sum(1) + 0.75 * LOSS).abs() < 0.01, "{}", sum(2) / sum(1));
    }

    #[test]
    fn it_stays_finite_at_its_ends() {
        for (&(c, r), closed) in [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)].iter().flat_map(|p| [(p, false), (p, true)]) {
            let mut s = if closed { PhysString::closed(44_100.0) } else { PhysString::new(44_100.0) };
            for i in 0..50_000 {
                let y = s.next(if i % 200 < 100 { 1.0 } else { -1.0 }, c, r, 0.0);
                // A string driven on a harmonic builds up, as Electra's does.
                assert!(y.is_finite() && y.abs() < 1e4, "{c} {r}: {y}");
            }
        }
    }
}

#[cfg(test)]
mod probe {
    use super::*;
    #[test]
    fn print_realized_pitch() {
        for &(closed, r) in &[(false, 0.385f32), (true, 0.385), (false, 0.75), (true, 0.75)] {
            let mut s = if closed { PhysString::closed(48_000.0) } else { PhysString::new(48_000.0) };
            let cut = 0.5 - 4.0 * TRACKING / 12.0 / OCTAVES;
            let n = 96_000;
            let y: Vec<f32> = (0..n).map(|i| s.next(if i == 0 { 1.0 } else { 0.0 }, cut, r, 0.0)).collect();
            let mut best = (0.0f64, 0.0f64);
            let mut f = 125.0f64;
            while f < 135.0 {
                let (mut re, mut im) = (0.0f64, 0.0f64);
                for (i, v) in y.iter().enumerate() {
                    let a = std::f64::consts::TAU * f * i as f64 / 48_000.0;
                    re += f64::from(*v) * a.cos();
                    im += f64::from(*v) * a.sin();
                }
                let m = re * re + im * im;
                if m > best.1 { best = (f, m); }
                f += 0.01;
            }
            println!("closed {closed} reso {r}: target {:.3} realized {:.3}", pitch(cut, r), best.0);
            let text: Vec<String> = y.iter().map(|v| format!("{v:e}")).collect();
            std::fs::write(format!("E:/pypy/electra-work/rust_ir_{closed}_{r}.txt"), text.join("\n")).unwrap();
        }
    }
}
