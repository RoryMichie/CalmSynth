//! What Surge XT's EQ and tone effects share (the EQ, graphic EQ, conditioner, distortion,
//! WaveShaper, exciter, and neuron), ported from Surge and the Surge Synth Team's libraries
//! (GPL-3.0-or-later; CREDITS.md, section 1):
//!
//! * Surge's `db_to_linear` (SurgeStorage.cpp), which is not 10^(dB / 20) but a table of it at
//!   every whole decibel from -384 to 127, read on the line between entries; its effects' gains
//!   and peaking bands go through it, so the port does too.
//! * The peaking band of sst-filters' BiquadFilter, `coeff_peakEQ`: Orfanidis's design ("Digital
//!   parametric equalizer design with prescribed Nyquist-frequency gain", JAES 1997), its gain at
//!   half the rate matched to the analog band's, made from the gain and half the gain in dB
//!   through that table.
//! * sst-basic-blocks' `lipol_sse` at Surge's block of 32, [`LipolBlock`]: a control moved in a
//!   line across a block from where it was to its target, the line laid out as Surge lays it out
//!   four samples to a register, and its `set_target_smoothed`, which goes a quarter of the way
//!   to the new target each block.
//! * sst-filters' `HalfRateFilter`, [`HalfRate`]: Laurent de Soras's polyphase halfband as Surge
//!   runs it, every order and both its steep and soft coefficient sets, each path a cascade of
//!   allpasses in z^-2 run over every sample of the higher rate, four lanes (left and right, each
//!   through both paths), so that going up and down is Surge's to the rounding:
//!
//! ```text
//! each allpass:  y[n] = x[n-2] + (x[n] - y[n-2]) a
//! up:    the sound with a 0 between samples through both paths; out[n] = A[n] + B[n-1], halved
//! down:  out = (B[2k] + A[2k+1]) / 2
//! ```
//!
//! Tested below: the table against Surge's formula at whole and half decibels; a band of 12 dB
//! is 12 dB at its centre and one of 0 dB no filter; the line reaches its target on a block's
//! last sample; each halfband passes 1 kHz whole and keeps out what would fold back.

use std::f64::consts::PI;
use std::sync::OnceLock;

use super::BLOCK;

/// Surge's table of decibels, 10^(0.05 (i - 384)) for i from 0 to 511.
fn db_table() -> &'static [f32; 512] {
    static TABLE: OnceLock<[f32; 512]> = OnceLock::new();
    TABLE.get_or_init(|| std::array::from_fn(|i| libm::powf(10.0, 0.05 * (i as f32 - 384.0))))
}

/// Surge's `db_to_linear`: its table read on the line between whole decibels, wrapping as
/// Surge's index does past 127 dB; a value that is not a number is taken as nothing.
#[inline]
pub fn db_to_linear(db: f32) -> f32 {
    let t = db_table();
    let x = if db.is_finite() { db.clamp(-384.0, 127.0) } else { 0.0 } + 384.0;
    let e = x as i32;
    let a = x - e as f32;
    (1.0 - a) * t[(e & 0x1ff) as usize] + a * t[((e + 1) & 0x1ff) as usize]
}

/// Surge's `calc_omega_from_Hz`: radians a sample of `hertz` at `rate`.
#[inline]
pub fn omega(hertz: f64, rate: f64) -> f64 {
    2.0 * PI * hertz / rate
}

