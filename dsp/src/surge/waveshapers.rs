//! Surge XT's waveshapers, ported from the Surge Synth Team's sst-waveshapers (GPL-3.0-or-later;
//! CREDITS.md, section 1): every shape of its `WaveshaperType`, from Off to Sine Fold, one sample
//! of one channel at a time. Surge runs them four voices to a SIMD register; here each is the same
//! arithmetic on one float, in the same order, so that the scene's waveshaper
//! (scene_waveshaper.rs), and later Surge's WaveShaper and Distortion effects, can share them.
//!
//! Each shape is a function of the sound, the drive (a gain, not decibels), and a little state,
//! Surge's `QuadWaveshaperState`: four registers and an `init` flag. The families:
//!
//! * Saturators: Soft, Surge's rational tanh `x (27 + x^2) / (27 + 9 x^2)` held within 1; Hard, a
//!   clip at 1; Asymmetric, a shifted tanh read from a table of 1024; Medium (ZamSat),
//!   `2x - sgn(x) x^2` after a clip; OJD, linear in the middle with parabolic knees to -1 and 1.
//! * Effects: Sine, a sine table read at `256 x` so that a drive of 2 reaches its peaks, clipped
//!   past them, and Sine Fold, the same table read round and round; Digital, the sound quantised
//!   to sixteenths of the drive.
//! * Harmonics: Soft Harmonic 2 to 5, the Chebyshev polynomial T2 to T5 of the sound held within
//!   1, through a DC blocker, then Soft; Additive 1+2 to Additive Square 3, Soft of 0.66 times the
//!   sound, then a sum of Chebyshev polynomials, those with even terms through a DC blocker.
//! * Rectifiers: Full Wave, Half Wave Positive and Negative, each after a clip, and Soft Rectifier
//!   (`2|x| - 1`, then a DC blocker, then Soft), each antialiased by its antiderivative (ADAA).
//! * Wavefolders: Single, Double, and West Coast Fold, piecewise-linear curves through Surge's
//!   points (the last from Esqueda, Pontynen, Valimaki, and Parker's Buchla 259 paper, DAFx-17),
//!   each antialiased by its antiderivative; Soft Single Fold, `x / (0.4 + 0.7 x^2)`; Linear Fold,
//!   a triangle of period 4 (Vital's, by way of Surge).
//! * Fuzzes: the sound clipped (or Soft) and read through a table of the line with a fixed noise
//!   added at every entry, then a DC blocker.
//! * Trigonometric: `x - sin(pi x)`, `x + (1 - |x|) sin(n pi x)`, `sin(n pi x)`, and
//!   `(1 - |x|) sin(n pi x)`, tabulated at 1024 or 2048 places over -1 to 1 and read after a clip.
//!
//! The antiderivative's step, Surge's ADAA:
//!
//! ```text
//! (f, F) = curve and its antiderivative at x
//! y = f                        if |x - x'| < 0.0001 or init
//!     (F - F') / (x - x')      otherwise
//! x' = x, F' = F
//! ```
//!
//! and its DC blocker, `y = x - x' + 0.9999 y'`. Surge sets `init` at the start of every block of
//! its scene, so the first sample of each block takes the curve itself; the scene's waveshaper
//! does the same.
//!
//! Surge reads its tables by rounding the position to the nearest entry (the processor's
//! conversion, ties to even) and going on from it by the remainder, which may be negative, so a
//! position just below an entry is read on the line from it to the entry above; this reads them
//! the same way, out to where Surge clamps them.
//!
//! Where it differs from Surge:
//!
//! * Surge's reciprocals are the processor's approximate ones (to 12 bits) in Soft (and so every
//!   shape built on it), Soft Single Fold, Digital, and the antiderivative's step; here they are
//!   divisions.
//! * The fuzzes' noise is drawn as libstdc++ and libc++ draw `uniform_real_distribution<float>`
//!   from `minstd_rand` seeded 2112, as Surge does on macOS and Linux; Windows' library draws it
//!   otherwise. Surge's Fuzz and Fuzz Soft Clip each keep a table of their own drawn from one
//!   stream, so the one played first in a session gets the first 1025 draws and the other the
//!   next; here both get the first, as either does when it is the only one played.
//! * Linear Fold and Sine Fold are sst-waveshapers' but not in Surge XT 1.x's list (it builds the
//!   library without them); they are here at the end of the list as the library has them.
//!
//! Tested below: each curve at known points against Surge's formulas, every table against the
//! formula it tabulates, the antiderivative steps against the mean of their curves, the folders'
//! antiderivatives continuous, and every shape finite and bounded on a loud sweep.

use std::f64::consts::PI;
use std::sync::OnceLock;

/// The shapes, in sst-waveshapers' order: a shape's index is Surge's `WaveshaperType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    None,
    Soft,
    Hard,
    Asym,
    Sine,
    Digital,
    Cheby2,
    Cheby3,
    Cheby4,
    Cheby5,
    FullWave,
    HalfPositive,
    HalfNegative,
    SoftRectifier,
    SingleFold,
    DualFold,
    WestFold,
    Add12,
    Add13,
    Add14,
    Add15,
    Add12345,
    AddSaw3,
    AddSquare3,
    Fuzz,
    FuzzSoft,
    FuzzHeavy,
    FuzzCenter,
    FuzzSoftEdge,
    SinPlusX,
    Sin2xPlusX,
    Sin3xPlusX,
    Sin7xPlusX,
    Sin10xPlusX,
    Cycle2,
    Cycle7,
    Cycle10,
    Cycle2Bound,
    Cycle7Bound,
    Cycle10Bound,
    Medium,
    Ojd,
    SoftFold,
    LinearFold,
    SineFold,
}

impl Shape {
    /// Every shape, in order.
    pub const ALL: [Shape; 45] = [
        Shape::None,
        Shape::Soft,
        Shape::Hard,
        Shape::Asym,
        Shape::Sine,
        Shape::Digital,
        Shape::Cheby2,
        Shape::Cheby3,
        Shape::Cheby4,
        Shape::Cheby5,
        Shape::FullWave,
        Shape::HalfPositive,
        Shape::HalfNegative,
        Shape::SoftRectifier,
        Shape::SingleFold,
        Shape::DualFold,
        Shape::WestFold,
        Shape::Add12,
        Shape::Add13,
        Shape::Add14,
        Shape::Add15,
        Shape::Add12345,
        Shape::AddSaw3,
        Shape::AddSquare3,
        Shape::Fuzz,
        Shape::FuzzSoft,
        Shape::FuzzHeavy,
        Shape::FuzzCenter,
        Shape::FuzzSoftEdge,
        Shape::SinPlusX,
        Shape::Sin2xPlusX,
        Shape::Sin3xPlusX,
        Shape::Sin7xPlusX,
        Shape::Sin10xPlusX,
        Shape::Cycle2,
        Shape::Cycle7,
        Shape::Cycle10,
        Shape::Cycle2Bound,
        Shape::Cycle7Bound,
        Shape::Cycle10Bound,
        Shape::Medium,
        Shape::Ojd,
        Shape::SoftFold,
        Shape::LinearFold,
        Shape::SineFold,
    ];

