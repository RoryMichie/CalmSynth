//! Surge XT's Mid-Side Tool, ported from Surge's MSToolEffect.cpp (GPL-3.0-or-later; CREDITS.md,
//! section 1): the sound taken apart into its mid and side, each through a low cut, a peaking
//! band, and a high cut of its own and a gain, put back together, and balanced:
//!
//! ```text
//! M = (L + R) / 2,  S = (L - R) / 2        (or L and R taken as M and S already)
//! M = gain_m * high_cut_m(band_m(low_cut_m(M)))      and the same for S
//! L = M + S,  R = M - S                    (or M and S put out as they are)
//! L *= clamp(1 - balance, -1, 1),  R *= clamp(1 + balance, -1, 1)
//! ```
//!
//! The cuts are Surge's biquads at a Q of 0.4, the bands its peaking band (Orfanidis's) an octave
//! wide, each coefficient gliding to its target by 0.004 a sample; the gains and balance are moved
//! in a line across each block, a quarter of the way to where they are asked each block (Surge's
//! smoothed lines). A filter switched off is not run, and its coefficients wait where they were.
//!
//! The band gains and the mid and side gains are taken as they come, modulated past their ranges
//! (24 dB either way; -48 to 12 dB), as Surge takes them; for safety alone they are held to 96 dB
//! either way.
//!
//! Where it differs from Surge: nothing but its frequencies being in hertz. Surge begins its
//! balance's left gain at -1 and smooths it to 1, so its left side starts upside down and turns
//! over within the first twenty or so blocks (about 13 ms at 48 kHz); that is kept, as are its
//! bands beginning at 1 dB and gliding to where they are set.
//!
//! Tested below: the matrix's identity at rest, the mid and side gains, and the balance.

use super::super::blocks::SurgeBiquad;
use super::super::fx::{BLOCK, BlockLine, omega_of};
use super::super::db_to_linear;

/// Where Surge's audible frequencies end, -60 and 70 semitones from 440 Hz.
pub const LOWEST: f32 = 13.75;
pub const HIGHEST: f32 = 25_087.707;

/// What goes in and comes out: Surge's L-R > M-S > L-R, L-R > M-S, and M-S > L-R.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Matrix {
    #[default]
    Through,
    Encode,
    Decode,
}

/// Which of the filters are on: Surge's deactivation of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Switches {
    pub matrix: Matrix,
    pub mid_low_cut: bool,
    pub mid_band: bool,
    pub mid_high_cut: bool,
    pub side_low_cut: bool,
    pub side_band: bool,
    pub side_high_cut: bool,
}

/// The controls, in hertz, dB, and from -1 to 1 for the balance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    pub mid_low_cut: f32,
    pub mid_band_gain: f32,
    pub mid_band_frequency: f32,
    pub mid_high_cut: f32,
    pub side_low_cut: f32,
    pub side_band_gain: f32,
    pub side_band_frequency: f32,
    pub side_high_cut: f32,
    pub mid_gain: f32,
    pub side_gain: f32,
    pub balance: f32,
}

impl Default for Controls {
    /// Surge's defaults: the bands at 300 Hz and 8 kHz (-6.63 and 50.21 semitones from 440).
    fn default() -> Self {
        Self {
            mid_low_cut: LOWEST,
            mid_band_gain: 0.0,
            mid_band_frequency: 300.0,
            mid_high_cut: HIGHEST,
            side_low_cut: LOWEST,
            side_band_gain: 0.0,
            side_band_frequency: 8_000.0,
            side_high_cut: HIGHEST,
            mid_gain: 0.0,
            side_gain: 0.0,
            balance: 0.0,
        }
    }
}

fn finite(x: f32, otherwise: f32) -> f32 {
    if x.is_finite() { x } else { otherwise }
}

/// The Mid-Side Tool.
#[derive(Clone, Debug)]
pub struct MsTool {
    filters: [SurgeBiquad; 6],
    amp_m: BlockLine,
    amp_s: BlockLine,
    post_l: BlockLine,
    post_r: BlockLine,
    rate: f64,
    count: usize,
}

impl MsTool {
    /// Begun as Surge's init() begins it, with the bands' first frequencies.
    pub fn new(rate: f64, first: &Controls) -> Self {
        let mut tool = Self {
            filters: [SurgeBiquad::default(); 6],
            amp_m: BlockLine::default(),
            amp_s: BlockLine::default(),
            post_l: BlockLine::default(),
            post_r: BlockLine::default(),
            rate,
            count: 0,
        };
        tool.init(first);
        tool
    }

    fn omega(&self, hertz: f32, otherwise: f32) -> f64 {
        omega_of(f64::from(finite(hertz, otherwise).clamp(LOWEST, HIGHEST)), self.rate)
    }

    fn init(&mut self, first: &Controls) {
        self.filters = [SurgeBiquad::default(); 6];
        let m = self.omega(first.mid_band_frequency, 300.0);
        let s = self.omega(first.side_band_frequency, 8_000.0);
        self.filters[1].peak_eq(m, 1.0, 1.0);
        self.filters[4].peak_eq(s, 1.0, 1.0);
        for filter in &mut self.filters {
            filter.instantize();
        }
        for (line, value) in
            [(&mut self.amp_m, 1.0), (&mut self.amp_s, 1.0), (&mut self.post_l, -1.0), (&mut self.post_r, 1.0)]
        {
            line.set_target(value);
            line.instantize();
        }
        self.count = 0;
    }

