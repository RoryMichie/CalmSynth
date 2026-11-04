//! Surge XT's two Moog-style ladders of its own: the legacy ladder (fut_lpmoog), from sst-filters'
//! FilterCoefficientMaker_Impl.h (Coeff_LP4L) and QuadFilterUnit_Impl.h (LPMOOGquad), and the
//! vintage ladder (fut_vintageladder), from VintageLadders.h (GPL-3.0-or-later; CREDITS.md,
//! section 1). Each runs as filter.rs's [`Channel`](super::filter::Channel) runs it: coefficients
//! once a block, eased and stepped along a line each sample, at twice the host's rate.
//!
//! The legacy ladder is four one-pole stages in a row, the first soft-clipped (Surge's softclip8,
//! `x - x^3 / (27 / 4 * 8^2 * 8)` within 12), fed back from the sum of the last stage's output now
//! and a sample before:
//!
//! ```text
//! g  = 1 - e^(-2 pi f / rate), f held to 0.187 of the rate
//! q  = min(2.15 reso, 0.5 / g^4)
//! s0 = clip8(s0 + g (x 3 / (3 - q) - q (s3 + s3') - s0))
//! s1 += g (s0 - s1); s2 += g (s1 - s2); s3 += g (s2 - s3)
//! ```
//!
//! and its subtype picks the stage heard: 6, 12, 18, or 24 dB an octave.
//!
//! The vintage ladder is three models, each with or without compensation of the bass a ladder's
//! resonance takes away (Surge's Type 1, 2, and 3):
//!
//! * type 1, Runge-Kutta: Miller Puckette's model of the ladder's four differential equations,
//!   each stage `y' = k (S(in) - S(y))` with S a cubic saturation within 3, the feedback 4.5 reso,
//!   integrated by fourth-order Runge-Kutta four times a sample, the input given to the first of
//!   the four and zero to the rest; the four outputs are summed by Lanczos weights and scaled by
//!   1.5. Compensation feeds back `y4 - 0.666 x` rather than `y4`.
//! * type 2, Huovilainen (2004): Victor Lazzarini's Csound version, tanh in each stage at a thermal
//!   voltage of 1 / 70, run twice a sample, the output half a sample late for its phase, the
//!   resonance held below 0.9925 and less near the top. Compensation feeds back `y - 0.5 x`.
//! * type 3, Huovilainen (2010): the improved model, each stage's one-pole with a zero at
//!   -0.3, the input driven by 4 into a tanh at 70 and the output scaled back by 1 / 8, its tuning
//!   and resonance by Huovilainen's polynomials in the angle. Compensation feeds back `y - 0.5 x`.
//!
//! Their tanh and exp are Surge's rational approximations (fasttanh clamped to +-5, fastexp), kept
//! because the saturation's shape is the sound. Where they differ from Surge: nothing in the
//! arithmetic but rounding. Surge's main filters do not use its "compensated" scaling of type 1 by
//! 1.994 (that is for its effects), and neither does this.
//!
//! Tested below: the legacy ladder's slopes at each subtype and its gain at DC against the design,
//! its resonance's peak; each vintage type's gain at DC and an octave past its cutoff against what
//! its model gives, its resonance ringing at the cutoff and rising to self-oscillation.

use super::filter::{Design, Lane, Maker};
use super::{NOTE_ZERO_HERTZ, note_to_pitch};

/// Surge's softclip8_ps: `x - (4 / 27 / 8^3) x^3` within 12.
#[inline]
fn softclip8(x: f32) -> f32 {
    let x = x.clamp(-12.0, 12.0);
    x + (-0.000_289_351_85 * x) * (x * x)
}

/// Surge's legacy ladder, its subtype the stage heard: 0 for 6 dB to 3 for 24 dB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LegacyLadder {
    pub subtype: usize,
}