    /// Surge's names for them, `wst_names`, in the same order.
    pub const NAMES: [&'static str; 45] = [
        "Off",
        "Soft",
        "Hard",
        "Asymmetric",
        "Sine",
        "Digital",
        "Soft Harmonic 2",
        "Soft Harmonic 3",
        "Soft Harmonic 4",
        "Soft Harmonic 5",
        "Full Wave",
        "Half Wave Positive",
        "Half Wave Negative",
        "Soft Rectifier",
        "Single Fold",
        "Double Fold",
        "West Coast Fold",
        "Additive 1+2",
        "Additive 1+3",
        "Additive 1+4",
        "Additive 1+5",
        "Additive 12345",
        "Additive Saw 3",
        "Additive Square 3",
        "Fuzz",
        "Fuzz Soft Clip",
        "Heavy Fuzz",
        "Fuzz Center",
        "Fuzz Soft Edge",
        "Sin+x",
        "Sin 2x + x",
        "Sin 3x + x",
        "Sin 7x + x",
        "Sin 10x + x",
        "2 Cycle",
        "7 Cycle",
        "10 Cycle",
        "2 Cycle Bound",
        "7 Cycle Bound",
        "10 Cycle Bound",
        "Medium",
        "OJD",
        "Soft Single Fold",
        "Linear Fold",
        "Sine Fold",
    ];

    /// Surge's index of it, `WaveshaperType`.
    pub fn index(self) -> usize {
        self as usize
    }

    /// The shape of Surge's index, None past the last.
    pub fn of_index(index: usize) -> Option<Shape> {
        Self::ALL.get(index).copied()
    }

    pub fn name(self) -> &'static str {
        Self::NAMES[self.index()]
    }

    /// Whether the shape keeps a state from sample to sample: an antiderivative's step or a DC
    /// blocker.
    pub fn has_state(self) -> bool {
        use Shape::*;
        matches!(
            self,
            Cheby2
                | Cheby3
                | Cheby4
                | Cheby5
                | FullWave
                | HalfPositive
                | HalfNegative
                | SoftRectifier
                | SingleFold
                | DualFold
                | WestFold
                | Add12
                | Add14
                | Add12345
                | AddSaw3
                | Fuzz
                | FuzzSoft
                | FuzzHeavy
                | FuzzCenter
                | FuzzSoftEdge
        )
    }
}

/// What a shape keeps between samples, Surge's `QuadWaveshaperState` for one voice: four
/// registers, and whether the next antiderivative step is to take the curve itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    pub r: [f32; 4],
    pub init: bool,
}

impl Default for State {
    /// Surge's registers as a voice begins: all 0, and the first step the curve's own.
    fn default() -> Self {
        Self { r: [0.0; 4], init: true }
    }
}

// ---------------------------------------------------------------------------------------------
// The processor's operations as Surge uses them.

/// `_mm_cvtps_epi32`: to the nearest whole number, ties to even, and the integer indefinite
/// (i32::MIN) where it does not fit or is not a number.
#[inline(always)]
fn cvtps(x: f32) -> i32 {
    let r = x.round_ties_even();
    if (-2_147_483_648.0..2_147_483_648.0).contains(&r) { r as i32 } else { i32::MIN }
}

/// `_mm_packs_epi32`'s saturation to 16 bits.
#[inline(always)]
fn packs(e: i32) -> i32 {
    e.clamp(-32768, 32767)
}

