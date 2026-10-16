//! A stereo imager that leaves the mono sum as it was: a side made from the mid and added to it,
//! which cancels when the two channels are summed.
//!
//! With L = M + S and R = M - S, L + R = 2M whatever S is, so any side made from the mid leaves
//! mono alone. What is left to choose is what each channel sounds like by itself. Take a mono
//! sound x, M = x, and a side S(w) = s(w) X(w) at each frequency w. The two channels are
//! (1 + s) X and (1 - s) X, and they are as loud as each other, and as loud at every frequency,
//! only where |1 + s| = |1 - s| = a constant: where s is i times a real number of fixed size,
//!
//! ```text
//! s(w) = +- i width
//! ```
//!
//! the side a quarter of a cycle from the mid, its sign free at each frequency and nothing else.
//! That is the one side that keeps mono exact and both channels flat. Below about 1.5 kHz the
//! ear hears the phase between the ears, and a quarter cycle is heard as width; above it the ear
//! hears only level and the envelope, and a quarter cycle has the same envelope on both sides,
//! so it is heard in the middle. Up there the side must be made to lean, louder on one side at
//! some frequencies and on the other at the next, which costs each channel's flatness but not the
//! sum of their powers, nor mono.
//!
//! So: below the spread frequency f0, the side is the quarter cycle; above it, the quarter cycle
//! is turned further by a chain of first-order allpasses, `density` corners an octave from f0,
//! each turning it half a cycle, so the phase between side and mid, psi, falls about 180 degrees
//! times the density an octave. Where psi is 0 the left is louder, 1 + width against 1 - width;
//! where it is 180 degrees the right; at 90 and 270 neither. So the highs lean left and right in
//! turn, a whole turn every 2 / density octaves, spaced evenly in octaves as the ear's bands are,
//! where a Haas delay's comb crowds its teeth into the highs.
//!
//! The two are joined by a fourth-order Linkwitz-Riley crossover at f0: the quarter side is split
//! into its low pass and high pass, and only the high pass is turned. The two halves of a
//! Linkwitz-Riley pair are in phase with each other and with the allpass they add up to, and
//! their sizes add up to 1, so with the mid put through that allpass too, the low half is exactly
//! a quarter cycle from the mid, and the chain's own phase below f0 is cut off with the high
//! half. Around f0 the side is quieter, as the two halves part in phase: at a width of 1, f0 at
//! 1 kHz, and a density of 3, the two channels' powers are up to 2.5 dB under the 3 dB elsewhere,
//! at 1.1 to 1.2 kHz, and the image narrower there (`print_around_the_spread`, ignored, prints it).
//!
//! ```text
//! mid  = (l + r) / 2,  side = (l - r) / 2
//! (i, q) = Hilbert pair of mid                    (the frequency shifter's)
//! mid'  = allpass_f0(i)
//! side' = allpass_f0(first of the pair, of side)  (lined up with mid')
//! made  = width (lowpass_f0(q) + chain(highpass_f0(q)))
//! side' = side' + made, high-passed at mono below
//! left = mid' + side',  right = mid' - side'
//! ```
//!
//! For any width, density, and spread frequency, left + right = 2 mid': the mono sum is the sound
//! turned in phase, its level the same at every frequency. And as every part of the made side is
//! an allpass of the mid, the two channels' powers add up to (1 + width^2) times the mid's twice
//! over, at every frequency: the imager is width^2 louder in power in stereo, 3 dB at a width of
//! 1, and not at all in mono.
//!
//! Drift: each corner wanders by up to the drift in octaves either way, slowly, at about the
//! drift rate, each by a wander of its own (crate::drift), so which highs lean which way moves
//! as on a tape machine, and the mono sum still does not move at all.

use crate::crossover::{Section, warped};
use crate::drift::Drift;
use crate::hilbert::Quadrature;

/// The most corners a chain has.
pub const MOST_CORNERS: usize = 64;

/// How often the corners are moved, in samples of the imager's own count.
const REFRESH: u32 = 16;

/// The highest a corner goes.
const HIGHEST: f64 = 20_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Corner {
    /// Its frequency at rest, in hertz.
    hertz: f64,
    a: f64,
    x1: f64,
    y1: f64,
    drift: Drift,
}

/// One imager: a voice's.
#[derive(Clone, Debug)]
pub struct Imager {
    mid_pair: Quadrature,
    side_pair: Quadrature,
    mid_pass: Section,
    side_pass: Section,
    low: [Section; 2],
    high: [Section; 2],
    mono: Section,
    corners: [Corner; MOST_CORNERS],
    count: usize,
    /// The crossover's warped frequency.
    g: f32,
    rate: f64,
    /// Samples until the corners are moved, and whether they are at rest.
    until: u32,
    resting: bool,
}