impl Design for LegacyLadder {
    fn make(&self, maker: &mut Maker, freq: f32, reso: f32, rate: f32) {
        let gg = (440.0 * f64::from(note_to_pitch(freq)) * f64::from(1.0 / rate)).clamp(0.0, 0.187);
        let t_b1 = 1.0 - libm::exp(-2.0 * std::f64::consts::PI * gg) as f32;
        let q = (2.15 * reso.clamp(0.0, 1.0)).min(0.5 / (t_b1 * t_b1 * t_b1 * t_b1));
        maker.from_direct([3.0 / (3.0 - q), t_b1, q, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }

    #[inline]
    fn process(&self, lane: &mut Lane, _: &mut [f32], x: f32, _: f32) -> f32 {
        lane.step(&[0, 1, 2]);
        let c = &lane.c;
        let r = &mut lane.r;
        r[0] = softclip8(r[0] + c[1] * ((x * c[0] - c[2] * (r[3] + r[4])) - r[0]));
        r[1] += c[1] * (r[0] - r[1]);
        r[2] += c[1] * (r[1] - r[2]);
        r[4] = r[3];
        r[3] += c[1] * (r[2] - r[3]);
        r[self.subtype.min(3)]
    }
}

/// The vintage ladder's models.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vintage {
    /// Type 1: Runge-Kutta.
    RungeKutta,
    /// Type 2: Huovilainen's 2004 model.
    Huovilainen,
    /// Type 3: Huovilainen's 2010 model.
    Huovilainen2010,
}

/// Surge's vintage ladder: a model, and whether the bass is compensated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VintageLadder {
    pub model: Vintage,
    pub compensated: bool,
}

impl VintageLadder {
    /// The ladder of Surge's subtype, 0 to 5: type 1, type 1 compensated, type 2, ...
    pub fn of_subtype(subtype: usize) -> Self {
        let model = [Vintage::RungeKutta, Vintage::Huovilainen, Vintage::Huovilainen2010][(subtype / 2).min(2)];
        Self { model, compensated: subtype % 2 == 1 }
    }
}

/// Surge's VintageLadder::Common::clampedFrequency: the cutoff in hertz, held from 5 Hz to 0.3 of
/// the rate.
fn clamped_frequency(pitch: f32, rate: f32) -> f32 {
    let freq = note_to_pitch(pitch + 69.0) * NOTE_ZERO_HERTZ as f32;
    freq.clamp(5.0, rate * 0.3)
}

/// Surge's fasttanh, a rational approximation, its input held to +-5.
#[inline]
fn fasttanh(x: f32) -> f32 {
    let x = x.clamp(-5.0, 5.0);
    let x2 = x * x;
    let num = x * (135_135.0 + x2 * (17_325.0 + x2 * (378.0 + x2)));
    let den = 135_135.0 + x2 * (62_370.0 + x2 * (3_150.0 + 28.0 * x2));
    num / den
}

/// Surge's fastexp, a rational approximation good from -6 to 4.
#[inline]
fn fastexp(x: f32) -> f32 {
    let num = 1680.0 + x * (840.0 + x * (180.0 + x * (20.0 + x)));
    let den = 1680.0 + x * (-840.0 + x * (180.0 + x * (-20.0 + x)));
    num / den
}

// Type 1, Runge-Kutta.
const RK_OVERSAMPLE: usize = 4;
const RK_SATURATION: f32 = 3.0;
const RK_SATURATION_INV: f32 = 0.333_333_33;
const RK_COMPENSATION: f32 = 0.666;

#[inline]
fn rk_clip(value: f32) -> f32 {
    let v2 = (value * RK_SATURATION_INV).clamp(-1.0, 1.0);
    RK_SATURATION * (v2 - (1.0 / 3.0) * (v2 * (v2 * v2)))
}

#[inline]
fn rk_derivatives(input: f32, state: &[f32; 4], cutoff: f32, resonance: f32, comp: f32) -> [f32; 4] {
    let s0 = rk_clip(state[0]);
    let s1 = rk_clip(state[1]);
    let s2 = rk_clip(state[2]);
    let start = rk_clip(input - resonance * (state[3] - comp * input));
    [cutoff * (start - s0), cutoff * (s0 - s1), cutoff * (s1 - s2), cutoff * (s2 - rk_clip(state[3]))]
}

