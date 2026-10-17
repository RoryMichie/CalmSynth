//! Tape: what a tape machine does to a sound on its way through, in three parts, as the machine
//! has them. Recording, the tape's magnetisation follows the head's field with hysteresis
//! ([`Hysteresis`]); the transport's speed wanders, slowly as wow and quickly as flutter, which
//! moves the pitch ([`Transport`]); and playing back, the head reads less of the short wavelengths
//! the further it is from the tape and the wider its gap ([`HeadLoss`]).
//!
//! The hysteresis is the Jiles-Atherton model, as Jatin Chowdhury made it a tape saturator
//! ("Real-time Physical Modelling for Analog Tape Machines", DAFx 2019), written from its
//! equations. With the magnetisation M saturating at 1, the field H, and Q = (H + alpha M) / a,
//!
//! ```text
//! M_an    = L(Q) = coth Q - 1 / Q                      the anhysteretic magnetisation
//! L'(Q)   = 1 / Q^2 - 1 / sinh^2 Q
//! delta   = the sign of dH;  dM_an = M_an - M
//! irr     = (1 - c) dM_an / ((1 - c) delta k - alpha dM_an)  where dM_an has delta's sign, else 0
//! dM / dH = (irr + c L'(Q) / a) / (1 - c alpha L'(Q) / a)
//! ```
//!
//! c is how much of the magnetisation follows the field reversibly, k how wide the loop is, and
//! alpha how the magnetisation feeds back on its own field. Over one step of the field from H0 to
//! H1, H moves in a straight line and delta does not change, so M is carried along by fourth-order
//! Runge-Kutta in H itself, with no time in it at all: the same at any rate, given the same field.
//! coth and 1 / sinh^2 come from one exponential, e = exp(2Q): coth Q = (e + 1) / (e - 1) and
//! 1 / sinh^2 Q = 4 e / (e - 1)^2; near Q = 0, where both cancel, their series.
//!
//! The transport delays the sound by what the tape's speed has wandered. A speed off by a share
//! e(t) of itself reads the tape at a delay d with d'(t) = -e(t), so a wander of depth D, a share
//! of the speed, at f hertz is a delay of
//!
//! ```text
//! d(t) = D / (2 pi f) (1 - cos 2 pi f t)      a sine, from nothing
//! d(t) = D / (2 pi f) (1 + w(t))              a smooth random wander w from -1 to 1
//! ```
//!
//! each never less than nothing and never more than D / (pi f). Flutter is the sine at three rates
//! at once, f, 1.618 f, and 2.618 f, as rollers and a capstan of different sizes turn, weighted 4,
//! 2, and 1 and adding to a peak of D. Wow is the sine at a rate that wanders a quarter either way
//! of f, by a smooth random wander ([`crate::drift::Drift`]) at half of f, as reels pull unevenly:
//! irregular, and each swing's pitch peaking at D times its rate over f, from 0.75 D to 1.25 D. (A
//! random wander as the delay itself was tried first: its slopes are mostly far below their
//! bound, so its pitch peaked at 0.29 D over eight seconds, and the depth did not say what it
//! did.)
//!
//! The head loss is the playback head's response at a wavelength lambda = v / f on tape moving at
//! v, k = 2 pi / lambda, with the head d from the tape and its gap g wide:
//!
//! ```text
//! spacing loss  exp(-k d)                    54.6 dB for each wavelength of spacing
//! gap loss      sin(k g / 2) / (k g / 2)     nothing at the wavelength the gap is
//! ```
//!
//! drawn as a linear-phase FIR by sampling that response at its taps' frequencies, through a Hann
//! window, and made again only when the speed or spacing changes. It is late by half its length.

use crate::drift::Drift;
use crate::line::Line;

/// How the magnetisation feeds back on its field.
const ALPHA: f64 = 1.6e-3;
/// The anhysteretic curve's breadth: at 1/3, with alpha so small, its slope at nothing is 1.
const A: f64 = 1.0 / 3.0;
/// How wide the loop is, as Chowdhury's.
const K: f64 = 0.478_75;

