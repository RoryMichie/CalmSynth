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
    /// Serum's distortion modes, read from its code (serum-notes/serum-distortion.md), each with
    /// its drive inside the shape as an amount d from 0 to 1, given in the bias's place. Not
    /// antialiased by an antiderivative, as Serum's are not; the module's oversampling is theirs.
    /// Tube: x (1 + g) / (1 + g |x|) with g = k / (1 - k), k = 0.989 d, held at 1.
    Tube,
    /// Serum's soft clip: v = (1 + 2.949 d^3) x, past a half bent to 0.5 + t / (1 + t), t = |v| - 0.5.
    SoftKnee,
    /// Serum's Diode 1: e = 100 (d^3 + 0.21), (|x| + e) x / (1 + (e + 1.4) |x| + x^2).
    Diode,
    /// Serum's Diode 2: v = 21.709 d x, sin(v + 0.0797) - 0.0796, held at 0.57 above 2.5 and
    /// -0.68 below -2.5.
    DiodeSine,
    /// Serum's linear fold: v = (1 + 2129.92 d^3) x, folded back at 1 and -1, each fold 0.925 as
    /// tall, until it is within them.
    LinearFold,
    /// Serum's sine fold: v = (1 + 2129.92 d^3) x, as it is within 1, sin(pi v / 2) beyond.
    SineFold,
    /// Serum's zero-square: x + d sgn x, then sgn 0.9 atan((1.1 |x|)^5)^(1/5).
    ZeroSquare,
    /// Serum's asym: v = (1 + 20 d^2) x, v / sqrt((v + (0.0515 v + 0.03899) v)^2 + 0.6211), held at 1.
    Asymmetric,
    /// Serum's rectify: -|x| (1 + 20 d^2), held at 1.
    Rectify,
    /// Serum's sine shaper: k = d^2 + 0.05, y = -0.9671 k sin((14.45 k + 0.5) x), three times
    /// y = (2 |y| - 4) y, a half of it.
    SineShaper,
    /// Serum's stomp box: g = 1 + 7 d, g x up to 0.8, past it the line from the knee through 1 at
    /// x = 1, sgn x + 0.2 g (x - sgn x) / (g - 0.8), not held.
    StompBox,
    /// Serum's tape: g = 1 + 3 d, g x up to 2/3, past it sgn x cos(0.8 pi g (x - sgn x) / (3 (g -
    /// 2/3))), not held, so it folds back past 1; at g of 1.0001 or less, x as it is.
    Tape,
}

/// What makes the pickup's steepest slope 1: the slope of 1 / (1 + u^2) is steepest at u = 1 /
/// sqrt 3, where it is 3 sqrt 3 / 8.
const PICKUP: f64 = 1.539_600_717_839_002;

impl Shape {
    /// Whether the shape is shaped sample by sample, with no antiderivative.
    fn plain(self) -> bool {
        matches!(
            self,
            Self::Tube
                | Self::SoftKnee
                | Self::Diode
                | Self::DiodeSine
                | Self::LinearFold
                | Self::SineFold
                | Self::ZeroSquare
                | Self::Asymmetric
                | Self::Rectify
                | Self::SineShaper
                | Self::StompBox
                | Self::Tape
        )
    }

    /// The shape at `x`, plainly, with no antialiasing: what a module works out its static auto
    /// gain from.
    pub fn curve(self, x: f64, bias: f64) -> f64 {
        self.f(x, bias)
    }

