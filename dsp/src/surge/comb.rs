//! Surge XT's comb filters (fut_comb_pos, fut_comb_neg) and its sample and hold (fut_SNH), ported
//! from sst-filters' FilterCoefficientMaker_Impl.h (Coeff_COMB, Coeff_SNH) and
//! QuadFilterUnit_Impl.h (COMBquad_SSE2, SNHquad) (GPL-3.0-or-later; CREDITS.md, section 1). Each
//! runs as filter.rs's [`Channel`](super::filter::Channel) runs it, at twice the host's rate, its
//! coefficients once a block, eased and stepped along a line each sample.
//!
//! The comb is a delay line of 4096 samples (Surge's MAX_FB_COMB, 2048 times its comb extension of
//! 2), read between samples by Surge's 12-tap windowed sinc (tables.rs) a period of the cutoff
//! back, fed back into itself at the resonance, positive or negative, through Surge's soft clip
//! (`x - 4 x^3 / 27` within 1.5); heard as the read mixed with the input, half and half or the read
//! alone:
//!
//! ```text
//! delay = rate / f, held from 12 to 4096 - 12 samples
//! read  = sinc(line, now - delay)
//! line  = softclip(x + fb read)            fb = +-reso, held to 0 to 1
//! y     = (1 - mix) read + mix x           mix = 0.5 for 50% wet, 0 for 100% wet
//! ```
//!
//! The delay is rounded to 256ths of a sample, as Surge rounds it. Surge patches saved before its
//! release 1.8 tune the comb six samples short (their period less the sinc's half-length); that
//! is offered as `legacy_tuning`.
//!
//! The sample and hold counts up by f / rate each sample and, each time the count passes 0, takes
//! the input less the resonance times what it holds, soft-clipped, and holds that:
//!
//! ```text
//! count += f / rate
//! if count > 0: held = softclip(x - reso held); count -= 1
//! ```
//!
//! Where they differ from Surge: nothing but rounding. Surge's comb filter also has continuous
//! subtypes (positive, negative, and both, mixed by an extra control) used only by its effects,
//! not its filter menu; they are not here.
//!
//! Tested below: the comb's peaks at the cutoff's harmonics, positive, and at its odd half
//! harmonics, negative; its 100% wet null at DC with negative feedback; the sample and hold's
//! steps at the rate.

use super::filter::{Design, Lane, Maker};
use super::note_to_pitch;
use super::note_to_pitch_inv;
use super::tables::{FIR_M, FIR_N, FIR_OFFSET, sinc};

/// The delay line's length, Surge's MAX_FB_COMB.
pub const COMB_LENGTH: usize = 4096;

/// Surge's softclip_ps: `x - 4 x^3 / 27` within 1.5.
#[inline]
pub fn softclip(x: f32) -> f32 {
    let x = x.clamp(-1.5, 1.5);
    x * (-4.0 / 27.0) * (x * x) + x
}

/// Surge's comb: positive or negative feedback, half or all wet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comb {
    pub negative: bool,
    pub all_wet: bool,
    /// Tuned as Surge patches before 1.8 were, six samples short.
    pub legacy_tuning: bool,
}

impl Design for Comb {
    /// The line and its overhang, a copy of its start past its end so the sinc reads straight on.
    const DELAY: usize = COMB_LENGTH + FIR_N;

    fn make(&self, maker: &mut Maker, freq: f32, reso: f32, rate: f32) {
        let mut dtime = (1.0 / 440.0) * note_to_pitch_inv(freq);
        dtime *= rate;
        if self.legacy_tuning {
            dtime -= FIR_OFFSET as f32;
        }
        let dtime = dtime.clamp(FIR_N as f32, (COMB_LENGTH - FIR_N) as f32);
        let reso = if self.negative { -1.0 } else { 1.0 } * reso.clamp(0.0, 1.0);
        let mix = if self.all_wet { 0.0 } else { 0.5 };
        maker.from_direct([dtime, reso, mix, 1.0 - mix, 0.0, 0.0, 0.0, 0.0]);
    }

