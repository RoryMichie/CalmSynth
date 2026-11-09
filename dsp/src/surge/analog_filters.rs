//! Surge XT's K35 and diode ladder filters as its scene runs them, ported from sst-filters'
//! K35Filter.h and DiodeLadder.h (GPL-3.0-or-later; CREDITS.md, section 1), which adapted them
//! from TheWaveWarden's Odin 2: the Korg 35 of the MS-20, low or high pass, and the diode ladder of
//! the TB-303. Each is a filter_unit.rs [`Unit`]: its coefficients made once a block of 64 samples
//! at twice the host's rate and slid across it, every coefficient a step along before each sample's
//! arithmetic, as Surge's `processCoeffs` has it.
//!
//! CalmSynth had ported both before (crate::analog, the korg 35 and diode ladder modules), in its
//! own fashion: at the host's rate, the cutoff worked out every sample, no smoothing. Surge's filter
//! block wants Surge's, so these are its again, line for line:
//!
//! ```text
//! K35, a block:   f = cutoff held from 5 Hz to 0.3 of the rate
//!                 g = fasttan(pi f / rate), G = g / (1 + g), k = 1.96 reso held from 0.01
//!                 low pass:  lb = (k - k G) / (1 + g), hb = -1 / (1 + g)
//!                 high pass: lb = 1 / (1 + g),         hb = -G / (1 + g)
//!                 alpha = 1 / (1 - k G + k G^2)
//! a sample (low): y1 = lpf(x); u = alpha (y1 + lb z2 + hb zh), blended with tanh(sat u)
//!                 y = k lpf2(u); hpf(y) for zh; out y / k
//! ```
//!
//! Its saturation is the subtype: none, mild, moderate, heavy, extreme, 0 to 4, the tanh blended
//! in as the saturation rises to 1 and driven harder past it. The diode ladder is four one-poles
//! coupled through each other's feedback, taken after the first to the fourth stage for 6 to
//! 24 dB an octave (scaled by 0.125, 0.3, 0.6, 1.2), its resonance k = 16 reso, the input raised
//! by 1 + 0.3 k against the passband's fall.
//!
//! Where they differ from Surge: each lane alone; the cutoff comes in hertz, not as a note, and
//! the tuning is not consulted; the diode ladder's reciprocals are divisions, where Surge takes
//! the processor's twelve-bit estimate (rcp_ps). The K35's continuous subtype (its saturation an
//! extra control) is not offered, as Surge's filter menu does not offer it.
//!
//! Tested below: the K35 low pass passes its bass and falls past the cutoff, the high pass the
//! other way, resonance raising the peak; the diode ladder falling faster for each stage and
//! ringing with resonance; all bounded at full resonance.

use super::filter_unit::{COEFFICIENTS, Coefficients, Controls, Unit, fast_tan, fast_tanh_clamped};

/// A K35: low or high pass, and the saturation, Surge's `fut_k35_saturations` of its subtype.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct K35Setup {
    pub low_pass: bool,
    pub saturation: f32,
}

impl K35Setup {
    /// The K35 of Surge's subtype, 0 (no saturation) to 4 (extreme).
    pub fn of_subtype(low_pass: bool, subtype: usize) -> Self {
        Self { low_pass, saturation: subtype.min(4) as f32 }
    }
}

const K35_G: usize = 0;
const K35_LB: usize = 1;
const K35_HB: usize = 2;
const K35_K: usize = 3;
const K35_ALPHA: usize = 4;
const K35_SATURATION: usize = 5;
const K35_BLEND: usize = 6;
const K35_BLEND_INV: usize = 7;

/// The K35's three one-poles' memories: the first low pass, the first high pass, and the second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct K35State {
    lz: f32,
    hz: f32,
    z2: f32,
}

/// Odin's one-pole low pass of zero-delay feedback, (x - z) G + z, advancing `z`.
#[inline(always)]
fn lpf(g: f32, x: f32, z: &mut f32) -> f32 {
    let v = (x - *z) * g;
    let out = v + *z;
    *z = v + out;
    out
}