/// `_mm_min_ps`: the second where either is not a number.
#[inline(always)]
fn min_ps(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

/// `_mm_max_ps`: the second where either is not a number.
#[inline(always)]
fn max_ps(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

/// 1 where x >= 0, else -1, as Surge's `sgn` from `cmpge_ps`.
#[inline(always)]
fn sgn(x: f32) -> f32 {
    if x >= 0.0 { 1.0 } else { -1.0 }
}

// ---------------------------------------------------------------------------------------------
// Tables.

/// The table size of `WaveshaperTables`.
pub const TABLE_SIZE: usize = 1024;

/// A piecewise-linear curve and its antiderivative, Surge's `FolderADAA`.
#[derive(Clone, Debug)]
pub struct Folder {
    pub xs: Vec<f32>,
    pub ys: Vec<f32>,
    pub slopes: Vec<f32>,
    pub intercepts: Vec<f32>,
}

impl Folder {
    fn new(xs: &[f32], ys: &[f32]) -> Self {
        let pts = xs.len();
        let mut slopes = vec![0.0f32; pts];
        let mut intercepts = vec![0.0f32; pts];
        intercepts[0] = -xs[0] * ys[0];
        for i in 0..pts - 1 {
            let dx = xs[i + 1] - xs[i];
            slopes[i] = (ys[i + 1] - ys[i]) / dx;
            let v_left = slopes[i] * dx * dx / 2.0 + ys[i] * xs[i + 1] + intercepts[i];
            let v_right = ys[i + 1] * xs[i + 1];
            intercepts[i + 1] = -v_right + v_left;
        }
        Self { xs: xs.to_vec(), ys: ys.to_vec(), slopes, intercepts }
    }

    /// The curve and its antiderivative at x; both 0 outside the outermost points, as Surge's are.
    #[inline]
    pub fn evaluate(&self, x: f32) -> (f32, f32) {
        let pts = self.xs.len();
        let (mut f, mut ad) = (0.0f32, 0.0f32);
        for i in 0..pts - 1 {
            if x >= self.xs[i] && x < self.xs[i + 1] {
                let ox = x - self.xs[i];
                f += self.slopes[i] * ox + self.ys[i];
                ad += (ox * ox) * (self.slopes[i] * 0.5) + (self.ys[i] * x + self.intercepts[i]);
            }
        }
        (f, ad)
    }
}

/// Every table the shapes read, made once: Surge's `WaveshaperTables` and the static tables of
/// its `TableEval`s and folders.
pub struct Tables {
    /// `WaveshaperTables`: the tanh, the hard curve, the shifted tanh, a sine, and the tanh again
    /// (the digital entry), each of 1024 at 32 entries a unit around entry 512 (the sine's a cycle
    /// over the table).
    pub soft: Vec<f32>,
    pub hard: Vec<f32>,
    pub asym: Vec<f32>,
    pub sine: Vec<f32>,
    pub digital: Vec<f32>,
    /// The fuzzes' tables, N + 1 entries over -1 to 1.
    pub fuzz: Vec<f32>,
    pub fuzz_heavy: Vec<f32>,
    pub fuzz_center: Vec<f32>,
    pub fuzz_edge: Vec<f32>,
    /// `x - sin(pi x)`, 1025 entries.
    pub sin_plus_x: Vec<f32>,
    /// `x + (1 - |x|) sin(n pi x)` for n of 2, 3, 7, 10; 2049 entries each.
    pub sin_nx_plus_x: [Vec<f32>; 4],
    /// `sin(n pi x)` for n of 2, 7, 10.
    pub sin_nx: [Vec<f32>; 3],
    /// `(1 - |x|) sin(n pi x)` for n of 2, 7, 10.
    pub sin_nx_bound: [Vec<f32>; 3],
    pub single_fold: Folder,
    pub dual_fold: Folder,
    pub west_fold: Folder,
}

/// `shafted_tanh` of WaveshaperTables.h.
fn shafted_tanh(x: f64) -> f64 {
    (libm::exp(x) - libm::exp(-x * 1.2)) / (libm::exp(x) + libm::exp(-x))
}

/// The C++ standard library's `minstd_rand` (48271, modulus 2^31 - 1) and
/// `uniform_real_distribution<float>` as libstdc++ and libc++ draw it.
struct MinStd(u64);

impl MinStd {
    const M: u64 = 2_147_483_647;

    fn new(seed: u64) -> Self {
        let s = seed % Self::M;
        Self(if s == 0 { 1 } else { s })
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0 * 48_271 % Self::M;
        self.0
    }

    /// `generate_canonical<float, 24>`: one draw, as a float over 2^31 (the range, 2^31 - 2,
    /// rounded to a float), kept below 1.
    fn canonical(&mut self) -> f32 {
        let r = (self.next() - 1) as f32 / 2_147_483_648.0f32;
        if r >= 1.0 { 1.0f32 - f32::EPSILON / 2.0 } else { r }
    }

    /// `uniform_real_distribution<float>(a, b)`.
    fn uniform(&mut self, a: f32, b: f32) -> f32 {
        self.canonical() * (b - a) + a
    }
}

/// Surge's `LUTBase<N, F>`: F at N + 1 places over -1 to 1, in order.
fn lut(n: usize, mut f: impl FnMut(f32) -> f32) -> Vec<f32> {
    let dx = 2.0f32 / n as f32;
    (0..=n).map(|i| f((f64::from(i as f32 * dx) - 1.0) as f32)).collect()
}

/// `FuzzTable<scale>`.
fn fuzz_table(scale: i32) -> Vec<f32> {
    let mut draws = MinStd::new(2112);
    let range = (0.1 * f64::from(scale)) as f32;
    lut(1024, |x| x * (1.0 - range) + draws.uniform(-range, range))
}

/// `FuzzCtrTable`.
fn fuzz_center_table() -> Vec<f32> {
    let mut draws = MinStd::new(2112);
    let b = 20.0f32;
    lut(2048, |x| {
        let g = libm::expf(-x * x * b);
        x + g * draws.uniform(-1.0, 1.0)
    })
}

/// `FuzzEdgeTable`, its sum in double as Surge's constants make it.
fn fuzz_edge_table() -> Vec<f32> {
    let mut draws = MinStd::new(2112);
    lut(2048, |x| {
        let g = x * x * x * x;
        (0.85 * f64::from(x) + 0.15 * f64::from(g) * f64::from(draws.uniform(-1.0, 1.0))) as f32
    })
}

/// `SinPlusX`.
pub fn sin_plus_x(x: f32) -> f32 {
    (f64::from(x) - libm::sin(f64::from(x) * PI)) as f32
}

/// `SinNXPlusXBound<n>`.
pub fn sin_nx_plus_x_bound(n: i32, x: f32) -> f32 {
    let z = 1.0 - x.abs();
    let r = f64::from(z) * libm::sin(f64::from(x) * PI * f64::from(n));
    (r + f64::from(x)) as f32
}

/// `SinNX<n>`.
pub fn sin_nx(n: i32, x: f32) -> f32 {
    libm::sin(f64::from(x) * PI * f64::from(n)) as f32
}

/// `SinNXBound<n>`.
pub fn sin_nx_bound(n: i32, x: f32) -> f32 {
    let z = 1.0 - x.abs();
    (f64::from(z) * libm::sin(f64::from(x) * PI * f64::from(n))) as f32
}

/// The tables, made the first time they are asked for. The West Coast fold's points are as
/// Surge writes them, rounded to floats as Surge's are.
#[allow(clippy::excessive_precision)]
pub fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut soft = vec![0.0f32; TABLE_SIZE];
        let mut hard = vec![0.0f32; TABLE_SIZE];
        let mut asym = vec![0.0f32; TABLE_SIZE];
        let mut sine = vec![0.0f32; TABLE_SIZE];
        let mut digital = vec![0.0f32; TABLE_SIZE];
        let mult = 1.0 / 32.0;
        for i in 0..TABLE_SIZE {
            let x = (i as f64 - 512.0) * mult;
            soft[i] = libm::tanh(x) as f32;
            let h = libm::pow(libm::tanh(libm::pow(x.abs(), 5.0)), 0.2) as f32;
            hard[i] = if x < 0.0 { -h } else { h };
            // (float)shafted_tanh(x + 0.5) - shafted_tanh(0.5), in double, then stored.
            asym[i] = (f64::from(shafted_tanh(x + 0.5) as f32) - shafted_tanh(0.5)) as f32;
            sine[i] = libm::sin((i as f64 - 512.0) * PI / 512.0) as f32;
            digital[i] = libm::tanh(x) as f32;
        }
        Tables {
            soft,
            hard,
            asym,
            sine,
            digital,
            fuzz: fuzz_table(1),
            fuzz_heavy: fuzz_table(3),
            fuzz_center: fuzz_center_table(),
            fuzz_edge: fuzz_edge_table(),
            sin_plus_x: lut(1024, sin_plus_x),
            sin_nx_plus_x: [2, 3, 7, 10].map(|n| lut(2048, |x| sin_nx_plus_x_bound(n, x))),
            sin_nx: [2, 7, 10].map(|n| lut(2048, |x| sin_nx(n, x))),
            sin_nx_bound: [2, 7, 10].map(|n| lut(2048, |x| sin_nx_bound(n, x))),
            single_fold: Folder::new(&[-10.0, -0.7, 0.7, 10.0], &[-1.0, 1.0, -1.0, 1.0]),
            dual_fold: Folder::new(
                &[-10.0, -3.0, -1.0, -0.3, 0.3, 1.0, 3.0, 10.0],
                &[-1.0, -0.9, 1.0, -1.0, 1.0, -1.0, 0.9, 1.0],
            ),
            west_fold: Folder::new(
                &[
                    -10.0,
                    -2.0,
                    -1.091_909_190_919_091_9,
                    -0.815_881_588_158_816,
                    -0.598_659_865_986_598_7,
                    -0.359_835_983_598_359_7,
                    -0.119_811_981_198_119_71,
                    0.119_811_981_198_119_71,
                    0.359_835_983_598_359_7,
                    0.598_659_865_986_598_7,
                    0.815_881_588_158_815_7,
                    1.091_909_190_919_091_9,
                    2.0,
                    10.0,
                ],
                &[
                    1.0,
                    0.9,
                    -0.679_765_619_488_133,
                    0.530_965_997_227_062_5,
                    -0.625_550_663_174_425_1,
                    0.599_179_917_991_798_7,
                    -0.599_059_905_990_598_6,
                    0.599_059_905_990_598_6,
                    -0.599_179_917_991_798_7,
                    0.625_550_663_174_425_1,
                    -0.530_965_997_227_064_2,
                    0.679_765_619_488_133,
                    -0.9,
                    -1.0,
                ],
            ),
        }
    })
}

