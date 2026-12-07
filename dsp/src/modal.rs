//! A bank of modes: what a bar, a drum skin, a plate, a string, or a tube is to the ear.
//!
//! Whatever vibrates without changing as it does is the sum of its modes, each a frequency, a
//! decay, and how far it moves at each place. A mode here is one complex number turned and
//! shrunk every sample,
//!
//! ```text
//! z' = (c + i s) z + (ar + i ai) x,   c = r cos w, s = r sin w
//! ```
//!
//! where w is the mode's frequency in radians a sample and r what it keeps of itself from one
//! sample to the next. The turn is a rotation and a shrinking, so nothing grows however w and r
//! are moved while it rings, which a filter kept as its two coefficients does not promise; and
//! its frequency is as exact at 20 Hz as at 2 kHz, where 2 r cos w in single precision is out
//! by cents. What is heard is the real part. What goes in goes in along (ar, ai), turned so
//! that the response has a zero at no frequency at all,
//!
//! ```text
//! H(z) = |u| (cos p - r cos(w - p) z^-1) / (1 - 2 c z^-1 + r^2 z^-2),   tan p = (1 - c) / s
//! ```
//!
//! a band pass about the mode with nothing below it: many modes together then add no offset and
//! no rumble under the lowest. A single sample of 1 rings the mode at |u|, so a short pulse
//! rings it by the pulse's area, whatever its shape, and by its shape only once the pulse is
//! long beside the mode's period: a harder mallet is brighter and no louder below.
//!
//! The modes are kept four to a lane, so that the loop over them is four at once with the
//! instructions every processor has. They are summed lane by lane and the lanes in a fixed
//! order, so the same on every machine.
//!
//! [`Modes`] is the part itself: each mode's frequency as a ratio of the lowest's, how readily
//! it is moved, and its shape along the part, from which come how hard a blow at one place
//! drives it and how much of it is heard at another. It is made once, off the audio thread.

use crate::oscillator::{Phase, offset_of, sin_of_phase, step_of};
use crate::pitch::exp2_many;

/// How many modes are worked at once.
pub const LANES: usize = 4;

/// The most modes a part has: a guard against a slip of the keyboard, not a bound of the
/// bank's own.
pub const MOST_MODES: usize = 1024;

/// How many steps a tabled shape is kept at, from one end of the part to the other.
pub const POINTS: usize = 256;

/// How hard the sound put in drives a mode, in amplitude for each second of full scale: a pulse
/// of full scale half a millisecond long, which is a mallet's, rings a mode at a quarter.
pub const DRIVE: f64 = 500.0;

/// A mode at or above this share of the rate is not played.
pub const MOST_CYCLES: f64 = 0.49;

/// The most a mode keeps of itself from one sample to the next, 1 - 2^-21, which single
/// precision holds exactly: a fall of 60 dB in about 300 seconds at 48 kHz. Nearer 1, rounding
/// could make the turn a growth.
const MOST_KEPT: f64 = 1.0 - 1.0 / 2_097_152.0;

/// A quarter of a cycle, as a phase.
const QUARTER: Phase = 1 << 62;

/// What a part is, which says where its modes are and how each is shaped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Body {
    /// A bar free at both ends, as a marimba's or a chime's: modes at 1, 2.76, 5.40, 8.93 and on
    /// as the squares of odd numbers. Places run from one end to the other.
    Bar,
    /// A bar held at one end and free at the other, as an electric piano's tine, a kalimba's
    /// key, or a music box's tooth: modes at 1, 6.27, 17.55, 34.39. Places run from the held end,
    /// 0, to the tip, 1.
    Tine,
    /// A round skin held at its edge: modes at the zeros of the Bessel functions, 1, 1.59,
    /// 2.14, 2.30, 2.65, 2.92. Places run from the centre, 0, to the edge, 1.
    Membrane,
    /// A stiff plate, so many times as long as it is wide, resting on its edges: modes at m^2
    /// + (n / aspect)^2. Places run from one corner, 0, through the middle to the far corner, 1.
    Plate { aspect: f32 },
    /// A string held at both ends: every whole multiple, made sharp by its stiffness as
    /// [`Modes::ratio`] has it.
    String,
    /// A tube closed at one end and open at the other: the odd multiples, as a clarinet's.
    /// Places run from the closed end, 0, to the open, 1.
    ClosedTube,
    /// No shape: the modes are where the caller says, and every place is alike.
    Free,
}

/// A part's modes: for each, its frequency over the lowest's, how readily it is moved, and its
/// shape.
#[derive(Clone, Debug, PartialEq)]
pub struct Modes {
    body: Body,
    ratios: Box<[f64]>,
    /// The lowest mode's mass over this one's.
    weights: Box<[f32]>,
    /// For a plate, each mode's half waves along and across.
    waves: Box<[[f32; 2]]>,
    /// For a bar, a tine, and a membrane, each mode's shape at [`POINTS`] + 1 places.
    table: Box<[f32]>,
}

