//! The ladder filter: four one-pole stages, each by trapezoidal integration, in a loop fed back
//! from the last to the first, with one saturation. The loop is solved as though it were linear,
//! in one division, and then the solved input to the first stage is put through a tanh, as Surge
//! XT's OB-Xd four-pole and K35 filters and Vital's Sallen-Key do; reference/ladder-filters.md,
//! section 7.2, item 3. Nobody iterates.
//!
//! Each stage gives y = G in + (1 - G) s, s its state and G = g / (1 + g) with g = tan(pi cutoff /
//! rate), so the loop's output is G^4 u + (1 - G)(G^3 s1 + G^2 s2 + G s3 + s4), and
//!
//! ```text
//! u = tanh((drive x - k (1 - G)(G^3 s1 + G^2 s2 + G s3 + s4)) / (1 + k G^4))
//! ```
//!
//! Its responses are mixes of the stages' outputs y1 to y4 and u, as the Oberheim Xpander's are.
//! With P = 1 / (1 + s), s in units of the cutoff, and the loop linear, each is (1 + k) times
//!
//! ```text
//! low pass 24 dB  P^4 / (1 + k P^4)
//! low pass 12 dB  P^2 / (1 + k P^4)
//! low pass 6 dB   P / (1 + k P^4)
//! low pass 18 dB  P^3 / (1 + k P^4)
//! band pass       2 (P^2 - 2 P^3 + P^4) / (1 + k P^4)
//! high pass       (1 - P)^4 / (1 + k P^4)
//! ```
//!
//! The 1 + k puts the passband back at 0 dB, which the feedback takes from it; so the gain at the
//! cutoff over the passband, the low pass's Q, is (1 + k) / (4 - k), and k is worked out from the
//! Q asked for: k = (4 Q - 1) / (Q + 1). A Q of 0.25 is no feedback. The drive is what the input
//! is multiplied by before the tanh, and the output divided by after it, so it changes how much
//! the filter saturates and not how loud it is.

/// Which of its responses a ladder gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LadderResponse {
    LowPass24,
    LowPass12,
    BandPass,
    HighPass,
    /// The first stage's output, 6 dB an octave, the loop round all four: P / (1 + k P^4).
    LowPass6,
    /// The third's, 18 dB an octave: P^3 / (1 + k P^4). Serum's MG Low 6 and 18 are these.
    LowPass18,
}

/// The least Q, no feedback, and the most, a feedback of 3.9875, short of where the loop would ring
/// on by itself at 4: Serum's MG filters reach 3.986 at full resonance, ringing 60 dB down in 1.2 s
/// at 1 kHz.
pub const LEAST_Q: f32 = 0.25;
pub const MOST_Q: f32 = 400.0;

/// The least drive; below it, the division that undoes it would lift noise.
pub const LEAST_DRIVE: f32 = 0.01;

/// tanh(x), as Surge's sst-basic-blocks has it, with x held within 5 either way: the same continued
/// fraction as its tan, within 1.01e-4 of tanh, the most at the hold, where it gives 1.00001.
#[inline(always)]
pub fn fast_tanh(x: f32) -> f32 {
    let x = x.clamp(-5.0, 5.0);
    let x2 = x * x;
    x * (135_135.0 + x2 * (17_325.0 + x2 * (378.0 + x2)))
        / (135_135.0 + x2 * (62_370.0 + x2 * (3_150.0 + x2 * 28.0)))
}

/// One channel of the ladder: its four stages' state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ladder {
    s: [f32; 4],
}

impl Ladder {
    pub const fn new() -> Self {
        Self { s: [0.0; 4] }
    }