fn rk_process(lane: &mut Lane, mut input: f32, rate: f32) -> f32 {
    let inv = 1.0 / rate;
    let step = inv * 0.25;
    let half = 0.5 * inv * 0.25;
    let mut outputs = [0.0f32; RK_OVERSAMPLE];
    let mut state = [lane.r[0], lane.r[1], lane.r[2], lane.r[3]];
    for output in &mut outputs {
        for j in 0..3 {
            lane.c[j] += 0.25 * lane.dc[j];
        }
        let (cutoff, resonance, comp) = (lane.c[0], lane.c[1], lane.c[2]);
        let d1 = rk_derivatives(input, &state, cutoff, resonance, comp);
        let temp: [f32; 4] = std::array::from_fn(|i| state[i] + half * d1[i]);
        let d2 = rk_derivatives(input, &temp, cutoff, resonance, comp);
        let temp: [f32; 4] = std::array::from_fn(|i| state[i] + half * d2[i]);
        let d3 = rk_derivatives(input, &temp, cutoff, resonance, comp);
        let temp: [f32; 4] = std::array::from_fn(|i| state[i] + half * d3[i]);
        let d4 = rk_derivatives(input, &temp, cutoff, resonance, comp);
        for i in 0..4 {
            state[i] += (1.0 / 6.0) * (step * (d1[i] + (2.0 * d2[i] + (2.0 * d3[i] + d4[i]))));
        }
        *output = state[3];
        // Zero stuffing.
        input = 0.0;
    }
    lane.r[..4].copy_from_slice(&state);
    // Surge's Lanczos factors, "only backwards".
    let window = [-0.063_684_4f32, 0.0, 0.573_159_17, 1.0];
    let mut ov = 0.0f32;
    for k in 0..RK_OVERSAMPLE {
        ov += outputs[k] * window[k];
    }
    1.5 * ov
}

// Type 2, Huovilainen 2004: registers 0..4 the stages, 4..7 their tanh, 7..13 the delays.
const H_STAGE: usize = 0;
const H_STAGE_TANH: usize = 4;
const H_DELAY: usize = 7;

fn huov_process(lane: &mut Lane, x: f32) -> f32 {
    let thermal = 1.0f32 / 70.0;
    let mut out = 0.0;
    for _ in 0..2 {
        let (fc, res) = (lane.c[2], lane.c[1]);
        let fr = fc * 0.5;
        let fc2 = fc * fc;
        let fc3 = fc * fc2;
        let fcr = 1.8730 * fc3 + (0.4995 * fc2 + (-0.6490 * fc + 0.9988));
        let acr = -3.9364 * fc2 + (1.8409 * fc + 0.9968);
        let tune = (1.0 - fastexp(-2.0 * std::f32::consts::PI * (fr * fcr))) * 70.0;
        let resquad = 4.0 * (res * acr);
        for k in 0..4 {
            lane.c[k] += 0.5 * lane.dc[k];
        }
        let r = &mut lane.r;
        let input = x - resquad * (r[H_DELAY + 5] - lane.c[3] * x);
        r[H_STAGE] = r[H_DELAY] + tune * (fasttanh(input * thermal) - r[H_STAGE_TANH]);
        r[H_DELAY] = r[H_STAGE];
        for k in 1..4 {
            let input = r[H_STAGE + k - 1];
            r[H_STAGE_TANH + k - 1] = fasttanh(input * thermal);
            let against = if k != 3 { r[H_STAGE_TANH + k] } else { fasttanh(r[H_DELAY + k] * thermal) };
            r[H_STAGE + k] = r[H_DELAY + k] + tune * (r[H_STAGE_TANH + k - 1] - against);
            r[H_DELAY + k] = r[H_STAGE + k];
        }
        // Half a sample's delay, for the phase.
        r[H_DELAY + 5] = 0.5 * (r[H_STAGE + 3] + r[H_DELAY + 4]);
        r[H_DELAY + 4] = r[H_STAGE + 3];
        out = r[H_DELAY + 5];
    }
    out
}

// Type 3, Huovilainen 2010: registers 0..4 the one-poles' inputs, 4..8 their outputs, 9 the
// ladder's output before.
const H10_IN: usize = 0;
const H10_OUT: usize = 4;
const H10_DELAY: usize = 9;

#[inline]
fn h10_nonlin(x: f32) -> f32 {
    70.0 * fasttanh(x * (1.0 / 70.0))
}

#[inline]
fn h10_one_pole(lane: &mut Lane, idx: usize, x: f32) -> f32 {
    let zd = lane.r[H10_IN + idx];
    lane.r[H10_IN + idx] = x;
    let n1 = zd * (0.3 / 1.3) as f32 + x * (1.0 / 1.3) as f32;
    let od = lane.r[H10_OUT + idx];
    let n3 = lane.c[2] * (n1 - od) + od;
    lane.r[H10_OUT + idx] = n3;
    n3
}