impl Modes {
    /// The lowest `count` modes of `body`, from 1 to [`MOST_MODES`]. It allocates, and for a
    /// membrane of many modes takes milliseconds: not for the audio thread.
    pub fn new(body: Body, count: usize) -> Self {
        let count = count.clamp(1, MOST_MODES);
        let ones = || vec![1.0f32; count].into_boxed_slice();
        let none = || Vec::new().into_boxed_slice();
        match body {
            Body::String | Body::Free => Self {
                body,
                ratios: (1..=count).map(|n| n as f64).collect(),
                weights: ones(),
                waves: Vec::new().into_boxed_slice(),
                table: none(),
            },
            Body::ClosedTube => Self {
                body,
                ratios: (1..=count).map(|n| (2 * n - 1) as f64).collect(),
                weights: ones(),
                waves: Vec::new().into_boxed_slice(),
                table: none(),
            },
            Body::Bar | Body::Tine => {
                let roots: Vec<f64> = (1..=count).map(|n| bar_root(body, n)).collect();
                let mut table = Vec::with_capacity(count * (POINTS + 1));
                for &root in &roots {
                    for point in 0..=POINTS {
                        let x = point as f64 / POINTS as f64;
                        table.push(bar_shape(body, root, x) as f32);
                    }
                }
                Self {
                    body,
                    ratios: roots.iter().map(|root| (root / roots[0]).powi(2)).collect(),
                    weights: ones(),
                    waves: Vec::new().into_boxed_slice(),
                    table: table.into_boxed_slice(),
                }
            }
            Body::Membrane => membrane(count),
            Body::Plate { aspect } => {
                let aspect = if aspect.is_finite() { f64::from(aspect).clamp(1.0, 16.0) } else { 1.0 };
                // Every pair within a quarter ellipse that holds more than enough, sorted.
                let most = 4.0 * count as f64 / (std::f64::consts::PI * aspect) * 1.5 + 16.0;
                let (along, across) = (most.sqrt().ceil() as usize, (most.sqrt() * aspect).ceil() as usize);
                let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
                for m in 1..=along {
                    for n in 1..=across {
                        let n_over = n as f64 / aspect;
                        pairs.push(((m * m) as f64 + n_over * n_over, m, n));
                    }
                }
                pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                pairs.truncate(count);
                Self {
                    body: Body::Plate { aspect: aspect as f32 },
                    ratios: pairs.iter().map(|pair| pair.0 / pairs[0].0).collect(),
                    weights: ones(),
                    waves: pairs.iter().map(|pair| [pair.1 as f32, pair.2 as f32]).collect(),
                    table: none(),
                }
            }
        }
    }

    pub fn body(&self) -> Body {
        self.body
    }

    /// How many modes it has.
    pub fn count(&self) -> usize {
        self.ratios.len()
    }

    /// Mode `k`'s frequency over the lowest's, `k` from 0. A string's are sharp of whole
    /// multiples by its inharmonicity B, as the string module's are: partial n at n sqrt((1 + B
    /// n^2) / (1 + B)), so that the lowest stays where it is.
    #[inline]
    pub fn ratio(&self, k: usize, inharmonicity: f64) -> f64 {
        let ratio = self.ratios[k];
        if self.body == Body::String && inharmonicity > 0.0 {
            ratio * ((1.0 + inharmonicity * ratio * ratio) / (1.0 + inharmonicity)).sqrt()
        } else {
            ratio
        }
    }

    /// How readily mode `k` is moved, beside the lowest.
    #[inline]
    pub fn weight(&self, k: usize) -> f32 {
        self.weights[k]
    }

    /// How far mode `k` moves at the place `x`, from 0 to 1 along the part, as a share of the
    /// most it moves anywhere; what is not a number is taken as 0. It allocates nothing and
    /// calls no library, so a place may be moved while the part rings.
    #[inline]
    pub fn shape(&self, k: usize, x: f32) -> f32 {
        let x = if x.is_nan() { 0.0 } else { x.clamp(0.0, 1.0) };
        // sin(pi h x), by the phase's own sine.
        let sine = |half_waves: f32| sin_of_phase(offset_of(half_waves * x * 0.5));
        match self.body {
            Body::Free => 1.0,
            Body::String => sine((k + 1) as f32),
            // cos(pi (2k + 1) x / 2): a quarter of a cycle on from the sine.
            Body::ClosedTube => sin_of_phase(offset_of((2 * k + 1) as f32 * x * 0.25).wrapping_add(QUARTER)),
            Body::Plate { .. } => {
                let [along, across] = self.waves[k];
                sine(along) * sine(across)
            }
            Body::Bar | Body::Tine | Body::Membrane => {
                let at = x * POINTS as f32;
                let whole = (at as usize).min(POINTS - 1);
                let t = at - whole as f32;
                let row = &self.table[k * (POINTS + 1)..(k + 1) * (POINTS + 1)];
                row[whole] + t * (row[whole + 1] - row[whole])
            }
        }
    }
}

/// The nth root of a bar's frequency equation, n from 1: cos b cosh b = 1 for a bar free at
/// both ends, and -1 for one held at one end, by Newton's method on cos b -+ 1 / cosh b from
/// where the root is once cosh has grown, an odd multiple of a quarter turn.
fn bar_root(body: Body, n: usize) -> f64 {
    let (sign, start) = match body {
        Body::Tine => (-1.0, (2 * n - 1) as f64),
        _ => (1.0, (2 * n + 1) as f64),
    };
    let mut root = start * std::f64::consts::FRAC_PI_2;
    for _ in 0..20 {
        let over = 1.0 / root.cosh();
        let f = root.cos() - sign * over;
        let slope = -root.sin() + sign * over * root.tanh();
        root -= f / slope;
    }
    root
}

/// A bar's mode of root `b` at `x`, from 0 to 1 along it, 1 or -1 at a free end. The textbook's
/// cosh b x - s sinh b x is the difference of two numbers that grow as e^(b x), which loses
/// everything past the first few modes, so it is written by its two decaying parts,
///
/// ```text
/// cosh b x - s sinh b x = (1 + s) / 2 e^(-b x) + E e^(-b (1 - x)),   E = (1 - s) e^b / 2
/// ```
///
/// with s and E each worked out from e^(-b), which never grows.
fn bar_shape(body: Body, b: f64, x: f64) -> f64 {
    let (small, sin, cos) = ((-b).exp(), b.sin(), b.cos());
    let ends = (-b * x).exp();
    let far = (-b * (1.0 - x)).exp();
    let (bx_sin, bx_cos) = ((b * x).sin(), (b * x).cos());
    match body {
        Body::Tine => {
            let under = 1.0 - small * small + 2.0 * small * sin;
            let s = (1.0 + small * small + 2.0 * small * cos) / under;
            let e = (sin - cos - small) / under;
            0.5 * (-bx_cos + s * bx_sin + 0.5 * (1.0 + s) * ends + e * far)
        }
        _ => {
            let under = 1.0 - small * small - 2.0 * small * sin;
            let s = (1.0 + small * small - 2.0 * small * cos) / under;
            let e = (cos - sin - small) / under;
            0.5 * (bx_cos - s * bx_sin + 0.5 * (1.0 + s) * ends + e * far)
        }
    }
}

