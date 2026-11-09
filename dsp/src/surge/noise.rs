//! Surge XT's scene noise, the noise source of a scene's mixer, in both its generators: the legacy
//! noise (`generate_legacy_noise` in Surge's src/common/dsp/SurgeVoice.cpp, with sst-basic-blocks'
//! `correlated_noise_o2mk2_supplied_value`) and the tilt noise of Surge XT 1.4 on
//! (`generate_tilt_noise`, src/common/dsp/TiltNoiseAdapter.cpp, sst-effects' TiltNoise, and
//! sst-filters' FastTiltNoiseFilter) (GPL-3.0-or-later; CREDITS.md, section 1).
//!
//! It runs at twice the host's rate in blocks of 64, its colour and level taken at each block's
//! start. Colour is Surge's Noise Color, -1 to 1.
//!
//! The legacy noise draws a uniform number from -1 to 1 every second sample (so once a sample at
//! the host's rate, held for two at twice it) and passes it through two one-pole stages whose
//! coefficient the colour sets, scaled back towards the white noise's loudness:
//!
//! ```text
//! w = 0.8 |colour|; w = 2w - w^2; f = w with colour's sign
//! s2 = r (1 - w) - f s2;  s1 = s2 (1 - w) - f s1;  out = s1 / sqrt(1 - w)
//! ```
//!
//! then times the level, a line across the block (Surge's `osclevels`).
//!
//! The tilt noise draws a number every sample, times an attenuation of colour * 6 dB (times -4
//! where that is above 0, so violet is quieter by up to 24 dB and red by 6), and passes it through
//! eleven of Andy Simper's state variable shelves in series, at 20, 40, ... 20,480 Hz, a resonance
//! of k = 1.86, each with a gain of colour * 3 dB: the first four and the seventh and eighth low
//! shelves cut by it, the others high shelves raised by it, together a slope of about colour * 6 dB
//! an octave. The shelves are run as Surge runs them, a sample passing one stage a sample (so eleven
//! late, which noise does not mind), primed with eleven draws when the voice begins, their gains
//! moving in a line across each block. Then times the level, its own line. In stereo the two sides
//! are drawn apart and go through Surge's width, which here fades both in over the first few
//! blocks (Surge's width interpolators begin at 0 and are smoothed a quarter of the way to 1 a
//! block, so the stereo tilt noise rises over about 10 ms of a note).
//!
//! Surge designs the tilt noise's shelves at the host's sample rate though it runs them at twice
//! it (its adapter gives TiltNoise `storage->samplerate`), so their corners are at twice their
//! nominal frequencies; the port does the same. Its `fasttan` is kept, as it sets the shelves'
//! corners.
//!
//! Where it differs from Surge:
//!
//! * the random numbers are each voice's own stream ([`Random`]), seeded by the voice, in place of
//!   Surge's clock-seeded generators shared by all voices, so a render is the same every time and
//!   the noise's statistics, not its samples, are Surge's;
//! * the legacy noise's `rsqrt_ss`, an approximation to 12 bits, is an exact 1 / sqrt.
//!
//! Odd in Surge, kept: TiltNoiseAdapter's stereo switch tests the noise colour parameter's id for
//! its stereo bit, not its deform type; the id is 43, odd, so TiltNoise's own switch is on whenever
//! the filter block is Wide, and as SurgeVoice calls its stereo path only for Wide and stereo, it
//! comes to the same.
//!
//! Tested below: the legacy noise's colour as its formula has it (white flat, red falling, violet
//! rising, by the correlation of neighbouring samples), the tilt noise's slope across the octaves,
//! the shelf stage against the SVF's equations, mono's two sides the same and stereo's apart.

use super::BLOCK_OS;
use super::common::{Lipol, Random};
use super::fx_tone::db_to_linear;

/// Which of Surge's generators: the noise colour's deform bit 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Generator {
    /// Surge's "Legacy (<XT 1.4)".
    #[default]
    Legacy,
    /// Surge's "Tilt Filter".
    Tilt,
}

