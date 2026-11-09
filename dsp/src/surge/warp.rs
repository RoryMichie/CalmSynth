//! Surge XT's cutoff warp and resonance warp filters, Jatin Chowdhury's, ported from sst-filters
//! CutoffWarp.h and ResonanceWarp.h (GPL-3.0-or-later; CREDITS.md, section 1): one to four
//! biquads of the Audio EQ Cookbook in a row, each a transposed direct form II with a saturator in
//! it. In the cutoff warp the saturator is on the feedback, so loud sound moves the poles and the
//! cutoff with them (Jatin's "nonlinear feedback"); in the resonance warp it is on the two states,
//! so loud sound eats the resonance (his "nonlinear biquad").
//!
//! With q = 18 resonance^3 + 0.1, w = 2 pi f / rate (f held from 5 Hz to 0.3 of the rate),
//! alpha = sin w / 2q, and the cookbook's b0, b1, b2 for the response (a1, a2 shared, all over a0
//! = 1 + alpha), each stage is
//!
//! ```text
//! cutoff warp:     out = z1 + b0 x;  n = sat(out)
//!                  z1 = z2 + b1 x - a1 n;  z2 = b2 x - a2 n;  y = makeup * out
//! resonance warp:  out = z1 + b0 x
//!                  z1 = sat(z2 + b1 x - a1 out);  z2 = sat(b2 x - a2 out);  y = out
//! ```
//!
//! sat being Surge's rational tanh (held at |x| = 5), its soft clip x - 4/27 x^3 (held at
//! |x| = 1.5), or, in the cutoff warp, OJD (linear from -0.3 to 0.9, bent to -1 and 1 by
//! parabolas). The cutoff warp's low and high passes have a makeup gain, applied at every stage:
//! a table of Surge's per subtype (tuned by ear) over (2f / rate)^0.1, or (1 - 2f / rate)^0.1 for
//! the high pass, and for OJD 1 / sqrt(max(resonance, 0.1 or 0.35)) more; its other responses
//! have none. Surge's coefficients take their sine and cosine by its rational approximations
//! (filter_unit), and the units advance their coefficients after each sample.
//!
//! Where it differs from Surge: each lane alone, the cutoff in hertz.
//!
//! Tested here: each response, quietly so the saturators are straight, against the cookbook's
//! design (raised to the stages, with the makeup) at DC, the cutoff, and an octave past it;
//! resonance raising the peak as q says; loud sound bending each as its saturator does.

use super::filter_unit::{
    COEFFICIENTS, Coefficients, Controls, Unit, fast_cos, fast_sin, fast_tanh_clamped, soft_clip,
};

/// Which of the two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warp {
    Cutoff,
    Resonance,
}

/// The responses, in the order of Surge's types: lp, hp, n, bp, ap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarpResponse {
    LowPass,
    HighPass,
    Notch,
    BandPass,
    AllPass,
}

/// The saturators, Surge's subtype divided by 4: the resonance warp has the first two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saturator {
    Tanh,
    SoftClip,
    Ojd,
}

/// A warp filter: which, its response, its stages (1 to 4), and its saturator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WarpSetup {
    pub warp: Warp,
    pub response: WarpResponse,
    pub stages: usize,
    pub saturator: Saturator,
}

impl WarpSetup {
    /// Surge's subtype: the stages less one, and the saturator times 4.
    pub fn subtype(&self) -> usize {
        let saturator = match (self.warp, self.saturator) {
            (_, Saturator::Tanh) => 0,
            (_, Saturator::SoftClip) => 1,
            (Warp::Cutoff, Saturator::Ojd) => 2,
            (Warp::Resonance, Saturator::Ojd) => 1,
        };
        saturator * 4 + self.stages.clamp(1, 4) - 1
    }
}

const A1: usize = 0;
const A2: usize = 1;
const B0: usize = 2;
const B1: usize = 3;
const B2: usize = 4;
const MAKEUP: usize = 5;

/// Surge's low and high pass makeups by subtype, "tweaked by hand and ear".
const NORMS: [f32; 12] = [
    1.53273, 1.33407, 1.08197, 0.958219, 1.27374, 0.932342, 0.761765, 0.665462, 0.776856, 0.597575, 0.496207, 0.471714,
];

/// The OJD pedal's shaper, as Surge's `ojd_waveshaper_ps` has it.
#[inline]
pub fn ojd(x: f32) -> f32 {
    if x <= -1.7 {
        -1.0
    } else if x < -0.3 {
        let low = x + 0.3;
        low + low * low / (4.0 * (1.0 - 0.3)) - 0.3
    } else if x <= 0.9 {
        x
    } else if x < 1.1 {
        let high = x - 0.9;
        high - high * high / (4.0 * (1.0 - 0.9)) + 0.9
    } else {
        1.0
    }
}

/// A warp filter's state: two for each of up to four stages.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WarpState {
    z: [[f32; 2]; 4],
}

impl Unit for WarpState {
    type Setup = WarpSetup;