/// The Bessel functions J_0 to J_(n - 1) at `x`, for `out` of n places, by Miller's recurrence
/// downward from far above both, which is stable where the upward one is not, made the right
/// size by J_0 + 2 (J_2 + J_4 + ...) = 1.
pub fn bessel(x: f64, out: &mut [f64]) {
    out.fill(0.0);
    if out.is_empty() {
        return;
    }
    if x.abs() < 1e-12 {
        out[0] = 1.0;
        return;
    }
    let most = (out.len() as f64).max(x.abs());
    let start = 2 * ((most + 60.0 + (160.0 * most).sqrt()) as usize / 2 + 1);
    let (mut above, mut here) = (0.0f64, 1e-300f64);
    let mut sum = 0.0;
    for k in (1..=start).rev() {
        // `here` is J_k and `above` J_(k + 1), up to the size still to be found.
        let below = 2.0 * k as f64 / x * here - above;
        (above, here) = (here, below);
        if k - 1 < out.len() {
            out[k - 1] = here;
        }
        if (k - 1) % 2 == 0 {
            sum += if k == 1 { here } else { 2.0 * here };
        }
        if here.abs() > 1e250 {
            (above, here, sum) = (above * 1e-250, here * 1e-250, sum * 1e-250);
            let kept = (k - 1).min(out.len());
            for value in &mut out[kept..] {
                *value *= 1e-250;
            }
        }
    }
    for value in out {
        *value /= sum;
    }
}

/// A round skin's lowest `count` modes. Mode (m, n) has m lines across the skin that stay
/// still and n circles, and is at the nth zero of J_m; its shape from the centre out is J_m of
/// that zero times the place, and its mass goes as J_(m + 1) squared at the zero, halved where m
/// is above 0. The zeros are found by walking outward a quarter at a time, which no two zeros of
/// one function are within, and closing in on each change of sign.
fn membrane(count: usize) -> Modes {
    const STEP: f64 = 0.25;
    let mut zeros: Vec<(f64, usize)> = Vec::new();
    let mut before: Vec<f64> = vec![1.0];
    let mut now: Vec<f64> = Vec::new();
    let mut x = 0.0;
    let value = |m: usize, x: f64| {
        let mut values = vec![0.0; m + 1];
        bessel(x, &mut values);
        values[m]
    };
    while zeros.len() < count {
        x += STEP;
        // J_m has no zero below m, so orders past x are not yet looked at; until its first
        // zero each is above nothing.
        let orders = x.ceil() as usize + 2;
        now.resize(orders, 0.0);
        bessel(x, &mut now);
        before.resize(orders, 1.0);
        for m in 0..orders {
            if before[m] * now[m] <= 0.0 && before[m] != 0.0 {
                // Between x - STEP and x, by halving, keeping the sign change between the ends.
                let (mut low, mut high, low_value) = (x - STEP, x, before[m]);
                for _ in 0..50 {
                    let middle = 0.5 * (low + high);
                    if value(m, middle) * low_value > 0.0 {
                        low = middle;
                    } else {
                        high = middle;
                    }
                }
                zeros.push((0.5 * (low + high), m));
            }
        }
        std::mem::swap(&mut before, &mut now);
    }
    zeros.sort_by(|a, b| a.0.total_cmp(&b.0));
    zeros.truncate(count);
    let mass = |&(zero, m): &(f64, usize)| {
        let mut values = vec![0.0; m + 2];
        bessel(zero, &mut values);
        values[m + 1] * values[m + 1] * if m == 0 { 1.0 } else { 0.5 }
    };
    let lowest = mass(&zeros[0]);
    // Every order at once on a fine grid out to the largest zero, read between by a straight
    // line: a recurrence for each place of each mode's shape would be a hundred times the work.
    const GRID: f64 = 1.0 / 64.0;
    let orders = zeros.iter().map(|zero| zero.1).max().unwrap_or(0) + 1;
    let rows = (zeros[count - 1].0 / GRID).ceil() as usize + 2;
    let mut grid = vec![0.0f64; rows * orders];
    for row in 0..rows {
        bessel(row as f64 * GRID, &mut grid[row * orders..(row + 1) * orders]);
    }
    let mut table = Vec::with_capacity(count * (POINTS + 1));
    for &(zero, m) in &zeros {
        for point in 0..=POINTS {
            let at = zero * point as f64 / POINTS as f64 / GRID;
            let row = (at as usize).min(rows - 2);
            let t = at - row as f64;
            let (a, b) = (grid[row * orders + m], grid[(row + 1) * orders + m]);
            table.push((a + t * (b - a)) as f32);
        }
    }
    Modes {
        body: Body::Membrane,
        ratios: zeros.iter().map(|zero| zero.0 / zeros[0].0).collect(),
        weights: zeros.iter().map(|zero| (lowest / mass(zero)) as f32).collect(),
        waves: Vec::new().into_boxed_slice(),
        table: table.into_boxed_slice(),
    }
}