/// sst-basic-blocks' `fasttan`, a Padé approximant good from -pi/2 to pi/2.
#[inline]
fn fasttan(x: f32) -> f32 {
    let x2 = x * x;
    let numerator = x * (-135135.0 + x2 * (17325.0 + x2 * (-378.0 + x2)));
    let denominator = -135135.0 + x2 * (62370.0 + x2 * (-3150.0 + 28.0 * x2));
    numerator / denominator
}

const STAGES: usize = 11;
/// The stages that are low shelves (cut by the gain); the rest are high shelves.
const LOW: [bool; STAGES] = [true, true, true, true, false, false, true, true, false, false, false];
/// The shelves' k, for a resonance of 0.07.
const K: f32 = 1.86;

/// sst-filters' FastTiltNoiseFilter: eleven SVF shelves, a sample passing one a step.
#[derive(Clone, Copy, Debug, PartialEq)]
struct TiltFilter {
    queue: [f32; STAGES],
    ic1: [f32; STAGES],
    ic2: [f32; STAGES],
    a1: [f32; STAGES],
    a2: [f32; STAGES],
    a3: [f32; STAGES],
    m: [[f32; STAGES]; 3],
    d: [[f32; STAGES]; 3],
    first_block: bool,
}

impl TiltFilter {
    /// Designed at `rate_inv` (one over the rate), the gain `gain` dB, primed with `noise`.
    fn new(rate_inv: f32, noise: &[f32; STAGES], gain: f32) -> Self {
        let mut f = Self {
            queue: [0.0; STAGES],
            ic1: [0.0; STAGES],
            ic2: [0.0; STAGES],
            a1: [0.0; STAGES],
            a2: [0.0; STAGES],
            a3: [0.0; STAGES],
            m: [[0.0; STAGES]; 3],
            d: [[0.0; STAGES]; 3],
            first_block: true,
        };
        for i in 0..STAGES {
            let freq = libm::pow(2.0, (i + 1) as f64) * 10.0;
            let g = fasttan((core::f64::consts::PI * freq * f64::from(rate_inv)) as f32);
            let gk = g + K;
            f.a1[i] = 1.0 / (1.0 + g * gk);
            f.a2[i] = g * f.a1[i];
            f.a3[i] = g * f.a2[i];
        }
        f.m = Self::coefficients(gain);
        for &x in noise {
            f.step(x);
        }
        f
    }

    /// The mixing coefficients m0, m1, m2 of each stage at `gain` dB.
    fn coefficients(gain: f32) -> [[f32; STAGES]; 3] {
        let neg = db_to_linear(-gain);
        let pos = db_to_linear(gain);
        let mut m = [[0.0; STAGES]; 3];
        for i in 0..STAGES {
            if LOW[i] {
                let a = neg;
                m[0][i] = 1.0;
                m[1][i] = K * (a - 1.0);
                m[2][i] = a * a - 1.0;
            } else {
                let a = pos;
                m[0][i] = a * a;
                m[1][i] = (K * (1.0 - a)) * a;
                m[2][i] = 1.0 - a * a;
            }
        }
        m
    }

    /// The block's gain: its coefficients move from where they were to it across the block, the
    /// first block's at once.
    fn set_block(&mut self, gain: f32) {
        let target = Self::coefficients(gain);
        if self.first_block {
            self.m = target;
            self.first_block = false;
        }
        let obs = 1.0 / BLOCK_OS as f32;
        for j in 0..3 {
            for i in 0..STAGES {
                self.d[j][i] = (target[j][i] - self.m[j][i]) * obs;
            }
        }
    }

    /// One step: `vin` into the first stage, every stage run once, the last stage's out.
    #[inline]
    fn step(&mut self, vin: f32) -> f32 {
        for i in (1..STAGES).rev() {
            self.queue[i] = self.queue[i - 1];
        }
        self.queue[0] = vin;
        for i in 0..STAGES {
            let v3 = self.queue[i] - self.ic2[i];
            let v1 = self.a1[i] * self.ic1[i] + self.a2[i] * v3;
            let v2 = self.ic2[i] + (self.a2[i] * self.ic1[i] + self.a3[i] * v3);
            self.ic1[i] = 2.0 * v1 - self.ic1[i];
            self.ic2[i] = 2.0 * v2 - self.ic2[i];
            self.queue[i] = self.m[0][i] * self.queue[i] + (self.m[1][i] * v1 + self.m[2][i] * v2);
        }
        self.queue[STAGES - 1]
    }