/// The Langevin function and its slope at `q`.
#[inline]
fn langevin(q: f64) -> (f64, f64) {
    if q.abs() < 1e-2 {
        let q2 = q * q;
        return (q / 3.0 - q * q2 / 45.0, 1.0 / 3.0 - q2 / 15.0 + 2.0 * q2 * q2 / 189.0);
    }
    // Beyond 300 both are as at infinity, and exp would overflow.
    let q = q.clamp(-300.0, 300.0);
    let e = (2.0 * q).exp();
    let coth = (e + 1.0) / (e - 1.0);
    let inverse = 1.0 / q;
    let csch2 = 4.0 * e / ((e - 1.0) * (e - 1.0));
    (coth - inverse, inverse * inverse - csch2)
}

/// One channel's magnetisation, carried from field to field.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hysteresis {
    /// The magnetisation, from -1 to 1.
    m: f64,
    /// The field it was carried to.
    h: f64,
}

impl Hysteresis {
    pub fn new() -> Self {
        Self::default()
    }

    /// dM / dH at magnetisation `m` and field `h`, the field going `delta`'s way, with `c` of it
    /// reversible.
    #[inline]
    fn slope(m: f64, h: f64, delta: f64, c: f64) -> f64 {
        let (anhysteretic, slope) = langevin((h + ALPHA * m) / A);
        let towards = anhysteretic - m;
        let irreversible = if towards * delta > 0.0 {
            // delta ((1 - c) k - alpha |towards|), kept from nothing.
            let under = (1.0 - c) * delta * K - ALPHA * towards;
            let under = if under.abs() < 1e-9 { 1e-9 * delta } else { under };
            (1.0 - c) * towards / under
        } else {
            0.0
        };
        let reversible = c * slope / A;
        (irreversible + reversible) / (1.0 - c * ALPHA * slope / A)
    }

    /// The magnetisation once the field has gone to `h`, `c` of it reversible, from 0.01 to 0.99.
    #[inline]
    pub fn next(&mut self, h: f64, c: f64) -> f64 {
        let step = h - self.h;
        if step == 0.0 {
            return self.m;
        }
        let delta = step.signum();
        let (h0, m0, half) = (self.h, self.m, step / 2.0);
        let k1 = Self::slope(m0, h0, delta, c);
        let k2 = Self::slope(m0 + half * k1, h0 + half, delta, c);
        let k3 = Self::slope(m0 + half * k2, h0 + half, delta, c);
        let k4 = Self::slope(m0 + step * k3, h, delta, c);
        let m = m0 + step / 6.0 * (k1 + 2.0 * k2 + 2.0 * k3 + k4);
        // A field leaping across the whole curve in one step can overshoot; the magnetisation
        // is never past saturation, and a step that made nothing of it starts again from nothing.
        self.m = if m.is_finite() { m.clamp(-1.0, 1.0) } else { 0.0 };
        self.h = h;
        self.m
    }
}

/// The share of the magnetisation that is reversible for a bias from 0 to 1: at 1, nearly all,
/// the tape all but a smooth saturator; at 0, a fifth, the loop wide and gritty. A quiet sound
/// comes through at about this share of its level, as only the reversible part follows a small
/// field at all, so it stops at a fifth, 14 dB down: below that a quiet sound all but vanishes.
#[inline]
pub fn reversible(bias: f32) -> f64 {
    0.2 + 0.79 * f64::from(bias.clamp(0.0, 1.0)).sqrt()
}

/// What the magnetisation is raised by, so that a quiet sound at a bias of 0.5 comes through at
/// its own level: 1 / reversible(0.5).
pub const MAKEUP: f64 = 1.0 / (0.2 + 0.79 * std::f64::consts::FRAC_1_SQRT_2);