/// How a mode at `cycles` of the rate is heard for being near half the rate: wholly below 0.45,
/// and not at all from [`MOST_CYCLES`], so that one moved past it fades and does not click.
#[inline]
pub fn below_half_the_rate(cycles: f64) -> f32 {
    ((MOST_CYCLES - cycles) * 25.0).clamp(0.0, 1.0) as f32
}

/// How many times a second a mode at `hertz` falls 60 dB, for a part whose lowest mode, at
/// `lowest` hertz, falls 60 dB in `decay` seconds and whose modes at `top_hertz` fall it in
/// `top`, never longer than the decay: a loss that is the same for every mode and one that
/// grows with the square of the frequency, which is how the air and the stuff of a bar or a
/// string take their sound (Chaigne and Askenfelt's string, and Bilbao's). The two times are the
/// string module's, so that one idea serves both.
pub struct Loss {
    base: f64,
    slope: f64,
    lowest_squared: f64,
}

impl Loss {
    pub fn new(decay: f64, top: f64, lowest: f64, top_hertz: f64) -> Self {
        let finite = |x: f64, otherwise: f64| if x.is_finite() { x } else { otherwise };
        let decay = finite(decay, 1000.0).clamp(0.001, 1000.0);
        let top = finite(top, 1000.0).clamp(0.001, decay);
        let lowest_squared = lowest * lowest;
        let span = top_hertz * top_hertz - lowest_squared;
        Self {
            base: 1.0 / decay,
            slope: if span > 0.0 { (1.0 / top - 1.0 / decay) / span } else { 0.0 },
            lowest_squared,
        }
    }

    /// Falls of 60 dB a second at `hertz`.
    #[inline]
    pub fn at(&self, hertz: f64) -> f64 {
        self.base + self.slope * (hertz * hertz - self.lowest_squared).max(0.0)
    }
}

/// Four modes as they ring: each a complex number.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lane {
    pub re: [f32; LANES],
    pub im: [f32; LANES],
}

/// Four modes' turns and how the sound goes into each.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tuned {
    c: [f32; LANES],
    s: [f32; LANES],
    ar: [f32; LANES],
    ai: [f32; LANES],
}

impl Tuned {
    /// Tunes the four: each to `cycles` of the rate, falling 60 dB `falls` times a sample, and
    /// driven by `drive` for each unit of the sound put in. A mode at or past
    /// [`MOST_CYCLES`], or at something that is not a number, is still, and loses what it had.
    #[inline]
    pub fn set(&mut self, cycles: &[f64; LANES], falls: &[f64; LANES], drive: &[f32; LANES]) {
        const LOG2_OF_1000: f64 = 9.965_784_284_662_087;
        let exponents: [f64; LANES] = std::array::from_fn(|l| -LOG2_OF_1000 * falls[l]);
        let kept = exp2_many(&exponents);
        for l in 0..LANES {
            let plays = cycles[l] >= 0.0 && cycles[l] < MOST_CYCLES && kept[l] >= 0.0;
            if !plays {
                (self.c[l], self.s[l], self.ar[l], self.ai[l]) = (0.0, 0.0, 0.0, 0.0);
                continue;
            }
            let r = kept[l].min(MOST_KEPT) as f32;
            let phase = step_of(cycles[l]);
            let (c, s) = (r * sin_of_phase(phase.wrapping_add(QUARTER)), r * sin_of_phase(phase));
            // Along (s, 1 - c), which puts the response's zero at no frequency at all; 1 - c
            // is exact in single precision, c being within a half of 1 wherever it matters.
            let (along, across) = (s, 1.0 - c);
            let size = (along * along + across * across).sqrt();
            let driven = if size > 1e-12 { drive[l] / size } else { 0.0 };
            (self.c[l], self.s[l]) = (c, s);
            (self.ar[l], self.ai[l]) = (driven * along, driven * across);
        }
    }
}

impl Tuned {
    /// Drives the four by `drive` from now, their tuning as it was: for a blow or a push that
    /// moves along a part, which changes how hard each mode is driven and nothing else, at a
    /// fraction of what tuning them again costs.
    #[inline]
    pub fn redrive(&mut self, drive: &[f32; LANES]) {
        for l in 0..LANES {
            let (along, across) = (self.s[l], 1.0 - self.c[l]);
            let size = (along * along + across * across).sqrt();
            let driven = if size > 1e-12 && (self.c[l] != 0.0 || self.s[l] != 0.0) { drive[l] / size } else { 0.0 };
            (self.ar[l], self.ai[l]) = (driven * along, driven * across);
        }
    }
}

/// Rings the modes with `input` and writes what is heard of them, each by its share in `heard`,
/// to `output`: one sample out for each in, none late. Sound that is not a number goes in as
/// silence, and sound beyond a million as a million, so that the modes stay numbers.
#[inline]
pub fn run(state: &mut [Lane], tuned: &[Tuned], heard: &[[f32; LANES]], input: &[f32], output: &mut [f32]) {
    for (&x, out) in input.iter().zip(output) {
        let x = if x.is_nan() { 0.0 } else { x.clamp(-1e6, 1e6) };
        let mut sums = [0.0f32; LANES];
        for ((lane, tuned), heard) in state.iter_mut().zip(tuned).zip(heard) {
            // Each line is the same arithmetic on four numbers side by side and nothing else,
            // which is what the compiler turns into one instruction for the four.
            let (re, im) = (lane.re, lane.im);
            let turned_re: [f32; LANES] =
                std::array::from_fn(|l| tuned.c[l] * re[l] - tuned.s[l] * im[l] + tuned.ar[l] * x);
            let turned_im: [f32; LANES] =
                std::array::from_fn(|l| tuned.s[l] * re[l] + tuned.c[l] * im[l] + tuned.ai[l] * x);
            lane.re = turned_re;
            lane.im = turned_im;
            sums = std::array::from_fn(|l| sums[l] + heard[l] * turned_re[l]);
        }
        *out = (sums[0] + sums[1]) + (sums[2] + sums[3]);
    }
}

