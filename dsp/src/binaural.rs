//! A sound placed around a head, as each ear hears it: Brown and Duda's structural model (1998)
//! in the horizontal plane, a delay and a head shadow for each ear.
//!
//! An ear's incidence is the angle between the sound and the ear, 0 where the sound is straight
//! out from it and 180 degrees where it is straight out from the other. For an azimuth phi, 0 in
//! front and 90 degrees to the right, the right ear's incidence is |phi - 90| and the left's
//! |phi + 90|.
//!
//! The delay is Woodworth's, the path round a sphere of radius a at the speed of sound c, here
//! measured from the ear nearest a sound straight out to the side, so that it is never below
//! nothing:
//!
//! ```text
//! delay(theta) = (a / c) (1 - cos theta)            theta below 90 degrees
//!              = (a / c) (1 + theta - pi / 2)       from 90 to 180
//! ```
//!
//! The two meet with the same slope at 90 degrees, and the ears differ by (a / c)(phi + sin phi),
//! Woodworth's interaural time, 0.656 ms at the side for a head of 8.75 cm.
//!
//! The shadow is a one-pole, one-zero shelf, flat at the lows and alpha times at the highs, its
//! corner at beta, about 1.25 kHz for a head of 8.75 cm:
//!
//! ```text
//! H(s) = (alpha s + beta) / (s + beta),   beta = 2 c / a
//! alpha(theta) = (1 + alpha_min / 2) + (1 - alpha_min / 2) cos(pi theta / theta_min)
//! alpha_min = 0.1, theta_min = 150 degrees
//! ```
//!
//! so an ear facing the sound hears its highs 6 dB up, and the ear behind the head 20 dB down at
//! 150 degrees, rising again to 11 dB down at 180, where the waves round both sides of the head
//! meet (the bright spot). It is made digital by the bilinear transform warped at beta, so the
//! shelf's corner is where the analog one's is.
//!
//! Without the pinna, a sound in front and its mirror behind are heard alike, so the azimuth is
//! held from -90 to 90 degrees.

/// The speed of sound, in metres a second.
pub const SOUND: f64 = 343.0;

const ALPHA_LEAST: f64 = 0.1;
const THETA_LEAST: f64 = 150.0;

/// Each ear's incidence, in degrees, for an azimuth in degrees: the left's and the right's.
#[inline]
pub fn incidences(azimuth: f64) -> [f64; 2] {
    let azimuth = azimuth.clamp(-90.0, 90.0);
    [(azimuth + 90.0).abs(), (azimuth - 90.0).abs()]
}

/// An ear's delay in seconds for an incidence in degrees and a head of `radius` metres.
#[inline]
pub fn delay(incidence: f64, radius: f64) -> f64 {
    let theta = incidence.to_radians();
    let across = radius / SOUND;
    if theta < std::f64::consts::FRAC_PI_2 {
        across * (1.0 - libm::cos(theta))
    } else {
        across * (1.0 + theta - std::f64::consts::FRAC_PI_2)
    }
}

/// The shadow's gain on the highs for an incidence in degrees: 2 facing the sound, 0.1 at 150.
#[inline]
pub fn alpha(incidence: f64) -> f64 {
    (1.0 + ALPHA_LEAST / 2.0)
        + (1.0 - ALPHA_LEAST / 2.0) * libm::cos(std::f64::consts::PI * incidence / THETA_LEAST)
}

/// One ear's head shadow: the shelf and the sample before, in and out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    b0: f64,
    b1: f64,
    a1: f64,
    x1: f64,
    y1: f64,
}

impl Default for Shadow {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            a1: 0.0,
            x1: 0.0,
            y1: 0.0,
        }
    }
}

impl Shadow {
    /// Sets the shelf to `alpha` times above the corner of a head of `radius` metres, at a rate
    /// of `rate`.
    pub fn set(&mut self, alpha: f64, radius: f64, rate: f64) {
        let beta = 2.0 * SOUND / radius;
        // Bilinear, warped so that s = i beta lands where it does in the analog shelf.
        let k = beta / libm::tan((beta / (2.0 * rate)).min(1.5));
        let over = 1.0 / (k + beta);
        self.b0 = (alpha * k + beta) * over;
        self.b1 = (beta - alpha * k) * over;
        self.a1 = (beta - k) * over;
    }

    #[inline]
    pub fn next(&mut self, x: f32) -> f32 {
        let x = f64::from(x);
        let y = self.b0 * x + self.b1 * self.x1 - self.a1 * self.y1;
        self.x1 = x;
        self.y1 = y;
        y as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    #[test]
    fn the_ears_differ_by_woodworths_time() {
        let a = 0.0875;
        for phi in [0.0f64, 15.0, 30.0, 60.0, 90.0] {
            let [l, r] = incidences(phi);
            let itd = delay(l, a) - delay(r, a);
            let woodworth = a / SOUND * (phi.to_radians() + phi.to_radians().sin());
            assert!((itd - woodworth).abs() < 1e-12, "{phi}: {itd} against {woodworth}");
        }
        // 0.656 ms at the side, and the nearer ear's delay nothing.
        let [l, r] = incidences(90.0);
        assert!((delay(l, a) - 0.000_656).abs() < 1e-6);
        assert_eq!(delay(r, a), 0.0);
    }

    /// The shelf's level in dB at `f`, from its coefficients.
    fn level(shadow: &Shadow, f: f64) -> f64 {
        let w = std::f64::consts::TAU * f / RATE;
        let (c, s) = (w.cos(), -w.sin());
        let num = (shadow.b0 + shadow.b1 * c, shadow.b1 * s);
        let den = (1.0 + shadow.a1 * c, shadow.a1 * s);
        10.0 * ((num.0 * num.0 + num.1 * num.1) / (den.0 * den.0 + den.1 * den.1)).log10()
    }

    /// The analog shelf's level in dB at `f`.
    fn analog(alpha: f64, radius: f64, f: f64) -> f64 {
        let (beta, w) = (2.0 * SOUND / radius, std::f64::consts::TAU * f);
        10.0 * ((alpha * alpha * w * w + beta * beta) / (w * w + beta * beta)).log10()
    }

    #[test]
    fn the_ear_facing_is_bright_and_the_ear_behind_dull() {
        let mut shadow = Shadow::default();
        for (incidence, top) in [(0.0, 6.02), (150.0, -20.0)] {
            shadow.set(alpha(incidence), 0.0875, RATE);
            assert!((20.0 * alpha(incidence).log10() - top).abs() < 0.01);
            for f in [20.0, 300.0, 1000.0, 1250.0, 3000.0, 8000.0, 15_000.0] {
                let (digital, analog) = (level(&shadow, f), analog(alpha(incidence), 0.0875, f));
                // The bilinear transform squeezes the highs towards the rate's half.
                let within = if f <= 3000.0 { 0.3 } else { 1.5 };
                assert!((digital - analog).abs() < within, "{incidence}, {f} Hz: {digital} against {analog}");
            }
        }
        // About 3 dB down at the corner, beta, behind the head.
        shadow.set(alpha(150.0), 0.0875, RATE);
        let corner = 2.0 * SOUND / 0.0875 / std::f64::consts::TAU;
        assert!((level(&shadow, corner) + 3.0).abs() < 0.1);
    }
}