fn h10_process(lane: &mut Lane, x: f32) -> f32 {
    let drive = 4.0f32;
    let zm1 = lane.r[H10_DELAY];
    let gaincomp = zm1 + lane.c[3] * (drive * x);
    let fb = lane.c[1] * gaincomp;
    let n1 = h10_nonlin(drive * x - fb);
    let s1 = h10_one_pole(lane, 0, n1);
    let s2 = h10_one_pole(lane, 1, s1);
    let s3 = h10_one_pole(lane, 2, s2);
    let s4 = h10_one_pole(lane, 3, s3);
    lane.r[H10_DELAY] = s4;
    lane.step(&[0, 1, 2, 3]);
    (0.5 / drive) * s4
}

impl Design for VintageLadder {
    fn make(&self, maker: &mut Maker, freq: f32, reso: f32, rate: f32) {
        let inv = 1.0 / rate;
        let mut c = [0.0f32; 8];
        match self.model {
            Vintage::RungeKutta => {
                c[0] = clamped_frequency(freq, rate) * 2.0 * std::f32::consts::PI;
                // "0-10 is value but above 4 or so it's just out of tune self-oscillation".
                c[1] = reso.clamp(0.0, 1.0) * 4.5;
                c[2] = if self.compensated { RK_COMPENSATION } else { 0.0 };
            }
            Vintage::Huovilainen => {
                let cutoff = clamped_frequency(freq, rate);
                c[0] = cutoff;
                // "Purely ear tuned at 48kHz with noise input."
                let co = (cutoff - rate * 0.33333).max(0.0) * 0.1 * inv;
                let trim = if self.compensated { 0.05 } else { 0.0 };
                c[1] = reso.clamp(0.0, 0.9925).clamp(0.0, 0.994 - co - trim);
                c[2] = cutoff * inv;
                c[3] = if self.compensated { 0.5 } else { 0.0 };
            }
            Vintage::Huovilainen2010 => {
                let cutoff = clamped_frequency(freq, rate);
                let omega = 2.0 * std::f64::consts::PI * f64::from(cutoff) * f64::from(inv);
                let ureso = f64::from(reso.clamp(0.0, 1.0));
                c[1] = (4.5 * ureso * (1.0029 + omega * (0.0526 + omega * (-0.0926 + 0.0218 * omega)))) as f32;
                c[2] = (omega * (0.9892 + omega * (-0.4342 + omega * (0.1381 - 0.0202 * omega)))) as f32;
                c[3] = if self.compensated { -0.5 } else { 0.0 };
            }
        }
        maker.from_direct(c);
    }

