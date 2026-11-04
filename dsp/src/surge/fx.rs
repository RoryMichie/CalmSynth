//! What Surge XT's effects share, ported from Surge's source and sst-basic-blocks and
//! sst-filters (GPL-3.0-or-later; CREDITS.md, section 1), for the effects in
//! [`effects`](super::effects):
//!
//! * its half-rate filter (sst-filters' HalfRateFilter.h), Laurent de Soras's polyphase IIR
//!   halfband in every order and steepness Surge offers, used to go up to twice the rate and
//!   back, or as a halfband low pass at the rate. calmsynth_dsp::oversample has the order 12
//!   steep one alone; this keeps Surge's interleaved form, so that it is the same to the bit
//!   whatever order an effect asks for;
//! * its block line (lipol_ps_blocksz, sst-basic-blocks' lipol_sse without first-run checks): a
//!   value moved in a line across a block of 32, set at once, or "smoothed", a quarter of the
//!   way to where it is asked to go each block;
//! * its scalar line (sst-basic-blocks' lipol), stepped a sample at a time;
//! * the biquad's other coefficient makers (sst-filters' BiquadFilter.h), on
//!   [`SurgeBiquad`](super::blocks::SurgeBiquad): low pass, band passes, notch, allpass, and the
//!   peaking band;
//! * `amp_to_linear` (x cubed), Surge's `calc_omega`, and its table lookup of the soft
//!   waveshaper (tanh read at 32nds between -16 and 16 and drawn straight between).

use std::f64::consts::PI;

use super::blocks::SurgeBiquad;

/// Samples a block, Surge's BLOCK_SIZE.
pub const BLOCK: usize = super::BLOCK;

/// Surge's `amp_to_linear`: x cubed, nothing below 0.
#[inline]
pub fn amp_to_linear(x: f32) -> f32 {
    let x = x.max(0.0);
    x * x * x
}

/// Surge's `calc_omega`: radians a sample of the frequency `octaves` above 440 Hz, at `rate`.
#[inline]
pub fn calc_omega(octaves: f64, rate: f64) -> f64 {
    2.0 * PI * 440.0 * f64::from(super::note_to_pitch((12.0 * octaves) as f32)) / rate
}

/// Radians a sample of `hertz` at `rate`, Surge's `calc_omega_from_Hz`.
#[inline]
pub fn omega_of(hertz: f64, rate: f64) -> f64 {
    2.0 * PI * hertz / rate
}

/// Surge's `lookup_waveshape(wst_soft, x)`: tanh as its table has it, at 32nds from -16 to 16,
/// read between entries in a line, and 1 or -1 beyond.
#[inline]
pub fn soft_lookup(x: f32) -> f32 {
    let x = x * 32.0 + 512.0;
    if !x.is_finite() {
        return if x > 0.0 { 1.0 } else { -1.0 };
    }
    let e = x as i32;
    let a = x - e as f32;
    if e > 0x3fd {
        return 1.0;
    }
    if e < 1 {
        return -1.0;
    }
    let entry = |i: i32| libm::tanh((f64::from(i & 0x3ff) - 512.0) / 32.0) as f32;
    (1.0 - a) * entry(e) + a * entry(e + 1)
}

/// Surge's lipol_ps_blocksz: a value moved in a line across a block, from where it was to its
/// target on the block's last sample. Unlike common.rs's `Lipol` it has no first-run check: its
/// first target is reached from 0 over a block unless instantized, as Surge's effects have it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BlockLine {
    pub current: f32,
    pub target: f32,
}

impl BlockLine {
    #[inline]
    pub fn set_target(&mut self, f: f32) {
        self.current = self.target;
        self.target = f;
    }

    /// A quarter of the way to `f` from the last target, Surge's `set_target_smoothed`.
    #[inline]
    pub fn set_target_smoothed(&mut self, f: f32) {
        self.current = self.target;
        self.target = 0.25 * f + 0.75 * self.target;
    }

    #[inline]
    pub fn set_target_instant(&mut self, f: f32) {
        self.target = f;
        self.current = f;
    }

    #[inline]
    pub fn instantize(&mut self) {
        self.current = self.target;
    }