    /// One step inside a block, the coefficients moved on after it.
    #[inline]
    fn block_step(&mut self, vin: f32) -> f32 {
        let out = self.step(vin);
        for j in 0..3 {
            for i in 0..STAGES {
                self.m[j][i] += self.d[j][i];
            }
        }
        out
    }
}

/// sst-basic-blocks' lipol_sse moved by `set_target_smoothed`: a quarter of the way to its aim a
/// block, a line across the block, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
struct Smoothed {
    current: f32,
    target: f32,
}

impl Smoothed {
    fn aim(&mut self, f: f32) {
        self.current = self.target;
        self.target = 0.25 * f + 0.75 * self.target;
    }

    fn at(&self, k: usize) -> f32 {
        let step = (self.target - self.current) * (4.0 / BLOCK_OS as f32);
        self.current + step * ((k + 1) as f32 * 0.25)
    }
}

/// One voice of Surge's scene noise at twice the host's rate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneNoise {
    pub generator: Generator,
    /// Drawn apart on each side (Surge's stereo, which it has only in its Wide configuration).
    pub stereo: bool,
    rate_inv: f32,
    random: Random,
    k: usize,
    colour: f32,
    level: Lipol,
    // The legacy noise.
    legacy: [[f32; 2]; 2],
    held: [f32; 2],
    // The tilt noise.
    filters: [TiltFilter; 2],
    atten: Lipol,
    width: Smoothed,
}

impl SceneNoise {
    /// A voice's noise at a host's `sample_rate`, its numbers drawn from `seed`'s stream.
    pub fn new(generator: Generator, stereo: bool, sample_rate: f64, seed: u64) -> Self {
        let rate_inv = (1.0 / sample_rate) as f32;
        let filter = TiltFilter::new(rate_inv, &[0.0; STAGES], 0.0);
        Self {
            generator,
            stereo,
            rate_inv,
            random: Random::new(seed),
            k: 0,
            colour: 0.0,
            level: Lipol::default(),
            legacy: [[0.0; 2]; 2],
            held: [0.0; 2],
            filters: [filter; 2],
            atten: Lipol::default(),
            width: Smoothed::default(),
        }
    }

    #[inline]
    fn draw(&mut self) -> f32 {
        self.random.unit() * 2.0 - 1.0
    }

    fn clamp_colour(colour: f32) -> f32 {
        if colour.is_finite() { colour.clamp(-1.0, 1.0) } else { 0.0 }
    }

    /// A note begins with `colour`: the stages emptied and the tilt's shelves primed, as a new
    /// voice of Surge's is. The random stream goes on.
    pub fn begin(&mut self, colour: f32) {
        let colour = Self::clamp_colour(colour);
        self.k = 0;
        self.level = Lipol::default();
        self.atten = Lipol::default();
        self.width = Smoothed::default();
        self.legacy = [[0.0; 2]; 2];
        self.held = [0.0; 2];
        let mut noise = [[0.0f32; STAGES]; 2];
        for i in 0..STAGES {
            noise[0][i] = self.draw();
            noise[1][i] = self.draw();
        }
        let slope = (colour * 6.0).clamp(-6.0, 6.0) / 2.0;
        self.filters =
            [TiltFilter::new(self.rate_inv, &noise[0], slope), TiltFilter::new(self.rate_inv, &noise[1], slope)];
    }

    /// Whether the next sample begins a block of 64, when [`Self::begin_block`] is due.
    #[inline]
    pub fn at_block_start(&self) -> bool {
        self.k == 0
    }