    #[inline]
    fn process(&self, lane: &mut Lane, _: &mut [f32], x: f32, rate: f32) -> f32 {
        match self.model {
            Vintage::RungeKutta => rk_process(lane, x, rate),
            Vintage::Huovilainen => huov_process(lane, x),
            Vintage::Huovilainen2010 => h10_process(lane, x),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surge::filter::tests::{RATE, db, gain};
    use crate::surge::filter::{Channel, semitones_of};

    /// The legacy ladder: a stage's DC gain is that of the loop, 3 / (3 - q) over 1 + 2 q, and
    /// each subtype falls 6 dB an octave more than the one before, far past the cutoff.
    #[test]
    fn the_legacy_ladder_falls_at_each_subtypes_slope() {
        let cutoff = 400.0;
        for reso in [0.0f32, 0.2] {
            let q = 2.15 * f64::from(reso);
            let dc = 3.0 / (3.0 - q) / (1.0 + 2.0 * q);
            for subtype in 0..4 {
                let ladder = LegacyLadder { subtype };
                let made = gain(ladder, cutoff, reso, 2.0);
                assert!((db(made) - db(dc)).abs() < 0.3, "{subtype} at {reso}: {} vs {}", db(made), db(dc));
            }
        }
        for subtype in 0..4 {
            let ladder = LegacyLadder { subtype };
            let decade = db(gain(ladder, 300.0, 0.0, 12_000.0)) - db(gain(ladder, 300.0, 0.0, 1_200.0));
            let slope = -20.0 * (subtype + 1) as f64;
            assert!((decade - slope).abs() < 3.0, "{subtype}: {decade} dB a decade, not {slope}");
        }
    }

    /// The legacy ladder's resonance peaks near its cutoff, and at the most it rings of itself
    /// without growing past its clip.
    #[test]
    fn the_legacy_ladder_resonates() {
        let ladder = LegacyLadder { subtype: 3 };
        // Its cutoff is its one-poles', and the loop's peak is near where each turns 45 degrees.
        let peak = |reso| (0..40).map(|k| gain(ladder, 1_000.0, reso, 600.0 + 25.0 * k as f64)).fold(0.0, f64::max);
        let rise = db(peak(0.8)) - db(gain(ladder, 1_000.0, 0.8, 20.0));
        assert!(rise > 6.0, "{rise}");
        let mut channel = Channel::new(ladder, RATE);
        let mut most = 0.0f32;
        for k in 0..96_000 {
            let y = channel.next(if k == 0 { 1.0 } else { 0.0 }, 1_000.0, 1.0);
            if k > 48_000 {
                most = most.max(y.abs());
            }
        }
        assert!(most > 0.1 && most < 20.0, "{most}");
    }

    /// Each vintage type passes its bass at the level its model gives and is down by an octave
    /// past its cutoff, with no resonance: types 1 and 2 at unity (Runge-Kutta's four sub-steps
    /// share the input once, then the Lanczos weights' sum by 1.5 gives back 0.566), type 3 at
    /// 1 / 2; 28 dB down an octave past, as four one-poles at the cutoff are. Four poles: 24 dB an octave far past it.
    #[test]
    fn each_vintage_type_passes_its_bass_and_falls_past_its_cutoff() {
        let cutoff = 500.0;
        let expected_dc = [
            (Vintage::RungeKutta, 0.25 * 1.5 * (1.0 - 0.063_684_4 + 0.573_159_17)),
            (Vintage::Huovilainen, 1.0),
            (Vintage::Huovilainen2010, 0.5),
        ];
        for (model, dc) in expected_dc {
            let ladder = VintageLadder { model, compensated: false };
            let made = gain(ladder, cutoff, 0.0, 5.0);
            assert!((db(made) - db(dc)).abs() < 0.5, "{model:?}: DC {} dB, the design {} dB", db(made), db(dc));
            let octave = db(gain(ladder, cutoff, 0.0, 1_000.0)) - db(made);
            // Four poles at the cutoff, each 1 / (1 + 2j) an octave past: 28 dB down.
            assert!((octave + 28.0).abs() < 4.0, "{model:?}: {octave} dB an octave past");
            let far = db(gain(ladder, cutoff, 0.0, 8_000.0)) - db(gain(ladder, cutoff, 0.0, 4_000.0));
            assert!((far + 24.0).abs() < 3.0, "{model:?}: {far} dB an octave far past");
        }
    }

    /// Resonance rings at the cutoff and takes away bass; compensated, less bass is taken; at the
    /// most each type sings of itself.
    #[test]
    fn each_vintage_type_resonates_and_compensation_keeps_the_bass() {
        let cutoff = 440.0 * libm::exp2f(semitones_of(800.0).round() / 12.0);
        for model in [Vintage::RungeKutta, Vintage::Huovilainen, Vintage::Huovilainen2010] {
            let plain = VintageLadder { model, compensated: false };
            let compensated = VintageLadder { model, compensated: true };
            let at = |l, reso| gain(l, cutoff, reso, f64::from(cutoff));
            let bass = |l, reso| gain(l, cutoff, reso, 20.0);
            assert!(db(at(plain, 0.8)) - db(at(plain, 0.0)) > 6.0, "{model:?}");
            assert!(bass(plain, 0.8) < bass(plain, 0.0) * 0.8, "{model:?}");
            assert!(bass(compensated, 0.8) > bass(plain, 0.8) * 1.3, "{model:?}");
            let mut channel = Channel::new(plain, RATE);
            let mut most = 0.0f32;
            for k in 0..96_000 {
                let y = channel.next(if k == 0 { 0.1 } else { 0.0 }, cutoff, 1.0);
                assert!(y.is_finite());
                if k > 48_000 {
                    most = most.max(y.abs());
                }
            }
            // Type 2 holds its resonance below 0.9925, so it rings long but dies.
            assert!(most > if model == Vintage::Huovilainen { 1e-6 } else { 0.05 }, "{model:?}: {most}");
        }
    }
}