/// As [`run`] with silence put in, which is most of what a struck part is given: the modes
/// ring on and are heard, at two thirds of the arithmetic. What it gives is what [`run`] gives
/// for a run of zeros, to the bit: the term left out adds nothing to a number, and where it
/// would have made a zero of one sign a zero of the other, no sum that is heard can tell.
#[inline]
pub fn ring(state: &mut [Lane], tuned: &[Tuned], heard: &[[f32; LANES]], output: &mut [f32]) {
    for out in output {
        let mut sums = [0.0f32; LANES];
        for ((lane, tuned), heard) in state.iter_mut().zip(tuned).zip(heard) {
            let (re, im) = (lane.re, lane.im);
            let turned_re: [f32; LANES] = std::array::from_fn(|l| tuned.c[l] * re[l] - tuned.s[l] * im[l]);
            let turned_im: [f32; LANES] = std::array::from_fn(|l| tuned.s[l] * re[l] + tuned.c[l] * im[l]);
            lane.re = turned_re;
            lane.im = turned_im;
            sums = std::array::from_fn(|l| sums[l] + heard[l] * turned_re[l]);
        }
        *out = (sums[0] + sums[1]) + (sums[2] + sums[3]);
    }
}

/// How much of each of four modes a side hears, as a complex number: the real part is the mode
/// as [`run`] hears it, the imaginary part the mode a quarter of a cycle on, so a side with both
/// hears the mode at a phase of its own, which is what a second ear or microphone does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Heard {
    pub re: [f32; LANES],
    pub im: [f32; LANES],
}

/// As [`run`], heard at two places at once, each mode by its [`Heard`] on the `left` and on the
/// `right`, for a board heard by a pair of ears or microphones. The modes are turned once.
#[inline]
pub fn run_stereo(
    state: &mut [Lane],
    tuned: &[Tuned],
    left: &[Heard],
    right: &[Heard],
    input: &[f32],
    output: [&mut [f32]; 2],
) {
    let [out_left, out_right] = output;
    for ((&x, out_l), out_r) in input.iter().zip(out_left).zip(out_right) {
        let x = if x.is_nan() { 0.0 } else { x.clamp(-1e6, 1e6) };
        let mut sums_l = [0.0f32; LANES];
        let mut sums_r = [0.0f32; LANES];
        for (((lane, tuned), left), right) in state.iter_mut().zip(tuned).zip(left).zip(right) {
            let (re, im) = (lane.re, lane.im);
            let turned_re: [f32; LANES] =
                std::array::from_fn(|l| tuned.c[l] * re[l] - tuned.s[l] * im[l] + tuned.ar[l] * x);
            let turned_im: [f32; LANES] =
                std::array::from_fn(|l| tuned.s[l] * re[l] + tuned.c[l] * im[l] + tuned.ai[l] * x);
            lane.re = turned_re;
            lane.im = turned_im;
            sums_l = std::array::from_fn(|l| sums_l[l] + left.re[l] * turned_re[l] + left.im[l] * turned_im[l]);
            sums_r = std::array::from_fn(|l| sums_r[l] + right.re[l] * turned_re[l] + right.im[l] * turned_im[l]);
        }
        *out_l = (sums_l[0] + sums_l[1]) + (sums_l[2] + sums_l[3]);
        *out_r = (sums_r[0] + sums_r[1]) + (sums_r[2] + sums_r[3]);
    }
}

/// As [`ring`], heard at two places: [`run_stereo`] with silence put in, to the bit.
#[inline]
pub fn ring_stereo(state: &mut [Lane], tuned: &[Tuned], left: &[Heard], right: &[Heard], output: [&mut [f32]; 2]) {
    let [out_left, out_right] = output;
    for (out_l, out_r) in out_left.iter_mut().zip(out_right) {
        let mut sums_l = [0.0f32; LANES];
        let mut sums_r = [0.0f32; LANES];
        for (((lane, tuned), left), right) in state.iter_mut().zip(tuned).zip(left).zip(right) {
            let (re, im) = (lane.re, lane.im);
            let turned_re: [f32; LANES] = std::array::from_fn(|l| tuned.c[l] * re[l] - tuned.s[l] * im[l]);
            let turned_im: [f32; LANES] = std::array::from_fn(|l| tuned.s[l] * re[l] + tuned.c[l] * im[l]);
            lane.re = turned_re;
            lane.im = turned_im;
            sums_l = std::array::from_fn(|l| sums_l[l] + left.re[l] * turned_re[l] + left.im[l] * turned_im[l]);
            sums_r = std::array::from_fn(|l| sums_r[l] + right.re[l] * turned_re[l] + right.im[l] * turned_im[l]);
        }
        *out_l = (sums_l[0] + sums_l[1]) + (sums_l[2] + sums_l[3]);
        *out_r = (sums_r[0] + sums_r[1]) + (sums_r[2] + sums_r[3]);
    }
}

/// What the modes add up to as they stand, each by its share in `weights`: how far the part
/// moves at a place, given each mode's shape there, for an exciter that feels it (the instrument
/// kit's felt hammer). What [`run`] gives for the sample just taken, read again elsewhere.
pub fn read(state: &[Lane], weights: &[[f32; LANES]]) -> f32 {
    let mut sums = [0.0f32; LANES];
    for (lane, weights) in state.iter().zip(weights) {
        sums = std::array::from_fn(|l| sums[l] + weights[l] * lane.re[l]);
    }
    (sums[0] + sums[1]) + (sums[2] + sums[3])
}