/// `lookup_waveshape` of WaveshaperTables.h: one of the 1024-entry tables read at x, -1 and 1
/// past its ends. `entry` is Soft, Hard, Asym, Sine, or Digital; others read Soft's.
pub fn lookup_waveshape(entry: Shape, x: f64) -> f64 {
    let t = tables();
    let table = match entry {
        Shape::Hard => &t.hard,
        Shape::Asym => &t.asym,
        Shape::Sine => &t.sine,
        Shape::Digital => &t.digital,
        _ => &t.soft,
    };
    let x = x * 32.0 + 512.0;
    let e = x as i32;
    let a = (x - f64::from(e)) as f32;
    if e > 0x3fd {
        return 1.0;
    }
    if e < 1 {
        return -1.0;
    }
    f64::from((1.0 - a) * table[(e & 0x3ff) as usize] + a * table[((e + 1) & 0x3ff) as usize])
}

// ---------------------------------------------------------------------------------------------
// The pieces the shapes are made of.

/// `CLIP`.
#[inline]
pub fn clip(x: f32, drive: f32) -> f32 {
    max_ps(min_ps(x * drive, 1.0), -1.0)
}

/// `TANH`: Surge's rational tanh, held within 1.
#[inline]
pub fn soft(x: f32, drive: f32) -> f32 {
    let x = x * drive;
    let xx = x * x;
    let denom = 27.0 + 9.0 * xx;
    let y = x * (27.0 + xx) / denom;
    max_ps(min_ps(y, 1.0), -1.0)
}

/// `dcBlock<r1, r2>`.
#[inline]
fn dc_block(s: &mut State, r1: usize, r2: usize, x: f32) -> f32 {
    let dx = x - s.r[r1];
    let filtered = dx + 0.9999f32 * s.r[r2];
    s.r[r1] = x;
    s.r[r2] = filtered;
    s.init = false;
    filtered
}

/// `ADAA<kernel, xr, ar, update_init>`.
#[inline]
fn adaa(s: &mut State, x: f32, xr: usize, ar: usize, update_init: bool, kernel: impl Fn(f32) -> (f32, f32)) -> f32 {
    const TOL: f32 = 0.0001;
    let (f, ad) = kernel(x);
    let dx = x - s.r[xr];
    let dad = ad - s.r[ar];
    let near = (dx < TOL && dx > -TOL) || s.init;
    let y = if near { f } else { dad / dx };
    s.r[xr] = x;
    s.r[ar] = ad;
    if update_init {
        s.init = false;
    }
    y
}

/// `WS_LUT<32, 512, 0x3ff>` on one of the 1024-entry tables.
#[inline]
fn ws_lut(table: &[f32], x: f32, drive: f32) -> f32 {
    let x = x * drive;
    let x = x * 32.0 + 512.0;
    let e = cvtps(x);
    let a = x - e as f32;
    let e = packs(e).clamp(0, 0x3fe) as usize;
    (1.0 - a) * table[e & 0x3ff] + a * table[(e + 1) & 0x3ff]
}

/// `WS_PM1_LUT<N>`: a table of N + 1 entries over -1 to 1, read at x.
#[inline]
fn pm1_lut(table: &[f32], x: f32) -> f32 {
    let n = (table.len() - 1) as f32;
    let x = x * (n / 2.0) + n / 2.0;
    let e = cvtps(max_ps(min_ps(x, n - 1.0), 0.0));
    let frac = x - e as f32;
    let e = packs(e) as usize;
    (1.0 - frac) * table[e] + frac * table[e + 1]
}

/// `SINUS_SSE2<fold>`.
#[inline]
fn sinus(x: f32, drive: f32, fold: bool) -> f32 {
    let table = &tables().sine;
    let x = x * drive;
    let x = x * 256.0 + 512.0;
    let e = cvtps(x);
    let a = x - e as f32;
    let e = if fold { packs(e & 0x3ff) } else { packs(e).clamp(0, 0x3fe) } as usize;
    (1.0 - a) * table[e & 0x3ff] + a * table[(e + 1) & 0x3ff]
}

/// `DIGI_SSE2`.
#[inline]
fn digital(x: f32, drive: f32) -> f32 {
    let inverse = 1.0 / drive;
    let a = cvtps(0.5 + inverse * (16.0 * x));
    drive * (0.0625 * (a as f32 - 0.5))
}

/// `ZAMSAT`.
#[inline]
fn zamsat(x: f32, drive: f32) -> f32 {
    let x = clip(x, drive);
    2.0 * x - sgn(x) * (x * x)
}

/// `OJD`.
#[inline]
fn ojd(x: f32, drive: f32) -> f32 {
    let x = x * drive;
    let den_low = 1.0f32 / (4.0 * (1.0 - 0.3f32));
    let den_high = 1.0f32 / (4.0 * (1.0 - 0.9f32));
    if x <= -1.7 {
        -1.0
    } else if x >= 1.1 {
        1.0
    } else if x < -0.3 {
        let low = x - -0.3;
        (low + den_low * (low * low)) + -0.3
    } else if x > 0.9 {
        let high = x - 0.9;
        (high - den_high * (high * high)) + 0.9
    } else if (-0.3..=0.9).contains(&x) {
        x
    } else {
        // Not a number: every mask false.
        0.0
    }
}

/// `SoftOneFold`.
#[inline]
fn soft_fold(x: f32, drive: f32) -> f32 {
    let y = x * drive;
    y / (0.4 + 0.7 * (y * y))
}

/// `LINFOLD_SSE2`.
#[inline]
fn linear_fold(x: f32, drive: f32) -> f32 {
    let x = x * drive;
    let x = x * 0.25 + 0.75;
    let e = cvtps(x);
    let mut a = x - e as f32;
    if a < 0.0 {
        a += 1.0;
    }
    let a = a * -4.0 + 2.0;
    a.abs() - 1.0
}

