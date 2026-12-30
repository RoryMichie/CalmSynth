//! Electra X's Fractal filter types, measured with nothing going in and with white noise
//! (E:/pypy/electra-work/fc4.py to fc11.py and stand_r0.py). Each is a square that rings on
//! whatever goes in, added to the sound before a chain of one-pole low passes:
//!
//! - The square is 0.451 times the resonance at its peak, so at no resonance it is silent and the
//!   type is its low passes alone. Its period is a whole number of samples, read from
//!   [`PERIODS`] by the cutoff in 128ths, except the second FractalL's, from [`LOW_PERIODS`],
//!   about 2.4 times as long. Electra's own periods come out a sample longer or shorter from one
//!   note to the next; the jumps in the tables, at the same cutoffs in both, are Electra's.
//! - The low passes are each y += a (x - y), a = 1 - e^(-2 pi f / rate), at f = sqrt 2 times 50
//!   Hz times 400 to the cutoff: two for the first FractalL, four for the second, one for the
//!   third, none for the first FractalF. Each fits Electra's response at no resonance within
//!   about 1.2 dB, and the square through them fits its ring within 12 to 45 dB.
//!
//! Electra lists these as FractalL (34 to 37) and FractalF (38, 39); 37 and 39 are not these.

/// The first FractalL's, the third's, and the first FractalF's period in samples at 48 kHz, by
/// the cutoff at 0, 1/128, ... 1 (fc11.py).
#[rustfmt::skip]
pub const PERIODS: [f32; 129] = [
    692.0, 673.0, 595.0, 579.5, 565.0, 551.0, 535.0, 483.5, 471.0, 460.0, 447.5, 406.0, 395.0, 384.0, 353.0, 343.0,
    334.0, 309.0, 300.0, 293.0, 273.0, 265.0, 248.0, 242.0, 227.0, 221.0, 207.0, 201.0, 189.0, 180.0, 174.0, 164.0,
    156.0, 149.0, 145.0, 138.0, 131.0, 125.0, 119.0, 115.0, 109.0, 103.0, 100.0, 94.0, 90.0, 84.5, 81.0, 77.0,
    74.0, 69.0, 67.0, 63.0, 61.0, 59.0, 56.0, 52.0, 50.0, 48.0, 46.0, 43.0, 41.0, 39.0, 38.0, 35.0,
    34.0, 32.5, 31.0, 30.0, 28.0, 26.0, 25.0, 24.0, 22.0, 21.0, 20.0, 20.0, 18.0, 18.0, 17.0, 15.5,
    14.0, 14.0, 13.0, 13.0, 13.0, 12.0, 10.0, 10.0, 10.0, 8.0, 8.0, 8.0, 7.5, 7.5, 6.0, 6.0,
    6.0, 5.0, 5.0, 5.0, 4.0, 4.0, 4.0, 3.5, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0,
    3.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0,
    2.0,
];

/// The second FractalL's period in samples at 48 kHz, by the cutoff as [`PERIODS`].
#[rustfmt::skip]
pub const LOW_PERIODS: [f32; 129] = [
    1662.0, 1616.0, 1429.0, 1391.0, 1356.0, 1321.0, 1287.0, 1161.0, 1132.0, 1104.0, 1075.0, 978.0, 949.0, 923.0, 848.0, 824.0,
    802.0, 742.0, 722.0, 702.0, 655.0, 637.0, 598.0, 582.0, 547.0, 531.0, 499.0, 485.0, 457.0, 431.0, 418.0, 396.0,
    376.0, 357.0, 347.0, 330.0, 315.0, 301.0, 287.0, 275.0, 262.0, 250.0, 238.0, 224.0, 215.0, 203.0, 195.0, 187.0,
    177.0, 168.0, 162.0, 154.0, 147.0, 141.0, 134.0, 128.0, 122.0, 116.0, 110.0, 104.0, 99.0, 95.0, 90.0, 86.0,
    82.0, 78.0, 74.0, 71.0, 68.0, 64.0, 61.0, 57.0, 55.0, 52.0, 50.0, 47.0, 44.0, 42.0, 41.0, 39.0,
    36.0, 34.0, 33.0, 31.0, 29.0, 28.0, 26.0, 25.0, 24.0, 22.0, 21.0, 20.0, 19.0, 18.0, 16.0, 16.0,
    15.0, 14.0, 13.0, 13.0, 12.0, 11.0, 10.0, 10.0, 9.0, 9.0, 8.0, 7.0, 7.0, 6.0, 6.0, 5.0,
    5.0, 5.0, 4.0, 4.0, 4.0, 4.0, 3.0, 3.0, 2.5, 2.5, 2.5, 2.5, 2.0, 2.0, 2.0, 2.0,
    2.0,
];

/// The square's peak at full resonance, against the sound going in.
pub const RING: f32 = 0.451;