#[inline(always)]
fn hpf(g: f32, x: f32, z: &mut f32) -> f32 {
    x - lpf(g, x, z)
}

/// Surge's `fasttan` of the cutoff's half angle, as its K35 and diode ladder both work out g.
fn prewarped(hertz: f32, rate: f32) -> f32 {
    let rate_inv = 1.0 / rate;
    let wd = hertz.clamp(5.0, rate * 0.3) * 2.0 * std::f32::consts::PI;
    let wa = (2.0 * rate) * fast_tan(wd * rate_inv * 0.5);
    wa * rate_inv * 0.5
}

impl Unit for K35State {
    type Setup = K35Setup;

    fn coefficients(setup: &K35Setup, controls: Controls, rate: f32) -> [f32; COEFFICIENTS] {
        let mut c = [0.0f32; COEFFICIENTS];
        let g = prewarped(controls.hertz, rate);
        let gp1 = 1.0 + g;
        let big_g = g / gp1;
        let k = controls.resonance * 1.96;
        let mk = if k > 1.96 {
            1.96
        } else if k < 0.01 {
            0.01
        } else {
            k
        };
        c[K35_G] = big_g;
        if setup.low_pass {
            c[K35_LB] = (mk - mk * big_g) / gp1;
            c[K35_HB] = -1.0 / gp1;
        } else {
            c[K35_LB] = 1.0 / gp1;
            c[K35_HB] = -big_g / gp1;
        }
        c[K35_K] = mk;
        c[K35_ALPHA] = 1.0 / (1.0 - mk * big_g + mk * big_g * big_g);
        c[K35_SATURATION] = setup.saturation;
        c[K35_BLEND] = setup.saturation.min(1.0);
        c[K35_BLEND_INV] = 1.0 - c[K35_BLEND];
        c
    }

    #[inline]
    fn step(&mut self, setup: &K35Setup, coefficients: &mut Coefficients, x: f32) -> f32 {
        coefficients.advance();
        let c = &coefficients.c;
        let g = c[K35_G];
        if setup.low_pass {
            let y1 = lpf(g, x, &mut self.lz);
            let s35 = c[K35_LB] * self.z2 + c[K35_HB] * self.hz;
            let u_clean = c[K35_ALPHA] * (y1 + s35);
            let u_driven = fast_tanh_clamped(u_clean * c[K35_SATURATION]);
            let u = u_clean * c[K35_BLEND_INV] + u_driven * c[K35_BLEND];
            let y = c[K35_K] * lpf(g, u, &mut self.z2);
            hpf(g, y, &mut self.hz);
            y / c[K35_K]
        } else {
            let y1 = hpf(g, x, &mut self.hz);
            let s35 = c[K35_HB] * self.z2 + c[K35_LB] * self.lz;
            let u = c[K35_ALPHA] * (y1 + s35);
            let y_clean = c[K35_K] * u;
            let y_driven = fast_tanh_clamped(y_clean * c[K35_SATURATION]);
            let y = y_clean * c[K35_BLEND_INV] + y_driven * c[K35_BLEND];
            let through = hpf(g, y, &mut self.z2);
            lpf(g, through, &mut self.lz);
            y / c[K35_K]
        }
    }
}

/// A diode ladder: the stage it is heard after, 1 to 4, Surge's subtype plus one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiodeSetup {
    pub poles: usize,
}

const DLF_ALPHA: usize = 0;
const DLF_GAMMA: usize = 1;
const DLF_G: usize = 2;
const DLF_G4: usize = 3;
const DLF_G3: usize = 4;
const DLF_G2: usize = 5;
const DLF_G1: usize = 6;
const DLF_KM: usize = 7;

/// The ladder's four one-poles' memories, and the feedback into the first three as it was the
/// sample before.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DiodeState {
    z: [f32; 4],
    feedback3: f32,
    feedback2: f32,
    feedback1: f32,
}