    /// The value at sample `k` of the block, as Surge's line has it.
    #[inline]
    pub fn at(&self, k: usize) -> f32 {
        let per_register = (self.target - self.current) * (1.0 / (BLOCK / 4) as f32);
        let quarter = [0.25f32, 0.5, 0.75, 1.0][k & 3];
        self.current + per_register * ((k >> 2) as f32 + quarter)
    }

    /// `a (1 - line) + b line` at sample `k`, Surge's fade.
    #[inline]
    pub fn fade(&self, k: usize, a: f32, b: f32) -> f32 {
        let t = self.at(k);
        a * (1.0 - t) + b * t
    }
}

/// sst-basic-blocks' lipol: a value stepped by a share of its last move each time it is
/// processed, `dv = (new - v) / block`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScalarLine {
    pub v: f32,
    pub new_v: f32,
    pub dv: f32,
    first: bool,
    first_run_checks: bool,
}

impl ScalarLine {
    pub fn new(first_run_checks: bool) -> Self {
        Self { v: 0.0, new_v: 0.0, dv: 0.0, first: true, first_run_checks }
    }

    #[inline]
    pub fn new_value(&mut self, f: f32) {
        self.v = self.new_v;
        self.new_v = f;
        if self.first_run_checks && self.first {
            self.v = f;
            self.first = false;
        }
        self.dv = (self.new_v - self.v) * (1.0 / BLOCK as f32);
    }

    #[inline]
    pub fn instantize(&mut self) {
        self.v = self.new_v;
        self.dv = 0.0;
    }

    #[inline]
    pub fn process(&mut self) {
        self.v += self.dv;
    }
}

/// The steep halfbands' coefficients, by order 2 to 12: path A, then path B.
const STEEP: [(&[f32], &[f32]); 6] = [
    (&[0.236_471_02], &[0.714_542_15]),
    (&[0.120_732_12, 0.663_202_04], &[0.390_362_2, 0.890_786_8]),
    (&[0.127_141_41, 0.652_824_6, 0.917_694_3], &[0.400_567_9, 0.820_416_4, 0.976_311_45]),
    (&[0.077_115_08, 0.482_070_63, 0.796_820_5, 0.941_251_4], &[0.265_968_53, 0.665_104_2, 0.884_101_5, 0.982_005_4]),
    (
        &[0.051_457_617, 0.359_786_57, 0.672_547_6, 0.859_088_5, 0.954_020_96],
        &[0.186_219_06, 0.529_951_4, 0.781_025_75, 0.914_181_6, 0.985_475],
    ),
    (
        &[0.036_681_502, 0.274_631_76, 0.561_098_97, 0.769_741_83, 0.892_260_8, 0.962_094_55],
        &[0.136_547_62, 0.423_138_62, 0.677_540_05, 0.839_889_6, 0.931_541_96, 0.987_816_37],
    ),
];

/// The softer halfbands' coefficients, by order 2 to 12.
const SOFT: [(&[f32], &[f32]); 6] = [
    (&[0.236_471_02], &[0.714_542_15]),
    (&[0.079_866_43, 0.545_353_65], &[0.283_829_34, 0.834_411_9]),
    (&[0.060_297_39, 0.412_590_72, 0.772_715_66], &[0.215_971_44, 0.604_358_6, 0.923_886_1]),
    (&[0.035_832_79, 0.272_040_14, 0.572_057_2, 0.827_124_8], &[0.134_090_14, 0.424_324_87, 0.706_292_1, 0.941_503_1]),
    (
        &[0.023_668_314, 0.189_894_76, 0.431_573_18, 0.663_202_04, 0.860_015_5],
        &[0.090_565_56, 0.307_857_57, 0.551_678_24, 0.765_214_7, 0.952_477_3],
    ),
    (
        &[0.016_774_667, 0.139_021_49, 0.332_501_1, 0.537_661_05, 0.721_418_4, 0.882_185_84],
        &[0.065_013_19, 0.230_941_3, 0.436_494_23, 0.632_960_95, 0.803_780_9, 0.959_968_76],
    ),
];