/// Electra's types made here.
pub fn is_fractal(index: usize) -> bool {
    matches!(index, 34 | 35 | 36 | 38)
}

/// How many one-pole low passes type `index` has.
fn poles(index: usize) -> usize {
    match index {
        34 => 2,
        35 => 4,
        36 => 1,
        _ => 0,
    }
}

/// The square's period in samples at 48 kHz by the cutoff, a whole number of samples as
/// Electra's, from the table between its points evenly in the logarithm.
pub fn period(index: usize, cut: f32) -> f32 {
    let table = if index == 35 { &LOW_PERIODS } else { &PERIODS };
    let v = cut.clamp(0.0, 1.0) * 128.0;
    let i = (v as usize).min(127);
    let f = v - i as f32;
    let p = libm::expf(libm::logf(table[i]) * (1.0 - f) + libm::logf(table[i + 1]) * f);
    libm::roundf(p).max(2.0)
}

#[derive(Clone, Copy, Debug)]
pub struct Fractal {
    rate: f32,
    lows: [f32; 4],
    /// Samples into the square's half, and which half.
    count: f32,
    high: bool,
    was: (usize, f32),
    half: f32,
    a: f32,
}

impl Fractal {
    pub fn new(rate: f64) -> Self {
        Self { rate: rate as f32, lows: [0.0; 4], count: 0.0, high: true, was: (usize::MAX, f32::NAN), half: 1.0, a: 1.0 }
    }

    pub fn reset(&mut self) {
        *self = Self::new(f64::from(self.rate));
    }

    /// The next sample of Electra's type `index` by the cutoff and resonance controls, 0 to 1.
    pub fn next(&mut self, index: usize, x: f32, cut: f32, reso: f32) -> f32 {
        if (index, cut) != self.was {
            self.was = (index, cut);
            // Half the period, at this rate: the halves of an odd period take turns.
            self.half = 0.5 * period(index, cut) * self.rate / 48_000.0;
            let f = (core::f32::consts::SQRT_2 * 50.0 * libm::powf(400.0, cut)).min(0.49 * self.rate);
            self.a = 1.0 - libm::expf(-core::f32::consts::TAU * f / self.rate);
        }
        self.count += 1.0;
        if self.count >= self.half {
            self.count -= self.half;
            self.high = !self.high;
        }
        let square = if self.high { RING } else { -RING };
        let mut y = x + reso * square;
        for low in self.lows.iter_mut().take(poles(index)) {
            *low += self.a * (y - *low);
            y = *low;
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_rings_a_square_of_its_period_as_loud_as_its_resonance() {
        // FractalF at a cutoff of 0.5 and full resonance: 34 samples a period, 0.451 rms, as Electra.
        let mut f = Fractal::new(48_000.0);
        let y: Vec<f32> = (0..48_000).map(|_| f.next(38, 0.0, 0.5, 1.0)).collect();
        let rms = (y.iter().map(|v| v * v).sum::<f32>() / y.len() as f32).sqrt();
        assert!((rms - 0.451).abs() < 0.002, "{rms}");
        let flips = y.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((flips as i32 - 48_000 / 34).abs() <= 1, "{flips}");
        let mut f = Fractal::new(48_000.0);
        let quiet: f32 = (0..4800).map(|_| f.next(38, 0.0, 0.5, 0.0).abs()).sum();
        assert_eq!(quiet, 0.0);
    }

    #[test]
    fn its_low_passes_are_one_poles_at_the_square_root_of_two_times_the_cutoff() {
        // Two one-poles at their corner take 6 dB, four take 12, one takes 3.
        for (index, db) in [(34, -6.0f32), (35, -12.0), (36, -3.0), (38, 0.0)] {
            let mut f = Fractal::new(48_000.0);
            let hz = core::f32::consts::SQRT_2 * 50.0 * libm::powf(400.0, 0.25);
            let w = core::f32::consts::TAU * hz / 48_000.0;
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for i in 0..96_000 {
                let y = f.next(index, libm::sinf(w * i as f32), 0.25, 0.0);
                if i >= 48_000 {
                    re += f64::from(y) * f64::from(libm::sinf(w * i as f32));
                    im += f64::from(y) * f64::from(libm::cosf(w * i as f32));
                }
            }
            let gain = 20.0 * (2.0 * (re * re + im * im).sqrt() / 48_000.0).log10() as f32;
            assert!((gain - db).abs() < 0.3, "{index}: {gain}");
        }
    }

    #[test]
    fn its_periods_are_whole_and_fall_as_the_cutoff_rises() {
        for index in [34, 35] {
            let mut last = f32::MAX;
            for i in 0..=256 {
                let p = period(index, i as f32 / 256.0);
                assert!(p == libm::roundf(p) && p >= 2.0 && p <= last + 1.0, "{index} {i} {p}");
                last = p;
            }
        }
    }
}
