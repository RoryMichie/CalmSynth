//! Waveshapers, each with the first-order antiderivative antialiasing of Parker, Esqueda, and
//! Bilbao (2016): rather than the shape of each sample, the mean of the shape over the straight
//! line from the sample before,
//!
//! ```text
//! y[n] = (F(x[n]) - F(x[n-1])) / (x[n] - x[n-1]),   F the shape's antiderivative
//! y[n] = f((x[n] + x[n-1]) / 2)                      where the two are all but equal
//! ```
//!
//! which is a low pass of the shaped signal taken before it is sampled, so that far less of what
//! the shape makes above half the rate folds back. It is half a sample late, which no module
//! declares, as half a sample cannot be made up for; and it is worked in double precision, as the
//! difference of two antiderivatives loses the rest.

/// A shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// tanh: soft, and symmetric.
    Soft,
    /// Held at -1 and 1.
    Hard,
    /// sin(pi x / 2): folds back past 1 rather than holding there.
    Fold,
    /// tanh(x + bias) - tanh(bias): soft, lopsided by the bias, so that even harmonics come.
    Lopsided,
    /// An electric piano's pickup: what a magnet and coil make of a tine swinging past them,
    /// k (1 / (1 + bias^2) - 1 / (1 + (x + bias)^2)), with k = 8 / (3 sqrt 3) so that its
    /// steepest slope is 1. The bias is how far to one side of the pickup the tine rests, in
    /// units of the pickup's reach: at 0 the tine swings across its middle, each side alike, and
    /// the note comes out an octave up, as a Rhodes's bell tone does; to one side the note
    /// itself comes through, and with more drive, which is the tine nearer, its harmonics.
    Pickup,
}

/// What makes the pickup's steepest slope 1: the slope of 1 / (1 + u^2) is steepest at u = 1 /
/// sqrt 3, where it is 3 sqrt 3 / 8.
const PICKUP: f64 = 1.539_600_717_839_002;

impl Shape {
    fn f(self, x: f64, bias: f64) -> f64 {
        match self {
            Self::Soft => x.tanh(),
            Self::Hard => x.clamp(-1.0, 1.0),
            Self::Fold => (std::f64::consts::FRAC_PI_2 * x).sin(),
            Self::Lopsided => (x + bias).tanh() - bias.tanh(),
            Self::Pickup => {
                PICKUP * (1.0 / (1.0 + bias * bias) - 1.0 / (1.0 + (x + bias) * (x + bias)))
            }
        }
    }

    /// The antiderivative.
    fn antiderivative(self, x: f64, bias: f64) -> f64 {
        // log cosh, without overflowing: |x| + log(1 + e^-2|x|) - log 2.
        let log_cosh = |x: f64| {
            let a = x.abs();
            a + (-2.0 * a).exp().ln_1p() - std::f64::consts::LN_2
        };
        match self {
            Self::Soft => log_cosh(x),
            Self::Hard => {
                if x.abs() <= 1.0 {
                    0.5 * x * x
                } else {
                    x.abs() - 0.5
                }
            }
            Self::Fold => -(std::f64::consts::FRAC_PI_2 * x).cos() / std::f64::consts::FRAC_PI_2,
            Self::Lopsided => log_cosh(x + bias) - x * bias.tanh(),
            Self::Pickup => PICKUP * (x / (1.0 + bias * bias) - libm::atan(x + bias)),
        }
    }
}

/// One channel of a waveshaper: the sample before, and its antiderivative.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shaper {
    before: f64,
    before_f: f64,
    /// The bias the antiderivative before was taken at.
    bias: f64,
}

impl Shaper {
    pub fn new() -> Self {
        Self::default()
    }

