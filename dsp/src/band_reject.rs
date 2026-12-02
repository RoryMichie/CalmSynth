//! The band reject's design: a Butterworth low pass of 1, 2, or 4 poles turned into a band stop,
//! which is as many state-variable sections in a row, each with its zero at the centre.
//!
//! With frequency counted in centres, so that the centre is 1, and the band `B` wide between
//! the two frequencies where it is 3 dB down (upper less lower), the low pass's `s` is replaced
//! by `B s / (s^2 + 1)`. Its level at `x` centres is then
//!
//! ```text
//! |H(x)|^2 = 1 / (1 + (B x / (1 - x^2)) ^ (2 poles))
//! ```
//!
//! nothing at the centre, half at the edges, and 1 far from it. A band `w` octaves wide, its
//! edges at 2^(-w/2) and 2^(w/2), has `B = 2^(w/2) - 2^(-w/2)`.
//!
//! A real pole of the low pass, -1, becomes one section, `(s^2 + 1) / (s^2 + B s + 1)`: a
//! notch of Q `1 / B`. A pair of poles `p` and its conjugate becomes two, whose poles are the
//! roots of `s^2 - (B / p) s + 1` with their conjugates: the roots multiply to 1, so one
//! section's poles are at `r` centres and the other's at `1 / r`, with the same damping `k`.
//! Each is
//!
//! ```text
//! (s^2 + 1) / (s^2 + k r s + r^2)  =  high pass + low pass / r^2
//! ```
//!
//! of a state-variable filter tuned to `r` centres ([`crate::svf::Svf::tick`]), and the gains
//! of a pair, `1 / r^2` and `r^2` at nothing, multiply to 1.

/// One section: where its poles are, in centres, its damping, and how much of its low pass is
/// added to its high pass, 1 over the square of the first.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Section {
    pub ratio: f32,
    pub k: f32,
    pub low: f32,
}

/// The most poles of the low pass, and so the most sections.
pub const MOST_POLES: usize = 4;

/// How wide, in centres, a band of `octaves` is between its edges.
pub fn bandwidth(octaves: f64) -> f64 {
    2f64.powf(octaves / 2.0) - 2f64.powf(-octaves / 2.0)
}

/// The sections of a band stop `bandwidth` centres wide made from a Butterworth low pass of
/// `poles` poles, 1 to [`MOST_POLES`]: as many sections, the rest of the array as it was made.
pub fn sections(poles: usize, bandwidth: f64) -> [Section; MOST_POLES] {
    let poles = poles.clamp(1, MOST_POLES);
    let mut made = [Section::default(); MOST_POLES];
    let mut count = 0;
    if poles % 2 == 1 {
        made[count] = Section { ratio: 1.0, k: bandwidth as f32, low: 1.0 };
        count += 1;
    }
    for pair in 0..poles / 2 {
        // The pole of the pair above the real axis, at this angle on the unit circle.
        let angle = std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * (2 * pair + 1) as f64 / (2 * poles) as f64;
        // u = B / p, and the roots of s^2 - u s + 1 are (u +- sqrt(u^2 - 4)) / 2.
        let (ur, ui) = (bandwidth * angle.cos(), -bandwidth * angle.sin());
        let (zr, zi) = (ur * ur - ui * ui - 4.0, 2.0 * ur * ui);
        let size = zr.hypot(zi);
        let (rr, ri) = (((size + zr) / 2.0).max(0.0).sqrt(), ((size - zr) / 2.0).max(0.0).sqrt().copysign(zi));
        let (sr, si) = ((ur + rr) / 2.0, (ui + ri) / 2.0);
        let ratio = sr.hypot(si);
        let k = (-2.0 * sr / ratio) as f32;
        for ratio in [ratio, 1.0 / ratio] {
            made[count] = Section { ratio: ratio as f32, k, low: (1.0 / (ratio * ratio)) as f32 };
            count += 1;
        }
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The level of the sections in a row at `x` centres, as the analog filter.
    fn level(sections: &[Section], x: f64) -> f64 {
        sections
            .iter()
            .map(|section| {
                let (r, k) = (f64::from(section.ratio), f64::from(section.k));
                (1.0 - x * x).abs() / (r * r - x * x).hypot(k * r * x)
            })
            .product()
    }

    #[test]
    fn the_sections_are_the_butterworth_band_stop() {
        for poles in [1, 2, 4] {
            for octaves in [0.1, 1.0, 3.0, 8.0] {
                let b = bandwidth(octaves);
                let made = sections(poles, b);
                for x in [0.01, 0.3, 0.7, 0.99, 1.0, 1.01, 1.5, 4.0, 60.0, 2f64.powf(octaves / 2.0)] {
                    let want = (1.0 / (1.0 + (b * x / (1.0 - x * x)).powi(2 * poles as i32))).sqrt();
                    let got = level(&made[..poles], x);
                    assert!((got - want).abs() < 1e-4, "{poles} poles, {octaves} octaves, at {x}: {got} for {want}");
                }
                // Stable, and the pair's gains at nothing multiply to 1.
                assert!(made[..poles].iter().all(|section| section.k > 0.0 && section.ratio > 0.0));
                let gain: f32 = made[..poles].iter().map(|section| section.low).product();
                assert!((gain - 1.0).abs() < 1e-4, "{gain}");
            }
        }
    }
}