/// The coefficients a0, a1, a2 and b0, b1, b2 of Orfanidis's peaking band, sst-filters'
/// `coeff_orfanidisEQ`, at `omega`, `bandwidth` octaves wide, its gain `g` at the centre, `gb`
/// at the band's edges, and `g0` away from it; none where the gain is the rest's.
pub fn orfanidis(omega: f64, bandwidth: f64, g: f64, gb: f64, g0: f64) -> ([f64; 3], [f64; 3]) {
    let square = |x: f64| x * x;
    let mut g = g;
    let mut w0 = omega;
    let bw = bandwidth.max(0.0001);
    let dww = 2.0 * w0 * libm::sinh((libm::log(2.0) / 2.0) * bw);
    if (g - g0).abs() <= 0.00001 {
        return ([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    }
    let f = (g * g - gb * gb).abs();
    let mut g00 = (g * g - g0 * g0).abs();
    let mut f00 = (gb * gb - g0 * g0).abs();
    let num = g0 * g0 * square(w0 * w0 - PI * PI) + g * g * f00 * (PI * PI) * dww * dww / f;
    let den = square(w0 * w0 - PI * PI) + f00 * PI * PI * dww * dww / f;
    let g1 = libm::sqrt(num / den);
    if omega > PI {
        g = g1 * 0.9999;
        w0 = PI - 0.00001;
        g00 = (g * g - g0 * g0).abs();
        f00 = (gb * gb - g0 * g0).abs();
    }
    let g01 = (g * g - g0 * g1).abs();
    let g11 = (g * g - g1 * g1).abs();
    let f01 = (gb * gb - g0 * g1).abs();
    let f11 = (gb * gb - g1 * g1).abs();
    let tan_half = libm::tan(w0 / 2.0);
    let w2 = libm::sqrt(g11 / g00) * square(tan_half);
    // Surge's powf, in single precision.
    let w_lower = w0 * f64::from(libm::powf(2.0, (-0.5 * bw) as f32));
    let w_upper =
        2.0 * libm::atan(libm::sqrt(f00 / f11) * libm::sqrt(g11 / g00) * square(tan_half) / libm::tan(w_lower / 2.0));
    let dw = (w_upper - w_lower).abs();
    let dw_big = (1.0 + libm::sqrt(f00 / f11) * w2) * libm::tan(dw / 2.0);
    let c = f11 * dw_big * dw_big - 2.0 * w2 * (f01 - libm::sqrt(f00 * f11));
    let d = 2.0 * w2 * (g01 - libm::sqrt(g00 * g11));
    let a = libm::sqrt((c + d) / f);
    let b = libm::sqrt((g * g * c + gb * gb * d) / f);
    ([1.0 + w2 + a, -2.0 * (1.0 - w2), 1.0 + w2 - a], [g1 + g0 * w2 + b, -2.0 * (g1 - g0 * w2), g1 - b + g0 * w2])
}

/// sst-filters' `coeff_peakEQ`: the peaking band at `omega`, `bandwidth` octaves wide, `gain`
/// dB at its centre, the gains through Surge's table.
pub fn peak_eq(omega: f64, bandwidth: f64, gain: f32) -> ([f64; 3], [f64; 3]) {
    orfanidis(omega, bandwidth, f64::from(db_to_linear(gain)), f64::from(db_to_linear(gain * 0.5)), 1.0)
}

/// sst-filters' `coeff_HP`: the RBJ high pass; nothing past pi.
pub fn high_pass(omega: f64, q: f64) -> ([f64; 3], [f64; 3]) {
    if omega > PI {
        return ([1.0, 0.0, 0.0], [0.0, 0.0, 0.0]);
    }
    let (cosi, sinu) = (libm::cos(omega), libm::sin(omega));
    let alpha = sinu / (2.0 * q);
    ([1.0 + alpha, -2.0 * cosi, 1.0 - alpha], [(1.0 + cosi) * 0.5, -(1.0 + cosi), (1.0 + cosi) * 0.5])
}

/// sst-filters' `coeff_LP2B`: a low pass whose gain at half the rate is the analog filter's;
/// everything passed past pi.
pub fn low_pass_2b(omega: f64, q: f64) -> ([f64; 3], [f64; 3]) {
    if omega > PI {
        return ([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    }
    let w_sq = omega * omega;
    let den = w_sq * w_sq + PI * PI * PI * PI + w_sq * (PI * PI) * (1.0 / q - 2.0);
    let g1 = (libm::sqrt(w_sq * w_sq / den) * 0.5).min(1.0);
    let (cosi, sinu) = (libm::cos(omega), libm::sin(omega));
    let alpha = sinu / (2.0 * q);
    let a = 2.0 * libm::sqrt(g1) * libm::sqrt(2.0 - g1);
    (
        [1.0 + alpha, -2.0 * cosi, 1.0 - alpha],
        [
            (1.0 - cosi + g1 * (1.0 + cosi) + a * sinu) * 0.5,
            1.0 - cosi - g1 * (1.0 + cosi),
            (1.0 - cosi + g1 * (1.0 + cosi) - a * sinu) * 0.5,
        ],
    )
}

/// sst-basic-blocks' `lipol_sse` at Surge's block of 32, without its first-run check: a control
/// moved in a line across each block, from where the last block ended to its target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LipolBlock {
    pub target: f32,
    pub current: f32,
    line: [f32; BLOCK],
}

impl Default for LipolBlock {
    fn default() -> Self {
        Self { target: 0.0, current: 0.0, line: [0.0; BLOCK] }
    }
}

impl LipolBlock {
    /// The line from `current` to `target` laid out as Surge lays it, four samples to a
    /// register, each register a step of a quarter of the block on from the last.
    fn update_line(&mut self) {
        let cs = self.current;
        let dy0 = (self.target - self.current) * (1.0 / (BLOCK >> 2) as f32);
        let quarters = [0.25f32, 0.5, 0.75, 1.0];
        let mut dy = quarters.map(|q| dy0 * q);
        for register in 0..BLOCK / 4 {
            for lane in 0..4 {
                self.line[register * 4 + lane] = cs + dy[lane];
                dy[lane] += dy0;
            }
        }
        self.current = self.target;
    }

    /// `set_target`: from the last target to `f` across the next block.
    pub fn set_target(&mut self, f: f32) {
        self.current = self.target;
        self.target = f;
        self.update_line();
    }

    /// `set_target_smoothed`: a quarter of the way from the last target to `f`.
    pub fn set_target_smoothed(&mut self, f: f32) {
        self.current = self.target;
        self.target = 0.25 * f + 0.75 * self.target;
        self.update_line();
    }

    /// `set_target_instant`: at `f` at once, across the whole block.
    pub fn set_target_instant(&mut self, f: f32) {
        self.target = f;
        self.current = f;
        self.update_line();
    }

    /// `instantize`: at its target at once.
    pub fn instantize(&mut self) {
        self.set_target_instant(self.target);
    }

    /// The line at sample `k` of the block.
    #[inline(always)]
    pub fn at(&self, k: usize) -> f32 {
        self.line[k]
    }
}

/// The most allpasses in each path, `halfrate_max_M`.
const MOST_M: usize = 6;

/// Each order's coefficients, path A then path B: steep (true) or soft (false), by M from 1.
fn coefficients(m: usize, steep: bool) -> (&'static [f32], &'static [f32]) {
    match (steep, m * 2) {
        (true, 12) => (
            &[
                0.036681502163648017,
                0.2746317593794541,
                0.56109896978791948,
                0.769741833862266,
                0.8922608180038789,
                0.962094548378084,
            ],
            &[
                0.13654762463195771,
                0.42313861743656667,
                0.6775400499741616,
                0.839889624849638,
                0.9315419599631839,
                0.9878163707328971,
            ],
        ),
        (true, 10) => (
            &[0.051457617441190984, 0.35978656070567017, 0.6725475931034693, 0.8590884928249939, 0.9540209867860787],
            &[0.18621906251989334, 0.529951372847964, 0.7810257527489514, 0.9141815687605308, 0.985475023014907],
        ),
        (true, 8) => (
            &[0.07711507983241622, 0.4820706250610472, 0.7968204713315797, 0.9412514277740471],
            &[0.2659685265210946, 0.6651041532634957, 0.8841015085506159, 0.9820054141886075],
        ),
        (true, 6) => (
            &[0.1271414136264853, 0.6528245886369117, 0.9176942834328115],
            &[0.40056789819445626, 0.8204163891923343, 0.9763114515836773],
        ),
        (true, 4) => (&[0.12073211751675449, 0.6632020224193995], &[0.3903621872345006, 0.890786832653497]),
        (false, 12) => (
            &[
                0.01677466677723562,
                0.13902148819717805,
                0.3325011117394731,
                0.53766105314488,
                0.7214184024215805,
                0.8821858402078155,
            ],
            &[
                0.06501319274445962,
                0.23094129990840923,
                0.4364942348420355,
                0.6329609551399348,
                0.80378086794111226,
                0.9599687404800694,
            ],
        ),
        (false, 10) => (
            &[0.02366831419883467, 0.18989476227180174, 0.43157318062118555, 0.6632020224193995, 0.860015542499582],
            &[0.09056555904993387, 0.3078575723749043, 0.5516782402507934, 0.7652146863779808, 0.95247728378667541],
        ),
        (false, 8) => (
            &[0.03583278843106211, 0.2720401433964576, 0.5720571972357003, 0.827124761997324],
            &[0.1340901419430669, 0.4243248712718685, 0.7062921421386394, 0.9415030941737551],
        ),
        (false, 6) => (
            &[0.06029739095712437, 0.4125907203610563, 0.7727156537429234],
            &[0.21597144456092948, 0.6043586264658363, 0.9238861386532906],
        ),
        (false, 4) => (&[0.07986642623635751, 0.5453536510711322], &[0.28382934487410993, 0.8344118914807379]),
        _ => (&[0.23647102099689224], &[0.7145421497126001]),
    }
}

/// sst-filters' `HalfRateFilter` of M allpasses a path, steep or soft, for two channels: four
/// lanes, left through A and B, right through A and B, each a cascade of allpasses in z^-2.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HalfRate {
    m: usize,
    /// Each stage's coefficient in each lane: A, B, A, B.
    a: [[f32; 4]; MOST_M],
    x: [[[f32; 4]; 3]; MOST_M],
    y: [[[f32; 4]; 3]; MOST_M],
    /// Path B's last output, left and right, for going up.
    oldout: [f32; 2],
}

impl HalfRate {
    pub fn new(m: usize, steep: bool) -> Self {
        let m = m.clamp(1, MOST_M);
        let (ca, cb) = coefficients(m, steep);
        let mut a = [[0.0f32; 4]; MOST_M];
        for i in 0..m {
            a[i] = [ca[i], cb[i], ca[i], cb[i]];
        }
        Self { m, a, x: [[[0.0; 4]; 3]; MOST_M], y: [[[0.0; 4]; 3]; MOST_M], oldout: [0.0; 2] }
    }

    /// Silence, as `reset`.
    pub fn reset(&mut self) {
        self.x = [[[0.0; 4]; 3]; MOST_M];
        self.y = [[[0.0; 4]; 3]; MOST_M];
        self.oldout = [0.0; 2];
    }

    /// One sample of the higher rate, in four lanes, through every stage.
    #[inline(always)]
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

    /// `process_block_U2` for one sample: two samples at twice the rate, left and right, the
    /// earlier first, halved where `halved` (Surge's U2, which halves; its `_fullscale` does
    /// not).
    #[inline]
    pub fn up(&mut self, l: f32, r: f32, halved: bool) -> [[f32; 2]; 2] {
        let mut out = [[0.0f32; 2]; 2];
        for (k, (sl, sr)) in [(l, r), (0.0, 0.0)].into_iter().enumerate() {
            let o = self.cascade([sl, sl, sr, sr]);
            let mut vl = o[0] + self.oldout[0];
            let mut vr = o[2] + self.oldout[1];
            if halved {
                vl *= 0.5;
                vr *= 0.5;
            }
            out[0][k] = vl;
            out[1][k] = vr;
            self.oldout = [o[1], o[3]];
        }
        out
    }

    /// `process_block_D2` for one pair: one sample, left and right, from two at twice the rate,
    /// the earlier first.
    #[inline]
    pub fn down(&mut self, l: [f32; 2], r: [f32; 2]) -> (f32, f32) {
        let first = self.cascade([l[0], l[0], r[0], r[0]]);
        let second = self.cascade([l[1], l[1], r[1], r[1]]);
        ((first[1] + second[0]) * 0.5, (first[3] + second[2]) * 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_surges_formula_at_whole_decibels_and_close_between() {
        for db in -48..=48 {
            let exact = 10f64.powf(f64::from(db) / 20.0);
            assert!((f64::from(db_to_linear(db as f32)) / exact - 1.0).abs() < 1e-6, "{db}");
            let half = db as f32 + 0.5;
            let exact = 10f64.powf(f64::from(half) / 20.0);
            assert!((f64::from(db_to_linear(half)) / exact - 1.0).abs() < 0.004, "{half}");
        }
    }

    fn response(c: ([f64; 3], [f64; 3]), w: f64) -> f64 {
        let (a, b) = c;
        let z = |c: [f64; 3]| {
            let (re, im) = (c[0] + c[1] * w.cos() + c[2] * (2.0 * w).cos(), -(c[1] * w.sin() + c[2] * (2.0 * w).sin()));
            (re * re + im * im).sqrt()
        };
        20.0 * (z(b) / z(a)).log10()
    }

    #[test]
    fn a_band_is_its_gain_at_its_centre() {
        let w = omega(1000.0, 48_000.0);
        for gain in [-12.0f32, 6.0, 12.0] {
            let db = response(peak_eq(w, 1.0, gain), w);
            assert!((db - f64::from(gain)).abs() < 0.05, "{gain}: {db}");
        }
        assert_eq!(peak_eq(w, 2.0, 0.0), ([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]));
        // A band an octave wide is half its gain an octave across, half an octave either side.
        let edge = response(peak_eq(w, 1.0, 12.0), w * 2f64.powf(0.5));
        assert!((edge - 6.0).abs() < 0.5, "{edge}");
    }

    #[test]
    fn the_line_reaches_its_target_on_the_last_sample() {
        let mut l = LipolBlock::default();
        l.set_target_instant(1.0);
        l.set_target(2.0);
        assert!((l.at(0) - (1.0 + 1.0 / 32.0)).abs() < 1e-6);
        assert_eq!(l.at(31), 2.0);
        l.set_target_smoothed(6.0);
        assert_eq!(l.target, 3.0);
    }

    #[test]
    fn each_halfband_passes_the_low_and_keeps_out_the_high() {
        let rate = 48_000.0;
        let level = |m: usize, steep: bool, hertz: f64| {
            let mut up = HalfRate::new(m, steep);
            let mut down = HalfRate::new(m, steep);
            let mut peak = 0.0f32;
            for k in 0..48_000 {
                let x = (std::f64::consts::TAU * hertz * k as f64 / rate).sin() as f32;
                let [l, _] = up.up(x, x, false);
                let (y, _) = down.down(l, l);
                if k > 24_000 {
                    peak = peak.max(y.abs());
                }
            }
            peak
        };
        for m in 1..=6 {
            for steep in [false, true] {
                let low = level(m, steep, 1000.0);
                assert!((low - 1.0).abs() < 0.01, "{m} {steep}: {low}");
            }
        }
        // 30 kHz at 96 kHz would fold to 18 kHz: the steep order 12 keeps it 100 dB down.
        let mut down = HalfRate::new(6, true);
        let mut peak = 0.0f32;
        for k in 0..96_000 {
            let s = |n: usize| (std::f64::consts::TAU * 30_000.0 * n as f64 / 96_000.0).sin() as f32;
            let (y, _) = down.down([s(2 * k), s(2 * k + 1)], [0.0; 2]);
            if k > 24_000 {
                peak = peak.max(y.abs());
            }
        }
        assert!(peak < 1e-5, "{peak}");
    }
}