    /// Back to the start, as Surge's suspend.
    pub fn reset(&mut self, first: &Controls) {
        self.init(first);
    }

    fn start_block(&mut self, c: &Controls) {
        let d = Controls::default();
        let omegas = [
            self.omega(c.mid_low_cut, d.mid_low_cut),
            self.omega(c.mid_band_frequency, d.mid_band_frequency),
            self.omega(c.mid_high_cut, d.mid_high_cut),
            self.omega(c.side_low_cut, d.side_low_cut),
            self.omega(c.side_band_frequency, d.side_band_frequency),
            self.omega(c.side_high_cut, d.side_high_cut),
        ];
        let band = |g: f32| f64::from(finite(g, 0.0).clamp(-96.0, 96.0));
        self.filters[0].high_pass(omegas[0], 0.4);
        self.filters[1].peak_eq(omegas[1], 1.0, band(c.mid_band_gain));
        self.filters[2].low_pass(omegas[2], 0.4);
        self.filters[3].high_pass(omegas[3], 0.4);
        self.filters[4].peak_eq(omegas[4], 1.0, band(c.side_band_gain));
        self.filters[5].low_pass(omegas[5], 0.4);
        let gain = |g: f32| db_to_linear(finite(g, 0.0).clamp(-96.0, 96.0));
        self.amp_m.set_target_smoothed(gain(c.mid_gain));
        self.amp_s.set_target_smoothed(gain(c.side_gain));
        let balance = finite(c.balance, 0.0);
        self.post_l.set_target_smoothed((1.0 - balance).clamp(-1.0, 1.0));
        self.post_r.set_target_smoothed((1.0 + balance).clamp(-1.0, 1.0));
    }

    /// One sample, its controls taken at each block's start.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], c: &Controls, on: &Switches) -> [f32; 2] {
        if self.count == 0 {
            self.start_block(c);
        }
        let k = self.count;
        let (mut m, mut s) = match on.matrix {
            Matrix::Through | Matrix::Encode => (0.5 * (x[0] + x[1]), 0.5 * (x[0] - x[1])),
            Matrix::Decode => (x[0], x[1]),
        };
        let switched = [on.mid_low_cut, on.mid_band, on.mid_high_cut, on.side_low_cut, on.side_band, on.side_high_cut];
        for (i, filter) in self.filters.iter_mut().enumerate() {
            if switched[i] {
                filter.step();
                if i < 3 {
                    m = filter.run(0, m);
                } else {
                    s = filter.run(0, s);
                }
            }
        }
        m *= self.amp_m.at(k);
        s *= self.amp_s.at(k);
        let (l, r) = match on.matrix {
            Matrix::Through | Matrix::Decode => (m + s, m - s),
            Matrix::Encode => (m, s),
        };
        let out = [l * self.post_l.at(k), r * self.post_r.at(k)];
        self.count += 1;
        if self.count == BLOCK {
            self.count = 0;
            for (i, filter) in self.filters.iter_mut().enumerate() {
                if switched[i] {
                    filter.flush();
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(c: &Controls, on: &Switches, x: [f32; 2], n: usize) -> [f32; 2] {
        let mut tool = MsTool::new(48_000.0, c);
        let mut y = [0.0; 2];
        for _ in 0..n {
            y = tool.next(x, c, on);
        }
        y
    }

    /// At rest, once the balance has turned over, it gives back what it was given.
    #[test]
    fn at_rest_it_is_the_identity() {
        let y = run(&Controls::default(), &Switches::default(), [0.3, -0.7], 4_800);
        assert!((y[0] - 0.3).abs() < 1e-5 && (y[1] + 0.7).abs() < 1e-5, "{y:?}");
    }

    /// The side at -48 dB leaves the mid on both sides; the matrix's encode puts out mid and side.
    #[test]
    fn the_gains_scale_mid_and_side() {
        let c = Controls { side_gain: -48.0, ..Controls::default() };
        let y = run(&c, &Switches::default(), [1.0, 0.0], 4_800);
        assert!((y[0] - 0.5).abs() < 0.01 && (y[1] - 0.5).abs() < 0.01, "{y:?}");
        let on = Switches { matrix: Matrix::Encode, ..Switches::default() };
        let c = Controls { mid_gain: 6.0, ..Controls::default() };
        let y = run(&c, &on, [1.0, 0.0], 4_800);
        assert!((y[0] - 0.5 * db_to_linear(6.0)).abs() < 1e-4 && (y[1] - 0.5).abs() < 1e-4, "{y:?}");
    }

    /// A balance of 1 silences the left and leaves the right whole.
    #[test]
    fn the_balance_leans() {
        let c = Controls { balance: 1.0, ..Controls::default() };
        let y = run(&c, &Switches::default(), [0.5, 0.5], 4_800);
        assert!(y[0].abs() < 1e-4 && (y[1] - 0.5).abs() < 1e-4, "{y:?}");
    }

    /// The mid low cut on stops DC in the mid and leaves the side.
    #[test]
    fn the_mid_low_cut_stops_dc() {
        let c = Controls { mid_low_cut: 200.0, ..Controls::default() };
        let on = Switches { mid_low_cut: true, ..Switches::default() };
        let y = run(&c, &on, [1.0, 0.0], 48_000);
        assert!((y[0] - 0.5).abs() < 1e-3 && (y[1] + 0.5).abs() < 1e-3, "{y:?}");
    }
}