/// The Chebyshev polynomials of `CHEBY_CORE`'s kernels.
#[inline]
fn cheby_kernel(order: u32, x: f32) -> f32 {
    match order {
        2 => 2.0 * (x * x) - 1.0,
        3 => (4.0 * (x * x) - 3.0) * x,
        4 => {
            let x2 = x * x;
            8.0 * (x2 * (x2 - 1.0)) + 1.0
        }
        _ => {
            let x2 = x * x;
            let x3 = x2 * x;
            let x5 = x3 * x2;
            16.0 * x5 + (-20.0 * x3 + 5.0 * x)
        }
    }
}

/// `CHEBY_CORE<kernel, true>`.
#[inline]
fn cheby(s: &mut State, order: u32, x: f32, drive: f32) -> f32 {
    let bound = cheby_kernel(order, max_ps(min_ps(x, 1.0), -1.0));
    let bound = dc_block(s, 0, 1, bound);
    soft(bound, drive)
}

/// `ChebSeries::eval`: the sum of weights[i] T_i(x).
#[inline]
fn cheb_series(weights: &[f32], x: f32) -> f32 {
    let mut tm1 = 1.0f32;
    let mut tn = x;
    let mut res = weights[0] + weights[1] * x;
    for &w in &weights[2..] {
        let next = 2.0 * tn * x - tm1;
        tm1 = tn;
        tn = next;
        res += w * tn;
    }
    res
}

/// The additive shapes: Soft of the sound scaled, a Chebyshev series, a DC blocker for some.
#[inline]
fn additive(s: &mut State, weights: &[f32], scale: f32, block: bool, x: f32, drive: f32) -> f32 {
    let y = cheb_series(weights, soft(x * scale, drive));
    if block { dc_block(s, 0, 1, y) } else { y }
}

const SAW3_FAC: f32 = (0.9f32 as f64 / (1.0 + 0.5 + 0.25)) as f32;
const SQR3_FAC: f32 = (0.9f32 as f64 / (1.0 - 0.25 + 1.0 / 16.0)) as f32;

/// A table read after a clip or Soft, then perhaps a DC blocker: `TableEval`.
#[inline]
fn table_eval(s: &mut State, table: &[f32], soft_first: bool, block: bool, x: f32, drive: f32) -> f32 {
    let bounded = if soft_first { soft(x, drive) } else { clip(x, drive) };
    let y = pm1_lut(table, bounded);
    if block { dc_block(s, 0, 1, y) } else { y }
}

/// The kernels of the rectifiers: the curve and its antiderivative.
#[inline]
fn positive_kernel(x: f32) -> (f32, f32) {
    let f = if x >= 0.0 { x } else { 0.0 };
    (f, 0.5 * (f * f))
}

#[inline]
fn negative_kernel(x: f32) -> (f32, f32) {
    let f = if x <= 0.0 { x } else { 0.0 };
    (f, 0.5 * (f * f))
}

#[inline]
fn full_wave_kernel(x: f32) -> (f32, f32) {
    let f = sgn(x) * x;
    (f, f * (x * 0.5))
}

#[inline]
fn soft_rectifier_kernel(x: f32) -> (f32, f32) {
    let s = sgn(x);
    (2.0 * (s * x) - 1.0, s * (x * x) - x)
}

// ---------------------------------------------------------------------------------------------
// The shapes.

/// One sample of `shape`: the sound `x` at the drive `drive` (a gain), with the shape's state.
/// None passes the sound.
#[inline]
pub fn shape(shape: Shape, s: &mut State, x: f32, drive: f32) -> f32 {
    use Shape::*;
    let t = tables();
    match shape {
        None => x,
        Soft => soft(x, drive),
        Hard => clip(x, drive),
        Asym => ws_lut(&t.asym, x, drive),
        Sine => sinus(x, drive, false),
        Digital => digital(x, drive),
        Cheby2 => cheby(s, 2, x, drive),
        Cheby3 => cheby(s, 3, x, drive),
        Cheby4 => cheby(s, 4, x, drive),
        Cheby5 => cheby(s, 5, x, drive),
        FullWave => adaa(s, clip(x, drive), 0, 1, true, full_wave_kernel),
        HalfPositive => adaa(s, clip(x, drive), 0, 1, true, positive_kernel),
        HalfNegative => adaa(s, clip(x, drive), 0, 1, true, negative_kernel),
        SoftRectifier => {
            let y = adaa(s, x, 0, 1, false, soft_rectifier_kernel);
            let y = dc_block(s, 2, 3, y);
            soft(y, drive)
        }
        SingleFold => adaa(s, x * drive, 0, 1, true, |x| t.single_fold.evaluate(x)),
        DualFold => adaa(s, x * drive, 0, 1, true, |x| t.dual_fold.evaluate(x)),
        WestFold => adaa(s, x * drive, 0, 1, true, |x| t.west_fold.evaluate(x)),
        Add12 => additive(s, &[0.0, 0.5, 0.5], 0.66, true, x, drive),
        Add13 => additive(s, &[0.0, 0.5, 0.0, 0.5], 0.66, false, x, drive),
        Add14 => additive(s, &[0.0, 0.5, 0.0, 0.0, 0.5], 0.66, true, x, drive),
        Add15 => additive(s, &[0.0, 0.5, 0.0, 0.0, 0.0, 0.5], 0.66, false, x, drive),
        Add12345 => additive(s, &[0.0, 0.2, 0.2, 0.2, 0.2, 0.2], 0.66, true, x, drive),
        AddSaw3 => additive(s, &[0.0, -SAW3_FAC, SAW3_FAC * 0.5, -SAW3_FAC * 0.25], -0.66, true, x, drive),
        AddSquare3 => {
            additive(s, &[0.0, SQR3_FAC, 0.0, -SQR3_FAC * 0.25, 0.0, SQR3_FAC / 16.0], 0.66, false, x, drive)
        }
        Fuzz => table_eval(s, &t.fuzz, false, true, x, drive),
        FuzzSoft => table_eval(s, &t.fuzz, true, true, x, drive),
        FuzzHeavy => table_eval(s, &t.fuzz_heavy, false, true, x, drive),
        FuzzCenter => table_eval(s, &t.fuzz_center, true, true, x, drive),
        FuzzSoftEdge => table_eval(s, &t.fuzz_edge, true, true, x, drive),
        SinPlusX => table_eval(s, &t.sin_plus_x, false, false, x, drive),
        Sin2xPlusX => table_eval(s, &t.sin_nx_plus_x[0], false, false, x, drive),
        Sin3xPlusX => table_eval(s, &t.sin_nx_plus_x[1], false, false, x, drive),
        Sin7xPlusX => table_eval(s, &t.sin_nx_plus_x[2], false, false, x, drive),
        Sin10xPlusX => table_eval(s, &t.sin_nx_plus_x[3], false, false, x, drive),
        Cycle2 => table_eval(s, &t.sin_nx[0], false, false, x, drive),
        Cycle7 => table_eval(s, &t.sin_nx[1], false, false, x, drive),
        Cycle10 => table_eval(s, &t.sin_nx[2], false, false, x, drive),
        Cycle2Bound => table_eval(s, &t.sin_nx_bound[0], false, false, x, drive),
        Cycle7Bound => table_eval(s, &t.sin_nx_bound[1], false, false, x, drive),
        Cycle10Bound => table_eval(s, &t.sin_nx_bound[2], false, false, x, drive),
        Medium => zamsat(x, drive),
        Ojd => ojd(x, drive),
        SoftFold => soft_fold(x, drive),
        LinearFold => linear_fold(x, drive),
        SineFold => sinus(x, drive, true),
    }
}