/// SplitMix64's step, to seed each corner's wander apart from the others'.
fn seed_of(seed: u64, n: usize) -> u64 {
    let mut z = seed.wrapping_add((n as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A first-order allpass's coefficient for a corner at `hertz`.
#[inline]
fn coefficient(hertz: f64, rate: f64) -> f64 {
    let t = libm::tan(std::f64::consts::PI * (hertz / rate).min(0.45));
    (t - 1.0) / (t + 1.0)
}

impl Imager {
    /// An imager turning from `spread` hertz up, `density` corners an octave, at `rate`, its
    /// wanders drawn from `seed`.
    pub fn new(spread: f64, density: usize, rate: f64, seed: u64) -> Self {
        let top = HIGHEST.min(0.45 * rate);
        let density = density.max(1);
        let mut corners = [Corner {
            hertz: 0.0,
            a: 0.0,
            x1: 0.0,
            y1: 0.0,
            drift: Drift::new(1),
        }; MOST_CORNERS];
        let mut count = 0;
        while count < MOST_CORNERS {
            let hertz = spread * libm::exp2(count as f64 / density as f64);
            if hertz > top {
                break;
            }
            corners[count] = Corner {
                hertz,
                a: coefficient(hertz, rate),
                x1: 0.0,
                y1: 0.0,
                drift: Drift::new(seed_of(seed, count)),
            };
            count += 1;
        }
        Self {
            mid_pair: Quadrature::default(),
            side_pair: Quadrature::default(),
            mid_pass: Section::default(),
            side_pass: Section::default(),
            low: [Section::default(); 2],
            high: [Section::default(); 2],
            mono: Section::default(),
            corners,
            count,
            g: warped(spread as f32, (1.0 / rate) as f32),
            rate,
            until: 0,
            resting: true,
        }
    }

    /// Forgets the sound it holds; the corners' wanders go on where they were.
    pub fn clear(&mut self) {
        self.mid_pair = Quadrature::default();
        self.side_pair = Quadrature::default();
        self.mid_pass = Section::default();
        self.side_pass = Section::default();
        self.low = [Section::default(); 2];
        self.high = [Section::default(); 2];
        self.mono = Section::default();
        for corner in &mut self.corners[..self.count] {
            corner.x1 = 0.0;
            corner.y1 = 0.0;
        }
    }

    /// How many corners the chain has.
    pub fn corners(&self) -> usize {
        self.count
    }

    /// Moves the corners by their wanders, `drift` octaves at most, the wanders on by `rate`
    /// hertz over a refresh; or back to rest at no drift.
    fn refresh(&mut self, drift: f64, rate: f64) {
        if drift <= 0.0 {
            if !self.resting {
                for corner in &mut self.corners[..self.count] {
                    corner.a = coefficient(corner.hertz, self.rate);
                }
                self.resting = true;
            }
            return;
        }
        let periods = rate.max(0.0) * f64::from(REFRESH) / self.rate;
        for corner in &mut self.corners[..self.count] {
            let wander = corner.drift.next(periods);
            corner.a = coefficient(corner.hertz * libm::exp2(drift * wander), self.rate);
        }
        self.resting = false;
    }

    /// One sample of left and right: `width` the made side's size against the mid, `below` the
    /// mono-below frequency warped (nothing or less for none), `drift` in octaves and `rate` in
    /// hertz.
    #[inline]
    pub fn next(&mut self, l: f32, r: f32, width: f32, below: f32, drift: f32, rate: f32) -> [f32; 2] {
        if self.until == 0 {
            self.refresh(f64::from(drift.clamp(0.0, 2.0)), f64::from(rate));
            self.until = REFRESH;
        }
        self.until -= 1;
        let g = self.g;
        let (mid, side) = (0.5 * (l + r), 0.5 * (l - r));
        let (i, q) = self.mid_pair.next(mid);
        let mid = self.mid_pass.all_pass(i as f32, g);
        let side = self.side_pass.all_pass(self.side_pair.first(side) as f32, g);
        let q = q as f32;
        let [low_a, low_b] = &mut self.low;
        let low = low_b.low_pass(low_a.low_pass(q, g), g);
        let [high_a, high_b] = &mut self.high;
        let mut high = f64::from(high_b.high_pass(high_a.high_pass(q, g), g));
        for corner in &mut self.corners[..self.count] {
            let y = corner.a * (high - corner.y1) + corner.x1;
            corner.x1 = high;
            corner.y1 = y;
            high = y;
        }
        let mut side = side + width.clamp(0.0, 2.0) * (low + high as f32);
        if below > 0.0 {
            side = self.mono.high_pass(side, below);
        }
        [mid + side, mid - side]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// The level of a sine of `f` in each channel and in their sum, in dB against the sine, from
    /// an imager made by `make`.
    fn levels(f: f64, width: f32, make: impl Fn() -> Imager) -> [f64; 3] {
        let mut imager = make();
        let (mut l, mut r, mut m) = (0.0, 0.0, 0.0);
        let n = 96_000;
        for k in 0..n {
            let x = (std::f64::consts::TAU * f * k as f64 / RATE).sin() as f32;
            let [a, b] = imager.next(x, x, width, 0.0, 0.0, 0.0);
            if k >= n / 2 {
                l += f64::from(a).powi(2);
                r += f64::from(b).powi(2);
                m += f64::from(0.5 * (a + b)).powi(2);
            }
        }
        let sine = (n / 2) as f64 / 2.0;
        [l, r, m].map(|p| 10.0 * (p / sine).log10())
    }

    const BAND: [f64; 10] = [40.0, 120.0, 400.0, 900.0, 1500.0, 2700.0, 4000.0, 7000.0, 11_000.0, 16_000.0];

    #[test]
    fn the_mono_sum_is_the_sound_at_every_frequency() {
        for spread in [300.0, 1500.0, 30_000.0] {
            for f in BAND {
                let [_, _, m] = levels(f, 1.0, || Imager::new(spread, 3, RATE, 5));
                assert!(m.abs() < 0.02, "{spread} Hz up, {f} Hz: mono {m} dB");
            }
        }
    }

    #[test]
    fn with_no_spread_both_sides_are_flat_and_a_quarter_cycle_apart() {
        // At a width of 1, each side is |1 + i| = sqrt 2, 3 dB up, at every frequency.
        for f in BAND {
            let [l, r, _] = levels(f, 1.0, || Imager::new(30_000.0, 3, RATE, 5));
            // Within the pair's degree of a quarter cycle.
            assert!((l - 3.01).abs() < 0.15 && (r - 3.01).abs() < 0.15, "{f} Hz: {l} and {r} dB");
        }
    }

    #[test]
    fn below_the_spread_the_sides_are_flat_and_above_they_lean_in_turn() {
        let make = || Imager::new(1000.0, 3, RATE, 5);
        for f in [40.0, 120.0, 250.0] {
            let [l, r, _] = levels(f, 0.5, make);
            // |1 + i / 2|: 0.97 dB.
            assert!((l - 0.97).abs() < 0.1 && (r - 0.97).abs() < 0.1, "{f} Hz: {l} and {r} dB");
        }
        let (mut left, mut right) = (0, 0);
        let mut f = 3500.0;
        while f < 16_000.0 {
            let [l, r, _] = levels(f, 0.5, make);
            // The powers add up to (1 + width^2) twice over, whichever way it leans.
            let sum = 10.0 * ((10f64.powf(l / 10.0) + 10f64.powf(r / 10.0)) / 2.0).log10();
            assert!((sum - 0.97).abs() < 0.1, "{f} Hz: powers {sum} dB");
            if l > r + 3.0 {
                left += 1;
            }
            if r > l + 3.0 {
                right += 1;
            }
            f *= 2f64.powf(1.0 / 12.0);
        }
        assert!(left >= 4 && right >= 4, "{left} leaning left and {right} right");
    }

    #[test]
    #[ignore]
    fn print_around_the_spread() {
        let make = || Imager::new(1000.0, 3, RATE, 5);
        let mut f = 250.0;
        while f < 8000.0 {
            let [l, r, _] = levels(f, 1.0, make);
            let sum = 10.0 * ((10f64.powf(l / 10.0) + 10f64.powf(r / 10.0)) / 2.0).log10();
            println!("{f:.0} Hz: left {l:.2}, right {r:.2}, powers {sum:.2} dB");
            f *= 2f64.powf(1.0 / 12.0);
        }
    }

    #[test]
    fn drifting_moves_the_sides_and_not_the_sum() {
        let mut still = Imager::new(1000.0, 3, RATE, 5);
        let mut moving = Imager::new(1000.0, 3, RATE, 5);
        let mut parted = 0.0f32;
        for k in 0..96_000 {
            let x = (std::f64::consts::TAU * 5000.0 * k as f64 / RATE).sin() as f32;
            let [a, b] = still.next(x, x, 1.0, 0.0, 0.0, 0.0);
            let [c, d] = moving.next(x, x, 1.0, 0.0, 0.5, 2.0);
            assert!(((a + b) - (c + d)).abs() < 1e-5, "{k}");
            parted = parted.max((a - c).abs());
        }
        assert!(parted > 0.1, "{parted}");
    }

    #[test]
    fn a_stereo_sound_keeps_its_own_side() {
        // A width of nothing: the sound turned in phase, the same turn on both sides, so its mid
        // and side are each as loud as they were.
        let mut imager = Imager::new(1000.0, 3, RATE, 5);
        let (mut side_in, mut side_out) = (0.0, 0.0);
        for k in 0..96_000 {
            let l = (std::f64::consts::TAU * 440.0 * k as f64 / RATE).sin() as f32;
            let r = (std::f64::consts::TAU * 660.0 * k as f64 / RATE).sin() as f32;
            let [a, b] = imager.next(l, r, 0.0, 0.0, 0.0, 0.0);
            if k >= 48_000 {
                side_in += f64::from(l - r).powi(2);
                side_out += f64::from(a - b).powi(2);
            }
        }
        assert!((10.0 * (side_out / side_in).log10()).abs() < 0.02);
    }
}