    /// The block's colour, -1 to 1, and level, a multiplier (Surge's amplitude cubed).
    pub fn begin_block(&mut self, colour: f32, level: f32) {
        let level = if level.is_finite() { level } else { 0.0 };
        self.colour = Self::clamp_colour(colour);
        match self.generator {
            Generator::Legacy => self.level.set_target(level.max(0.0)),
            Generator::Tilt => {
                self.level.set_target(level);
                let mut tilt = self.colour * 6.0;
                let slope = tilt.clamp(-6.0, 6.0) / 2.0;
                if tilt > 0.0 {
                    tilt *= -4.0;
                }
                self.atten.set_target(db_to_linear(tilt));
                if self.stereo {
                    self.width.aim(1.0);
                }
                for f in &mut self.filters {
                    f.set_block(slope);
                }
            }
        }
    }

    /// The next sample at twice the rate, left and right.
    #[inline]
    pub fn next(&mut self) -> [f32; 2] {
        let k = self.k;
        self.k = (k + 1) % BLOCK_OS;
        let level = self.level.at(k, BLOCK_OS);
        match self.generator {
            Generator::Legacy => {
                if k % 2 == 0 {
                    self.held[0] = self.legacy_step(0);
                    self.held[1] = if self.stereo { self.legacy_step(1) } else { self.held[0] };
                }
                [self.held[0] * level, self.held[1] * level]
            }
            Generator::Tilt => {
                let atten = self.atten.at(k, BLOCK_OS);
                if self.stereo {
                    let l = self.draw() * atten;
                    let r = self.draw() * atten;
                    let w = self.width.at(k);
                    let mid = 0.5 * (l + r) * w;
                    let side = 0.5 * (l - r) * w;
                    let l = self.filters[0].block_step(mid + side);
                    let r = self.filters[1].block_step(mid - side);
                    [l * level, r * level]
                } else {
                    let x = self.draw() * atten;
                    let out = self.filters[0].block_step(x) * level;
                    [out, out]
                }
            }
        }
    }