#[cfg(test)]
#[allow(clippy::type_complexity)]
mod tests {
    use super::*;

    fn fresh(shape_: Shape, x: f32, drive: f32) -> f32 {
        shape(shape_, &mut State::default(), x, drive)
    }

    fn close(a: f64, b: f64, tolerance: f64, what: &str) {
        assert!((a - b).abs() <= tolerance, "{what}: {a} against {b}");
    }

    /// Soft is Surge's rational tanh, held within 1; Hard a clip; Medium ZamSat's curve.
    #[test]
    fn the_saturators_follow_surges_formulas() {
        for i in -300..=300 {
            let x = i as f32 * 0.01;
            for drive in [0.5f32, 1.0, 3.0] {
                let d = f64::from(x * drive);
                let rational = (d * (27.0 + d * d) / (27.0 + 9.0 * d * d)).clamp(-1.0, 1.0);
                close(f64::from(fresh(Shape::Soft, x, drive)), rational, 1e-6, "soft");
                close(f64::from(fresh(Shape::Hard, x, drive)), d.clamp(-1.0, 1.0), 1e-7, "hard");
                let c = d.clamp(-1.0, 1.0);
                close(f64::from(fresh(Shape::Medium, x, drive)), 2.0 * c - c.signum() * c * c, 1e-6, "medium");
            }
        }
        // The rational tanh meets 1 at 3 and stays.
        assert_eq!(fresh(Shape::Soft, 3.0, 1.0), 1.0);
        assert_eq!(fresh(Shape::Soft, -7.0, 1.0), -1.0);
    }

    /// OJD: the line from -0.3 to 0.9, parabolic knees meeting -1 at -1.7 and 1 at 1.1 with
    /// their slopes 0 there, and held past them.
    #[test]
    fn ojd_has_its_knees_where_surge_puts_them() {
        assert_eq!(fresh(Shape::Ojd, 0.5, 1.0), 0.5);
        assert_eq!(fresh(Shape::Ojd, -0.3, 1.0), -0.3);
        assert_eq!(fresh(Shape::Ojd, 2.0, 1.0), 1.0);
        assert_eq!(fresh(Shape::Ojd, -2.0, 1.0), -1.0);
        close(f64::from(fresh(Shape::Ojd, 1.0999, 1.0)), 1.0, 1e-6, "top knee");
        close(f64::from(fresh(Shape::Ojd, -1.6999, 1.0)), -1.0, 1e-6, "bottom knee");
        // The knees by their formulas: x - (x - 0.9)^2 / 0.4 above 0.9.
        close(f64::from(fresh(Shape::Ojd, 1.0, 1.0)), 1.0 - 0.01 / 0.4 * 1.0, 1e-6, "upper");
        close(f64::from(fresh(Shape::Ojd, -1.0, 1.0)), -1.0 + 0.49 / 2.8, 1e-6, "lower");
    }

    /// Asymmetric reads its table of the shifted tanh; the table is that tanh at every entry.
    #[test]
    fn asymmetric_is_the_shifted_tanh() {
        let t = tables();
        for i in 0..TABLE_SIZE {
            let x = (i as f64 - 512.0) / 32.0;
            let want = shafted_tanh(x + 0.5) - shafted_tanh(0.5);
            close(f64::from(t.asym[i]), want, 1e-6 * want.abs().max(1.0), "table");
        }
        for i in -100..=100 {
            let x = i as f32 * 0.03;
            let want = shafted_tanh(f64::from(x) + 0.5) - shafted_tanh(0.5);
            // Read between entries a 32nd apart: within the line's error.
            close(f64::from(fresh(Shape::Asym, x, 1.0)), want, 5e-4, "asym");
        }
        assert_eq!(fresh(Shape::Asym, 0.0, 1.0), t.asym[512]);
    }

    /// Sine is sin(pi x / 2) to 2, then held at its last entry; Sine Fold carries on round.
    #[test]
    fn sine_and_sine_fold_read_a_sine() {
        for i in -400..=400 {
            let x = i as f32 * 0.01;
            let want = (PI * f64::from(x) / 2.0).sin();
            close(f64::from(fresh(Shape::SineFold, x, 1.0)), want, 2e-5, "sine fold");
            if x.abs() < 1.99 {
                close(f64::from(fresh(Shape::Sine, x, 1.0)), want, 2e-5, "sine");
            }
        }
        // Past the table's end it is clamped, near 0 where the sine comes back round.
        assert!(fresh(Shape::Sine, 3.0, 1.0).abs() < 0.02);
        assert!(fresh(Shape::Sine, -3.0, 1.0).abs() < 0.02);
    }

    /// Digital quantises to sixteenths of the drive, at the halves between.
    #[test]
    fn digital_quantises_to_sixteenths() {
        for (x, drive) in [(0.1f32, 1.0f32), (0.33, 1.0), (-0.5, 2.0), (0.7, 0.5)] {
            let q = (f64::from(0.5 + (16.0 * x) / drive)).round_ties_even();
            close(f64::from(fresh(Shape::Digital, x, drive)), f64::from(drive) * (q - 0.5) / 16.0, 1e-6, "digital");
        }
        // Silence is -1/32 of the drive: 0.5 rounds to 0, ties to even.
        assert_eq!(fresh(Shape::Digital, 0.0, 1.0), -0.03125);
    }

    /// Soft Single Fold is x / (0.4 + 0.7 x^2); Linear Fold a triangle of period 4.
    #[test]
    fn the_unstateful_folders_follow_their_formulas() {
        for i in -500..=500 {
            let x = i as f32 * 0.013;
            let d = f64::from(x);
            close(f64::from(fresh(Shape::SoftFold, x, 1.0)), d / (0.4 + 0.7 * d * d), 1e-5, "soft fold");
            let triangle = 1.0 - (((d + 1.0).rem_euclid(4.0)) - 2.0).abs();
            close(f64::from(fresh(Shape::LinearFold, x, 1.0)), triangle, 1e-5, "linear fold");
        }
    }