    fn f(self, x: f64, bias: f64) -> f64 {
        let d = bias.clamp(0.0, 1.0);
        match self {
            Self::Tube => {
                let k = 0.989 * d;
                let g = k / (1.0 - k);
                (x * (1.0 + g) / (1.0 + g * x.abs())).clamp(-1.0, 1.0)
            }
            Self::SoftKnee => {
                let v = (1.0 + 2.949_12 * d * d * d) * x;
                if v.abs() > 0.5 {
                    let t = v.abs() - 0.5;
                    (0.5 + t / (1.0 + t)).copysign(v)
                } else {
                    v
                }
            }
            Self::Diode => {
                let e = 100.0 * (d * d * d + 0.21);
                (x.abs() + e) * x / (1.0 + (e + 1.4) * x.abs() + x * x)
            }
            Self::DiodeSine => {
                let v = 21.708_8 * d * x;
                if v > 2.5 {
                    0.57
                } else if v < -2.5 {
                    -0.68
                } else {
                    (v + 0.079_706_5).sin() - 0.079_622_1
                }
            }
            Self::LinearFold => {
                let mut v = (1.0 + 2129.92 * d * d * d) * x;
                for _ in 0..400 {
                    if v > 1.0 {
                        v = 1.0 - 0.925 * (v - 1.0);
                    } else if v < -1.0 {
                        v = 0.925 * (-1.0 - v) - 1.0;
                    } else {
                        break;
                    }
                }
                v.clamp(-1.0, 1.0)
            }
            Self::SineFold => {
                let v = (1.0 + 2129.92 * d * d * d) * x;
                if v.abs() > 1.0 { (std::f64::consts::FRAC_PI_2 * v).sin() } else { v }
            }
            Self::ZeroSquare => {
                let s = if x > 1e-4 {
                    1.0
                } else if x < -1e-4 {
                    -1.0
                } else {
                    0.0
                };
                let v = x + d * s;
                let shaped = 0.9 * libm::atan((1.1 * v.abs()).powi(5)).powf(0.2);
                shaped.copysign(v)
            }
            Self::Asymmetric => {
                let v = (1.0 + 20.0 * d * d) * x;
                let q = v + (0.0515 * v + 0.038_99) * v;
                (v / (q * q + 0.6211).sqrt()).clamp(-1.0, 1.0)
            }
            Self::Rectify => (-x.abs() * (1.0 + 20.0 * d * d)).clamp(-1.0, 1.0),
            Self::SineShaper => {
                let k = d * d + 0.05;
                let mut y = -0.9671 * k * ((14.45 * k + 0.5) * x).sin();
                for _ in 0..3 {
                    y *= 2.0 * y.abs() - 4.0;
                }
                0.5 * y
            }
            Self::StompBox => {
                let g = 1.0 + 7.0 * d;
                if (g * x).abs() <= 0.8 {
                    g * x
                } else {
                    let s = x.signum();
                    s + 0.2 / (g - 0.8) * g * (x - s)
                }
            }
            Self::Tape => {
                let g = 1.0 + 3.0 * d;
                if g <= 1.0001 || (g * x).abs() <= 2.0 / 3.0 {
                    if g <= 1.0001 { x } else { g * x }
                } else {
                    let s = x.signum();
                    s * (0.8 * std::f64::consts::PI / 3.0 / (g - 2.0 / 3.0) * g * (x - s)).cos()
                }
            }
            Self::Soft => x.tanh(),
            Self::Hard => x.clamp(-1.0, 1.0),
            Self::Fold => (std::f64::consts::FRAC_PI_2 * x).sin(),
            Self::Lopsided => (x + bias).tanh() - bias.tanh(),
            Self::Pickup => PICKUP * (1.0 / (1.0 + bias * bias) - 1.0 / (1.0 + (x + bias) * (x + bias))),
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
            // Shaped plainly: never asked for.
            _ => 0.0,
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
        if shape.plain() {
            return shape.f(x, bias) as f32;
        }
        let now_f = shape.antiderivative(x, bias);
        // The antiderivative before, again, if the bias has moved.
        let before_f = if bias == self.bias { self.before_f } else { shape.antiderivative(self.before, bias) };
        let step = x - self.before;
        let y = if step.abs() > 1e-6 { (now_f - before_f) / step } else { shape.f(0.5 * (x + self.before), bias) };
        (self.before, self.before_f, self.bias) = (x, now_f, bias);
        y as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serum_s_shapes_are_its_formulas() {
        // Worked by hand from each formula.
        let at = |shape: Shape, x: f64, d: f64| shape.f(x, d);
        let close = |a: f64, b: f64| (a - b).abs() < 1e-4;
        assert!(close(at(Shape::Tube, 0.5, 0.0), 0.5));
        assert!(close(at(Shape::Tube, 0.5, 0.5), 0.664_15), "{}", at(Shape::Tube, 0.5, 0.5));
        assert!(close(at(Shape::SoftKnee, 0.75, 0.0), 0.7));
        assert!(close(at(Shape::Diode, 0.5, 0.0), 10.75 / 12.45));
        assert!(close(at(Shape::LinearFold, 1.5, 0.0), 0.5375));
        assert!(close(at(Shape::SineFold, 1.5, 0.0), std::f64::consts::FRAC_1_SQRT_2));
        assert!(close(at(Shape::SineFold, 0.5, 0.0), 0.5));
        assert!(close(at(Shape::Asymmetric, 0.5, 0.0), 0.5 / (0.532_37f64 * 0.532_37 + 0.6211).sqrt()));
        assert!(close(at(Shape::DiodeSine, 1.0, 1.0), 0.57));
        assert!(close(at(Shape::Rectify, 0.5, 0.0), -0.5));
        assert!(close(at(Shape::Rectify, -0.5, 0.5), -1.0));
        assert!(close(at(Shape::StompBox, 0.5, 0.0), 0.5));
        assert!(close(at(Shape::StompBox, 0.9, 0.0), 0.9));
        assert!(close(at(Shape::StompBox, 1.0, 1.0), 1.0));
        assert!(close(at(Shape::Tape, 0.5, 0.0), 0.5));
        assert!(close(at(Shape::Tape, 0.1, 1.0), 0.4));
        assert!(close(at(Shape::Tape, -1.0, 1.0), -1.0));
        assert!(close(at(Shape::SineShaper, 0.0, 0.7), 0.0));
        // The stomp box and the tape are not held past 1, as Serum's are not: within it they are.
        for shape in [Shape::Rectify, Shape::SineShaper, Shape::StompBox, Shape::Tape] {
            for i in -20..=20 {
                let y = at(shape, i as f64 / 20.0, 1.0);
                assert!(y.is_finite() && y.abs() <= 1.0 + 1e-9, "{shape:?} at {}: {y}", i as f64 / 20.0);
            }
        }
        // Every shape is finite, and no louder than a little past 1, however hard it is driven.
        for shape in [
            Shape::Tube,
            Shape::SoftKnee,
            Shape::Diode,
            Shape::DiodeSine,
            Shape::LinearFold,
            Shape::SineFold,
            Shape::ZeroSquare,
            Shape::Asymmetric,
        ] {
            for i in -400..=400 {
                let y = at(shape, i as f64 / 20.0, 1.0);
                assert!(y.is_finite() && y.abs() <= 1.5, "{shape:?} at {}: {y}", i as f64 / 20.0);
            }
        }
    }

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