    /// sst-basic-blocks' `correlated_noise_o2mk2_supplied_value` on side `side`.
    #[inline]
    fn legacy_step(&mut self, side: usize) -> f32 {
        let r = self.draw();
        let wf = self.colour;
        let mut wfabs = wf.abs() * 0.8;
        wfabs = 2.0 * wfabs - wfabs * wfabs;
        let wf = if wf > 0.0 { wfabs } else { -wfabs };
        let m = 1.0 / (1.0 - wfabs).sqrt();
        let [s1, s2] = &mut self.legacy[side];
        *s2 = r * (1.0 - wfabs) - wf * *s2;
        *s1 = *s2 * (1.0 - wfabs) - wf * *s1;
        *s1 * m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn run(generator: Generator, stereo: bool, colour: f32, n: usize) -> Vec<[f32; 2]> {
        let mut noise = SceneNoise::new(generator, stereo, RATE, 7);
        noise.begin(colour);
        (0..n)
            .map(|_| {
                if noise.at_block_start() {
                    noise.begin_block(colour, 1.0);
                }
                noise.next()
            })
            .collect()
    }

    /// The correlation of neighbouring samples at the host's rate (every other sample).
    fn neighbours(x: &[f32]) -> f64 {
        let y: Vec<f64> = x.iter().step_by(2).map(|&v| f64::from(v)).collect();
        let num: f64 = y.windows(2).map(|w| w[0] * w[1]).sum();
        let den: f64 = y.iter().map(|v| v * v).sum();
        num / den
    }

    /// The legacy noise: white is uncorrelated, red's neighbours alike, violet's opposite; each
    /// held for two samples at twice the rate.
    #[test]
    fn the_legacy_colour_sets_the_correlation() {
        let left =
            |colour: f32| run(Generator::Legacy, false, colour, 200_000).iter().map(|s| s[0]).collect::<Vec<_>>();
        let white = left(0.0);
        assert!(white.chunks(2).all(|c| c[0] == c[1]));
        assert!(neighbours(&white).abs() < 0.02, "{}", neighbours(&white));
        // White uniform noise from -1 to 1 has a power of 1/3.
        let power = white.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / white.len() as f64;
        assert!((power - 1.0 / 3.0).abs() < 0.01, "{power}");
        assert!(neighbours(&left(1.0)) < -0.5, "{}", neighbours(&left(1.0)));
        assert!(neighbours(&left(-1.0)) > 0.5, "{}", neighbours(&left(-1.0)));
    }

    /// The power of `x` (at twice the rate) in the octave from `low` Hz, by a plain DFT summed over
    /// the octave's bins.
    fn octave_power(x: &[f32], low: f64) -> f64 {
        let n = 8192;
        let rate = 2.0 * RATE;
        let mut total = 0.0;
        let mut count = 0;
        for chunk in x.chunks_exact(n).take(6) {
            let lo = (low * n as f64 / rate) as usize;
            let hi = (2.0 * low * n as f64 / rate) as usize;
            for bin in lo..hi {
                let w = std::f64::consts::TAU * bin as f64 / n as f64;
                let (mut re, mut im) = (0.0, 0.0);
                for (t, &v) in chunk.iter().enumerate() {
                    re += f64::from(v) * (w * t as f64).cos();
                    im += f64::from(v) * (w * t as f64).sin();
                }
                total += re * re + im * im;
                count += 1;
            }
        }
        total / count as f64
    }

    /// The tilt noise slopes by its colour: flat at 0; at -1 (red) each octave quieter than the
    /// last by several dB; at 1 (violet) louder.
    #[test]
    fn the_tilt_colour_sets_the_slope() {
        let db = |colour: f32, low: f64| {
            let x: Vec<f32> =
                run(Generator::Tilt, false, colour, 6 * 8192 + 64).iter().skip(64).map(|s| s[0]).collect();
            10.0 * octave_power(&x, low).log10()
        };
        let slope = |colour: f32| db(colour, 2_000.0) - db(colour, 500.0);
        let white = slope(0.0);
        assert!(white.abs() < 1.5, "white {white}");
        // Two octaves apart: about 12 dB at the extremes, on the shelves' nominal slope of 6 an
        // octave (their corners are at twice their nominal frequencies, the slope the same).
        let red = slope(-1.0);
        assert!(red < -8.0 && red > -16.0, "red {red}");
        let violet = slope(1.0);
        assert!(violet > 8.0 && violet < 16.0, "violet {violet}");
    }

    /// One SVF shelf against the trapezoidal SVF's equations solved directly: a step through a low
    /// shelf at 0 dB is passed unchanged, and with a cut, its DC is cut by the shelf's gain squared.
    #[test]
    fn a_low_shelf_cuts_dc_by_its_gain_squared() {
        let mut f = TiltFilter::new((1.0 / RATE) as f32, &[0.0; STAGES], 0.0);
        f.set_block(0.0);
        let mut out = 0.0;
        for _ in 0..20_000 {
            out = f.step(1.0);
        }
        assert!((out - 1.0).abs() < 1e-3, "{out}");
        // At 3 dB each, six low shelves at DC give (10^(-3/20))^2 each, the high shelves 1.
        let mut f = TiltFilter::new((1.0 / RATE) as f32, &[0.0; STAGES], 3.0);
        f.set_block(3.0);
        for _ in 0..200_000 {
            out = f.step(1.0);
        }
        let expected = libm::powf(10.0, -3.0 / 20.0).powi(12);
        assert!((out / expected - 1.0).abs() < 0.02, "{out} against {expected}");
    }

    #[test]
    fn mono_is_the_same_on_both_sides_and_stereo_is_not() {
        for generator in [Generator::Legacy, Generator::Tilt] {
            let mono = run(generator, false, 0.3, 4096);
            assert!(mono.iter().all(|s| s[0] == s[1]));
            let stereo = run(generator, true, 0.3, 4096);
            assert!(stereo.iter().filter(|s| s[0] != s[1]).count() > 4000);
        }
    }

    /// The stereo tilt noise fades in over its first blocks, as Surge's width interpolators do.
    #[test]
    fn the_stereo_tilt_noise_fades_in() {
        let x = run(Generator::Tilt, true, 0.0, 64 * 40);
        let power = |s: &[[f32; 2]]| s.iter().map(|v| f64::from(v[0]).powi(2)).sum::<f64>() / s.len() as f64;
        // Past the eleven primed samples, the first block's width is at most a quarter.
        let (early, late) = (power(&x[16..64]), power(&x[64 * 30..]));
        assert!(early < 0.1 * late, "{early} against {late}");
    }
}