/// (feedback delta + z) beta.
#[inline(always)]
fn fo(beta: f32, delta: f32, feedback: f32, z: f32) -> f32 {
    (feedback * delta + z) * beta
}

/// One stage: input gamma + feedback + epsilon feedback_output, through a one-pole.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn stage(
    input: f32,
    alpha: f32,
    gamma: f32,
    epsilon: f32,
    ma0: f32,
    feedback: f32,
    feedback_output: f32,
    z: &mut f32,
) -> f32 {
    let i = (input * gamma + feedback) + epsilon * feedback_output;
    let v = (ma0 * i - *z) * alpha;
    let out = v + *z;
    *z = v + out;
    out
}

impl Unit for DiodeState {
    type Setup = DiodeSetup;

    fn coefficients(_: &DiodeSetup, controls: Controls, rate: f32) -> [f32; COEFFICIENTS] {
        let g = prewarped(controls.hertz, rate);
        let g4 = 0.5 * g / (1.0 + g);
        let g3 = 0.5 * g / (1.0 + g - 0.5 * g * g4);
        let g2 = 0.5 * g / (1.0 + g - 0.5 * g * g3);
        let g1 = g / (1.0 + g - g * g2);
        let gamma = g4 * g3 * g2 * g1;
        let big_g = g / (1.0 + g);
        let k = controls.resonance * 16.0;
        let km = if k > 16.0 {
            16.0
        } else if k < 0.0 {
            0.0
        } else {
            k
        };
        let mut c = [0.0f32; COEFFICIENTS];
        c[DLF_ALPHA] = big_g;
        c[DLF_GAMMA] = gamma;
        c[DLF_G] = g;
        c[DLF_G4] = g4;
        c[DLF_G3] = g3;
        c[DLF_G2] = g2;
        c[DLF_G1] = g1;
        c[DLF_KM] = km;
        c
    }