    /// Soft Harmonic n is T_n of the sound within 1, then Soft: its first sample, the DC blocker
    /// fresh, is that.
    #[test]
    fn the_soft_harmonics_are_chebyshev_polynomials() {
        let shapes = [Shape::Cheby2, Shape::Cheby3, Shape::Cheby4, Shape::Cheby5];
        for (k, &shape_) in shapes.iter().enumerate() {
            let n = (k + 2) as f64;
            for i in -10..=10 {
                let x = i as f32 * 0.1;
                let t = (n * f64::from(x).acos()).cos();
                let want = (t * (27.0 + t * t) / (27.0 + 9.0 * t * t)).clamp(-1.0, 1.0);
                close(f64::from(fresh(shape_, x, 1.0)), want, 1e-5, shape_.name());
            }
        }
    }

    /// The additive shapes are their Chebyshev sums of Soft(0.66 x).
    #[test]
    fn the_additive_shapes_sum_their_harmonics() {
        let t = |n: f64, x: f64| (n * x.acos()).cos();
        let saw = 0.9 / 1.75;
        let square = 0.9 / 0.8125;
        let cases: [(Shape, f64, &dyn Fn(f64) -> f64); 7] = [
            (Shape::Add12, 0.66, &|y| 0.5 * y + 0.5 * t(2.0, y)),
            (Shape::Add13, 0.66, &|y| 0.5 * y + 0.5 * t(3.0, y)),
            (Shape::Add14, 0.66, &|y| 0.5 * y + 0.5 * t(4.0, y)),
            (Shape::Add15, 0.66, &|y| 0.5 * y + 0.5 * t(5.0, y)),
            (Shape::Add12345, 0.66, &|y| 0.2 * (1..=5).map(|n| t(n as f64, y)).sum::<f64>()),
            (Shape::AddSaw3, -0.66, &|y| saw * (-y + 0.5 * t(2.0, y) - 0.25 * t(3.0, y))),
            (Shape::AddSquare3, 0.66, &|y| square * (y - 0.25 * t(3.0, y) + t(5.0, y) / 16.0)),
        ];
        for (shape_, scale, sum) in cases {
            for i in -20..=20 {
                let x = i as f32 * 0.1;
                let d = f64::from(x) * scale;
                let y = (d * (27.0 + d * d) / (27.0 + 9.0 * d * d)).clamp(-1.0, 1.0);
                close(f64::from(fresh(shape_, x, 1.0)), sum(y), 1e-5, shape_.name());
            }
        }
    }

    /// Every trigonometric table is its formula at every entry, and each shape reads it after a
    /// clip, within the line's error between entries.
    #[test]
    fn the_trigonometric_tables_are_their_formulas() {
        let t = tables();
        let entry = |n: usize, i: usize| i as f64 * 2.0 / n as f64 - 1.0;
        for i in 0..=1024 {
            let x = entry(1024, i);
            close(f64::from(t.sin_plus_x[i]), x - (PI * x).sin(), 1e-6, "sin+x");
        }
        for i in 0..=2048 {
            let x = entry(2048, i);
            let z = 1.0 - x.abs();
            for (k, &n) in [2.0, 3.0, 7.0, 10.0].iter().enumerate() {
                close(f64::from(t.sin_nx_plus_x[k][i]), x + z * (n * PI * x).sin(), 1e-6, "sin nx + x");
            }
            for (k, &n) in [2.0, 7.0, 10.0].iter().enumerate() {
                close(f64::from(t.sin_nx[k][i]), (n * PI * x).sin(), 1e-6, "n cycle");
                close(f64::from(t.sin_nx_bound[k][i]), z * (n * PI * x).sin(), 1e-6, "n cycle bound");
            }
        }
        let cases: [(Shape, &dyn Fn(f64) -> f64); 11] = [
            (Shape::SinPlusX, &|x| x - (PI * x).sin()),
            (Shape::Sin2xPlusX, &|x| x + (1.0 - x.abs()) * (2.0 * PI * x).sin()),
            (Shape::Sin3xPlusX, &|x| x + (1.0 - x.abs()) * (3.0 * PI * x).sin()),
            (Shape::Sin7xPlusX, &|x| x + (1.0 - x.abs()) * (7.0 * PI * x).sin()),
            (Shape::Sin10xPlusX, &|x| x + (1.0 - x.abs()) * (10.0 * PI * x).sin()),
            (Shape::Cycle2, &|x| (2.0 * PI * x).sin()),
            (Shape::Cycle7, &|x| (7.0 * PI * x).sin()),
            (Shape::Cycle10, &|x| (10.0 * PI * x).sin()),
            (Shape::Cycle2Bound, &|x| (1.0 - x.abs()) * (2.0 * PI * x).sin()),
            (Shape::Cycle7Bound, &|x| (1.0 - x.abs()) * (7.0 * PI * x).sin()),
            (Shape::Cycle10Bound, &|x| (1.0 - x.abs()) * (10.0 * PI * x).sin()),
        ];
        for (shape_, f) in cases {
            for i in -150..=150 {
                let x = i as f32 * 0.00937;
                let want = f(f64::from(x).clamp(-1.0, 1.0));
                close(f64::from(fresh(shape_, x, 1.0)), want, 1e-3, shape_.name());
            }
        }
    }

    /// The fuzz tables are the line with noise no wider than Surge's: a tenth (three tenths for
    /// heavy) of the range, the line scaled down to leave room; the centre fuzz's noise under
    /// exp(-20 x^2); the edge's under 0.15 x^4. And the draws are minstd_rand's from 2112.
    #[test]
    fn the_fuzz_tables_hold_their_noise_where_surge_puts_it() {
        let mut draws = MinStd::new(2112);
        // minstd_rand's first outputs from 2112.
        assert_eq!(draws.next(), 2112 * 48_271);
        let t = tables();
        let entry = |n: usize, i: usize| i as f64 * 2.0 / n as f64 - 1.0;
        let mut spread = 0.0f64;
        for i in 0..=1024 {
            let x = entry(1024, i);
            let noise = f64::from(t.fuzz[i]) - x * 0.9;
            assert!(noise.abs() <= 0.1 + 1e-6, "fuzz {i}");
            spread = spread.max(noise.abs());
            assert!((f64::from(t.fuzz_heavy[i]) - x * 0.7).abs() <= 0.3 + 1e-6, "heavy {i}");
        }
        assert!(spread > 0.09, "the noise reaches near its range: {spread}");
        for i in 0..=2048 {
            let x = entry(2048, i);
            let g = (-20.0 * x * x).exp();
            assert!((f64::from(t.fuzz_center[i]) - x).abs() <= g + 1e-6, "centre {i}");
            assert!((f64::from(t.fuzz_edge[i]) - 0.85 * x).abs() <= 0.15 * x.powi(4) + 1e-6, "edge {i}");
        }
        // The first entry of Fuzz is -0.9 plus the first draw over -0.1 to 0.1.
        let mut draws = MinStd::new(2112);
        let range = 0.1f64 as f32;
        assert_eq!(t.fuzz[0], -(1.0 - range) + draws.uniform(-range, range));
        // The fuzzes read their tables after a clip (or Soft), a fresh DC blocker passing the
        // first sample.
        assert_eq!(fresh(Shape::Fuzz, 1.0, 1.0), t.fuzz[1024]);
        assert_eq!(fresh(Shape::FuzzHeavy, -3.0, 1.0), t.fuzz_heavy[0]);
        assert_eq!(fresh(Shape::FuzzCenter, 0.0, 1.0), t.fuzz_center[1024]);
    }