/// The flutter's three rates, as shares of its rate, and their weights.
const FLUTTER: [(f64, f64); 3] = [(1.0, 4.0 / 7.0), (1.618_034, 2.0 / 7.0), (2.618_034, 1.0 / 7.0)];
/// The slowest wow and flutter, in hertz, so that their delays stay within the line.
pub const SLOWEST_WOW: f64 = 0.05;
pub const SLOWEST_FLUTTER: f64 = 0.5;
/// The longest the transport delays, in seconds: a wow of 5 percent at its slowest is 0.32 s.
pub const LONGEST_DELAY: f64 = 0.35;

/// The tape's wander in speed, as the delay it makes, for a voice: the same for both channels,
/// as one tape carries both.
pub struct Transport {
    lines: [Line; 2],
    /// What wanders the wow's rate.
    wow: Drift,
    /// The wow's phase and the flutter's three, in cycles.
    wow_phase: f64,
    phases: [f64; 3],
    period: f64,
    rate: f64,
}

impl Transport {
    /// How many samples of storage each of its two lines takes at `rate`.
    pub fn storage_len(rate: f64) -> usize {
        Line::storage_len((LONGEST_DELAY * rate).ceil() as usize + 2)
    }

    /// A still transport at `rate`, its wow drawn from `seed`.
    pub fn new(rate: f64, seed: u64) -> Self {
        let longest = (LONGEST_DELAY * rate).ceil() as usize + 2;
        Self {
            lines: [Line::new(longest), Line::new(longest)],
            wow: Drift::new(seed),
            wow_phase: 0.0,
            phases: [0.0; 3],
            period: 1.0 / rate,
            rate,
        }
    }

    /// The next sample of each channel, a sample late at least, the wow and flutter `wow` and
    /// `flutter` shares of the speed at so many hertz.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], wow: f64, wow_rate: f64, flutter: f64, flutter_rate: f64) -> [f32; 2] {
        let wow_rate = wow_rate.max(SLOWEST_WOW);
        let flutter_rate = flutter_rate.max(SLOWEST_FLUTTER);
        let wander = self.wow.next(0.5 * wow_rate * self.period);
        let mut seconds =
            wow.max(0.0) / (std::f64::consts::TAU * wow_rate) * (1.0 - (std::f64::consts::TAU * self.wow_phase).cos());
        self.wow_phase += wow_rate * (1.0 + 0.25 * wander) * self.period;
        self.wow_phase -= self.wow_phase.floor();
        for ((share, weight), phase) in FLUTTER.iter().zip(&mut self.phases) {
            let hertz = flutter_rate * share;
            seconds += flutter.max(0.0) * weight / (std::f64::consts::TAU * hertz)
                * (1.0 - (std::f64::consts::TAU * *phase).cos());
            *phase += hertz * self.period;
            *phase -= phase.floor();
        }
        let delay = (1.0 + seconds * self.rate).min(LONGEST_DELAY * self.rate) as f32;
        [0, 1].map(|channel| {
            let line = &mut self.lines[channel];
            line.push(x[channel]);
            line.read(delay)
        })
    }

    /// Back to still and silent, the wow as it was made.
    pub fn clear(&mut self, seed: u64) {
        for line in &mut self.lines {
            line.clear();
        }
        self.wow = Drift::new(seed);
        self.wow_phase = 0.0;
        self.phases = [0.0; 3];
    }
}

/// The playback head's gap, in metres: a studio machine's, from 1 to 2 micrometres.
pub const GAP: f64 = 1.5e-6;
/// Metres in an inch.
pub const INCH: f64 = 0.0254;

/// The playback head's loss as a linear-phase FIR, both channels, made again when the speed or
/// spacing changes.
pub struct HeadLoss {
    /// Half the taps, past the middle: 2 half + 1 taps.
    half: usize,
    /// The taps from the middle out, h[half + j] = h[half - j].
    taps: Box<[f32]>,
    /// cos(2 pi k j / n) for bin k and tap j from the middle, k major.
    cosines: Box<[f32]>,
    /// The Hann window from the middle out.
    window: Box<[f32]>,
    /// The speed and spacing the taps were made for, as bits; none yet.
    made_for: Option<(u64, u64)>,
    lines: [Line; 2],
    rate: f64,
}