    fn coefficients(setup: &WarpSetup, controls: Controls, rate: f32) -> [f32; COEFFICIENTS] {
        let mut c = [0.0f32; COEFFICIENTS];
        let reso = controls.resonance.clamp(0.0, 1.0);
        let q = reso * reso * reso * 18.0 + 0.1;
        let hertz = controls.hertz.clamp(5.0, rate * 0.3);
        let normalised = 2.0 * hertz / rate;
        let wc = std::f32::consts::PI * normalised;
        let (wsin, wcos) = (fast_sin(wc), fast_cos(wc));
        let alpha = wsin / (2.0 * q);
        let a0r = 1.0 / (1.0 + alpha);
        c[A1] = -2.0 * wcos * a0r;
        c[A2] = (1.0 - alpha) * a0r;
        c[MAKEUP] = 1.0;
        let subtype = setup.subtype();
        let cutoff = setup.warp == Warp::Cutoff;
        let res_makeup = if subtype < 8 {
            1.0
        } else {
            let least = if setup.response == WarpResponse::LowPass { 0.1 } else { 0.35 };
            1.0 / libm::powf(reso.max(least), 0.5)
        };
        match setup.response {
            WarpResponse::LowPass => {
                c[B1] = (1.0 - wcos) * a0r;
                c[B0] = c[B1] * 0.5;
                c[B2] = c[B0];
                if cutoff {
                    c[MAKEUP] = res_makeup * NORMS[subtype] / libm::powf(normalised.max(0.001), 0.1);
                }
            }
            WarpResponse::HighPass => {
                c[B1] = -(1.0 + wcos) * a0r;
                c[B0] = c[B1] * -0.5;
                c[B2] = c[B0];
                if cutoff {
                    c[MAKEUP] = res_makeup * NORMS[subtype] / libm::powf((1.0 - normalised).max(0.001), 0.1);
                }
            }
            WarpResponse::Notch => {
                c[B0] = a0r;
                c[B1] = -2.0 * wcos * a0r;
                c[B2] = c[B0];
            }
            WarpResponse::BandPass => {
                c[B0] = wsin * 0.5 * a0r;
                c[B1] = 0.0;
                c[B2] = -c[B0];
            }
            WarpResponse::AllPass => {
                c[B0] = c[A2];
                c[B1] = c[A1];
                c[B2] = 1.0;
            }
        }
        c
    }

    #[inline]
    fn step(&mut self, setup: &WarpSetup, coefficients: &mut Coefficients, x: f32) -> f32 {
        let c = coefficients.c;
        let mut input = x;
        let stages = setup.stages.clamp(1, 4);
        for z in &mut self.z[..stages] {
            let out = z[0] + c[B0] * input;
            match setup.warp {
                Warp::Cutoff => {
                    let n = match setup.saturator {
                        Saturator::SoftClip => soft_clip(out),
                        Saturator::Ojd => ojd(out),
                        Saturator::Tanh => fast_tanh_clamped(out),
                    };
                    z[0] = z[1] + (c[B1] * input - c[A1] * n);
                    z[1] = c[B2] * input - c[A2] * n;
                    input = out * c[MAKEUP];
                }
                Warp::Resonance => {
                    let z1 = z[1] + (c[B1] * input - c[A1] * out);
                    let z2 = c[B2] * input - c[A2] * out;
                    (z[0], z[1]) = match setup.saturator {
                        Saturator::Tanh => (fast_tanh_clamped(z1), fast_tanh_clamped(z2)),
                        _ => (soft_clip(z1), soft_clip(z2)),
                    };
                    input = out;
                }
            }
        }
        coefficients.advance();
        input
    }
}

#[cfg(test)]
mod tests {
    use super::super::filter_unit::testing::{Complex, RATE, db, gain, s_at};
    use super::*;

    const CUTOFF: f32 = 1000.0;
    const RESPONSES: [WarpResponse; 5] = [
        WarpResponse::LowPass,
        WarpResponse::HighPass,
        WarpResponse::Notch,
        WarpResponse::BandPass,
        WarpResponse::AllPass,
    ];

    fn controls(resonance: f32) -> Controls {
        Controls { hertz: CUTOFF, resonance, extra: 0.0 }
    }

    /// The cookbook's response of one stage at `frequency`, its z^-1 = e^-jw, at the
    /// coefficients the unit makes, times the makeup; raised to the stages.
    fn design(setup: WarpSetup, resonance: f32, frequency: f64) -> f64 {
        let c = WarpState::coefficients(&setup, controls(resonance), RATE).map(f64::from);
        let w = std::f64::consts::TAU * frequency / f64::from(RATE);
        let z1 = Complex(w.cos(), -w.sin());
        let z2 = z1 * z1;
        let one = Complex(1.0, 0.0);
        let h = (one * c[B0] + z1 * c[B1] + z2 * c[B2]) / (one + z1 * c[A1] + z2 * c[A2]);
        let makeup = if setup.warp == Warp::Cutoff { c[MAKEUP] } else { 1.0 };
        (h.abs() * makeup).powi(setup.stages as i32)
    }