/// What [`read`] will give after the next sample if silence is put in: the modes turned once
/// and added by `weights`, with nothing turned. For an exciter that must know how the part moves
/// where it acts before it says what it gives; what it then gives adds [`yields`] times itself.
pub fn ahead(state: &[Lane], tuned: &[Tuned], weights: &[[f32; LANES]]) -> f32 {
    let mut sums = [0.0f32; LANES];
    for ((lane, tuned), weights) in state.iter().zip(tuned).zip(weights) {
        sums = std::array::from_fn(|l| sums[l] + weights[l] * (tuned.c[l] * lane.re[l] - tuned.s[l] * lane.im[l]));
    }
    (sums[0] + sums[1]) + (sums[2] + sums[3])
}

/// How much of a unit of sound put in is in what [`read`] gives at once, by `weights`: the
/// modes' drives added by them.
pub fn yields(tuned: &[Tuned], weights: &[[f32; LANES]]) -> f32 {
    let mut sum = 0.0;
    for (tuned, weights) in tuned.iter().zip(weights) {
        for l in 0..LANES {
            sum += weights[l] * tuned.ar[l];
        }
    }
    sum
}

/// How loud the modes are as they stand, as the square of an amplitude: each mode's size by
/// its share in `heard`, squared and added.
pub fn loudness(state: &[Lane], heard: &[[f32; LANES]]) -> f32 {
    let mut sums = [0.0f32; LANES];
    for (lane, heard) in state.iter().zip(heard) {
        for l in 0..LANES {
            sums[l] += heard[l] * heard[l] * (lane.re[l] * lane.re[l] + lane.im[l] * lane.im[l]);
        }
    }
    (sums[0] + sums[1]) + (sums[2] + sums[3])
}