    /// Filters `input` into `output`, a sample at a time, with the cutoff in hertz times `scale`,
    /// the Q, and the drive as they are at each sample. `period` is one over the sample rate.
    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    pub fn run(
        &mut self,
        response: LadderResponse,
        input: &[f32],
        cutoff: &[f32],
        scale: f32,
        q: &[f32],
        drive: &[f32],
        period: f32,
        output: &mut [f32],
    ) {
        let [mut s1, mut s2, mut s3, mut s4] = self.s;
        let samples = input.iter().zip(cutoff).zip(q).zip(drive).zip(output.iter_mut());
        for ((((&x, &hertz), &q), &drive), out) in samples {
            // G = g / (1 + g) with g = n / d, Surge's tan: n / (n + d), in one division.
            let along = (hertz * scale * period).clamp(0.0, 0.499);
            let a = std::f32::consts::PI * along;
            let a2 = a * a;
            let n = a * (-135_135.0 + a2 * (17_325.0 + a2 * (-378.0 + a2)));
            let d = -135_135.0 + a2 * (62_370.0 + a2 * (-3_150.0 + a2 * 28.0));
            let big_g = n / (n + d);
            let q = q.clamp(LEAST_Q, MOST_Q);
            let k = (4.0 * q - 1.0) / (q + 1.0);
            let drive = drive.max(LEAST_DRIVE);
            let g2 = big_g * big_g;
            let known = (1.0 - big_g) * (g2 * big_g * s1 + g2 * s2 + big_g * s3 + s4);
            let u = fast_tanh((drive * x - k * known) / (1.0 + k * g2 * g2));
            // Each stage: v = G (in - s), y = v + s, s = y + v.
            let stage = |s: &mut f32, into: f32| {
                let v = big_g * (into - *s);
                let y = v + *s;
                *s = y + v;
                y
            };
            let y1 = stage(&mut s1, u);
            let y2 = stage(&mut s2, y1);
            let y3 = stage(&mut s3, y2);
            let y4 = stage(&mut s4, y3);
            let mixed = match response {
                LadderResponse::LowPass24 => y4,
                LadderResponse::LowPass12 => y2,
                LadderResponse::BandPass => 2.0 * (y2 - 2.0 * y3 + y4),
                LadderResponse::HighPass => u - 4.0 * y1 + 6.0 * y2 - 4.0 * y3 + y4,
                LadderResponse::LowPass6 => y1,
                LadderResponse::LowPass18 => y3,
            };
            *out = mixed * (1.0 + k) / drive;
        }
        self.s = [s1, s2, s3, s4];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_tanh_is_tanh_to_about_a_ten_thousandth() {
        for n in -800..=800 {
            let x = n as f64 / 100.0;
            let error = (f64::from(fast_tanh(x as f32)) - x.tanh()).abs();
            assert!(error < 1.01e-4, "at {x}, {error}");
        }
    }

    /// The linear response at w, in units of the cutoff: |(1 + k) M(P) / (1 + k P^4)|.
    fn analog(response: LadderResponse, w: f64, q: f64) -> f64 {
        #[derive(Clone, Copy)]
        struct C(f64, f64);
        let mul = |a: C, b: C| C(a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0);
        let div = |a: C, b: C| {
            let m = b.0 * b.0 + b.1 * b.1;
            C((a.0 * b.0 + a.1 * b.1) / m, (a.1 * b.0 - a.0 * b.1) / m)
        };
        let add = |a: C, b: C| C(a.0 + b.0, a.1 + b.1);
        let scale = |a: C, x: f64| C(a.0 * x, a.1 * x);
        let k = (4.0 * q - 1.0) / (q + 1.0);
        let p = div(C(1.0, 0.0), C(1.0, w));
        let p2 = mul(p, p);
        let p3 = mul(p2, p);
        let p4 = mul(p2, p2);
        let one_less = add(C(1.0, 0.0), scale(p, -1.0));
        let m = match response {
            LadderResponse::LowPass24 => p4,
            LadderResponse::LowPass12 => p2,
            LadderResponse::BandPass => scale(add(add(p2, scale(p3, -2.0)), p4), 2.0),
            LadderResponse::HighPass => mul(mul(one_less, one_less), mul(one_less, one_less)),
            LadderResponse::LowPass6 => p,
            LadderResponse::LowPass18 => p3,
        };
        let h = scale(div(m, add(C(1.0, 0.0), scale(p4, k))), 1.0 + k);
        (h.0 * h.0 + h.1 * h.1).sqrt()
    }

    #[test]
    fn a_quiet_signal_has_the_linear_response_at_the_warped_frequency() {
        let rate = 48_000.0f64;
        let responses = [
            LadderResponse::LowPass24,
            LadderResponse::LowPass12,
            LadderResponse::BandPass,
            LadderResponse::HighPass,
            LadderResponse::LowPass6,
            LadderResponse::LowPass18,
        ];
        for response in responses {
            for (cutoff, q) in [(1000.0f32, 0.25f32), (1000.0, 0.7071), (400.0, 4.0), (6000.0, 2.0)] {
                for frequency in [60.0f64, 400.0, 1000.0, 2500.0, 11_000.0] {
                    let samples = 48_000;
                    // A thousandth of full scale: the tanh is linear there to a millionth.
                    let input: Vec<f32> = (0..samples)
                        .map(|n| 1e-3 * (2.0 * std::f64::consts::PI * frequency * n as f64 / rate).sin() as f32)
                        .collect();
                    let mut output = vec![0.0; samples];
                    Ladder::new().run(
                        response,
                        &input,
                        &vec![cutoff; samples],
                        1.0,
                        &vec![q; samples],
                        &vec![1.0; samples],
                        (1.0 / rate) as f32,
                        &mut output,
                    );
                    let tail = &output[samples / 2..];
                    let level = 1e3
                        * (tail.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>() / tail.len() as f64
                            * 2.0)
                            .sqrt();
                    let w = (std::f64::consts::PI * frequency / rate).tan()
                        / (std::f64::consts::PI * f64::from(cutoff) / rate).tan();
                    let expected = analog(response, w, f64::from(q));
                    let db = |x: f64| 20.0 * x.max(1e-9).log10();
                    if expected > 1e-3 {
                        assert!(
                            (db(level) - db(expected)).abs() < 0.05,
                            "{response:?} at {cutoff} Hz, Q {q}: {frequency} Hz is {:.3} dB, not {:.3}",
                            db(level),
                            db(expected)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_gain_at_the_cutoff_is_the_q() {
        for q in [0.5, 1.0, 2.0, 8.0] {
            let gain = analog(LadderResponse::LowPass24, 1.0, q);
            assert!((gain / q - 1.0).abs() < 1e-9, "Q {q}, gain {gain}");
            assert!((analog(LadderResponse::LowPass24, 1e-6, q) - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn a_loud_signal_at_the_most_resonance_and_a_swept_cutoff_stays_bounded() {
        let samples = 48_000;
        let input: Vec<f32> = (0..samples).map(|n| if (n / 50) % 2 == 0 { 4.0 } else { -4.0 }).collect();
        let cutoff: Vec<f32> = (0..samples).map(|n| 10_000.0 * (1.0 + (n as f32 * 0.21).sin())).collect();
        let drive: Vec<f32> = (0..samples).map(|n| 1.0 + 9.0 * ((n % 1000) as f32 / 1000.0)).collect();
        let mut output = vec![0.0; samples];
        Ladder::new().run(
            LadderResponse::LowPass24,
            &input,
            &cutoff,
            1.0,
            &vec![MOST_Q; samples],
            &drive,
            1.0 / 48_000.0,
            &mut output,
        );
        // The stages cannot pass the tanh's 1 by more than their own ringing; the output is that
        // times 1 + k over the drive.
        assert!(output.iter().all(|s| s.is_finite() && s.abs() < 50.0));
    }
}