    #[test]
    fn each_response_quietly_is_the_cookbooks() {
        for warp in [Warp::Cutoff, Warp::Resonance] {
            for response in RESPONSES {
                for stages in [1, 4] {
                    for saturator in [Saturator::Tanh, Saturator::SoftClip] {
                        let setup = WarpSetup { warp, response, stages, saturator };
                        for f in [20.0, 1000.0, 2000.0] {
                            let measured = gain::<WarpState>(setup, controls(0.3), f, 1e-3);
                            let designed = design(setup, 0.3, f);
                            let close =
                                (db(measured) - db(designed)).abs() < 0.3 || (designed < 1e-4 && measured < 3e-4);
                            assert!(close, "{setup:?} at {f}: {} against {}", db(measured), db(designed));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_cookbook_design_is_what_its_responses_should_be() {
        // Without the makeup the low pass is 1 at DC and q at the cutoff; the notch nothing at the
        // cutoff; the band pass q at the cutoff (the cookbook's band pass of constant skirt gain);
        // the allpass 1 everywhere. At the cutoff the bilinear transform's warping is undone.
        let setup = |response| WarpSetup { warp: Warp::Resonance, response, stages: 1, saturator: Saturator::Tanh };
        let q = 18.0 * 0.5f64.powi(3) + 0.1;
        assert!((design(setup(WarpResponse::LowPass), 0.5, 1.0) - 1.0).abs() < 1e-3);
        assert!((design(setup(WarpResponse::LowPass), 0.5, 1000.0) / q - 1.0).abs() < 0.01);
        assert!(design(setup(WarpResponse::Notch), 0.5, 1000.0) < 0.01);
        assert!((design(setup(WarpResponse::BandPass), 0.5, 1000.0) / q - 1.0).abs() < 0.01);
        for f in [20.0, 1000.0, 2000.0] {
            assert!((design(setup(WarpResponse::AllPass), 0.5, f) - 1.0).abs() < 0.01);
        }
        // Without resonance q is 0.1, heavily damped: an octave past the cutoff one stage is
        // 1 / |(1 - 4) + 2j / 0.1| down, 26 dB, and four stages four times that.
        let at = |stages| db(design(WarpSetup { stages, ..setup(WarpResponse::LowPass) }, 0.0, 2000.0));
        assert!((at(1) + 26.1).abs() < 0.3, "{}", at(1));
        assert!((at(4) - 4.0 * at(1)).abs() < 0.01);
        let _ = s_at;
    }

    #[test]
    fn resonance_raises_the_peak() {
        for warp in [Warp::Cutoff, Warp::Resonance] {
            let setup = WarpSetup { warp, response: WarpResponse::BandPass, stages: 1, saturator: Saturator::Tanh };
            // The band pass's skirts stay where they are and its peak is q, 18 r^3 + 0.1.
            let peak = |resonance| gain::<WarpState>(setup, controls(resonance), 1000.0, 1e-3);
            assert!((peak(0.8) / (18.0 * 0.512 + 0.1) - 1.0).abs() < 0.05, "{warp:?} {}", peak(0.8));
            let lp = WarpSetup { response: WarpResponse::LowPass, ..setup };
            let peak = |resonance| gain::<WarpState>(lp, controls(resonance), 1000.0, 1e-3);
            assert!(peak(0.8) > peak(0.2) * 4.0, "{warp:?}");
        }
    }

    #[test]
    fn loud_sound_bends_each_as_its_saturator_does() {
        // The resonance warp's saturated states eat the resonance: a loud sine at the cutoff of a
        // resonant low pass is far quieter, against itself, than a quiet one.
        let setup =
            WarpSetup { warp: Warp::Resonance, response: WarpResponse::LowPass, stages: 1, saturator: Saturator::Tanh };
        let quiet = gain::<WarpState>(setup, controls(0.8), 1000.0, 1e-3);
        let loud = gain::<WarpState>(setup, controls(0.8), 1000.0, 1.0);
        assert!(loud < quiet * 0.5, "{loud} {quiet}");
        // Every saturator stays bounded however loud.
        for saturator in [Saturator::Tanh, Saturator::SoftClip, Saturator::Ojd] {
            for warp in [Warp::Cutoff, Warp::Resonance] {
                let setup = WarpSetup { warp, response: WarpResponse::LowPass, stages: 4, saturator };
                let g = gain::<WarpState>(setup, controls(1.0), 1000.0, 10.0);
                assert!(g.is_finite() && g < 100.0, "{setup:?} {g}");
            }
        }
    }

    #[test]
    fn ojd_is_straight_in_the_middle_and_flat_at_the_ends() {
        assert_eq!(ojd(0.5), 0.5);
        assert_eq!(ojd(-2.0), -1.0);
        assert_eq!(ojd(2.0), 1.0);
        assert!((ojd(1.1) - 1.0).abs() < 1e-6);
        assert!((ojd(-1.7) + 1.0).abs() < 1e-6);
    }
}
