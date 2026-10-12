//! A Hilbert transformer: two chains of allpasses whose outputs are a quarter of a cycle apart
//! across the band, after Olli Niemitalo's design, and a frequency shifter made of it.
//!
//! Each chain is four second-order allpasses in z^2, a^2 (x[n] + y[n-2]) - x[n-2]; the first's
//! output is taken a sample later (the other way round, the two drift to 75 degrees apart by
//! 1 kHz: measured). Across 20 Hz to about 20 kHz at 44.1 kHz and above, the two
//! differ by 90 degrees to within a fraction of a degree, which the tests measure. A shift of f
//! hertz is then the one times cos and the other times sin of a phase turning at f:
//!
//! ```text
//! up by f:   i cos(2 pi f t) + q sin(2 pi f t)
//! ```
//!
//! every component moving up by f, or down where f is below nothing. Unlike a pitch shift, the
//! harmonics move by the same hertz and cease to be harmonic.

const A: [f64; 4] = [0.692_387_8, 0.936_065_432_295_9, 0.988_229_522_686_0, 0.998_748_845_273_7];
const B: [f64; 4] = [0.402_192_116_242_6, 0.856_171_088_242_0, 0.972_290_954_565_1, 0.995_288_479_127_8];

/// One chain: each stage's two inputs and two outputs before.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Chain {
    x: [[f64; 2]; 4],
    y: [[f64; 2]; 4],
}

impl Chain {
    #[inline(always)]
    fn next(&mut self, coefficients: &[f64; 4], mut s: f64) -> f64 {
        for (stage, &a) in coefficients.iter().enumerate() {
            let [x1, x2] = self.x[stage];
            let [y1, y2] = self.y[stage];
            let y = a * a * (s + y2) - x2;
            self.x[stage] = [s, x1];
            self.y[stage] = [y, y1];
            s = y;
        }
        s
    }
}

/// The two chains of one channel: two allpasses of the sound whose outputs are a quarter of a
/// cycle apart across the band. Each output alone is the sound turned in phase, its level the same
/// at every frequency.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Quadrature {
    i: Chain,
    q: Chain,
    /// The first chain's output a sample before.
    i_before: f64,
}

impl Quadrature {
    /// The two outputs a quarter of a cycle apart, for one sample of `x`.
    #[inline]
    pub fn next(&mut self, x: f32) -> (f64, f64) {
        let i = self.first(x);
        let q = self.q.next(&B, f64::from(x));
        (i, q)
    }

    /// The first output alone, the second chain left still: what [`Quadrature::next`] gives
    /// first, for a sound that is to line up with another's first output.
    #[inline]
    pub fn first(&mut self, x: f32) -> f64 {
        let i = self.i_before;
        self.i_before = self.i.next(&A, f64::from(x));
        i
    }
}

/// One channel of a frequency shifter.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shifter {
    pair: Quadrature,
    /// The turning phase, in cycles.
    phase: f64,
}

impl Shifter {
    pub fn new() -> Self {
        Self::default()
    }

    /// The two outputs a quarter of a cycle apart, for one sample of `x`.
    #[inline]
    pub fn quadrature(&mut self, x: f32) -> (f64, f64) {
        self.pair.next(x)
    }

    /// The next sample of `x` moved up by `hertz`, `period` one over the rate.
    #[inline]
    pub fn next(&mut self, x: f32, hertz: f32, period: f64) -> f32 {
        let (i, q) = self.quadrature(x);
        let turn = std::f64::consts::TAU * self.phase;
        self.phase += f64::from(hertz) * period;
        self.phase -= self.phase.floor();
        (i * libm::cos(turn) + q * libm::sin(turn)) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// The phase of a sine of `f` in `samples`, from a DFT bin.
    fn phase(samples: &[f64], f: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (k, &s) in samples.iter().enumerate() {
            let w = std::f64::consts::TAU * f * k as f64 / RATE;
            re += s * w.cos();
            im -= s * w.sin();
        }
        im.atan2(re)
    }

    #[test]
    fn the_two_are_a_quarter_of_a_cycle_apart_across_the_band() {
        for f in [30.0, 200.0, 1000.0, 5000.0, 15_000.0, 20_000.0] {
            let mut shifter = Shifter::new();
            let (mut i, mut q) = (Vec::new(), Vec::new());
            for k in 0..96_000 {
                let (a, b) = shifter.quadrature((std::f64::consts::TAU * f * k as f64 / RATE).sin() as f32);
                if k >= 48_000 {
                    i.push(a);
                    q.push(b);
                }
            }
            let mut difference = (phase(&i, f) - phase(&q, f)).to_degrees().abs() % 360.0;
            if difference > 180.0 {
                difference = 360.0 - difference;
            }
            assert!((difference - 90.0).abs() < 1.0, "{f} Hz: {difference} degrees");
        }
    }

    /// The level in dB of `f` in a sine of 1000 Hz moved by `by`.
    fn moved(by: f32, f: f64) -> f64 {
        let mut shifter = Shifter::new();
        let out: Vec<f64> = (0..96_000)
            .map(|k| {
                let x = (std::f64::consts::TAU * 1000.0 * k as f64 / RATE).sin() as f32;
                f64::from(shifter.next(x, by, 1.0 / RATE))
            })
            .skip(48_000)
            .collect();
        let (mut re, mut im) = (0.0, 0.0);
        for (k, &s) in out.iter().enumerate() {
            let w = std::f64::consts::TAU * f * k as f64 / RATE;
            re += s * w.cos();
            im += s * w.sin();
        }
        20.0 * (2.0 * (re * re + im * im).sqrt() / out.len() as f64).log10()
    }

    #[test]
    fn a_sine_moves_by_the_shift_and_its_mirror_is_gone() {
        assert!(moved(100.0, 1100.0).abs() < 0.1, "{}", moved(100.0, 1100.0));
        assert!(moved(100.0, 900.0) < -40.0, "{}", moved(100.0, 900.0));
        assert!(moved(-250.0, 750.0).abs() < 0.1, "{}", moved(-250.0, 750.0));
        assert!(moved(-250.0, 1250.0) < -40.0, "{}", moved(-250.0, 1250.0));
    }
}