    #[inline]
    fn step(&mut self, setup: &DiodeSetup, coefficients: &mut Coefficients, input: f32) -> f32 {
        coefficients.advance();
        let c = &coefficients.c;
        let sg3 = c[DLF_G4];
        let sg2 = sg3 * c[DLF_G3];
        let sg1 = sg2 * c[DLF_G2];
        let g = c[DLF_G];
        let gp1 = g + 1.0;
        let hg = c[DLF_G] * 0.5;
        let beta1 = 1.0 / (gp1 - g * c[DLF_G2]);
        let beta2 = 1.0 / (gp1 - hg * c[DLF_G3]);
        let beta3 = 1.0 / (gp1 - hg * c[DLF_G4]);
        let beta4 = 1.0 / gp1;
        let gamma1 = c[DLF_G1] * c[DLF_G2] + 1.0;
        let gamma2 = c[DLF_G2] * c[DLF_G3] + 1.0;
        let gamma3 = c[DLF_G3] * c[DLF_G4] + 1.0;
        let [z1, z2, z3, z4] = self.z;
        let feedback3 = fo(beta4, 0.0, 0.0, z4);
        let feedback2 = fo(beta3, hg, self.feedback3, z3);
        let feedback1 = fo(beta2, hg, self.feedback2, z2);
        let sigma = sg1 * fo(beta1, g, feedback1, z1)
            + sg2 * fo(beta2, hg, feedback2, z2)
            + sg3 * fo(beta3, hg, feedback3, z3)
            + fo(beta4, 0.0, 0.0, z4);
        self.feedback3 = feedback3;
        self.feedback2 = feedback2;
        self.feedback1 = feedback1;
        let km = c[DLF_KM];
        let comp = (0.3 * km + 1.0) * input;
        let u = (comp - km * sigma) / (km * c[DLF_GAMMA] + 1.0);
        let alpha = c[DLF_ALPHA];
        let mut z = self.z;
        let fo1 = fo(beta1, g, feedback1, z[0]);
        let r1 = stage(u, alpha, gamma1, c[DLF_G2], 1.0, feedback1, fo1, &mut z[0]);
        let fo2 = fo(beta2, hg, feedback2, z[1]);
        let r2 = stage(r1, alpha, gamma2, c[DLF_G3], 0.5, feedback2, fo2, &mut z[1]);
        let fo3 = fo(beta3, hg, feedback3, z[2]);
        let r3 = stage(r2, alpha, gamma3, c[DLF_G4], 0.5, feedback3, fo3, &mut z[2]);
        let fo4 = fo(beta4, 0.0, 0.0, z[3]);
        let r4 = stage(r3, alpha, 1.0, 0.0, 0.5, 0.0, fo4, &mut z[3]);
        self.z = z;
        match setup.poles {
            1 => r1 * 0.125,
            2 => r2 * 0.3,
            3 => r3 * 0.6,
            _ => r4 * 1.2,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surge::filter_unit::testing::{RATE, db, gain};

    fn controls(hertz: f32, resonance: f32) -> Controls {
        Controls { hertz, resonance, extra: 0.0 }
    }

    #[test]
    fn the_k35_low_pass_passes_its_bass_and_the_high_pass_its_treble() {
        let low = K35Setup::of_subtype(true, 0);
        let high = K35Setup::of_subtype(false, 0);
        let at = |setup, f| db(gain::<K35State>(setup, controls(1000.0, 0.0), f, 0.1));
        assert!(at(low, 100.0).abs() < 1.0, "{}", at(low, 100.0));
        // Two poles: 12 dB an octave, so well past 30 dB three octaves up.
        assert!(at(low, 8000.0) < -30.0, "{}", at(low, 8000.0));
        assert!(at(high, 16_000.0).abs() < 1.5, "{}", at(high, 16_000.0));
        assert!(at(high, 100.0) < -15.0, "{}", at(high, 100.0));
    }

    #[test]
    fn the_k35_rings_at_its_cutoff_with_resonance() {
        let low = K35Setup::of_subtype(true, 0);
        let peak = |r| db(gain::<K35State>(low, controls(1000.0, r), 1000.0, 0.01));
        assert!(peak(0.9) > peak(0.1) + 6.0, "{} {}", peak(0.9), peak(0.1));
    }

    #[test]
    fn the_k35_saturation_tames_a_loud_sound() {
        let at = |subtype| gain::<K35State>(K35Setup::of_subtype(true, subtype), controls(1000.0, 0.5), 200.0, 4.0);
        assert!(at(4) < 0.7 * at(0), "{} {}", at(4), at(0));
    }

    #[test]
    fn the_diode_ladder_falls_faster_for_each_stage() {
        let at = |poles, f| db(gain::<DiodeState>(DiodeSetup { poles }, controls(500.0, 0.0), f, 0.1));
        let falls: Vec<f64> = (1..=4).map(|poles| at(poles, 100.0) - at(poles, 8000.0)).collect();
        assert!(falls.windows(2).all(|w| w[1] > w[0] + 3.0), "{falls:?}");
        assert!(falls[3] > 60.0, "{falls:?}");
    }

    #[test]
    fn the_diode_ladder_rings_and_stays_bounded() {
        let setup = DiodeSetup { poles: 4 };
        let peak = |r| db(gain::<DiodeState>(setup, controls(1000.0, r), 1000.0, 0.01));
        assert!(peak(0.8) > peak(0.0) + 6.0, "{} {}", peak(0.8), peak(0.0));
        let mut state = DiodeState::default();
        let mut c = Coefficients::default();
        c.from_direct(DiodeState::coefficients(&setup, controls(2000.0, 1.0), RATE));
        let loudest = (0..96_000)
            .map(|k| state.step(&setup, &mut c, if k < 10 { 1.0 } else { 0.0 }).abs())
            .fold(0.0f32, f32::max);
        assert!(loudest.is_finite() && loudest < 10.0, "{loudest}");
    }
}