/// Surge's HalfRateFilter: M stages (1 to 6), each a pair of allpasses of z^-2 at the higher rate
/// for each side, path A and path B, every sample at the higher rate going through both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HalfRate {
    m: usize,
    /// Each stage's coefficient for lanes L-A, L-B, R-A, R-B.
    a: [[f32; 4]; 6],
    x: [[[f32; 4]; 3]; 6],
    y: [[[f32; 4]; 3]; 6],
    /// The B paths' last outputs, left and right.
    oldout: [f32; 2],
}

impl HalfRate {
    /// Of `m` stages (order 2m), steep or soft, as Surge's constructor.
    pub fn new(m: usize, steep: bool) -> Self {
        let m = m.clamp(1, 6);
        let (ca, cb) = if steep { STEEP[m - 1] } else { SOFT[m - 1] };
        let mut a = [[0.0; 4]; 6];
        for i in 0..m {
            a[i] = [ca[i], cb[i], ca[i], cb[i]];
        }
        Self { m, a, x: [[[0.0; 4]; 3]; 6], y: [[[0.0; 4]; 3]; 6], oldout: [0.0; 2] }
    }

    pub fn reset(&mut self) {
        self.x = [[[0.0; 4]; 3]; 6];
        self.y = [[[0.0; 4]; 3]; 6];
        self.oldout = [0.0; 2];
    }

    /// One sample at the higher rate, [L, L, R, R], through every stage.
    #[inline]
    fn cascade(&mut self, mut o: [f32; 4]) -> [f32; 4] {
        for j in 0..self.m {
            let (x, y, a) = (&mut self.x[j], &mut self.y[j], &self.a[j]);
            for lane in 0..4 {
                x[2][lane] = x[1][lane];
                x[1][lane] = x[0][lane];
                x[0][lane] = o[lane];
                y[2][lane] = y[1][lane];
                y[1][lane] = y[0][lane];
                y[0][lane] = x[2][lane] + (x[0][lane] - y[2][lane]) * a[lane];
                o[lane] = y[0][lane];
            }
        }
        o
    }

    /// One sample at the same rate through the halfband low pass, Surge's `process_block`:
    /// half of path A now and path B a sample before.
    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let o = self.cascade([l, l, r, r]);
        let out = ((o[0] + self.oldout[0]) * 0.5, (o[2] + self.oldout[1]) * 0.5);
        self.oldout = [o[1], o[3]];
        out
    }

    /// One sample made two at twice the rate, Surge's `process_block_U2`, which halves them (so
    /// that a sound raised and lowered again comes back at half its level, as in Surge).
    #[inline]
    pub fn up(&mut self, l: f32, r: f32) -> ([f32; 2], [f32; 2]) {
        let mut ol = [0.0; 2];
        let mut or = [0.0; 2];
        for (k, input) in [[l, l, r, r], [0.0; 4]].into_iter().enumerate() {
            let o = self.cascade(input);
            ol[k] = (o[0] + self.oldout[0]) * 0.5;
            or[k] = (o[2] + self.oldout[1]) * 0.5;
            self.oldout = [o[1], o[3]];
        }
        (ol, or)
    }

    /// Two samples at twice the rate made one, Surge's `process_block_D2`: half of path B of the
    /// first and path A of the second.
    #[inline]
    pub fn down(&mut self, l: [f32; 2], r: [f32; 2]) -> (f32, f32) {
        let first = self.cascade([l[0], l[0], r[0], r[0]]);
        let second = self.cascade([l[1], l[1], r[1], r[1]]);
        ((first[1] + second[0]) * 0.5, (first[3] + second[2]) * 0.5)
    }
}