    #[inline]
    fn process(&self, lane: &mut Lane, line: &mut [f32], x: f32, _: f32) -> f32 {
        lane.step(&[0, 1]);
        let e = (lane.c[0] * FIR_M as f32).round_ties_even() as i32;
        let dt = (e >> 8) as usize;
        let se = (0xff - (e & 0xff)) as usize;
        let rp = (lane.wp.wrapping_sub(dt).wrapping_sub(FIR_OFFSET)) & (COMB_LENGTH - 1);
        let table = &sinc().table[se * FIR_N * 2..se * FIR_N * 2 + FIR_N];
        // Surge sums its twelve products four at a time, then across.
        let mut lanes = [0.0f32; 4];
        for group in 0..3 {
            for k in 0..4 {
                lanes[k] += line[rp + 4 * group + k] * table[4 * group + k];
            }
        }
        let read = (lanes[0] + lanes[1]) + (lanes[2] + lanes[3]);
        let d = softclip(x + read * lane.c[1]);
        line[lane.wp] = d;
        if lane.wp < FIR_N {
            line[lane.wp + COMB_LENGTH] = d;
        }
        lane.wp = (lane.wp + 1) & (COMB_LENGTH - 1);
        lane.c[3] * read + lane.c[2] * x
    }
}

/// Surge's sample and hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SampleAndHold;

impl Design for SampleAndHold {
    fn make(&self, maker: &mut Maker, freq: f32, reso: f32, rate: f32) {
        let dtime = (1.0 / 440.0) * note_to_pitch(-freq) * rate;
        maker.from_direct([1.0 / dtime, reso, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }

    #[inline]
    fn process(&self, lane: &mut Lane, _: &mut [f32], x: f32, _: f32) -> f32 {
        lane.step(&[0, 1]);
        lane.r[0] += lane.c[0];
        if lane.r[0] > 0.0 {
            lane.r[1] = softclip(x - lane.c[1] * lane.r[1]);
            lane.r[0] -= 1.0;
        }
        lane.r[1]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surge::filter::Channel;
    use crate::surge::filter::tests::{RATE, db, gain};

    /// Positive feedback rings at the cutoff and its harmonics, and notches halfway between;
    /// negative the other way round. The cutoff is on a semitone, and its period at the twice rate
    /// is what the comb delays by.
    #[test]
    fn the_comb_peaks_at_its_harmonics() {
        let f = 440.0f64;
        for (negative, peak_at, dip_at) in [(false, f, 1.5 * f), (true, 1.5 * f, f)] {
            let comb = Comb { negative, all_wet: false, legacy_tuning: false };
            let peak = gain(comb, f as f32, 0.7, peak_at);
            let dip = gain(comb, f as f32, 0.7, dip_at);
            // Half wet, the negative's dip is the dry plus a loop in phase, 0.5 + 0.5 / 1.7: shallow.
            assert!(
                db(peak) - db(dip) > if negative { 3.0 } else { 12.0 },
                "negative {negative}: {} vs {}",
                db(peak),
                db(dip)
            );
            // Half wet: the peak is half the dry and half the loop's gain, 1 / (1 - 0.7), which
            // negative is turned over against the dry at its odd half harmonics.
            let expected = if negative { 0.5 / (1.0 - 0.7) - 0.5 } else { 0.5 + 0.5 / (1.0 - 0.7) };
            assert!((db(peak) - db(expected)).abs() < 0.5, "negative {negative}: {} vs {}", db(peak), db(expected));
        }
        // All wet, negative: the read alone, y = x - 0.7 y at DC, so 1 / 1.7.
        let comb = Comb { negative: true, all_wet: true, legacy_tuning: false };
        let low = gain(comb, 440.0, 0.7, 2.0);
        assert!((db(low) - db(1.0 / 1.7)).abs() < 0.5, "{}", db(low));
    }

    /// Legacy tuning delays six samples less, so its harmonics are sharp.
    #[test]
    fn legacy_tuning_is_six_samples_short() {
        let f = 1_000.0f64;
        let short_period = f64::from(RATE) / f - 6.0;
        let sharp = f64::from(RATE) / short_period;
        let comb = Comb { negative: false, all_wet: true, legacy_tuning: true };
        let at_sharp = gain(comb, f as f32, 0.9, sharp);
        let at_f = gain(comb, f as f32, 0.9, f);
        assert!(at_sharp > 2.0 * at_f, "{at_sharp} {at_f}");
    }

    /// With no resonance the sample and hold steps: it takes a sample every rate / f samples and
    /// holds it between.
    #[test]
    fn the_sample_and_hold_holds_at_its_rate() {
        let mut channel = Channel::new(SampleAndHold, RATE);
        let f = 1_000.0f32;
        let mut changes = 0;
        let mut before = 0.0;
        let n = 96_000;
        for k in 0..n {
            let x = (k as f32 * 0.37).sin() * 0.5;
            let y = channel.next(x, f, 0.0);
            if y != before {
                changes += 1;
            }
            before = y;
        }
        let expected = f64::from(f) * f64::from(n as u32) / f64::from(RATE);
        assert!((f64::from(changes) - expected).abs() < expected * 0.01, "{changes} vs {expected}");
    }
}