/// The square of the modes' size as they stand, whatever is heard of them.
pub fn size(state: &[Lane]) -> f32 {
    let mut sums = [0.0f32; LANES];
    for lane in state {
        for l in 0..LANES {
            sums[l] += lane.re[l] * lane.re[l] + lane.im[l] * lane.im[l];
        }
    }
    (sums[0] + sums[1]) + (sums[2] + sums[3])
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// One mode at `hertz` falling 60 dB in `decay` seconds, rung by `input` and then silence.
    fn rung(hertz: f64, decay: f64, input: &[f32], samples: usize) -> Vec<f32> {
        let mut tuned = [Tuned::default()];
        tuned[0].set(&[hertz / RATE, 0.6, 0.6, 0.6], &[1.0 / (decay * RATE); LANES], &[1.0; LANES]);
        let mut state = [Lane::default()];
        let mut sound = vec![0.0f32; samples];
        sound[..input.len()].copy_from_slice(input);
        let mut out = vec![0.0f32; samples];
        run(&mut state, &tuned, &[[1.0, 0.0, 0.0, 0.0]], &sound, &mut out);
        out
    }

    /// The level of `hertz` in `piece`, as an amplitude, by one bin under a Hann window.
    fn level(piece: &[f32], hertz: f64) -> f64 {
        let (mut re, mut im, mut weight) = (0.0, 0.0, 0.0);
        let n = piece.len() as f64;
        for (k, &sample) in piece.iter().enumerate() {
            let window = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n).cos();
            let w = std::f64::consts::TAU * hertz * k as f64 / RATE;
            re += window * f64::from(sample) * w.cos();
            im += window * f64::from(sample) * w.sin();
            weight += window;
        }
        2.0 * (re * re + im * im).sqrt() / weight
    }

    /// The loudest frequency within 30 cents of `near`, a fiftieth of a cent at a time.
    fn peak(piece: &[f32], near: f64) -> f64 {
        let mut best = near;
        for step in [1.0, 0.02] {
            let centre = best;
            best = (-30..=30)
                .map(|s| centre * 2f64.powf(f64::from(s) * step / 1200.0))
                .max_by(|a, b| level(piece, *a).total_cmp(&level(piece, *b)))
                .unwrap();
        }
        best
    }

    #[test]
    fn a_mode_rings_where_it_is_tuned_low_and_high() {
        for hertz in [27.5, 440.0, 3520.0, 14_080.0] {
            let out = rung(hertz, 4.0, &[1.0], 48_000);
            let heard = peak(&out[4800..], hertz);
            let cents = 1200.0 * (heard / hertz).log2();
            assert!(cents.abs() < 0.1, "{hertz} Hz: {cents} cents out");
        }
    }

    #[test]
    fn a_mode_falls_60_db_in_its_decay() {
        for (hertz, decay) in [(110.0, 0.5), (440.0, 2.0), (2000.0, 0.05)] {
            let samples = (decay * RATE) as usize + 9600;
            let out = rung(hertz, decay, &[1.0], samples);
            let window = (decay * RATE * 0.1) as usize;
            let (early, late) = (window, window + (decay * RATE * 0.5) as usize);
            let fall =
                20.0 * (level(&out[early..early + window], hertz) / level(&out[late..late + window], hertz)).log10();
            assert!((fall - 30.0).abs() < 0.3, "{hertz} Hz: {fall} dB in half its decay");
        }
    }

    /// A single sample of 1 rings a mode at its drive, and a pulse by its area: twice as long at
    /// half the height is as loud, while it is short beside the mode's period.
    #[test]
    fn a_pulse_rings_a_mode_by_its_area() {
        let one = rung(200.0, 1000.0, &[1.0], 9600);
        let size = |out: &[f32]| out[4800..].iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((size(&one) - 1.0).abs() < 0.01, "{}", size(&one));
        let short = rung(200.0, 1000.0, &[0.25; 4], 9600);
        let long = rung(200.0, 1000.0, &[0.125; 8], 9600);
        assert!((size(&short) - 1.0).abs() < 0.01, "{}", size(&short));
        assert!((size(&long) - 1.0).abs() < 0.01, "{}", size(&long));
    }

    /// Sound that does not move leaves nothing behind: the response has a zero at no frequency.
    #[test]
    fn a_steady_offset_goes_through_as_nothing() {
        for hertz in [50.0, 1000.0] {
            let out = rung(hertz, 0.2, &[1.0; 48_000], 48_000);
            let left = out[40_000..].iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(left < 2e-3, "{hertz} Hz: {left} left of an offset of 1");
        }
    }

    #[test]
    fn nothing_grows_however_the_tuning_is_moved_while_it_rings() {
        let mut state = [Lane::default(); 2];
        let mut tuned = [Tuned::default(); 2];
        let heard = [[1.0f32; LANES]; 2];
        let mut out = [0.0f32; 1];
        let mut most = 0.0f32;
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        for n in 0..200_000 {
            // A new tuning every sample, anywhere, with the longest decay there is.
            let cycles: [f64; LANES] = std::array::from_fn(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                (seed >> 11) as f64 / (1u64 << 53) as f64 * 0.48
            });
            for lane in &mut tuned {
                lane.set(&cycles, &[0.0; LANES], &[1.0; LANES]);
            }
            run(&mut state, &tuned, &heard, &[if n == 0 { 1.0 } else { 0.0 }], &mut out);
            most = most.max(size(&state));
        }
        // Eight modes, each rung at 1 and none ever larger.
        assert!(most <= 8.0 * 1.0001, "{most}");
    }

    /// Ringing on with nothing put in is running with silence put in, to the bit, for modes
    /// that play and modes that do not, from any state.
    #[test]
    fn ringing_on_is_running_on_silence_to_the_bit() {
        let mut tuned = [Tuned::default(); 3];
        tuned[0].set(&[0.01, 0.13, 0.31, 0.6], &[1e-5, 1e-3, 0.0, 0.0], &[1.0, 0.5, 0.25, 1.0]);
        tuned[1].set(&[0.002, 0.25, 0.48, f64::NAN], &[1e-4; LANES], &[1.0; LANES]);
        tuned[2].set(&[0.07; LANES], &[1e-2; LANES], &[0.0, -1.0, 1.0, 2.0]);
        let heard = [[1.0f32, -0.5, 0.25, 1.0], [0.0, 1.0, 1.0, 1.0], [0.3; LANES]];
        let mut ran = [Lane::default(); 3];
        let burst: Vec<f32> = (0..40).map(|n| ((n * 7919 % 101) as f32 / 50.0) - 1.0).collect();
        let mut out = vec![0.0f32; 40];
        run(&mut ran, &tuned, &heard, &burst, &mut out);
        // A mode at rest with a zero of the other sign in it, as a mode retuned to nothing has.
        ran[1].re[3] = -0.0;
        let mut rang = ran;
        let (mut a, mut b) = (vec![0.0f32; 4000], vec![0.0f32; 4000]);
        run(&mut ran, &tuned, &heard, &vec![0.0f32; 4000], &mut a);
        ring(&mut rang, &tuned, &heard, &mut b);
        for (n, (a, b)) in a.iter().zip(&b).enumerate() {
            assert_eq!(a.to_bits(), b.to_bits(), "sample {n}");
        }
    }

    #[test]
    fn a_mode_past_half_the_rate_or_at_no_number_is_still() {
        let mut tuned = Tuned::default();
        tuned.set(&[0.49, 0.7, f64::NAN, -0.1], &[0.0, 0.0, 0.0, 0.0], &[1.0; LANES]);
        assert_eq!(tuned, Tuned::default());
        tuned.set(&[0.1; LANES], &[f64::NAN; LANES], &[1.0; LANES]);
        assert_eq!(tuned, Tuned::default());
        let out = rung(100.0, 1.0, &[f32::NAN, f32::INFINITY, 1e30], 4800);
        assert!(out.iter().all(|sample| sample.is_finite()));
        assert_eq!((below_half_the_rate(0.2), below_half_the_rate(0.49), below_half_the_rate(0.6)), (1.0, 0.0, 0.0));
    }

    fn close(a: f64, b: f64, within: f64) -> bool {
        (a - b).abs() <= within
    }

    #[test]
    fn a_bars_modes_are_where_the_textbook_has_them() {
        let bar = Modes::new(Body::Bar, 6);
        for (k, wanted) in [1.0, 2.7565, 5.4039, 8.9330, 13.3443, 18.6379].into_iter().enumerate() {
            assert!(close(bar.ratio(k, 0.0), wanted, 1e-3), "bar {k}: {}", bar.ratio(k, 0.0));
        }
        let tine = Modes::new(Body::Tine, 4);
        for (k, wanted) in [1.0, 6.2669, 17.5475, 34.3861].into_iter().enumerate() {
            assert!(close(tine.ratio(k, 0.0), wanted, 1e-3), "tine {k}: {}", tine.ratio(k, 0.0));
        }
    }

    /// A free end moves the most there is, a held end not at all; a free bar's lowest mode is
    /// still at 0.2242 of the way along, where a marimba's bar is held; and far up the modes the
    /// shapes are still numbers no larger than 1, which the textbook's own form is not.
    #[test]
    fn a_bars_shapes_are_free_at_free_ends_and_still_at_their_nodes() {
        let bar = Modes::new(Body::Bar, 200);
        let tine = Modes::new(Body::Tine, 200);
        for k in [0, 1, 2, 7, 40, 199] {
            assert!(close(f64::from(bar.shape(k, 0.0)), 1.0, 1e-5), "bar {k}");
            assert!(close(f64::from(bar.shape(k, 1.0).abs()), 1.0, 1e-5), "bar {k}");
            assert!(f64::from(tine.shape(k, 0.0).abs()) < 1e-5, "tine {k}");
            assert!(close(f64::from(tine.shape(k, 1.0).abs()), 1.0, 1e-5), "tine {k}");
            for point in 0..=100 {
                let x = point as f32 / 100.0;
                assert!(bar.shape(k, x).abs() <= 1.0001 && tine.shape(k, x).abs() <= 1.0001);
            }
        }
        assert!(bar.shape(0, 0.2242).abs() < 2e-3, "{}", bar.shape(0, 0.2242));
        // The lowest is the same either side of the middle, and the second the other way up.
        assert!(close(f64::from(bar.shape(0, 0.3)), f64::from(bar.shape(0, 0.7)), 1e-4));
        assert!(close(f64::from(bar.shape(1, 0.3)), -f64::from(bar.shape(1, 0.7)), 1e-4));
    }

    #[test]
    fn bessel_functions_are_the_tables() {
        let mut values = [0.0f64; 6];
        bessel(1.0, &mut values);
        for (m, wanted) in [0.765_197_686_6, 0.440_050_585_7, 0.114_903_484_9, 0.019_563_354_0].into_iter().enumerate()
        {
            assert!(close(values[m], wanted, 1e-9), "J_{m}(1) = {}", values[m]);
        }
        bessel(10.0, &mut values);
        for (m, wanted) in [-0.245_935_764_5, 0.043_472_746_2, 0.254_630_313_7, 0.058_379_379_3].into_iter().enumerate()
        {
            assert!(close(values[m], wanted, 1e-9), "J_{m}(10) = {}", values[m]);
        }
        bessel(60.0, &mut values);
        assert!(close(values[0], -0.091_471_804_1, 1e-8), "J_0(60) = {}", values[0]);
        bessel(0.0, &mut values);
        assert_eq!(values, [1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn a_drums_modes_are_the_zeros_of_the_bessel_functions() {
        let skin = Modes::new(Body::Membrane, 12);
        let wanted = [1.0, 1.5933, 2.1355, 2.2954, 2.6531, 2.9173, 3.1555, 3.5001, 3.5985, 3.6475, 4.0589, 4.1317];
        for (k, wanted) in wanted.into_iter().enumerate() {
            assert!(close(skin.ratio(k, 0.0), wanted, 1e-3), "{k}: {}", skin.ratio(k, 0.0));
        }
        // The edge is held; at the centre only the modes with no line across the skin move,
        // which are the first, the fourth, and the ninth.
        for k in 0..12 {
            assert!(skin.shape(k, 1.0).abs() < 1e-4, "{k} at the edge: {}", skin.shape(k, 1.0));
            let moves = skin.shape(k, 0.0).abs() > 0.5;
            assert_eq!(moves, [0, 3, 8].contains(&k), "{k} at the centre");
        }
        assert_eq!(skin.weight(0), 1.0);
        assert!(skin.weight(11) > 0.0 && skin.weight(11).is_finite());
        // Many modes are found, in order, and are numbers.
        let many = Modes::new(Body::Membrane, 300);
        assert!((1..300).all(|k| many.ratio(k, 0.0) >= many.ratio(k - 1, 0.0)));
        assert!((0..300).all(|k| many.shape(k, 0.37).is_finite() && many.weight(k).is_finite()));
    }

    #[test]
    fn a_plates_modes_are_the_sums_of_squares_and_a_strings_and_a_tubes_are_multiples() {
        let square = Modes::new(Body::Plate { aspect: 1.0 }, 4);
        for (k, wanted) in [1.0, 2.5, 2.5, 4.0].into_iter().enumerate() {
            assert!(close(square.ratio(k, 0.0), wanted, 1e-9), "{k}: {}", square.ratio(k, 0.0));
        }
        // The middle moves in the lowest and not in the next, which has a line through it.
        assert!(close(f64::from(square.shape(0, 0.5)), 1.0, 1e-5));
        assert!(square.shape(1, 0.5).abs() < 1e-5);
        let string = Modes::new(Body::String, 8);
        assert_eq!(string.ratio(4, 0.0), 5.0);
        let stiff = string.ratio(4, 0.001);
        assert!(close(stiff, 5.0 * (1.025f64 / 1.001).sqrt(), 1e-12), "{stiff}");
        assert_eq!(string.ratio(0, 0.001), 1.0);
        // Struck a seventh of the way along, the seventh partial is not rung.
        assert!(string.shape(6, 1.0 / 7.0).abs() < 1e-5);
        assert!(close(f64::from(string.shape(0, 0.5)), 1.0, 1e-6));
        let tube = Modes::new(Body::ClosedTube, 3);
        assert_eq!((tube.ratio(0, 0.0), tube.ratio(1, 0.0), tube.ratio(2, 0.0)), (1.0, 3.0, 5.0));
        assert!(close(f64::from(tube.shape(1, 0.0)), 1.0, 1e-6) && tube.shape(1, 1.0).abs() < 1e-5);
        assert_eq!(Modes::new(Body::Free, 3).shape(2, 0.4), 1.0);
    }

    #[test]
    fn a_loss_is_its_two_decays_and_more_above() {
        let loss = Loss::new(4.0, 0.5, 100.0, 4000.0);
        assert!(close(loss.at(100.0), 0.25, 1e-12) && close(loss.at(4000.0), 2.0, 1e-12));
        assert!(loss.at(2000.0) > 0.25 && loss.at(2000.0) < 2.0 && loss.at(8000.0) > 2.0);
        assert!(close(loss.at(50.0), 0.25, 1e-12));
        // A top decay longer than the decay is the decay.
        assert!(close(Loss::new(1.0, 9.0, 100.0, 4000.0).at(4000.0), 1.0, 1e-12));
    }
}