/// The coefficient makers of Surge's biquad that blocks.rs does not have.
impl SurgeBiquad {
    /// coeff_LP: the RBJ low pass; everything passed past pi.
    pub fn low_pass(&mut self, omega: f64, q: f64) {
        if omega > PI {
            self.set_coef(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        } else {
            let (cosi, sinu) = (omega.cos(), omega.sin());
            let alpha = sinu / (2.0 * q);
            self.set_coef(1.0 + alpha, -2.0 * cosi, 1.0 - alpha, (1.0 - cosi) * 0.5, 1.0 - cosi, (1.0 - cosi) * 0.5);
        }
    }

    /// coeff_BP: the RBJ band pass of constant skirt gain.
    pub fn band_pass(&mut self, omega: f64, q: f64) {
        let (cosi, sinu) = (omega.cos(), omega.sin());
        let alpha = sinu / (2.0 * q);
        self.set_coef(1.0 + alpha, -2.0 * cosi, 1.0 - alpha, alpha, 0.0, -alpha);
    }

    /// coeff_NOTCH, its Q from a resonance of 0 to 1.
    pub fn notch(&mut self, omega: f64, reso: f64) {
        if omega > PI {
            self.set_coef(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        } else {
            let (cosi, sinu) = (omega.cos(), omega.sin());
            let reso = reso.clamp(0.0, 1.0);
            let q = 1.0 / (0.02 + 30.0 * reso * reso);
            let alpha = sinu / (2.0 * q);
            self.set_coef(1.0 + alpha, -2.0 * cosi, 1.0 - alpha, 1.0, -2.0 * cosi, 1.0);
        }
    }

    /// coeff_APF: the RBJ allpass.
    pub fn all_pass(&mut self, omega: f64, q: f64) {
        if !(0.0..=PI).contains(&omega) {
            self.set_coef(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        } else {
            let (cosi, sinu) = (omega.cos(), omega.sin());
            let alpha = sinu / (2.0 * q);
            self.set_coef(1.0 + alpha, -2.0 * cosi, 1.0 - alpha, 1.0 - alpha, -2.0 * cosi, 1.0 + alpha);
        }
    }

    /// coeff_peakEQ: Orfanidis's peaking band, `bandwidth` octaves wide, `gain` dB.
    pub fn peak_eq(&mut self, omega: f64, bandwidth: f64, gain: f64) {
        let (a, b) = crate::reverb1::peak(omega, bandwidth, gain);
        self.set_coef(a[0], a[1], a[2], b[0], b[1], b[2]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The halfband raised and lowered passes a low sine at half its level (Surge's U2 halves)
    /// and the same-rate halfband passes it whole and stops one near the top.
    #[test]
    fn the_half_rate_filter_passes_low_and_stops_high() {
        for (m, steep) in [(6, true), (3, true), (4, false), (1, true)] {
            let mut up = HalfRate::new(m, steep);
            let mut down = HalfRate::new(m, steep);
            let mut same = HalfRate::new(m, steep);
            let (mut peak_round, mut peak_low) = (0.0f32, 0.0f32);
            for n in 0..20_000 {
                let low = (n as f32 * 0.05).sin();
                let (l, r) = up.up(low, low);
                let (y, _) = down.down(l, r);
                let (sl, _) = same.process(low, low);
                if n > 10_000 {
                    peak_round = peak_round.max(y.abs());
                    peak_low = peak_low.max(sl.abs());
                }
            }
            assert!((peak_round - 0.5).abs() < 0.02, "{m} {steep}: {peak_round}");
            assert!((peak_low - 1.0).abs() < 0.02, "{m} {steep}: {peak_low}");
        }
        // Near the top: the same-rate halfband stops a sine at 0.9 of half the rate.
        let mut same = HalfRate::new(6, true);
        let mut peak = 0.0f32;
        for n in 0..20_000 {
            let x = (n as f32 * 0.9 * std::f32::consts::PI).sin();
            let (y, _) = same.process(x, x);
            if n > 10_000 {
                peak = peak.max(y.abs());
            }
        }
        assert!(peak < 0.01, "{peak}");
    }

    #[test]
    fn the_soft_lookup_is_tanh() {
        for x in [-3.0f32, -0.5, 0.0, 0.25, 1.0, 2.0] {
            assert!((soft_lookup(x) - x.tanh()).abs() < 2e-3, "{x}");
        }
        assert_eq!(soft_lookup(40.0), 1.0);
        assert_eq!(soft_lookup(-40.0), -1.0);
    }

    #[test]
    fn the_block_line_reaches_its_target_on_the_last_sample() {
        let mut line = BlockLine::default();
        line.set_target(1.0);
        assert!((line.at(BLOCK - 1) - 1.0).abs() < 1e-6);
        assert!((line.at(0) - 1.0 / 32.0).abs() < 1e-6);
        line.set_target_smoothed(0.0);
        assert!((line.target - 0.75).abs() < 1e-6);
    }
}