    /// The mean of a curve over [a, b], by Simpson's rule on many pieces.
    fn mean(f: impl Fn(f64) -> f64, a: f64, b: f64) -> f64 {
        let n = 2000;
        let h = (b - a) / n as f64;
        let mut sum = f(a) + f(b);
        for i in 1..n {
            sum += f(a + i as f64 * h) * if i % 2 == 1 { 4.0 } else { 2.0 };
        }
        sum * h / 3.0 / (b - a)
    }

    /// Each antiderivative step is the mean of its curve between the two samples; the first,
    /// and any where the sound hardly moves, the curve itself.
    #[test]
    fn the_antiderivative_steps_are_their_curves_means() {
        let t = tables();
        let folder = |f: &'static Folder| move |x: f64| f64::from(f.evaluate(x as f32).0);
        let cases: [(Shape, Box<dyn Fn(f64) -> f64>); 6] = [
            (Shape::FullWave, Box::new(|x: f64| x.abs())),
            (Shape::HalfPositive, Box::new(|x: f64| x.max(0.0))),
            (Shape::HalfNegative, Box::new(|x: f64| x.min(0.0))),
            (Shape::SingleFold, Box::new(folder(&t.single_fold))),
            (Shape::DualFold, Box::new(folder(&t.dual_fold))),
            (Shape::WestFold, Box::new(folder(&t.west_fold))),
        ];
        let pairs = [(-0.9f32, 0.4f32), (0.2, 0.25), (0.6, -0.8), (-0.05, 0.05), (1.5, 2.6), (-2.5, -0.5)];
        for (shape_, f) in &cases {
            let clipped = !matches!(shape_, Shape::SingleFold | Shape::DualFold | Shape::WestFold);
            for &(a, b) in &pairs {
                let mut s = State::default();
                let first = shape(*shape_, &mut s, a, 1.0);
                let held = |x: f32| if clipped { f64::from(x.clamp(-1.0, 1.0)) } else { f64::from(x) };
                close(f64::from(first), f(held(a)), 1e-6, "the first sample is the curve's");
                let y = shape(*shape_, &mut s, b, 1.0);
                let (ha, hb) = (held(a), held(b));
                let want = if (hb - ha).abs() < 1e-4 { f(hb) } else { mean(f, ha, hb) };
                close(f64::from(y), want, 2e-4, shape_.name());
            }
        }
        // Soft Rectifier: the mean of 2|x| - 1, blocked (the fresh blocker passes the second
        // sample less the first), then Soft.
        let mut s = State::default();
        let y0 = shape(Shape::SoftRectifier, &mut s, 0.5, 1.0);
        let soft64 = |d: f64| (d * (27.0 + d * d) / (27.0 + 9.0 * d * d)).clamp(-1.0, 1.0);
        close(f64::from(y0), soft64(0.0), 1e-6, "soft rectifier first");
        let y1 = shape(Shape::SoftRectifier, &mut s, -0.3, 1.0);
        let m = mean(|x| 2.0 * x.abs() - 1.0, 0.5, -0.3);
        close(f64::from(y1), soft64(m - 0.0 + 0.9999 * 0.0), 2e-4, "soft rectifier");
    }

    /// The folders' antiderivatives are continuous at every point, so their steps do not jump;
    /// and every antiderivative shape on a slow sweep moves by no more than its curve's slope
    /// allows from one sample to the next.
    #[test]
    fn the_antiderivative_shapes_are_continuous() {
        let t = tables();
        for folder in [&t.single_fold, &t.dual_fold, &t.west_fold] {
            for &x in &folder.xs[1..folder.xs.len() - 1] {
                let below = folder.evaluate(x - 1e-4).1;
                let above = folder.evaluate(x + 1e-4).1;
                assert!((below - above).abs() < 1e-3, "at {x}: {below} {above}");
            }
        }
        let shapes = [
            (Shape::FullWave, 1.0f32),
            (Shape::HalfPositive, 1.0),
            (Shape::HalfNegative, 1.0),
            (Shape::SoftRectifier, 2.0),
            (Shape::SingleFold, 2.9),
            (Shape::DualFold, 6.7),
            (Shape::WestFold, 11.0),
        ];
        for (shape_, slope) in shapes {
            let mut s = State::default();
            let step = 0.002f32;
            let mut before = shape(shape_, &mut s, -2.5, 1.0);
            for i in 1..2500 {
                let x = -2.5 + i as f32 * step;
                let y = shape(shape_, &mut s, x, 1.0);
                assert!((y - before).abs() <= slope * step * 1.5 + 1e-3, "{} at {x}: {before} to {y}", shape_.name());
                before = y;
            }
        }
    }

    /// Every shape on a loud sine at several drives stays finite and within reason, its state
    /// with it.
    #[test]
    fn every_shape_is_finite_and_bounded() {
        for shape_ in Shape::ALL {
            for drive in [0.004f32, 1.0, 16.0, 251.0] {
                let mut s = State::default();
                for i in 0..4000 {
                    let x = 1.5 * (i as f32 * 0.0123).sin();
                    let y = shape(shape_, &mut s, x, drive);
                    assert!(y.is_finite(), "{} at drive {drive}", shape_.name());
                    if shape_ != Shape::None && shape_ != Shape::Digital {
                        // The shifted tanh runs down to -e^3.2 at its table's end.
                        assert!(y.abs() < 25.0, "{} at drive {drive}: {y}", shape_.name());
                    }
                }
            }
        }
    }

    /// The names are Surge's, one a shape, in its order.
    #[test]
    fn the_shapes_are_surges_in_order() {
        assert_eq!(Shape::ALL.len(), Shape::NAMES.len());
        for (i, shape_) in Shape::ALL.iter().enumerate() {
            assert_eq!(shape_.index(), i);
            assert_eq!(Shape::of_index(i), Some(*shape_));
        }
        assert_eq!(Shape::Medium.name(), "Medium");
        assert_eq!(Shape::of_index(45), None);
        // lookup_waveshape reads the soft table, -1 and 1 past its ends.
        close(lookup_waveshape(Shape::Soft, 0.5), 0.5f64.tanh(), 1e-4, "lookup");
        assert_eq!(lookup_waveshape(Shape::Soft, 40.0), 1.0);
    }
}