    /// The next sample of `x` shaped by `shape`, antialiased.
    #[inline]
    pub fn next(&mut self, shape: Shape, x: f32, bias: f32) -> f32 {
        let (x, bias) = (f64::from(x), f64::from(bias));
        if !x.is_finite() {
            return x as f32;
        }
        let now_f = shape.antiderivative(x, bias);
        // The antiderivative before, again, if the bias has moved.
        let before_f = if bias == self.bias {
            self.before_f
        } else {
            shape.antiderivative(self.before, bias)
        };
        let step = x - self.before;
        let y = if step.abs() > 1e-6 {
            (now_f - before_f) / step
        } else {
            shape.f(0.5 * (x + self.before), bias)
        };
        (self.before, self.before_f, self.bias) = (x, now_f, bias);
        y as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How much of a sine at `hertz`, driven by `drive`, folds back below it, against the plain
    /// shape: the power at frequencies that are not its harmonics.
    fn folded(shape: Shape, antialiased: bool, hertz: f64, drive: f64) -> f64 {
        let rate = 48_000.0;
        let n = 48_000;
        let mut shaper = Shaper::new();
        let out: Vec<f64> = (0..n)
            .map(|k| {
                let x = drive * (std::f64::consts::TAU * hertz * k as f64 / rate).sin();
                if antialiased {
                    f64::from(shaper.next(shape, x as f32, 0.2))
                } else {
                    shape.f(f64::from(x as f32), 0.2)
                }
            })
            .collect();
        // All the energy, less that of the harmonics below half the rate and the offset: what is
        // left is what folded back. Over a whole second every component is a whole number of
        // hertz, so each harmonic's energy is 2 |X|^2 / N of its bin, and the offset's |X|^2 / N.
        let bin = |f: f64| {
            let (mut re, mut im) = (0.0, 0.0);
            for (k, &y) in out.iter().enumerate() {
                let w = std::f64::consts::TAU * f * k as f64 / rate;
                re += y * w.cos();
                im += y * w.sin();
            }
            re * re + im * im
        };
        let total: f64 = out.iter().map(|y| y * y).sum();
        let mut harmonics = bin(0.0) / n as f64;
        let mut k = 1.0;
        while k * hertz < rate / 2.0 {
            harmonics += 2.0 * bin(k * hertz) / n as f64;
            k += 1.0;
        }
        (total - harmonics).max(0.0)
    }

    /// Measured on 30 September 2026: a 3013 Hz sine driven four times over folds back 6.0 dB
    /// less soft, 7.0 hard, 6.2 folded, and 5.6 lopsided. First-order antialiasing is a start;
    /// the host's oversampling does the rest.
    #[test]
    fn antialiasing_folds_back_less() {
        for shape in [Shape::Soft, Shape::Hard, Shape::Fold, Shape::Lopsided, Shape::Pickup] {
            let plain = folded(shape, false, 3013.0, 4.0);
            let smoothed = folded(shape, true, 3013.0, 4.0);
            let decibels = 10.0 * (smoothed / plain).log10();
            assert!(decibels < -5.0, "{shape:?}: only {decibels} dB less");
        }
    }

    /// A tine swinging across the middle of its pickup comes out an octave up, and one resting
    /// to the side comes out at its own pitch; a small swing where the slope is steepest comes
    /// through as it is.
    #[test]
    fn a_pickup_doubles_a_centred_tine_and_passes_one_to_the_side() {
        let heard = |bias: f32, swing: f64| {
            let mut shaper = Shaper::new();
            let out: Vec<f64> = (0..4800)
                .map(|k| {
                    let x = swing * (std::f64::consts::TAU * 100.0 * k as f64 / 48_000.0).sin();
                    f64::from(shaper.next(Shape::Pickup, x as f32, bias))
                })
                .collect();
            let at = |hertz: f64| {
                let (mut re, mut im) = (0.0, 0.0);
                for (k, y) in out.iter().enumerate() {
                    let w = std::f64::consts::TAU * hertz * k as f64 / 48_000.0;
                    re += y * w.cos();
                    im += y * w.sin();
                }
                2.0 * (re * re + im * im).sqrt() / out.len() as f64
            };
            (at(100.0), at(200.0))
        };
        let (own, octave) = heard(0.0, 0.5);
        assert!(own < 1e-3 && octave > 0.1, "centred: {own} at its pitch, {octave} an octave up");
        let (own, octave) = heard(1.0, 0.5);
        assert!(own > 5.0 * octave, "to the side: {own} at its pitch, {octave} an octave up");
        let (own, _) = heard(1.0 / 3.0f32.sqrt(), 0.01);
        assert!((own / 0.01 - 1.0).abs() < 0.01, "a small swing comes through {} times", own / 0.01);
    }

    #[test]
    fn a_quiet_signal_is_shaped_as_the_shape_would() {
        let mut shaper = Shaper::new();
        let mut last = 0.0;
        for k in 0..480 {
            let x = 0.5 * (std::f64::consts::TAU * 100.0 * k as f64 / 48_000.0).sin();
            last = shaper.next(Shape::Soft, x as f32, 0.0);
        }
        // Half a sample late: tanh of the mean of the last two.
        let (a, b) = (
            0.5 * (std::f64::consts::TAU * 100.0 * 478.0 / 48_000.0).sin(),
            0.5 * (std::f64::consts::TAU * 100.0 * 479.0 / 48_000.0).sin(),
        );
        assert!((f64::from(last) - (0.5 * (a + b)).tanh()).abs() < 1e-4);
    }
}