impl HeadLoss {
    /// Half the taps at `rate`: 32 at 48 kHz, so that the filter is as long in time at any rate.
    pub fn half(rate: f64) -> usize {
        ((32.0 * rate / 48_000.0).round() as usize).max(8)
    }

    /// How many floats it keeps at `rate`.
    pub fn floats(rate: f64) -> usize {
        let half = Self::half(rate);
        (half + 1) * (half + 1) + 2 * (half + 1) + 2 * Line::storage_len(2 * half + 1)
    }

    pub fn new(rate: f64) -> Self {
        let half = Self::half(rate);
        let n = (2 * half + 1) as f64;
        let mut cosines = Vec::with_capacity((half + 1) * (half + 1));
        for k in 0..=half {
            for j in 0..=half {
                cosines.push((std::f64::consts::TAU * (k * j) as f64 / n).cos() as f32);
            }
        }
        // Hann over the 2 half + 1 taps, nothing just beyond either end.
        let window = (0..=half)
            .map(|j| (0.5 + 0.5 * (std::f64::consts::PI * j as f64 / (half + 1) as f64).cos()) as f32)
            .collect();
        let mut taps = vec![0.0; half + 1].into_boxed_slice();
        taps[0] = 1.0;
        Self {
            half,
            taps,
            cosines: cosines.into_boxed_slice(),
            window,
            made_for: None,
            lines: [Line::new(2 * half + 1), Line::new(2 * half + 1)],
            rate,
        }
    }

    /// The head's response at `hertz`, the tape at `speed` metres a second and the head `spacing`
    /// metres from it.
    pub fn response(hertz: f64, speed: f64, spacing: f64) -> f64 {
        let k = std::f64::consts::TAU * hertz / speed.max(1e-3);
        let x = k * GAP / 2.0;
        let gap = if x < 1e-6 { 1.0 } else { x.sin() / x };
        (-k * spacing.max(0.0)).exp() * gap
    }

    /// Makes the taps for `speed` metres a second and `spacing` metres, unless they are made.
    pub fn set(&mut self, speed: f64, spacing: f64) {
        let key = (speed.to_bits(), spacing.to_bits());
        if self.made_for == Some(key) {
            return;
        }
        self.made_for = Some(key);
        let half = self.half;
        let n = (2 * half + 1) as f64;
        let bins: Vec<f64> = (0..=half).map(|k| Self::response(k as f64 * self.rate / n, speed, spacing)).collect();
        let mut sum = 0.0;
        for j in 0..=half {
            let mut tap = bins[0];
            for (k, bin) in bins.iter().enumerate().skip(1) {
                tap += 2.0 * bin * f64::from(self.cosines[k * (half + 1) + j]);
            }
            let tap = tap / n * f64::from(self.window[j]);
            self.taps[j] = tap as f32;
            sum += if j == 0 { tap } else { 2.0 * tap };
        }
        // Nothing lost at nothing, as the head loses nothing there, whatever the window did.
        for tap in self.taps.iter_mut() {
            *tap = (f64::from(*tap) / sum) as f32;
        }
    }

    /// The next sample of each channel, `half` samples late.
    #[inline]
    pub fn next(&mut self, x: [f32; 2]) -> [f32; 2] {
        let half = self.half;
        [0, 1].map(|channel| {
            let line = &mut self.lines[channel];
            line.push(x[channel]);
            let mut y = self.taps[0] * line.at(half);
            for j in 1..=half {
                y += self.taps[j] * (line.at(half - j) + line.at(half + j));
            }
            y
        })
    }

    /// How late it is, in samples.
    pub fn latency(&self) -> usize {
        self.half
    }

    /// Silent again; the taps stay as they were made.
    pub fn clear(&mut self) {
        for line in &mut self.lines {
            line.clear();
        }
    }
}
