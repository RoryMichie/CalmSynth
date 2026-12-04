//! A Serum preset made into a CalmSynth patch: the batch of commands that builds it on the
//! starting patch, as the command line takes them, and a report of what was made of each part
//! and what was not. docs/cli/import.md says how each part of Serum is made.

use crate::params::PARAMS;
use crate::patch::{AuxMode, Embedded, Patch, SOURCES};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Where Serum keeps its tables and noises, and a folder for the files an import writes.
pub struct Places {
    pub tables: PathBuf,
    pub noises: PathBuf,
    pub scratch: PathBuf,
}

impl Places {
    /// Serum's folders under the user's Documents, and a scratch folder.
    pub fn usual(scratch: PathBuf) -> Places {
        let documents = std::env::var("USERPROFILE").map(PathBuf::from).unwrap_or_default().join("Documents");
        let root = documents.join("Xfer").join("Serum Presets");
        Places { tables: root.join("Tables"), noises: root.join("Noises"), scratch }
    }
}

pub use calmsynth_steps::Import;

/// A name or a value as a batch line has it once quoted: a double quote within it a single.
fn plain(s: &str) -> String {
    s.replace('"', "'")
}

use calmsynth_steps::n;
pub use calmsynth_steps::{Step, number};

/// Whether a part Serum has off is kept, muted or bypassed, for the player to turn on: where a
/// slot moves any of its parameters, or any is changed from Serum's init, as a designer leaves an
/// effect set up and off with a macro on it. A part as the init has it is not made.
pub(super) fn kept_off(patch: &Patch, prefixes: &[&str]) -> bool {
    let ours = |name: &str| {
        prefixes.iter().any(|prefix| name.starts_with(prefix))
            && !name.contains("Enable")
            && !name.ends_with(" On")
            && !name.contains("curve")
    };
    let changed =
        PARAMS.iter().zip(&patch.params).any(|(&(name, init), &value)| ours(name) && (value - init).abs() > 1e-4);
    let moved = patch
        .mods
        .iter()
        .any(|m| m.source != 0 && PARAMS.get(m.destination as usize).is_some_and(|&(name, _)| ours(name)));
    changed || moved
}

fn p(patch: &Patch, name: &str) -> f64 {
    f64::from(patch.param(name))
}

fn index(name: &str) -> usize {
    PARAMS.iter().position(|x| x.0 == name).unwrap_or_else(|| panic!("no Serum parameter {name}"))
}

/// What the oscillators' curves give less what Serum's filter and effects hear, in dB, taken at
/// the oscillators: the voice sum rests at 1 in an import, so that the filter hears a voice at
/// Serum's own level and its drive and resonance meet it as Serum's do. Measured by the soft
/// clip's ceiling, which Serum brings out at exactly 4 with the master at full (the clip's 1 times
/// the voice's 4, LEVEL): a saw, the sub's sine, and the noise, driven flat into it, each
/// reached the clip 1.2104 times as loud in Serum as at 12.04 dB here (the quarter, from a first
/// reading of 0.17 into the filter where CalmSynth's heard 0.73), 1.66 dB less.
const VOICE: f64 = 10.3818;

/// What a Serum knob is in natural units, as Serum shows it (serum-notes/serum-preset.md and the
/// host's display, sampled by serum-host params).
#[derive(Clone, Copy, PartialEq)]
enum Curve {
    /// dB = 40 log10 k: the oscillators', the noise's, and Env 1's sustain.
    Volume,
    /// dB = 60 log10 k: the master volume.
    Master,
    /// Seconds, 32 k^5: the envelopes' times.
    EnvTime,
    /// Hertz, 8.1758 * 2^(11.4 k), held to 22,050: the filter's cutoff.
    Cutoff,
    /// Hertz, 8.1758 * 2^(10.666 k): the effects filter's.
    FxCutoff,
    /// A straight line from a to b.
    Line(f64, f64),
    /// The sub's level, linear in the knob: dB = 20 log10 k - 3.64, measured against Serum.
    SubLevel,
    /// k^2: an envelope's sustain level, which Serum shows for Env 1 as 40 log10 k dB.
    Square,
    /// Steps of `step` from `from`, by round(k * count): an octave or a semitone knob.
    Steps(f64, f64, f64),
    /// Semitones from the note to the outermost copies: k^2.5 * 48 * range.
    Detune(f64),
    /// What Serum shows for host parameter i, times a scale (0.01 for a percentage).
    Shown(usize, f64),
    /// FM's depth in cycles of phase, scale k^4 radians, the scale signed: measured on sines.
    Fm(f64),
    /// Through measured points (knob, value), in a straight line between, held past the ends.
    Points(&'static [(f64, f64)]),
    /// Held at each point's value from its knob value up to the next's, as a synced rate is.
    Stair(&'static [(f64, f64)]),
    /// Hertz, 20 * 800^k, held to 10 kHz: the phaser's frequency, as its code has it.
    PhaserFrequency,
    /// Octaves, log2(1 + 8 pi' k^3), pi' Serum's 3.1419528: the phaser's depth.
    PhaserDepth,
    /// a + b k^2.
    Quadratic(f64, f64),
    /// Another curve times a factor.
    Times(&'static Curve, f64),
    /// Another curve at a + b k.
    Within(&'static Curve, f64, f64),
    /// a + b times another curve.
    Scaled(&'static Curve, f64, f64),
    /// a + b (1 - (1 - k)^3).
    Cubed(f64, f64),
    /// Serum's EQ filter types' amount from Var: m = 2 k - 1, doubled above 0, cubed: -1 to 8.
    SerumEq,
    /// Seconds, the period of the note a + b k: Serum's plate's lengths and decay.
    PlatePeriod(f64, f64),
    /// The hall's size, 1 - (1 - k)^6, as Serum's reverb sets it.
    HallSize,
    /// Hertz of the one-pole whose coefficient Serum's hall works out of its knob's c, 1 - k for
    /// the high cut and 0.05 + 0.95 k for the low (serum-notes/serum-reverb.md, section 2).
    HallCut(bool),
    /// An effect's wet, sin^2(pi k / 2), and its dry, 1 less the wet squared, as Serum's code
    /// mixes its reverb.
    MixWet,
    MixDry,
    /// The compressor's ratio, 1 / (1 - k), held to 100,000, as its code sets it.
    SerumRatio,
    /// dB of a + b k^2: the multiband compressor's gain and an effect's level.
    Power(f64, f64),
    /// a k^4: the delay's free time in seconds.
    Quartic(f64),
    /// Another curve at min(k^2, a) + b: the distortion filter's resonance from its bandwidth.
    SquaredHeld(&'static Curve, f64, f64),
    /// An edge of the delay's band from its BW knob, times a scale in hertz: the lower edge
    /// (false) or the upper (true), sqrt(1 + 1 / (4 Q^2)) -+ 1 / (2 Q), Q fitted (DELAY_Q).
    DelayEdge(bool, f64),
    /// The filter's Stereo knob as a multiplier of one side's cutoff, the right (true) or the
    /// left: 2^(+-11.4 x 0.235 (2k - 1)^3), its cutoff knob moved by +-0.235 (2k - 1)^3.
    FilterStereo(bool),
    /// -20 log10(1 + k): the combs' and phasers' dry, 1 / (1 + r), in dB.
    Resonance,
    /// The Bandreject's factor on one of its cutoffs from Var, 2^(-+w), w = 5.3333 (0.01 +
    /// 0.99 k) octaves: the low pass's (false) below the cutoff, the high pass's (true) above.
    /// Its modulation multiplies the cutoff, as Var widens the reject about it.
    Reject(bool),
}

/// ln Q of the delay's band pass by its BW knob, fitted on a click's first echo within 0.1 dB at
/// Freq 0.1 to 0.9 (serum-notes/serum-delay.md, section 4).
const DELAY_Q: &[(f64, f64)] = &[
    (0.0, 0.080),
    (0.025, -0.174),
    (0.05, -0.371),
    (0.075, -0.553),
    (0.1, -0.734),
    (0.2, -1.291),
    (0.4, -2.241),
    (0.6, -3.137),
    (0.8, -4.046),
    (1.0, -4.95),
];

impl Curve {
    fn at(self, k: f64) -> f64 {
        let k = k.clamp(0.0, 1.0);
        match self {
            Curve::Volume => {
                if k <= 1e-6 {
                    -150.0
                } else {
                    40.0 * k.log10()
                }
            }
            Curve::Master => {
                if k <= 1e-6 {
                    -150.0
                } else {
                    60.0 * k.log10()
                }
            }
            Curve::EnvTime => 32.0 * k.powi(5),
            Curve::Cutoff => (8.1758 * 2f64.powf(11.4 * k)).min(22_050.0),
            Curve::FxCutoff => 8.1758 * 2f64.powf(10.666 * k),
            Curve::PhaserFrequency => (20.0 * 800f64.powf(k)).min(10_000.0),
            Curve::PhaserDepth => (1.0 + 8.0 * 3.141_952_8 * k.powi(3)).log2(),
            Curve::Quadratic(a, b) => a + b * k * k,
            Curve::Times(curve, factor) => curve.at(k) * factor,
            Curve::Within(curve, a, b) => curve.at(a + b * k),
            Curve::Scaled(curve, a, b) => a + b * curve.at(k),
            Curve::Cubed(a, b) => a + b * (1.0 - (1.0 - k).powi(3)),
            Curve::SerumEq => {
                let m = 2.0 * k - 1.0;
                let m = if m > 0.0 { 2.0 * m } else { m };
                m * m * m
            }
            Curve::PlatePeriod(a, b) => 1.0 / (440.0 * 2f64.powf((a + b * k) / 12.0)),
            Curve::HallSize => 1.0 - (1.0 - k).powi(6),
            Curve::HallCut(low) => {
                let c = if low { 0.05 + 0.95 * k } else { 1.0 - k };
                let x = c * c;
                let pole = (1.0 + 1.6 * x * x - 3.6 * x).clamp(-1.0, 1.0);
                // The bilinear one-pole's pole is tan(pi/4 - pi f / rate), at Serum's 44.1 kHz.
                44_100.0 * (std::f64::consts::FRAC_PI_4 - pole.atan()) / std::f64::consts::PI
            }
            Curve::MixWet => (std::f64::consts::FRAC_PI_2 * k).sin().powi(2),
            Curve::MixDry => 1.0 - (std::f64::consts::FRAC_PI_2 * k).sin().powi(4),
            Curve::SerumRatio => 1.0 / (1.0 - k + 1e-6).clamp(1e-5, 1.0),
            Curve::Quartic(a) => a * k.powi(4),
            Curve::SquaredHeld(curve, a, b) => curve.at((k * k).min(a) + b),
            Curve::DelayEdge(upper, scale) => {
                let q = Curve::Points(DELAY_Q).at(k).exp();
                let (h, s) = (0.5 / q, (1.0 + 0.25 / (q * q)).sqrt());
                scale * if upper { s + h } else { s - h }
            }
            Curve::Power(a, b) => {
                if a + b * k * k <= 1e-8 {
                    -150.0
                } else {
                    20.0 * (a + b * k * k).log10()
                }
            }
            Curve::Line(a, b) => a + (b - a) * k,
            Curve::Square => k * k,
            Curve::SubLevel => {
                if k <= 1e-6 {
                    -150.0
                } else {
                    20.0 * k.log10() - 3.64
                }
            }
            Curve::Steps(from, step, count) => from + step * (k * count).round(),
            // The outermost copy, measured from a sine's copies apart in its spectrum: 200 k^2.5
            // cents at the default range of 1/24, at every key.
            Curve::Detune(range) => k.powf(2.5) * 48.0 * range,
            Curve::Shown(i, scale) => shown(i, k) * scale,
            Curve::Fm(scale) => scale * k.powi(4) / std::f64::consts::TAU,
            Curve::Resonance => -20.0 * (1.0 + k).log10(),
            Curve::FilterStereo(right) => {
                2f64.powf(if right { 1.0 } else { -1.0 } * 11.4 * 0.235 * (2.0 * k - 1.0).powi(3))
            }
            Curve::Reject(high) => 2f64.powf(if high { 1.0 } else { -1.0 } * 5.3333 * (0.01 + 0.99 * k)),
            Curve::Stair(pts) => pts.iter().rev().find(|pt| k >= pt.0 - 1e-6).map_or(pts[0].1, |pt| pt.1),
            Curve::Points(pts) => {
                let i = pts.iter().position(|pt| pt.0 >= k).unwrap_or(pts.len() - 1);
                if i == 0 {
                    return pts[0].1;
                }
                let (a, b) = (pts[i - 1], pts[i]);
                if b.0 <= k {
                    return b.1;
                }
                a.1 + (b.1 - a.1) * (k - a.0) / (b.0 - a.0)
            }
        }
    }

    /// Whether the curve is a level in dB that falls to nothing at the bottom of the knob, as
    /// 20 or 40 log10 k does, so that a map of it wants points ever nearer the bottom.
    fn logarithmic(self) -> bool {
        match self {
            Curve::Volume | Curve::Master | Curve::SubLevel | Curve::Power(..) => true,
            Curve::Times(curve, _) => curve.logarithmic(),
            _ => false,
        }
    }

    /// Whether the map between knob and units is a staircase.
    fn stepped(self) -> bool {
        matches!(self, Curve::Steps(..))
    }

    /// The curve as a formula of `x`, the knob from 0 to 1, in the language of
    /// docs/files/wavetables.md, where it is one: every curve but those through measured points,
    /// what Serum shows, and the staircases, which are tables and stay maps. `x` is what stands
    /// for the knob, in brackets where it is more than a name. A function of it over 0 to 1 is
    /// `at` at every place of its table (tested below).
    fn formula(self, x: &str) -> Option<String> {
        // A level in dB that falls to nothing: held where `at` gives up, a millionth of the
        // knob, and falling all the way there, where `at` has -150 at the very bottom.
        let decibels = |scale: f64, of: &str| format!("{scale} * log10(max({of}, 0.000001))");
        // What an inner curve is of: a line of the knob held from 0 to 1, as `at` holds it.
        let held = |inner: String, lo: f64, hi: f64| {
            if lo >= 0.0 && hi <= 1.0 { format!("({inner})") } else { format!("min(max({inner}, 0), 1)") }
        };
        Some(match self {
            Curve::Volume => decibels(40.0, x),
            Curve::Master => decibels(60.0, x),
            Curve::SubLevel => format!("20 * log10(max({x}, 0.000001)) - 3.64"),
            Curve::EnvTime => format!("32 * {x} ^ 5"),
            Curve::Cutoff => format!("min(8.1758 * 2 ^ (11.4 * {x}), 22050)"),
            Curve::FxCutoff => format!("8.1758 * 2 ^ (10.666 * {x})"),
            Curve::PhaserFrequency => format!("min(20 * 800 ^ {x}, 10000)"),
            Curve::PhaserDepth => format!("log2(1 + {} * {x} ^ 3)", 8.0 * 3.141_952_8),
            Curve::Quadratic(a, b) => format!("{} + {} * {x} ^ 2", fnum(a), fnum(b)),
            Curve::Times(curve, factor) => format!("({}) * {}", curve.formula(x)?, fnum(factor)),
            Curve::Within(curve, a, b) => {
                curve.formula(&held(format!("{} + {} * {x}", fnum(a), fnum(b)), a.min(a + b), a.max(a + b)))?
            }
            Curve::Scaled(curve, a, b) => format!("{} + {} * ({})", fnum(a), fnum(b), curve.formula(x)?),
            Curve::Cubed(a, b) => format!("{} + {} * (1 - (1 - {x}) ^ 3)", fnum(a), fnum(b)),
            // m = 2 k - 1, doubled above 0: m + max(m, 0).
            Curve::SerumEq => format!("(2 * {x} - 1 + max(2 * {x} - 1, 0)) ^ 3"),
            Curve::PlatePeriod(a, b) => format!("1 / (440 * 2 ^ (({} + {} * {x}) / 12))", fnum(a), fnum(b)),
            Curve::HallSize => format!("1 - (1 - {x}) ^ 6"),
            Curve::HallCut(low) => {
                let c = if low { format!("(0.05 + 0.95 * {x})") } else { format!("(1 - {x})") };
                format!("44100 * (0.25 - atan(min(max(1 + 1.6 * {c} ^ 4 - 3.6 * {c} ^ 2, -1), 1)) / pi)")
            }
            Curve::MixWet => format!("sin(pi / 2 * {x}) ^ 2"),
            Curve::MixDry => format!("1 - sin(pi / 2 * {x}) ^ 4"),
            Curve::SerumRatio => format!("1 / min(max(1.000001 - {x}, 0.00001), 1)"),
            Curve::Quartic(a) => format!("{} * {x} ^ 4", fnum(a)),
            Curve::SquaredHeld(curve, a, b) => {
                curve.formula(&held(format!("min({x} ^ 2, {}) + {}", fnum(a), fnum(b)), b, a.min(1.0) + b))?
            }
            Curve::Power(a, b) => {
                format!("20 * log10(max({} + {} * {x} ^ 2, 0.00000001))", fnum(a), fnum(b))
            }
            Curve::Line(a, b) if a == b => fnum(a),
            Curve::Line(a, b) if a == 0.0 && b == 1.0 => x.to_string(),
            Curve::Line(a, b) if a == 0.0 => format!("{} * {x}", fnum(b)),
            Curve::Line(a, b) => format!("{} + {} * {x}", fnum(a), fnum(b - a)),
            Curve::Square => format!("{x} ^ 2"),
            Curve::Detune(range) => format!("{} * {x} ^ 2.5", fnum(48.0 * range)),
            Curve::Fm(scale) => format!("{} * {x} ^ 4", fnum(scale / std::f64::consts::TAU)),
            Curve::Resonance => format!("-20 * log10(1 + {x})"),
            Curve::FilterStereo(right) => {
                format!("2 ^ ({} * (2 * {x} - 1) ^ 3)", fnum(if right { 1.0 } else { -1.0 } * 11.4 * 0.235))
            }
            Curve::Reject(high) => {
                format!("2 ^ ({} * (0.01 + 0.99 * {x}))", fnum(if high { 5.3333 } else { -5.3333 }))
            }
            Curve::Steps(..) | Curve::Shown(..) | Curve::Points(_) | Curve::Stair(_) | Curve::DelayEdge(..) => {
                return None;
            }
        })
    }
}

/// A number as a formula has it, a negative one in brackets.
fn fnum(v: f64) -> String {
    if v < 0.0 { format!("({v})") } else { format!("{v}") }
}

/// The cents a preset's AnaMark tuning puts every key from equal temperament, 0 where it has
/// none, or nothing where its keys are not all moved alike (within a hundredth of a cent).
fn tuning_offset(tuning: Option<&str>) -> Option<f64> {
    let Some(text) = tuning else { return Some(0.0) };
    let mut moved = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("note ") else { continue };
        let Some((key, cents)) = rest.split_once('=') else { continue };
        if let (Ok(key), Ok(cents)) = (key.trim().parse::<f64>(), cents.trim().parse::<f64>()) {
            moved.push(cents - 100.0 * key);
        }
    }
    let Some(&first) = moved.first() else { return Some(0.0) };
    moved.iter().all(|m| (m - first).abs() < 0.01).then_some(first)
}

/// What Serum shows for parameter i at knob k, between its displays at steps of 0.01.
fn shown(i: usize, k: f64) -> f64 {
    let v = &crate::displays::VALUES[i];
    let x = k.clamp(0.0, 1.0) * 100.0;
    let a = x.floor() as usize;
    let b = (a + 1).min(100);
    let t = x - a as f64;
    let (va, vb) = (v[a], v[b]);
    let finite = |y: f64| if y.is_finite() { y } else { -150.0 };
    if va.is_nan() || vb.is_nan() {
        return 0.0;
    }
    finite(va) + (finite(vb) - finite(va)) * t
}

/// An input a Serum parameter sets: the module, the input, and the curve. Where several
/// parameters set one input (the pitch's octave, semitone, fine, and coarse), each adds its part.
#[derive(Clone)]
struct Target {
    module: String,
    input: String,
    curve: Curve,
    /// Added to what the curve gives, in the input's units.
    offset: f64,
}

impl Target {
    /// A target whose connections multiply, as an MSEG's speed or a gain's amplitude: it rests
    /// at 1 under a map.
    fn multiplies(&self) -> bool {
        self.input == "speed" || self.input == "amplitude"
    }
}

mod effects;
mod filter;
mod lfo;

/// Each Serum parameter used, to the inputs it sets: most set one; a filter's resonance sets its
/// Q and the level into it.
type Targets = BTreeMap<usize, Vec<Target>>;

fn put(targets: &mut Targets, i: usize, t: Target) {
    targets.entry(i).or_default().push(t);
}

pub fn import(patch: &Patch, embedded: &Embedded, places: &Places) -> Import {
    let mut b = Builder {
        outs: BTreeMap::new(),
        fm: Vec::new(),
        am: Vec::new(),
        steps: Vec::new(),
        report: Vec::new(),
        rests: BTreeMap::new(),
        smoothed: BTreeMap::new(),
        names: ["note", "voice sum", "master"].map(String::from).to_vec(),
        macros: BTreeMap::new(),
        rack: BTreeSet::new(),
        curved: BTreeMap::new(),
        functions: BTreeSet::new(),
        knob_ends: BTreeMap::new(),
    };
    b.build(patch, embedded, places);
    // Each volume, pan, and level was made as a module where Serum has it: tidied, it is its
    // neighbour's minimixer.
    b.steps.push(Step::Tidy);
    let macros: Vec<(usize, f32, String)> =
        (0..4).map(|m| (m + 1, patch.param(&format!("Macro {}", m + 1)), macro_name(patch, m))).collect();
    Import::of(b.steps, b.report, macros)
}

/// The number of frames, where Serum plays a table of its own frame by frame, frame floor(k n)
/// of n whole: the first digit of the flags in its `clm ` chunk is 0, as in Basic Shapes and
/// Basic Mg (measured: halfway between two frames Serum's wave is one of them, where a table
/// whose digit is 1 crossfades; Basic Shapes's 7 frames change at 1/7, 3/7 of the way).
fn stepped(file: &std::path::Path) -> Option<usize> {
    let d = std::fs::read(file).ok()?;
    let (mut at, mut zero, mut length, mut format, mut samples) = (12, false, 2048, None, None);
    while at + 8 <= d.len() {
        let size = u32::from_le_bytes(d[at + 4..at + 8].try_into().unwrap()) as usize;
        let body = &d[(at + 8).min(d.len())..(at + 8 + size).min(d.len())];
        match &d[at..at + 4] {
            b"clm " => {
                let mut words = body.split(|&c| c == b' ');
                let first = words.next().unwrap_or(&[]);
                length = std::str::from_utf8(first.get(3..).unwrap_or(&[]))
                    .ok()
                    .and_then(|t| t.parse().ok())
                    .unwrap_or(2048);
                zero = words.next().and_then(|flags| flags.first()) == Some(&b'0');
            }
            b"fmt " if body.len() >= 16 => {
                format = Some((
                    u16::from_le_bytes([body[2], body[3]]) as usize,
                    u16::from_le_bytes([body[14], body[15]]) as usize,
                ))
            }
            b"data" => samples = Some(size),
            _ => {}
        }
        at += 8 + size + (size & 1);
    }
    let (channels, bits) = format?;
    let frames = samples? / (channels.max(1) * (bits / 8).max(1)) / length.max(1);
    (zero && frames > 0).then_some(frames)
}

fn macro_name(patch: &Patch, m: usize) -> String {
    // A name the command line would take for an option, "-7" or "- ", loses its dashes.
    let given = patch.macro_names[m].trim().trim_start_matches(|c: char| c == '-' || c.is_whitespace());
    if given.is_empty() || given == format!("Macro {}", m + 1) { format!("Macro {}", m + 1) } else { given.to_string() }
}

struct Builder {
    /// The maps that bend Velo and Note# by the preset's curves, each with the lowest and highest
    /// it gives, which a slot from it is set by, as a modulation spans its source's ends.
    curved: BTreeMap<String, (f64, f64)>,
    /// Modules whose sound comes out of an output not called "audio": a crossfade's "out".
    outs: BTreeMap<String, &'static str>,
    /// Oscillators phase-modulated by another module, wired once every source is made: the
    /// oscillator, the source, and the warp knob's parameter.
    fm: Vec<(String, String, usize)>,
    /// AM and RM to make once every oscillator is: the oscillator, the other, the warp knob,
    /// and whether it is RM.
    am: Vec<(String, String, usize, bool)>,
    steps: Vec<Step>,
    report: Vec<String>,
    /// Each input's rest as the parameters that set it add up: (module, input) to units.
    rests: BTreeMap<(String, String), f64>,
    names: Vec<String>,
    /// Each smoothed LFO's input, the parameter of its smoothing, and the LFO where it is a
    /// oneshot, so that a quicker twin can be made for the oscillators' volumes (import/lfo.rs).
    smoothed: BTreeMap<String, (String, usize, Option<String>)>,
    /// Each of Serum's macros made, by its number from 0, and its module's name.
    macros: BTreeMap<usize, String>,
    /// The modules of the effects rack, all global, as Serum's rack is one chain after the voices.
    rack: BTreeSet<String>,
    /// The knobs made as functions, whose input is "x" where a map's is "in".
    functions: BTreeSet<String>,
    /// Each knob's lowest and highest, which every modulation out of it spans.
    knob_ends: BTreeMap<String, (f64, f64)>,
}

impl Builder {
    /// A step, its names and values made as a batch line has them.
    fn step(&mut self, step: Step) {
        let step = match step {
            Step::Name(a) => Step::Name(plain(&a)),
            Step::Author(a) => Step::Author(plain(&a)),
            Step::Remove(a) => Step::Remove(plain(&a)),
            Step::Insert { kind, name } => Step::Insert { kind: plain(&kind), name: plain(&name) },
            Step::Voicing { module, per_voice } => Step::Voicing { module: plain(&module), per_voice },
            Step::Set { module, input, value } => Step::Set { module: plain(&module), input: plain(&input), value },
            Step::Setting { module, setting, value } => {
                Step::Setting { module: plain(&module), setting: plain(&setting), value: plain(&value) }
            }
            Step::Connect { from, output, to, input } => {
                Step::Connect { from: plain(&from), output: plain(&output), to: plain(&to), input: plain(&input) }
            }
            Step::Modulate { from, output, to, input, minimum, maximum, name } => Step::Modulate {
                from: plain(&from),
                output: plain(&output),
                to: plain(&to),
                input: plain(&input),
                minimum,
                maximum,
                name: plain(&name),
            },
            Step::Combines { modulation, multiplies } => Step::Combines { modulation: plain(&modulation), multiplies },
            Step::Disconnect { from, to } => Step::Disconnect { from: plain(&from), to: plain(&to) },
            Step::Wavetable { module, file } => Step::Wavetable { module: plain(&module), file: plain(&file) },
            Step::Harmonics { module, formula } => Step::Harmonics { module: plain(&module), formula: plain(&formula) },
            Step::Sample { module, file } => Step::Sample { module: plain(&module), file: plain(&file) },
            Step::Mute(module) => Step::Mute(plain(&module)),
            Step::Bypass(module) => Step::Bypass(plain(&module)),
            other => other,
        };
        self.steps.push(step);
    }

    fn say(&mut self, s: impl Into<String>) {
        self.report.push(s.into());
    }

    /// Whether a module of this name, as names are told apart (whatever the case), is made.
    fn taken(&self, name: &str) -> bool {
        self.names.iter().any(|n| n.eq_ignore_ascii_case(name))
    }

    /// Inserts a module free under a name, per voice or for all voices as asked.
    fn add(&mut self, kind: &str, name: &str, per_voice: Option<bool>) {
        self.step(Step::Insert { kind: kind.into(), name: name.into() });
        if kind == "crossfade" {
            self.outs.insert(name.to_string(), "out");
        }
        if let Some(per_voice) = per_voice {
            self.step(Step::Voicing { module: name.into(), per_voice });
        }
        self.names.push(name.to_string());
    }

    fn set(&mut self, module: &str, input: &str, v: f64) {
        self.step(Step::Set { module: module.into(), input: input.into(), value: v });
    }

    fn setting(&mut self, module: &str, setting: &str, v: &str) {
        self.step(Step::Setting { module: module.into(), setting: setting.into(), value: v.into() });
    }

    fn connect(&mut self, from: &str, out: &str, to: &str, input: &str) {
        let out = if out == "audio" { self.outs.get(from).copied().unwrap_or(out) } else { out };
        self.step(Step::Connect { from: from.into(), output: out.into(), to: to.into(), input: input.into() });
    }

    fn modulate(&mut self, from: &str, out: &str, to: &str, input: &str, lo: f64, hi: f64, name: &str) {
        self.step(Step::Modulate {
            from: from.into(),
            output: out.into(),
            to: to.into(),
            input: input.into(),
            minimum: lo,
            maximum: hi,
            name: name.into(),
        });
    }

    /// Adds a parameter's part to an input's rest.
    fn rest(&mut self, t: &Target, k: f64) {
        *self.rests.entry((t.module.clone(), t.input.clone())).or_default() += t.curve.at(k) + t.offset;
    }

    /// Sets every input's rest as the parameters added up.
    fn rests(&mut self) {
        let rests = std::mem::take(&mut self.rests);
        for ((module, input), v) in rests {
            self.set(&module, &input, v);
        }
    }

    /// An oscillator's table: carried in the preset, among Serum's own, or where its path says.
    /// Gives the number of frames where Serum steps through the table (see `stepped`).
    fn table(&mut self, name: &str, osc: usize, patch: &Patch, embedded: &Embedded, places: &Places) -> Option<usize> {
        let path = &patch.tables[osc];
        if let Some(frames) = &embedded.tables[osc] {
            let file = places.scratch.join(format!("osc {}.wav", ["A", "B"][osc]));
            if std::fs::write(&file, wav(&[frames.clone()], true, 44_100)).is_ok() {
                self.step(Step::Wavetable { module: (name).to_string(), file: file.to_string_lossy().into_owned() });
                return None;
            }
        }
        match find(path, &places.tables) {
            Some(file) => {
                self.step(Step::Wavetable { module: (name).to_string(), file: file.to_string_lossy().into_owned() });
                let frames = stepped(&file);
                if frames.is_some() {
                    self.setting(name, "interpolation", "instant step");
                }
                frames
            }
            None => {
                // Serum keeps the table it had, which loaded over its init patch is the init's
                // saw: a ramp rising from 0, i / 1024 and then (i - 2047) / 1024, its level
                // that of Serum's (measured: the 1 / h saw, normalised, was 3.9 dB louder heard).
                let ramp: Vec<f32> = (0..2048)
                    .map(|i| if i < 1024 { i as f32 / 1024.0 } else { (i as f32 - 2047.0) / 1024.0 })
                    .collect();
                let file = places.scratch.join(format!("osc {} saw.wav", ["A", "B"][osc]));
                if std::fs::write(&file, wav(&[ramp], true, 44_100)).is_ok() {
                    self.step(Step::Wavetable {
                        module: (name).to_string(),
                        file: file.to_string_lossy().into_owned(),
                    });
                } else {
                    self.step(Step::Harmonics { module: name.into(), formula: "1 / h".into() });
                }
                self.say(format!("{name}: its table {path} is not found here, so it plays Serum's init saw."));
                None
            }
        }
    }

    /// The noise oscillator: a sampler playing Serum's noise, looping, at its own rate.
    fn noise(&mut self, patch: &Patch, embedded: &Embedded, places: &Places) {
        let path = &patch.tables[2];
        let file = if let Some(noise) = &embedded.noise {
            let file = places.scratch.join("noise.wav");
            std::fs::write(&file, wav(&noise.channels, false, 44_100)).ok().map(|_| file)
        } else {
            find(path, &places.noises).and_then(|f| {
                // An AIFF, as some of Serum's noises are, is made a WAV.
                let lower = f.to_string_lossy().to_lowercase();
                if lower.ends_with(".aif") || lower.ends_with(".aiff") {
                    let (channels, rate) = aiff(&std::fs::read(&f).ok()?)?;
                    let file = places.scratch.join("noise.wav");
                    std::fs::write(&file, wav(&channels, false, rate)).ok()?;
                    Some(file)
                } else {
                    Some(f)
                }
            })
        };
        match file {
            Some(file) => {
                self.step(Step::Sample { module: "Noise".into(), file: file.to_string_lossy().into_owned() });
                self.setting("Noise", "embedded", "on");
            }
            None => self.say(format!("Noise: its sample {path} is not found here, so it is silent.")),
        }
        self.setting("Noise", "mode", if patch.noise_one_shot { "one-shot" } else { "loop" });
        self.setting("Noise", "key tracking", if patch.noise_keytrack { "1" } else { "0" });
        self.setting("Noise", "root key", "C4");
    }

    /// An oscillator's warp, as near as CalmSynth's warps come.
    fn warp(&mut self, name: &str, letter: &str, patch: &Patch, targets: &mut Targets) {
        // Over 23: Serum's list has a 24th, empty entry (the host's display, at steps of 0.001).
        let mode = (p(patch, &format!("WarpOsc{letter}")) * 23.0).round() as usize;
        let serum = [
            "off",
            "Sync",
            "Sync 1/2 Win.",
            "Sync Window",
            "Bend +",
            "Bend -",
            "Bend +/-",
            "PWM",
            "Asym +",
            "Asym -",
            "Asym +/-",
            "Flip",
            "Mirror",
            "Remap 1",
            "Remap 2",
            "Remap 3",
            "Remap 4",
            "Quantize",
            "FM",
            "AM",
            "RM",
            "FM (Noise)",
            "FM (Sub)",
        ];
        let other = if letter == "A" { "Osc B" } else { "Osc A" };
        let fm_from = match mode {
            18 => Some(other),
            21 => Some("Noise"),
            22 => Some("Sub"),
            _ => None,
        };
        if let Some(from) = fm_from {
            self.fm.push((name.into(), from.into(), index(&format!("{letter} Warp"))));
            return;
        }
        if mode == 19 || mode == 20 {
            self.am.push((name.into(), other.into(), index(&format!("{letter} Warp")), mode == 20));
            return;
        }
        // Remap reads the wave at the oscillator's remap curve of the phase, Remap 2, 3, and 4
        // the curve over halves, thirds, and quarters, the last mirrored, the knob mixing it with
        // the phase (serum-notes/serum-warps.md): the oscillator's remap warp, its curve the preset's
        // as MSEG points, each x a place and each value a start.
        if (13..=16).contains(&mode) {
            let curve = &patch.remaps[usize::from(letter == "B")];
            let parts = ["once", "twice", "three times", "four times"][mode - 13];
            self.setting(name, "warp mode", &format!("remap {parts}"));
            let points = &curve.points;
            self.setting(name, "remap points", &points.len().max(2).to_string());
            for (k, pt) in points.iter().enumerate() {
                let next = points.get(k + 1).map_or(pt.x, |q| q.x);
                self.set(name, &format!("remap point {} start", k + 1), pt.value);
                self.set(name, &format!("remap point {} length", k + 1), (next - pt.x).max(0.0));
                if (pt.curve - 0.5).abs() < 0.005 {
                    self.setting(name, &format!("remap point {} curve", k + 1), "linear");
                } else {
                    self.setting(name, &format!("remap point {} curve", k + 1), "curved");
                    self.set(name, &format!("remap point {} halfway", k + 1), lfo::halfway(pt.curve));
                }
            }
            put(
                targets,
                index(&format!("{letter} Warp")),
                Target { module: name.into(), input: "warp".into(), curve: Curve::Line(0.0, 1.0), offset: 0.0 },
            );
            return;
        }
        // Bend, Asym, PWM, Mirror, and Quantize are Serum's own warps, their amounts as its
        // code gives them from the knob (serum-notes/serum-warps.md); the steps' amount is
        // 1 - (1 - k)^5, Serum's 1022 (1 - k)^5 + 2 steps.
        const STEPS: &[(f64, f64)] = &[
            (0.0, 0.0),
            (0.05, 0.2262),
            (0.1, 0.4095),
            (0.15, 0.5563),
            (0.2, 0.6723),
            (0.25, 0.7627),
            (0.3, 0.8319),
            (0.4, 0.9222),
            (0.5, 0.9688),
            (0.6, 0.9898),
            (0.7, 0.9976),
            (0.8, 0.9997),
            (1.0, 1.0),
        ];
        let made: Option<(&str, Curve, bool)> = match mode {
            0 => None,
            // Serum's three syncs as its code makes them (serum-notes/serum-warps.md, section 5):
            // the knob is the amount, the wave 1 + 15 k^3 times a cycle.
            1 => Some(("sync at start", Curve::Line(0.0, 1.0), true)),
            2 => Some(("sync tapered", Curve::Line(0.0, 1.0), true)),
            3 => Some(("sync windowed", Curve::Line(0.0, 1.0), true)),
            4 => Some(("half curves", Curve::Line(0.5, 0.1), true)),
            5 => Some(("half curves", Curve::Line(0.5, 0.9), true)),
            6 => Some(("half curves", Curve::Line(0.1, 0.9), true)),
            7 => Some(("front pulse", Curve::Line(0.0, 1.0), true)),
            8 => Some(("midpoint", Curve::Line(0.5, 0.1), true)),
            9 => Some(("midpoint", Curve::Line(0.5, 0.9), true)),
            10 => Some(("midpoint", Curve::Line(0.1, 0.9), true)),
            11 => Some(("flip", Curve::Line(0.0, 1.0), true)),
            12 => Some(("mirror", Curve::Line(0.05, 0.95), true)),
            17 => Some(("steps", Curve::Points(STEPS), true)),
            _ => None,
        };
        let amount = index(&format!("{letter} Warp"));
        if let Some((ours, curve, measured)) = made {
            // Uni Warp spreads each copy's knob by 2u - 1 times its weight, so the spread is that
            // in the amount's terms: the curve's slope, exact for a line; for sync and the steps,
            // whose curves bend, across half the knob about where it rests, as the copies move
            // by up to half the knob (Sync at 0.3 and 0.6 spread 3.3 to 4.0 dB heard from Serum,
            // where a tenth's slope was 6.2 and none 5.6 to 8.4).
            let k = p(patch, &format!("{letter} Warp"));
            let (below, above) = ((k - 0.25).max(0.0), (k + 0.25).min(1.0));
            let slope = (curve.at(above) - curve.at(below)) / (above - below);
            put(
                targets,
                index(&format!("{letter} Uni Warp")),
                Target {
                    module: name.into(),
                    input: "warp spread".into(),
                    curve: Curve::Line(-slope, slope),
                    offset: 0.0,
                },
            );
            self.setting(name, "warp mode", ours);
            put(targets, amount, Target { module: name.into(), input: "warp".into(), curve, offset: 0.0 });
            if !measured {
                self.say(format!(
                    "{name}: Serum's {} warp is played as CalmSynth's {ours}, not measured against it.",
                    serum[mode]
                ));
            }
        } else if mode != 0 {
            self.say(format!("{name}: Serum's {} warp is not made yet; the oscillator plays unwarped.", serum[mode]));
        }
    }

    fn build(&mut self, patch: &Patch, embedded: &Embedded, places: &Places) {
        let on = |name: &str| patch.param(name) > 0.5;
        self.step(Step::Name(patch.name.clone()));
        if !patch.author.is_empty() {
            self.step(Step::Author(format!("{} (from Serum)", patch.author)));
        }
        self.step(Step::Remove("waves1".into()));
        // Serum's bend range, up and down, each 0.5 + semitones / 48 (its default 2 either way
        // is 0.5417 and 0.4583): CalmSynth's is one range both ways, the larger.
        let (up, down) = ((p(patch, "Bend U") - 0.5) * 48.0, (0.5 - p(patch, "Bend D")) * 48.0);
        let range = up.abs().max(down.abs()).round().min(48.0);
        if (range - 2.0).abs() > 1e-9 {
            self.setting("note", "bend range", &n(range));
        }
        if (up.round() - down.round()).abs() > 0.5 {
            self.say(format!(
                "The pitch wheel bends {} up and {} down in Serum; here {} both ways.",
                n(up.round()),
                n(down.round()),
                n(range)
            ));
        }
        // Serum's portamento: mono, legato; poly, each note from the last struck, which is smart
        // glide from the last note (docs/engine/voices.md, section 7.2).
        let glide = 8.0 * p(patch, "PortTime").powi(5);
        let glides = glide > 0.0005;
        if patch.mono {
            self.step(Step::Mono { glide: glides });
        } else if glides {
            self.step(Step::GlideFromLast);
        }
        if glides {
            self.step(Step::GlideTime(glide));
            // Serum's curve knob c bends the glide by k = 5 ln((1 - c) / c), which is
            // CalmSynth's bend of a halfway c^2.5 / (c^2.5 + (1 - c)^2.5) (serum-notes/serum-
            // preset.md, section 2.5), held within 0.001 of either end as the glide holds it.
            let c = f64::from(p(patch, "PortCurve")).clamp(0.0, 1.0);
            if (c - 0.5).abs() > 1e-6 {
                let halfway = c.powf(2.5) / (c.powf(2.5) + (1.0 - c).powf(2.5));
                self.step(Step::GlideHalfway(halfway.clamp(0.001, 0.999)));
            }
            if patch.glide_always {
                self.step(Step::GlideAlways);
            }
        }
        let _ = std::fs::create_dir_all(&places.scratch);
        // Each Serum parameter used, to its target; what is modulated is gathered first, so that
        // a modulated parameter is made through its knob (section 3 of docs/cli/import.md).
        let modulated: Vec<usize> = patch.mods.iter().map(|m| m.destination as usize).collect();
        let mut targets: Targets = BTreeMap::new();
        let mut routed: Vec<String> = Vec::new();
        let mut direct: Vec<String> = Vec::new();

        // The oscillators.
        for (osc, letter) in [(0usize, "A"), (1, "B")] {
            let off = !on(&format!("Osc {letter} On"));
            if off && !kept_off(patch, &[&format!("{letter} "), &format!("Osc{letter}"), &format!("WarpOsc{letter}")]) {
                continue;
            }
            let name = format!("Osc {letter}");
            self.add("wavetable", &name, Some(true));
            let track = p(patch, &format!("Osc{letter}PitchTrack")) > 0.5;
            self.setting(&name, "key tracking", if track { "1" } else { "0" });
            self.setting(&name, "retrigger", "every note");
            // Serum's copies are Vital's: pairs panned hard to alternate sides, in its linear
            // mode evenly apart in semitones (measured: four copies at full detune sit at -2,
            // -0.67, 0.67, and 2), and in its other modes by the engine's laws of them.
            self.setting(&name, "spread mode", "sides");
            self.setting(&name, "detune curve", "0");
            self.setting(&name, "blend law", "rising");
            // The wavetable oscillator's detune laws, in Serum's order of its modes.
            let law = ["by the detune curve", "super", "towards the middle", "towards the edges", "scattered"]
                [patch.unison_mode[osc].min(4)];
            self.setting(&name, "detune law", law);
            self.setting(&name, "interpolation", "crossfade");
            let stepped = self.table(&name, osc, patch, embedded, places);
            let unison = (p(patch, &format!("{letter} Unison")) * 15.0).round() as usize + 1;
            self.setting(&name, "unison", &unison.to_string());
            // Serum spreads the warp and the table position over the copies by its own law
            // (serum-notes/serum-warps.md, section 4). The frame spread needs the audio-rate
            // crossfade, which a stepped table's instant step is not.
            self.setting(&name, "spread law", "Serum's");
            let uni_position = index(&format!("{letter} Uni WTPos"));
            let position_spread = unison > 1
                && ((p(patch, &format!("{letter} Uni WTPos")) - 0.5).abs() > 0.01 || modulated.contains(&uni_position));
            if position_spread {
                // The audio-rate step plays a stepped table's nearest frame as the instant step
                // does, and lets each copy play its own.
                self.setting(
                    &name,
                    "interpolation",
                    if stepped.is_some() { "audio-rate step" } else { "audio-rate crossfade" },
                );
            }
            self.setting(&name, "random phase", &n(p(patch, &format!("{letter} RandPhase"))));
            let range = f64::from(range_word(patch, osc));
            let t =
                |input: &str, curve: Curve| Target { module: name.clone(), input: input.into(), curve, offset: 0.0 };
            put(&mut targets, index(&format!("{letter} Octave")), t("pitch", Curve::Steps(-48.0, 12.0, 8.0)));
            put(&mut targets, index(&format!("{letter} Semi")), t("pitch", Curve::Steps(-12.0, 1.0, 24.0)));
            put(&mut targets, index(&format!("{letter} Fine")), t("pitch", Curve::Line(-1.0, 1.0)));
            put(&mut targets, index(&format!("{letter} CoarsePit")), t("pitch", Curve::Line(-64.0, 64.0)));
            // Serum steps to frame floor(k n) of n; the instant step plays the nearest to its
            // frame input's (n - 1) f, so f is k n / (n - 1) less half a frame, a line, so that
            // a slot moving it moves it as Serum's. Where k n is whole, an LFO's step exactly at
            // a frame's edge, the nearest is a tie, which a rounding in the eighth figure settled
            // either way. The line is a ten-thousandth of a frame down, so the tie goes to the
            // frame below: SQ 2notes [GS], whose LFOs step from edge to edge of a table of 24, is
            // 5.96 dB from Serum's so, 5.92 as the rounding had happened to fall before, and 7.95
            // with the tie taken up, as floor(k n) would have it of a knob exactly there
            // (3 December 2026; one preset, so not settled: docs/cli/import.md, section 5).
            let frame = match stepped {
                Some(n) if n > 1 => {
                    let n = n as f64;
                    Curve::Line((-0.5 - 1e-4) / (n - 1.0), (n - 0.5 - 1e-4) / (n - 1.0))
                }
                _ => Curve::Line(0.0, 1.0),
            };
            put(&mut targets, index(&format!("{letter} WTPos")), t("frame", frame));
            // In the frame's terms: a stepped table's frame line is n / (n - 1) of the knob.
            let scale = match stepped {
                Some(n) if n > 1 => n as f64 / (n as f64 - 1.0),
                _ => 1.0,
            };
            put(&mut targets, uni_position, t("frame spread", Curve::Line(-scale, scale)));
            put(&mut targets, index(&format!("{letter} UniDet")), t("detune", Curve::Detune(range)));
            put(&mut targets, index(&format!("{letter} UniBlend")), t("blend", Curve::Line(0.0, 1.0)));
            put(&mut targets, index(&format!("{letter} Uni LR")), t("spread", Curve::Line(0.0, 1.0)));
            put(&mut targets, index(&format!("{letter} Phase")), t("phase", Curve::Line(0.0, 1.0)));
            self.warp(&name, letter, patch, &mut targets);
            let volume = format!("{name} volume");
            self.add("gain", &volume, None);
            self.connect(&name, "audio", &volume, "audio");
            put(
                &mut targets,
                index(&format!("{letter} Vol")),
                Target { module: volume.clone(), input: "dB".into(), curve: Curve::Volume, offset: -VOICE },
            );
            let pan = format!("{name} pan");
            self.add("pan", &pan, None);
            self.connect(&volume, "audio", &pan, "audio");
            put(
                &mut targets,
                index(&format!("{letter} Pan")),
                Target { module: pan.clone(), input: "pan".into(), curve: Curve::Line(-1.0, 1.0), offset: 0.0 },
            );
            if on(&format!("Osc{letter}>Fil")) {
                routed.push(pan)
            } else {
                direct.push(pan)
            }
            if off {
                self.step(Step::Mute(name.clone()));
                self.say(format!("{name}: off in Serum, made muted."));
            }
        }

        // The noise.
        let noise_off = !on("Osc N On");
        if !noise_off || kept_off(patch, &["Noise ", "OscN"]) {
            self.add("sampler", "Noise", Some(true));
            self.noise(patch, embedded, places);
            self.add("gain", "Noise volume", None);
            self.connect("Noise", "audio", "Noise volume", "audio");
            // 0.85 dB louder than its curve says, measured at two levels against Serum.
            put(
                &mut targets,
                index("Noise Level"),
                Target {
                    module: "Noise volume".into(),
                    input: "dB".into(),
                    curve: Curve::Volume,
                    offset: 0.85 - VOICE,
                },
            );
            // The pitch knob, the noise not following the key, as Serum's is unless its key tracking
            // is on: 96 semitones over the knob's upper half and 384 over its lower, measured.
            // Tracked, C5 at the knob's middle plays the sample as recorded and the knob is 128
            // semitones; not, 96 semitones over its upper half and 384 over its lower
            // (serum-notes/serum-preset.md, section 2.11). The sample's root is C4.
            let pitch = if patch.noise_keytrack {
                Curve::Line(-76.0, 52.0)
            } else {
                Curve::Points(&[(0.0, -192.0), (0.5, 0.0), (1.0, 48.0)])
            };
            put(
                &mut targets,
                index("Noise Pitch"),
                Target { module: "Noise".into(), input: "pitch".into(), curve: pitch, offset: 0.0 },
            );
            self.add("pan", "Noise pan", None);
            self.connect("Noise volume", "audio", "Noise pan", "audio");
            put(
                &mut targets,
                index("Noise Pan"),
                Target { module: "Noise pan".into(), input: "pan".into(), curve: Curve::Line(-1.0, 1.0), offset: 0.0 },
            );
            if on("OscN>Fil") {
                routed.push("Noise pan".into())
            } else {
                direct.push("Noise pan".into())
            }
            if noise_off {
                self.step(Step::Mute("Noise".into()));
                self.say("Noise: off in Serum, made muted.");
            }
        }

        // The sub.
        let sub_off = !on("Osc S On");
        if !sub_off || kept_off(patch, &["Sub Osc", "SubOsc", "OscS"]) {
            let shape = (p(patch, "SubOscShape") * 5.0).round() as usize;
            // Serum's rounded rectangle and pulse are not among the VA's shapes: they are played
            // from a frame of their own, measured from Serum's sub alone at 55 Hz (a cycle
            // folded from a second of it): the rounded rectangle a triangle with rounded tops,
            // by its first 40 harmonics, the triangle a little skewed (rising for 0.5105 of its
            // cycle), and the pulse a rectangle low for 0.2706 of its cycle,
            // every harmonic |sin(pi h w)| / h of it.
            let frame = match shape {
                1 => Some(sub_frame_from(&SUB_ROUNDED)),
                2 => Some(sub_triangle_frame(0.5105, -0.028)),
                5 => Some(sub_pulse_frame(0.2706)),
                _ => None,
            };
            let written = frame.and_then(|frame| {
                let file = places.scratch.join("sub shape.wav");
                std::fs::write(&file, wav(&[frame], true, 44_100)).ok().map(|_| file)
            });
            if let Some(file) = &written {
                self.add("wavetable", "Sub", Some(true));
                self.setting("Sub", "key tracking", "1");
                self.setting("Sub", "retrigger", "every note");
                self.step(Step::Wavetable { module: ("Sub").to_string(), file: file.to_string_lossy().into_owned() });
            } else {
                self.add("sine", "Sub", Some(true));
                self.setting("Sub", "key tracking", "1");
                self.setting("Sub", "retrigger", "every note");
                self.setting("Sub", "edge smoothing", "smooth");
                let ours = match shape {
                    3 => "saw",
                    4 => "square",
                    _ => "sine",
                };
                self.setting("Sub", "shape", ours);
            }
            // Against an oscillator, every shape but the saw starts half a cycle on from ours
            // (measured: Serum's init saw and its sub at one pitch add where ours cancelled, 8 dB
            // apart, at either of the saw's phases 0 and 0.5, for the sine, both rectangles, the
            // triangle, and the square; its sine starts falling).
            if shape != 3 {
                self.set("Sub", "phase", 0.5);
            }
            put(
                &mut targets,
                index("SubOscOctave"),
                Target {
                    module: "Sub".into(),
                    input: "pitch".into(),
                    curve: Curve::Steps(-48.0, 12.0, 8.0),
                    offset: 0.0,
                },
            );
            self.add("gain", "Sub volume", None);
            self.connect("Sub", "audio", "Sub volume", "audio");
            put(
                &mut targets,
                index("Sub Osc Level"),
                Target { module: "Sub volume".into(), input: "dB".into(), curve: Curve::SubLevel, offset: -VOICE },
            );
            self.add("pan", "Sub pan", None);
            self.connect("Sub volume", "audio", "Sub pan", "audio");
            put(
                &mut targets,
                index("Sub Osc Pan"),
                Target { module: "Sub pan".into(), input: "pan".into(), curve: Curve::Line(-1.0, 1.0), offset: 0.0 },
            );
            if patch.sub_direct {
                // Its Direct Out: to the master volume past the filter and the rack, wired below.
            } else if on("OscS>Fil") {
                routed.push("Sub pan".into())
            } else {
                direct.push("Sub pan".into())
            }
            if sub_off {
                self.step(Step::Mute("Sub".into()));
                self.say("Sub: off in Serum, made muted.");
            }
        }

        // The master tune, 128 (k - 0.5) semitones as the coarse pitch, onto every oscillator,
        // with the preset's tuning: every one of Rory's is equal temperament, 463 of them 31.77
        // cents flat (A at 432 Hz), so it is an offset; a scale is not made.
        let tuning = tuning_offset(embedded.tuning.as_deref());
        let detuned = match tuning {
            Some(cents) => cents / 100.0,
            None => {
                self.say(
                    "The preset's tuning is not equal temperament, which is not made; it plays in equal temperament."
                        .to_string(),
                );
                0.0
            }
        };
        for osc in ["Osc A", "Osc B", "Sub"] {
            if self.taken(osc) {
                put(
                    &mut targets,
                    index("Mast.Tun"),
                    Target {
                        module: osc.into(),
                        input: "pitch".into(),
                        curve: Curve::Line(-64.0, 64.0),
                        offset: detuned,
                    },
                );
            }
        }

        // The filter, with its mix of what goes through it and what goes round.
        let filter_off = !on("Filter On");
        let made_before = direct.len();
        if (!filter_off || kept_off(patch, &["Fil "])) && !routed.is_empty() {
            let kind = (p(patch, "Fil Type") * 95.0).round() as usize;
            self.add("gain", "Filter input", None);
            for r in &routed {
                self.connect(r, "audio", "Filter input", "audio");
            }
            let made = filter::make(self, "Filter", kind, patch, &mut targets, false);
            // Key tracking multiplies whatever the cutoff knob sets, and what modulates it, by
            // 2^((key - 32) / 12): the knob's cutoff at key 32, doubling each octave up (measured
            // on PP 12 with its resonance high: 128 Hz at C1 and 1024 at C4 where untracked it
            // stays at 203). PP 12's second peak, set by Var, stays where it is.
            if patch.filter_keytrack && made.is_some() {
                let tracked: Vec<(String, String)> = targets
                    .get(&index("Fil Cutoff"))
                    .map_or(Vec::new(), |ts| ts.iter().map(|t| (t.module.clone(), t.input.clone())).collect());
                if !tracked.is_empty() {
                    // The note's key, -69 to 58, as 0 to 1 into the function: the MIDI key is 127 x.
                    self.add("function", "Filter key", Some(true));
                    self.setting("Filter key", "formula", "2 ^ ((127 * x - 32) / 12)");
                    self.modulate("note", "key", "Filter key", "x", 0.0, 1.0, "Filter key in");
                    let (lo, hi) = (2f64.powf(-32.0 / 12.0), 2f64.powf(95.0 / 12.0));
                    for (i, (module, input)) in tracked.iter().enumerate() {
                        let name = format!("Filter key {}", i + 1);
                        self.modulate("Filter key", "out", module, input, lo, hi, &name);
                        self.step(Step::Combines { modulation: name.clone(), multiplies: true });
                    }
                }
            }
            // Stereo parts the two sides' cutoffs, moving the cutoff knob down by 0.235 (2k - 1)^3
            // on the left and up on the right (measured on MG Low 24 at cutoffs 0.3 to 0.7, Stereo
            // 0 to 1: each side within the 0.005 of the grid it was matched on); made as a
            // multiplier from a constant giving -1 on the left and 1 on the right, on each stereo
            // cutoff the knob reaches.
            if made.is_some()
                && ((p(patch, "Fil Stereo") - 0.5).abs() > 1e-4 || modulated.contains(&index("Fil Stereo")))
            {
                let kinds: Vec<(String, String)> = self
                    .steps
                    .iter()
                    .filter_map(|s| match s {
                        Step::Insert { kind, name } => Some((name.clone(), kind.clone())),
                        _ => None,
                    })
                    .collect();
                let stereo = |module: &str| {
                    kinds.iter().any(|(n, k)| {
                        n == module
                            && [
                                "chamberlin",
                                "digital ladder",
                                "saturating ladder",
                                "looped low pass",
                                "ring modulator",
                            ]
                            .contains(&k.as_str())
                    })
                };
                let cut: Vec<(String, String)> = targets
                    .get(&index("Fil Cutoff"))
                    .map_or(Vec::new(), |ts| ts.iter().map(|t| (t.module.clone(), t.input.clone())).collect());
                let (spread, single): (Vec<_>, Vec<_>) = cut.into_iter().partition(|(module, _)| stereo(module));
                if !spread.is_empty() {
                    self.add("constant", "Filter stereo", None);
                    self.set("Filter stereo", "value", 0.0);
                    self.set("Filter stereo", "spread", 1.0);
                    for (i, (module, input)) in spread.iter().enumerate() {
                        let name = format!("Filter stereo {}", i + 1);
                        self.modulate("Filter stereo", "out", module, input, 1.0, 1.0, &name);
                        self.step(Step::Combines { modulation: name.clone(), multiplies: true });
                        put(
                            &mut targets,
                            index("Fil Stereo"),
                            Target {
                                module: name.clone(),
                                input: "minimum".into(),
                                curve: Curve::FilterStereo(false),
                                offset: 0.0,
                            },
                        );
                        put(
                            &mut targets,
                            index("Fil Stereo"),
                            Target {
                                module: name,
                                input: "maximum".into(),
                                curve: Curve::FilterStereo(true),
                                offset: 0.0,
                            },
                        );
                    }
                }
                if !single.is_empty() {
                    self.say(
                        "The filter's Stereo is not made for this filter type, whose cutoff is the same on both sides."
                            .to_string(),
                    );
                }
            }
            if let Some((input, out)) = made {
                self.connect("Filter input", "audio", &input, "audio");
                let mix = p(patch, "Fil Mix");
                if mix < 0.999 || modulated.contains(&index("Fil Mix")) {
                    // Serum's dry is the sound driven and through the soft clip, as the filter
                    // hears it (serum-notes/serum-filter.md, section 4): a gain of the drive less
                    // 1.5, into the clip as a function of -1 to 1, s - 4/27 s^3 at s = 1.5 x. On
                    // the combs, flangers, and phasers it is over 1 + r, their own dry's law, so
                    // that with theirs the dry is (1 - m / 2) / (1 + r). German LP, Add Bass, the
                    // formants, the distorted combs, and the screams take the sound as it came.
                    // Measured at mixes of 0 and a half, a drive of 0.53 and resonances of 0.1 and
                    // 0.5, on 26 types: at a mix of 0 every type within 0.0 dB louder.
                    // A preset saved by Serum 1.60 or before takes the sound as it came, but for
                    // an MG ladder saved by 1.50 to 1.60 with its mix above 0, which has no dry:
                    // its mix scales the wet alone (copied: the dry's gain 0 where it is 1 - mix
                    // from 1.601; measured: Bass - Blown Sub, saved by 1.511, silent at a mix of
                    // 0 and within 0.2 dB heard at 0.2 to 0.6). Chosen by the 800 presets at
                    // random: of the old presets with a mix below full, the MG ladders of 1.50 to
                    // 1.60 come nearer with no dry (13 of 14, Bass - TKO 8.0 to 0.3 dB heard) and
                    // every other kind, version, and a mix stored at 0, with the sound as it came.
                    // A mix a slot moves is taken so too: STR HYBRD Tropical Stabs, an LFO taking
                    // it down from 1, is 6.6 dB heard with the sound as it came and 7.8 with none,
                    // but 808 - Nodal Point 6.7 and 1.6.
                    let raw = matches!(kind, 84..=88 | 90..=95);
                    let dry = if patch.version <= 0.16 {
                        if kind <= 3 && patch.version >= 0.15 && mix > 0.001 { "" } else { "Filter input" }
                    } else if raw {
                        "Filter input"
                    } else {
                        self.add("gain", "Filter dry drive", None);
                        self.connect("Filter input", "audio", "Filter dry drive", "audio");
                        put(
                            &mut targets,
                            index("Fil Driv"),
                            Target {
                                module: "Filter dry drive".into(),
                                input: "dB".into(),
                                curve: Curve::Points(filter::CHAMBERLIN_DRIVE),
                                offset: -20.0 * 1.5f64.log10(),
                            },
                        );
                        self.add("function", "Filter dry", None);
                        self.setting("Filter dry", "range", "-1 to 1");
                        self.setting("Filter dry", "formula", "1.5 * x - 0.5 * x ^ 3");
                        self.connect("Filter dry drive", "audio", "Filter dry", "x");
                        if (39..=70).contains(&kind) {
                            self.add("gain", "Filter dry level", None);
                            self.connect("Filter dry", "out", "Filter dry level", "audio");
                            put(
                                &mut targets,
                                index("Fil Reso"),
                                Target {
                                    module: "Filter dry level".into(),
                                    input: "dB".into(),
                                    curve: Curve::Resonance,
                                    offset: 0.0,
                                },
                            );
                            "Filter dry level"
                        } else {
                            "Filter dry"
                        }
                    };
                    self.add("crossfade", "Filter mix", None);
                    if !dry.is_empty() {
                        let out_of = if dry == "Filter dry" { "out" } else { "audio" };
                        self.connect(dry, out_of, "Filter mix", "a");
                    }
                    self.connect(&out, "audio", "Filter mix", "b");
                    put(
                        &mut targets,
                        index("Fil Mix"),
                        Target {
                            module: "Filter mix".into(),
                            input: "mix".into(),
                            curve: Curve::Line(0.0, 1.0),
                            offset: 0.0,
                        },
                    );
                    direct.push("Filter mix".into());
                } else {
                    direct.push(out);
                }
            } else {
                direct.push("Filter input".into());
            }
            // Off in Serum: the whole filter, from its input to where it comes out, gone past by
            // one bypass, which the dry wet's dry passes, the sound as it came.
            if filter_off && direct.len() > made_before {
                let exit = direct.pop().expect("the filter's way out");
                if exit != "Filter input" {
                    self.add("dry wet", "Filter out", None);
                    self.connect("Filter input", "audio", "Filter out", "dry");
                    self.connect(&exit, "audio", "Filter out", "wet");
                    self.set("Filter out", "dry level", 0.0);
                    self.set("Filter out", "wet level", 1.0);
                    self.step(Step::Bypass("Filter out".into()));
                    self.say("Filter: off in Serum, made with Filter out bypassed.");
                    direct.push("Filter out".into());
                } else {
                    direct.push(exit);
                }
            }
        } else {
            direct.extend(routed.drain(..));
        }
        for d in &direct {
            self.connect(d, "audio", "voice sum", "audio");
        }
        // FM: the source's own sound into the oscillator's phase, at a depth the warp knob sets
        // (section 2), whether or not the source is heard; nothing where it is not on in Serum.
        for (osc, from, knob) in std::mem::take(&mut self.fm) {
            if !self.names.contains(&from) {
                self.say(format!("{osc}: its FM from {from} does nothing, as {from} is off."));
                continue;
            }
            let fm = format!("{osc} FM");
            // From the other oscillator (and the noise, taken as it) Serum's FM is phase
            // modulation, 16 pi k^4 radians (eight cycles at full) whatever the carrier's and the
            // source's pitch: fitted on a sine by a sine from forty harmonics, at warps 0.2 to 1
            // and C2 to C5, 50.4 to 50.6 k^4. Measured on a sine carrier from its first sideband
            // against itself: From the sub it is frequency modulation, the
            // index doubling an octave down: a deviation of 129 k^4 times the carrier's
            // frequency, made as phase modulation by the sub's integral, a sine a quarter cycle
            // behind for a sine (and roughly for the triangle and saw) and a triangle for a square.
            let depth = if from == "Sub" {
                let letter = if osc == "Osc A" { "A" } else { "B" };
                let steps = |name: &str, n: f64, from: f64| (p(patch, name) * n).round() + from;
                let carrier = 12.0 * steps(&format!("{letter} Octave"), 8.0, -4.0)
                    + steps(&format!("{letter} Semi"), 24.0, -12.0)
                    + 128.0 * (p(patch, &format!("{letter} CoarsePit")) - 0.5);
                let sub = 12.0 * steps("SubOscOctave", 8.0, -4.0);
                let ratio = 2f64.powf((carrier - sub) / 12.0);
                let shape = (p(patch, "SubOscShape") * 5.0).round() as usize;
                let (ours, share) = match shape {
                    0 | 1 => ("sine", std::f64::consts::TAU / std::f64::consts::TAU),
                    2 | 3 => ("sine", std::f64::consts::TAU / 8.0),
                    _ => ("triangle", std::f64::consts::TAU / 4.0),
                };
                if !self.taken("Sub FM") {
                    self.add("sine", "Sub FM", Some(true));
                    self.setting("Sub FM", "key tracking", "1");
                    self.setting("Sub FM", "retrigger", "every note");
                    self.setting("Sub FM", "shape", ours);
                    if ours == "sine" {
                        self.set("Sub FM", "phase", 0.75);
                    }
                    put(
                        &mut targets,
                        index("SubOscOctave"),
                        Target {
                            module: "Sub FM".into(),
                            input: "pitch".into(),
                            curve: Curve::Steps(-48.0, 12.0, 8.0),
                            offset: 0.0,
                        },
                    );
                    put(
                        &mut targets,
                        index("Mast.Tun"),
                        Target {
                            module: "Sub FM".into(),
                            input: "pitch".into(),
                            curve: Curve::Line(-64.0, 64.0),
                            offset: 0.0,
                        },
                    );
                }
                self.modulate("Sub FM", "audio", &osc, "phase", 0.0, 0.0, &fm);
                129.0 * ratio * share
            } else if from == "Noise" {
                self.modulate(&from, "audio", &osc, "phase", 0.0, 0.0, &fm);
                16.0 * std::f64::consts::PI
            } else {
                // The other oscillator's copies, each moving this one's copy of the same place
                // (measured: Serum pairs them so), at unit level, its depth in cycles.
                self.connect(&from, "copies", &osc, "copy FM");
                put(
                    &mut targets,
                    knob,
                    Target {
                        module: osc.clone(),
                        input: "copy FM depth".into(),
                        curve: Curve::Fm(16.0 * std::f64::consts::PI),
                        offset: 0.0,
                    },
                );
                continue;
            };
            put(
                &mut targets,
                knob,
                Target { module: fm.clone(), input: "maximum".into(), curve: Curve::Fm(depth), offset: 0.0 },
            );
            put(
                &mut targets,
                knob,
                Target { module: fm, input: "minimum".into(), curve: Curve::Fm(-depth), offset: 0.0 },
            );
        }
        // AM and RM, read from Serum's code (serum-notes/serum-warps.md): the oscillator times
        // 1 + 2 a o for AM and (1 - a) + 2 a o for RM, o the other oscillator's sample and a the
        // knob as it is; made on the oscillator's volume, its amplitude resting at 1 or 1 - a and
        // the other added from -2 a to 2 a.
        for (osc, from, knob, ring) in std::mem::take(&mut self.am) {
            if !self.names.contains(&from) {
                self.say(format!(
                    "{osc}: its {} from {from} does nothing, as {from} is off.",
                    if ring { "RM" } else { "AM" }
                ));
                continue;
            }
            let volume = format!("{osc} volume");
            let am = format!("{osc} {}", if ring { "RM" } else { "AM" });
            self.modulate(&from, "audio", &volume, "amplitude", 0.0, 0.0, &am);
            self.step(Step::Combines { modulation: am.clone(), multiplies: false });
            put(
                &mut targets,
                knob,
                Target { module: am.clone(), input: "maximum".into(), curve: Curve::Line(0.0, 2.0), offset: 0.0 },
            );
            put(
                &mut targets,
                knob,
                Target { module: am, input: "minimum".into(), curve: Curve::Line(0.0, -2.0), offset: 0.0 },
            );
            if ring {
                put(
                    &mut targets,
                    knob,
                    Target { module: volume, input: "amplitude".into(), curve: Curve::Line(1.0, 0.0), offset: 0.0 },
                );
            }
        }

        // The envelopes: Env 1 is the amplifier's; Env 2 and 3 are made where a slot uses them.
        let used = |source: u16| patch.mods.iter().any(|m| m.source == source || m.aux == source);
        for e in 1..=3usize {
            if e > 1 && !used(1 + e as u16) {
                continue;
            }
            let name = format!("Env {e}");
            self.add("envelope", &name, Some(true));
            let (atk, hold, dec, sus, rel) = match e {
                1 => ("Env1 Atk", "Env1 Hold", "Env1 Dec", "Env1 Sus", "Env1 Rel"),
                2 => ("Env2 Atk", "Env2 Hld", "Env2 Dec", "Env2 Sus", "Env2 Rel"),
                _ => ("Env3 Atk", "Env3 Hld", "Env3 Dec", "Env3 Sus", "Env3 Rel"),
            };
            let t =
                |input: &str, curve: Curve| Target { module: name.clone(), input: input.into(), curve, offset: 0.0 };
            put(&mut targets, index(atk), t("attack", Curve::EnvTime));
            put(&mut targets, index(dec), t("decay", Curve::EnvTime));
            put(&mut targets, index(rel), t("release", Curve::EnvTime));
            put(&mut targets, index(sus), t("sustain", Curve::Square));
            put(&mut targets, index(hold), t("hold", Curve::EnvTime));
            for (stage, curve, input) in [
                ("A", "attack", "attack halfway"),
                ("D", "decay", "decay halfway"),
                ("R", "release", "release halfway"),
            ] {
                let c = p(patch, &format!("{stage} curve{e}"));
                let _ = curve;
                self.set(&name, input, envelope_halfway(stage, c));
            }
        }
        // Env 1 opens the voice; Serum's Amp. is a gain of twice its knob on it (measured: +6 dB at
        // full, -6 at a quarter, nothing at 0), the voice sum's dB, so that a velocity slot on it
        // moves each voice. 20 log10(2 k) is the sub's curve raised by 6.02 + 3.64 dB.
        self.modulate("Env 1", "level", "voice sum", "amplitude", 0.0, 1.0, "Env 1 to amplitude");
        self.set("voice sum", "amplitude", 1.0);
        put(
            &mut targets,
            index("Amp."),
            Target { module: "voice sum".into(), input: "dB".into(), curve: Curve::SubLevel, offset: 6.02 + 3.64 },
        );
        // A sub sent out directly is a voice of its own past the rack, with the voice sum's
        // envelope and Amp. on it, summed into the master volume.
        let sub_direct = patch.sub_direct && self.taken("Sub pan");
        if sub_direct {
            self.add("gain", "Sub direct", Some(true));
            self.connect("Sub pan", "audio", "Sub direct", "audio");
            self.modulate("Env 1", "level", "Sub direct", "amplitude", 0.0, 1.0, "Env 1 to sub direct");
            self.set("Sub direct", "amplitude", 1.0);
            put(
                &mut targets,
                index("Amp."),
                Target { module: "Sub direct".into(), input: "dB".into(), curve: Curve::SubLevel, offset: 6.02 + 3.64 },
            );
        }

        effects::chain(self, patch, &mut targets);
        if sub_direct {
            self.connect("Sub direct", "audio", "Master volume", "audio");
        }

        // The modulators the slots use, and the slots.
        let mut sources: BTreeMap<u16, (String, String)> = BTreeMap::new();
        for m in &patch.mods {
            for s in [m.source, m.aux] {
                if s != 0 && !sources.contains_key(&s) {
                    if let Some(made) = self.source(s, patch, &mut targets) {
                        sources.insert(s, made);
                    }
                }
            }
        }
        let mut knobs: BTreeMap<(usize, usize), String> = BTreeMap::new();
        // The targets of a parameter that share an earlier target's knob: the same curve onto
        // another input, as the master tune onto each oscillator's pitch. One knob then gives
        // them all, the slots into it once.
        let mut sharing: BTreeSet<(usize, usize)> = BTreeSet::new();
        // What a slot adds to its knob, from its source's lowest to its highest.
        let span = |b: &Builder, m: &crate::patch::ModSlot, from: &str, out: &str| {
            let depth = f64::from(m.amount * m.output);
            // Bipolar, Serum centres the slot on the knob, keeping its width (measured: an LFO
            // into a fine tune moves it 36 cents either way).
            // The bend is -1 to 1 and Serum's slot its value times the amount, nothing at rest
            // (measured: a delay's wet that only the bend moves is not heard with the bend at
            // its middle).
            let (lo, hi) = if m.bipolar {
                (-depth / 2.0, depth / 2.0)
            } else if out == "pitch bend" {
                (-depth, depth)
            } else {
                (0.0, depth)
            };
            // A faded or smoothed LFO comes through a gain or a filter, whose output is a sound
            // from -1 to 1: its 0 to 1 is the top half of that, so the slot's bottom is put as
            // far below again.
            let lo = if from.ends_with(" faded") || from.ends_with(" smoothed") { 2.0 * lo - hi } else { lo };
            // A curved source gives out its curve's lowest to highest, where the slot spans 0
            // to 1 of it.
            match b.curved.get(from) {
                Some(&(a, c)) => (lo + (hi - lo) * a, lo + (hi - lo) * c),
                None => (lo, hi),
            }
        };
        // How far below and above its rest the slots together can take each knob. A knob that
        // stays within 0 to 1 is never held at an end, so where its curve is a straight line it
        // needs no module: each slot is a modulation straight onto the input, the line's slope
        // times what it added to the knob.
        let mut reach: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
        for m in &patch.mods {
            if m.aux_mode == AuxMode::Bypass {
                continue;
            }
            if let Some((from, out)) = sources.get(&m.source) {
                let (lo, hi) = span(self, m, from, out);
                let r = reach.entry(m.destination as usize).or_default();
                r.0 += lo.min(hi).min(0.0);
                r.1 += lo.max(hi).max(0.0);
            }
        }
        for m in &patch.mods {
            let d = m.destination as usize;
            let Some(all) = targets.get(&d).cloned() else {
                self.say(format!(
                    "Slot {}: {} to {} is left out: {} is not made.",
                    m.slot + 1,
                    source_name(m.source),
                    PARAMS[d].0,
                    PARAMS[d].0
                ));
                continue;
            };
            let Some((from, out)) = sources.get(&m.source).cloned() else {
                self.say(format!(
                    "Slot {}: {} to {} is left out: {} is not made.",
                    m.slot + 1,
                    source_name(m.source),
                    PARAMS[d].0,
                    source_name(m.source)
                ));
                continue;
            };
            if m.aux_mode == AuxMode::Bypass {
                continue;
            }
            for (ti, target) in all.iter().enumerate() {
                let (lo, hi) = span(self, m, &from, &out);
                let name = if ti == 0 {
                    format!("slot {}", m.slot + 1)
                } else {
                    format!("slot {} to {} {}", m.slot + 1, target.module, target.input)
                };
                // Serum smooths an LFO into an oscillator's volume four times as quickly as into
                // anything else (lfo::quicker).
                let quick = from.ends_with(" smoothed") && matches!(PARAMS[d].0, "A Vol" | "B Vol" | "Sub Osc Level");
                let rest: f64 = patch.params[d].into();
                let (below, above) = reach.get(&d).copied().unwrap_or_default();
                let straight = match target.curve {
                    Curve::Line(a, c)
                        if !target.multiplies() && rest + below >= -1e-9 && rest + above <= 1.0 + 1e-9 =>
                    {
                        Some(c - a)
                    }
                    _ => None,
                };
                let (to, input, lo, hi) = match straight {
                    // Straight onto the input, which rests where the line has the knob (below).
                    Some(slope) if !knobs.contains_key(&(d, ti)) => {
                        (target.module.clone(), target.input.clone(), lo * slope, hi * slope)
                    }
                    _ => {
                        let knob = match knobs.get(&(d, ti)) {
                            Some(k) => k.clone(),
                            None => {
                                let alike = |other: &Target| {
                                    other.curve == target.curve
                                        && other.offset == target.offset
                                        && other.multiplies() == target.multiplies()
                                        && self.rack.contains(&other.module) == self.rack.contains(&target.module)
                                };
                                let shared =
                                    (0..ti).find(|&tj| alike(&all[tj])).and_then(|tj| knobs.get(&(d, tj)).cloned());
                                let k = match shared {
                                    Some(k) => {
                                        self.knob_out(
                                            &k,
                                            target,
                                            &format!("{k} out to {} {}", target.module, target.input),
                                        );
                                        sharing.insert((d, ti));
                                        k
                                    }
                                    None => self.knob(d, ti, target, patch.params[d].into()),
                                };
                                knobs.insert((d, ti), k.clone());
                                k
                            }
                        };
                        // A shared knob has this slot already, from the target that made it.
                        if sharing.contains(&(d, ti)) {
                            continue;
                        }
                        let knob_in = if self.functions.contains(&knob) { "x" } else { "in" };
                        (knob, knob_in.to_string(), lo, hi)
                    }
                };
                let source = if quick { lfo::quicker(self, &from, &mut targets) } else { from.clone() };
                self.modulate(&source, &out, &to, &input, lo, hi, &name);
                if straight.is_some() && !knobs.contains_key(&(d, ti)) {
                    self.step(Step::Combines { modulation: name.clone(), multiplies: false });
                }
                if m.aux != 0 {
                    if let Some((afrom, aout)) = sources.get(&m.aux).cloned() {
                        let (alo, ahi) = if m.aux_mode == AuxMode::Inverted { (1.0, 0.0) } else { (0.0, 1.0) };
                        let (alo, ahi) = match self.curved.get(&afrom) {
                            Some(&(a, b)) => (alo + (ahi - alo) * a, alo + (ahi - alo) * b),
                            None => (alo, ahi),
                        };
                        for end in ["minimum", "maximum"] {
                            let aux = format!("{name} aux {end}");
                            self.modulate(&afrom, &aout, &name, end, alo, ahi, &aux);
                            self.step(Step::Combines { modulation: aux.clone(), multiplies: true });
                        }
                    }
                }
            }
        }
        // What is not modulated is set at its rest; a factor, which multiplies, by a map at its
        // rest (where the slot that would move it was left out).
        for (&i, all) in &targets {
            for (ti, t) in all.iter().enumerate() {
                if !knobs.contains_key(&(i, ti)) {
                    if matches!(t.curve, Curve::Reject(_)) {
                        self.knob(i, ti, t, patch.params[i].into());
                    } else {
                        self.rest(t, patch.params[i].into());
                    }
                }
            }
        }
        self.rests();
    }

    /// A modulated parameter made as Serum makes it: a map from the knob, 0 to 1, to the
    /// parameter's units, by Serum's own curve, its input at the knob's rest, the slots adding
    /// to its input in the knob's terms, and its output the target's (section 3).
    fn knob(&mut self, i: usize, ti: usize, t: &Target, rest: f64) -> String {
        let name = if ti == 0 {
            format!("{} knob", PARAMS[i].0)
        } else {
            format!("{} knob to {} {}", PARAMS[i].0, t.module, t.input)
        };
        // A knob of the rack is global with it, so that it keeps its rest when no voice sounds and
        // a per-voice slot moves it by the newest voice, as Serum's does.
        let voicing = self.rack.contains(&t.module).then_some(false);
        // A curve that is a formula is a function of the knob over 0 to 1, its ends held as the
        // knob's are: played from a table of 1,025 places, where a map had 33 and more.
        // The table is worked out here as the module works it out, for the lowest and highest the
        // function declares, which the modulation out of it must be given exactly: it spans them.
        let function = t.curve.formula("x").and_then(|formula| {
            let formula = if t.offset == 0.0 { formula } else { format!("{formula} + {}", fnum(t.offset)) };
            let table = calmsynth_wavetables::function(&formula).ok()?;
            Some((formula, table))
        });
        let entries: Vec<(f64, f64)> = if let Some((formula, table)) = function {
            self.add("function", &name, voicing);
            self.setting(&name, "range", "0 to 1");
            self.setting(&name, "formula", &formula);
            self.set(&name, "x", rest);
            self.functions.insert(name.clone());
            let places = (table.len() - 1) / 2;
            let number = |value: f32| if value.is_finite() { f64::from(value) } else { 0.0 };
            (0..=places).map(|place| (place as f64 / places as f64, number(table[places + place]))).collect()
        } else {
            self.add("map", &name, voicing);
            self.map_entries(&name, t, rest)
        };
        let lo = entries.iter().map(|e| e.1).fold(f64::INFINITY, f64::min);
        let hi = entries.iter().map(|e| e.1).fold(f64::NEG_INFINITY, f64::max);
        self.knob_ends.insert(name.clone(), (lo, hi));
        self.knob_out(&name, t, &format!("{} out", name));
        name
    }

    /// A knob's output onto a target, by a modulation of this name that spans the knob's ends.
    fn knob_out(&mut self, knob: &str, t: &Target, modulation: &str) {
        // The target rests at 0 plus what other parameters give it, as the knob gives the rest; or
        // at 1 where its connections multiply.
        if t.multiplies() {
            self.set(&t.module, &t.input, 1.0);
        } else {
            self.rests.entry((t.module.clone(), t.input.clone())).or_default();
        }
        let (lo, hi) = self.knob_ends[knob];
        self.modulate(knob, "out", &t.module, &t.input, lo, hi, modulation);
        if matches!(t.curve, Curve::Reject(_)) {
            self.step(Step::Combines { modulation: modulation.into(), multiplies: true });
        }
    }

    /// A knob's map, for a curve that is no formula: its entries, set, with the lookup that suits
    /// them and its input at the knob's rest. Gives the entries.
    fn map_entries(&mut self, name: &str, t: &Target, rest: f64) -> Vec<(f64, f64)> {
        let entries: Vec<(f64, f64)> = if let Curve::Stair(pts) = t.curve {
            pts.iter().map(|&(x, y)| (x, y + t.offset)).collect()
        } else if t.curve.stepped() {
            let Curve::Steps(_, _, count) = t.curve else { unreachable!() };
            (0..=count as usize).map(|s| (s as f64 / count, t.curve.at(s as f64 / count) + t.offset)).collect()
        } else {
            // Every 32nd of the knob, closer and closer to the top, where a resonance's Q climbs
            // steeply (1 - 2^-n to 1/4096 of the top), and a curve of points its own points too,
            // so that a knee between two 32nds (the Q rising to lossless past 0.999) is kept.
            let mut xs: Vec<f64> = (0..=32).map(|s| s as f64 / 32.0).collect();
            xs.extend((6..=12).map(|n| 1.0 - 0.5f64.powi(n)));
            // And on a level in dB, closer and closer to the bottom (1/64 to 2^-16), so that a
            // modulation fading it out falls as the curve does, within about a dB, where between
            // 0 and 1/32 it fell 116 dB in a straight line (PLUCK - Pika's tail, gone at -90 dB
            // where Serum's was at -40).
            if t.curve.logarithmic() {
                xs.extend((6..=16).map(|n| 0.5f64.powi(n)));
            }
            if let Curve::Points(pts) = t.curve {
                xs.extend(pts.iter().map(|p| p.0).filter(|x| (0.0..=1.0).contains(x)));
            }
            xs.sort_by(f64::total_cmp);
            xs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
            xs.into_iter().map(|x| (x, t.curve.at(x) + t.offset)).collect()
        };
        self.setting(name, "entries", &entries.len().to_string());
        let lookup = match t.curve {
            Curve::Stair(_) => "step",
            Curve::Steps(..) => "nearest",
            _ => "linear",
        };
        self.setting(name, "lookup", lookup);
        for (e, (x, y)) in entries.iter().enumerate() {
            self.set(name, &format!("entry {} in", e + 1), *x);
            self.set(name, &format!("entry {} out", e + 1), *y);
        }
        self.set(name, "in", rest);
        entries
    }

    /// Velo or Note#, the note's output, or where the preset draws a curve for it, a map of the
    /// MIDI value 0 to 127 to the curve's values (serum-notes/serum-preset.md, section 2.12), made
    /// once, with only the points where its slope turns.
    fn curved_source(&mut self, name: &str, output: &str, curve: Option<&[f32]>) -> (String, String) {
        let Some(curve) = curve else {
            return ("note".into(), output.into());
        };
        if !self.curved.contains_key(name) {
            let at = |k: usize| f64::from(curve[k]);
            // Kept where the slope turns: elsewhere the line between the points kept is the curve.
            let mut kept = vec![0usize];
            kept.extend((1..127).filter(|&k| (at(k + 1) - 2.0 * at(k) + at(k - 1)).abs() > 1e-5));
            kept.push(127);
            self.add("map", name, Some(true));
            self.setting(name, "entries", &kept.len().to_string());
            self.setting(name, "lookup", "linear");
            for (e, &k) in kept.iter().enumerate() {
                self.set(name, &format!("entry {} in", e + 1), k as f64 / 127.0);
                self.set(name, &format!("entry {} out", e + 1), at(k));
            }
            // The note's velocity is 0 to 1 already; its key, -69 to 58, is the MIDI key over 127
            // as 0 to 1.
            self.modulate("note", output, name, "in", 0.0, 1.0, &format!("{name} in"));
            let lowest = kept.iter().map(|&k| at(k)).fold(f64::INFINITY, f64::min);
            let highest = kept.iter().map(|&k| at(k)).fold(f64::NEG_INFINITY, f64::max);
            self.curved.insert(name.to_string(), (lowest, highest));
        }
        (name.to_string(), "out".into())
    }

    /// The module and output a Serum source is made as, made where it is not yet.
    fn source(&mut self, s: u16, patch: &Patch, targets: &mut Targets) -> Option<(String, String)> {
        match s {
            2..=4 => Some((format!("Env {}", s - 1), "level".into())),
            5..=12 => {
                let n = (s - 5) as usize;
                let name = format!("LFO {}", n + 1);
                if let Some(rate) = lfo::make(self, &name, n, &patch.lfos[n], patch) {
                    put(targets, index(&format!("LFO{} Rate", n + 1)), rate);
                }
                Some((lfo::faded(self, &name, n, &patch.lfos[n], patch, targets), "audio".into()))
            }
            13 => Some(self.curved_source("Velo curve", "velocity", patch.velocity_curve.as_deref())),
            // A value drawn at each note, the note's two random values, each over its whole range
            // as Serum's is over its; the patch is seeded by time, so they differ every time the
            // instance is made, as Serum's do.
            20 => Some(("note".into(), "random".into())),
            21 => Some(("note".into(), "random 2".into())),
            14 => Some(self.curved_source("Note# curve", "key", patch.note_curve.as_deref())),
            24..=27 => {
                let m = (s - 24) as usize;
                // A macro called as a module is ("REVERB" beside the reverb) is called "<name> macro".
                if let Some(name) = self.macros.get(&m) {
                    return Some((name.clone(), "value".into()));
                }
                let mut name = macro_name(patch, m);
                if self.taken(&name) {
                    name = format!("{name} macro");
                }
                while self.taken(&name) {
                    name.push('+');
                }
                self.add("macro", &name, None);
                self.setting(&name, "macro", &(m + 1).to_string());
                self.macros.insert(m, name.clone());
                Some((name, "value".into()))
            }
            1 | 15 | 16 | 28 => {
                // The wheel, aftertouch, poly aftertouch, and the bend, from the player's MIDI as
                // in Serum, by way of the note.
                let output = match s {
                    1 => "mod wheel",
                    15 => "aftertouch",
                    16 => "pressure",
                    _ => "pitch bend",
                };
                // Serum keeps its wheel's place in the preset, and plays it there until it moves.
                if s == 1 && patch.param("Mod Wheel") > 0.001 {
                    self.setting("note", "mod wheel at start", &n(f64::from(patch.param("Mod Wheel"))));
                }
                Some(("note".into(), output.into()))
            }
            22 | 23 => {
                let name = if s == 22 { "NoteOn Alt" } else { "NoteOn Alt 2" };
                if !self.names.contains(&name.to_string()) {
                    self.add("alternator", name, Some(true));
                }
                Some((name.into(), "step".into()))
            }
            17 | 18 => {
                // Serum's chaos as CalmSynth's Lorenz, its x, which swings between two sides about
                // once a second at a speed of 1: its speed Serum's rate in hertz, 1000 k^5. Chaos
                // is chance, so no two match; this is its kind of movement at its rate.
                let n = s - 16;
                let name = format!("Chaos {n}");
                if !self.names.contains(&name) {
                    self.add("lorenz", &name, Some(false));
                    let rate = p(patch, &format!("Chaos{n} Rate"));
                    self.set(&name, "speed", (1000.0 * rate.powi(5)).max(0.001));
                    if p(patch, &format!("Chaos{n} BPM")) > 0.5 {
                        self.say(format!("{name}: its rate synced to the tempo is taken as free."));
                    }
                }
                Some((name, "x".into()))
            }
            33 => {
                if !self.names.contains(&"Fixed".to_string()) {
                    self.add("constant", "Fixed", None);
                }
                Some(("Fixed".into(), "out".into()))
            }
            _ => {
                self.say(format!("{} is not made yet: the slots from it are left out.", source_name(s)));
                None
            }
        }
    }
}

/// A table or noise's file: under Serum's folder by its path, or the path itself.
fn find(path: &str, root: &Path) -> Option<PathBuf> {
    if path.is_empty() {
        return None;
    }
    let rel = path.trim_start_matches(['/', '\\']).replace('/', "\\");
    let under = root.join(&rel);
    if under.is_file() {
        return Some(under);
    }
    let whole = PathBuf::from(path);
    whole.is_file().then_some(whole)
}

/// A WAV of 32-bit floats, one or two channels, at 44.1 kHz; with Serum's clm chunk where it is a
/// table of 2,048-sample frames.
/// Serum's sub's rounded rectangle, by the DC and the first 40 harmonics of a cycle of it folded
/// from Serum's sub alone at 55 Hz, each (amplitude, phase) of a cosine.
const SUB_ROUNDED: (f32, [(f32, f32); 40]) = (
    -0.02839,
    [
        (1.00012, -1.7159),
        (0.02105, 2.2362),
        (0.00298, 0.8849),
        (0.00576, -0.5247),
        (0.02078, 0.8574),
        (0.00205, -1.5408),
        (0.00234, -2.7244),
        (0.00219, 2.1486),
        (0.00458, -2.8197),
        (0.00096, -0.0305),
        (0.00253, -0.0435),
        (0.00080, -2.3992),
        (0.00019, 2.2585),
        (0.00014, 0.4460),
        (0.00016, 2.1712),
        (0.00033, 1.0837),
        (0.00028, 2.7501),
        (0.00030, -1.9675),
        (0.00032, -0.9191),
        (0.00017, 1.5177),
        (0.00016, 2.0518),
        (0.00010, -1.8789),
        (0.00008, -0.8046),
        (0.00010, 0.2442),
        (0.00010, 2.2888),
        (0.00011, 2.9736),
        (0.00011, -1.0370),
        (0.00009, -0.4157),
        (0.00009, 1.7494),
        (0.00005, 2.4895),
        (0.00008, -1.4388),
        (0.00005, -1.1670),
        (0.00009, 1.4989),
        (0.00005, 1.5210),
        (0.00009, -1.8608),
        (0.00004, -2.0136),
        (0.00009, 0.9304),
        (0.00003, 0.6995),
        (0.00008, -2.5086),
        (0.00002, -2.9183),
    ],
);

/// A triangle of 2048 samples rising for `rise` of its cycle, from its rising zero, and offset by
/// `dc`: Serum's sub's triangle rises for 0.5105 and sits 0.028 low (fitted to a cycle folded
/// from Serum's sub alone at 55 Hz within 0.33 percent).
fn sub_triangle_frame(rise: f32, dc: f32) -> Vec<f32> {
    (0..2048)
        .map(|i| {
            let u = ((i as f32 + 0.5) / 2048.0 + rise / 2.0).fract();
            let v = if u < rise { -1.0 + 2.0 * u / rise } else { 1.0 - 2.0 * (u - rise) / (1.0 - rise) };
            v + dc
        })
        .collect()
}

/// A frame of 2048 samples from a DC and harmonics.
fn sub_frame_from(shape: &(f32, [(f32, f32); 40])) -> Vec<f32> {
    let (dc, harmonics) = shape;
    (0..2048)
        .map(|i| {
            let t = i as f32 / 2048.0;
            dc + harmonics
                .iter()
                .enumerate()
                .map(|(h, &(a, phase))| a * (std::f32::consts::TAU * (h + 1) as f32 * t + phase).cos())
                .sum::<f32>()
        })
        .collect()
}

/// A rectangle of 2048 samples, high and then low for `low` of its cycle, between 1 and -1.
fn sub_pulse_frame(low: f32) -> Vec<f32> {
    (0..2048).map(|i| if (i as f32 + 0.5) / 2048.0 < 1.0 - low { 1.0 } else { -1.0 }).collect()
}

fn wav(channels: &[Vec<f32>], table: bool, rate: u32) -> Vec<u8> {
    let c = channels.len().max(1) as u16;
    let frames = channels.first().map_or(0, |ch| ch.len());
    let mut data = Vec::with_capacity(frames * 4 * c as usize);
    for i in 0..frames {
        for ch in channels {
            data.extend_from_slice(&ch[i].to_le_bytes());
        }
    }
    let mut out = Vec::new();
    let clm = b"<!>2048 10000000 wavetable (serum import)";
    let clm_len = if table { 8 + clm.len() + clm.len() % 2 } else { 0 };
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((4 + 24 + clm_len + 8 + data.len()) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&3u16.to_le_bytes());
    out.extend_from_slice(&c.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 4 * u32::from(c)).to_le_bytes());
    out.extend_from_slice(&(4 * c).to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    if table {
        out.extend_from_slice(b"clm ");
        out.extend_from_slice(&(clm.len() as u32).to_le_bytes());
        out.extend_from_slice(clm);
        if clm.len() % 2 == 1 {
            out.push(0);
        }
    }
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

/// An AIFF or AIFF-C file's channels as floats, and its rate: PCM of 8 to 32 bits, big-endian,
/// or little-endian ('sowt'), or 32-bit floats ('fl32').
fn aiff(file: &[u8]) -> Option<(Vec<Vec<f32>>, u32)> {
    if file.len() < 12 || &file[0..4] != b"FORM" || !(&file[8..12] == b"AIFF" || &file[8..12] == b"AIFC") {
        return None;
    }
    let (mut channels, mut frames, mut bits, mut rate, mut kind) = (0usize, 0usize, 0usize, 44_100u32, *b"NONE");
    let mut sound: Option<&[u8]> = None;
    let mut at = 12;
    while at + 8 <= file.len() {
        let id = &file[at..at + 4];
        let size = u32::from_be_bytes(file[at + 4..at + 8].try_into().ok()?) as usize;
        let body = file.get(at + 8..(at + 8 + size).min(file.len()))?;
        if id == b"COMM" && body.len() >= 18 {
            channels = u16::from_be_bytes([body[0], body[1]]) as usize;
            frames = u32::from_be_bytes(body[2..6].try_into().ok()?) as usize;
            bits = u16::from_be_bytes([body[6], body[7]]) as usize;
            // An 80-bit float: sign and exponent, then a 64-bit mantissa.
            let exponent = i32::from(u16::from_be_bytes([body[8], body[9]]) & 0x7fff) - 16_383;
            let mantissa = u64::from_be_bytes(body[10..18].try_into().ok()?);
            rate = (mantissa as f64 * 2f64.powi(exponent - 63)).round() as u32;
            if body.len() >= 22 {
                kind.copy_from_slice(&body[18..22]);
            }
        } else if id == b"SSND" && body.len() >= 8 {
            let offset = u32::from_be_bytes(body[0..4].try_into().ok()?) as usize;
            sound = body.get(8 + offset..);
        }
        at += 8 + size + size % 2;
    }
    let sound = sound?;
    if channels == 0 {
        return None;
    }
    let width = if &kind == b"fl32" { 4 } else { bits.div_ceil(8) };
    let frames = frames.min(sound.len() / (width * channels));
    let mut out = vec![Vec::with_capacity(frames); channels];
    for f in 0..frames {
        for (c, ch) in out.iter_mut().enumerate() {
            let s = &sound[(f * channels + c) * width..][..width];
            let v = if &kind == b"fl32" {
                f32::from_be_bytes(s.try_into().ok()?)
            } else {
                let mut x: i64 = 0;
                if &kind == b"sowt" {
                    for (i, &byte) in s.iter().enumerate() {
                        x |= i64::from(byte) << (8 * i);
                    }
                } else {
                    for &byte in s {
                        x = (x << 8) | i64::from(byte);
                    }
                }
                let shift = 64 - 8 * width as u32;
                ((x << shift) >> shift) as f32 / (1i64 << (8 * width - 1)) as f32
            };
            ch.push(v);
        }
    }
    Some((out, rate))
}

fn source_name(s: u16) -> &'static str {
    SOURCES.get(s as usize).copied().unwrap_or("an unknown source")
}

/// The word that sets an oscillator's unison range: the outermost copies at 48 times it in
/// semitones, at full detune (serum-notes/serum-preset.md, section 2.10).
fn range_word(patch: &Patch, osc: usize) -> f32 {
    let w = patch.unison_range[osc];
    if w > 0.0 { w } else { 1.0 / 24.0 }
}

/// An envelope stage's curve as CalmSynth's halfway, measured through serum-host (Env 2 into a
/// pitch): the same exponential as an LFO segment's, h(c) = (1 - c)^2.5 / (c^2.5 + (1 - c)^2.5),
/// the attack's level halfway being 1 - h(c), and a decay's or release's level left halfway h(c).
/// The stage is then e^(k x) with k = 5 ln((1 - c) / c), Serum's own to the knob's end: measured
/// on a decay of a second, k 6.9 at 0.8, 11 at 0.9, 14.7 at 0.95, and 180 at 1, where 1 - c is
/// a double's epsilon; c is held only to that.
fn envelope_halfway(stage: &str, c: f64) -> f64 {
    let c = c.clamp(f64::EPSILON, 1.0 - f64::EPSILON);
    let (a, b) = ((1.0 - c).powf(2.5), c.powf(2.5));
    if stage == "A" { b / (a + b) } else { a / (a + b) }
}

#[cfg(test)]
mod tests {
    /// Every curve that is a formula, as a function's table has it, is the curve: at each of the
    /// table's places from 0 to 1, within a thousandth of a unit or a hundred-thousandth of it.
    #[test]
    fn a_curve_s_formula_is_the_curve() {
        const INNER: Curve = Curve::Cutoff;
        const FX: Curve = Curve::FxCutoff;
        let curves = [
            Curve::Volume,
            Curve::Master,
            Curve::SubLevel,
            Curve::EnvTime,
            Curve::Cutoff,
            Curve::FxCutoff,
            Curve::PhaserFrequency,
            Curve::PhaserDepth,
            Curve::Quadratic(0.0001, 0.9999),
            Curve::Quadratic(2.0, -1.5),
            Curve::Times(&INNER, 0.5),
            Curve::Within(&INNER, 0.2, 0.6),
            Curve::Within(&FX, -0.3, 1.6),
            Curve::Within(&Curve::MixDry, 0.0, 0.5),
            Curve::Scaled(&Curve::MixWet, 1.0, -5.0 / 9.0),
            Curve::Cubed(0.1, 3.0),
            Curve::SerumEq,
            Curve::PlatePeriod(-20.0, 55.0),
            Curve::HallSize,
            Curve::HallCut(false),
            Curve::HallCut(true),
            Curve::MixWet,
            Curve::MixDry,
            Curve::SerumRatio,
            Curve::Quartic(0.7),
            Curve::SquaredHeld(&INNER, 0.6, 0.1),
            Curve::SquaredHeld(&FX, 0.9, 0.3),
            Curve::Power(1.0, 31.0),
            Curve::Power(0.0, 4.0),
            Curve::Line(0.0, 1.0),
            Curve::Line(1.0, 0.0),
            Curve::Line(-24.0, 24.0),
            Curve::Line(0.0, 0.01),
            Curve::Line(3.0, 3.0),
            Curve::Square,
            Curve::Detune(1.0 / 24.0),
            Curve::Fm(-40.0),
            Curve::Resonance,
            Curve::FilterStereo(true),
            Curve::FilterStereo(false),
            Curve::Reject(true),
            Curve::Reject(false),
        ];
        for curve in curves {
            let formula = curve.formula("x").expect("a formula");
            let table = calmsynth_wavetables::function(&formula).unwrap_or_else(|error| panic!("{formula}: {error:?}"));
            let places = (table.len() - 1) / 2;
            for place in 0..=places {
                let k = place as f64 / places as f64;
                let (made, wanted) = (f64::from(table[places + place]), curve.at(k));
                // Below -120 dB both are nothing: the formula falls on where the curve stops.
                assert!(
                    (made - wanted).abs() <= 1e-3f64.max(1e-5 * wanted.abs()) || (made < -120.0 && wanted < -120.0),
                    "{formula} at {k}: {made}, and the curve {wanted}"
                );
            }
        }
        // Measured points, what Serum shows, and staircases have none.
        assert!(Curve::Points(DELAY_Q).formula("x").is_none());
        assert!(Curve::Steps(-4.0, 1.0, 8.0).formula("x").is_none());
        assert!(Curve::Times(&Curve::Points(DELAY_Q), 2.0).formula("x").is_none());
    }

    use super::*;
    use crate::patch::ModSlot;

    /// The init patch's parameters, in a preset of the current block, its filter a Bandreject
    /// at Var 0.25, and the slots given.
    fn bandreject(mods: Vec<ModSlot>) -> Patch {
        let mut block = vec![0u8; 28_232];
        block[18_836..18_840].copy_from_slice(&0.1631f32.to_le_bytes());
        let mut patch = Patch::read(&block).unwrap();
        patch.params = PARAMS.iter().map(|p| p.1).collect();
        patch.params[index("Filter On")] = 1.0;
        patch.params[index("Fil Type")] = 89.0 / 95.0;
        patch.params[index("Fil Var")] = 0.25;
        patch.mods = mods;
        patch
    }

    /// A parameter that sets several inputs by one curve has one knob: the master tune, moved by a
    /// slot, is one function with the slot into it once and a modulation out to each pitch; and
    /// the import ends by tidying.
    #[test]
    fn inputs_set_by_one_curve_share_a_knob_and_a_line_within_its_ends_needs_none() {
        let slot = |slot: usize, destination: &str, amount: f32| ModSlot {
            slot,
            source: 5,
            aux: 0,
            destination: index(destination) as u16,
            amount,
            output: 1.0,
            bipolar: false,
            aux_mode: AuxMode::Multiply,
        };
        // The master tune is a line: by a slot that can take it past the top of the knob it is
        // held there, so it is a function, one for every oscillator's pitch, the slot into it once.
        let mut patch = bandreject(vec![slot(0, "Mast.Tun", 1.0)]);
        patch.params[index("Osc B On")] = 1.0;
        patch.params[index("Mast.Tun")] = 0.5;
        let steps = imported(&patch);
        let functions = |steps: &[Step]| {
            steps
                .iter()
                .filter_map(|step| match step {
                    Step::Insert { kind, name } if kind == "function" && name.starts_with("Mast.Tun knob") => {
                        Some(name.clone())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(functions(&steps), ["Mast.Tun knob"], "one function for the master tune");
        let outs = steps
            .iter()
            .filter(|step| matches!(step, Step::Modulate { from, output, input, .. } if from == "Mast.Tun knob" && output == "out" && input == "pitch"))
            .count();
        assert!(outs >= 2, "out to each oscillator's pitch: {outs}");
        let slots = steps
            .iter()
            .filter(|step| matches!(step, Step::Modulate { to, input, .. } if to == "Mast.Tun knob" && input == "x"))
            .count();
        assert_eq!(slots, 1, "the slot goes into the knob once");
        assert_eq!(steps.last(), Some(&Step::Tidy));

        // By a slot that keeps it within the knob, it is never held: no function, the slot straight
        // onto each pitch, the line's slope times what it adds to the knob.
        let mut patch = bandreject(vec![slot(0, "Mast.Tun", 0.25)]);
        patch.params[index("Osc B On")] = 1.0;
        patch.params[index("Mast.Tun")] = 0.5;
        let steps = imported(&patch);
        assert!(functions(&steps).is_empty(), "no knob for a line within its ends");
        let spans: Vec<(f64, f64)> = steps
            .iter()
            .filter_map(|step| match step {
                Step::Modulate { name, input, minimum, maximum, .. }
                    if name.starts_with("slot 1") && input == "pitch" =>
                {
                    Some((*minimum, *maximum))
                }
                _ => None,
            })
            .collect();
        assert!(spans.len() >= 2, "the slot onto each oscillator's pitch: {spans:?}");
        assert!(spans.iter().all(|&span| span == spans[0] && span.0 == 0.0 && span.1 > 0.0), "{spans:?}");
    }

    fn imported(patch: &Patch) -> Vec<Step> {
        let embedded = Embedded { tables: [None, None], noise: None, tuning: None };
        // A folder of its own for each call, as the tests run side by side.
        static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let scratch = std::env::temp_dir().join(format!("calmsynth-reject-{}-{call}", std::process::id()));
        std::fs::create_dir_all(&scratch).unwrap();
        let steps = import(
            patch,
            &embedded,
            &Places { tables: scratch.clone(), noises: scratch.clone(), scratch: scratch.clone() },
        )
        .steps;
        let _ = std::fs::remove_dir_all(&scratch);
        steps
    }

    /// Where the preset draws a curve for Note#, a slot from Note# comes through a map of the
    /// MIDI key to the curve, kept only where its slope turns, and spans the curve's lowest to
    /// highest as the slot spans 0 to 1.
    #[test]
    fn a_note_curve_bends_the_key_on_its_way_to_a_slot() {
        let pitch = ModSlot {
            slot: 0,
            source: 14,
            aux: 0,
            destination: index("A CoarsePit") as u16,
            amount: 1.0,
            output: 1.0,
            bipolar: false,
            aux_mode: AuxMode::Multiply,
        };
        let mut patch = bandreject(vec![pitch]);
        patch.note_curve = Some(
            (0..128)
                .map(|k| {
                    if k <= 24 {
                        0.0
                    } else if k <= 48 {
                        0.8 * (k - 24) as f32 / 24.0
                    } else {
                        0.8
                    }
                })
                .collect(),
        );
        let steps = imported(&patch);
        let set = |name: &str| {
            steps.iter().find_map(|step| match step {
                Step::Set { module, input, value } if module == "Note# curve" && input == name => Some(*value),
                _ => None,
            })
        };
        assert!(steps.iter().any(|step| matches!(step, Step::Setting { module, setting, value } if module == "Note# curve" && setting == "entries" && value == "4")));
        for (e, key, out) in [(1, 0.0, 0.0), (2, 24.0, 0.0), (3, 48.0, 0.8), (4, 127.0, 0.8)] {
            assert!((set(&format!("entry {e} in")).unwrap() - key / 127.0).abs() < 1e-9);
            assert!((set(&format!("entry {e} out")).unwrap() - out).abs() < 1e-6);
        }
        assert!(steps.iter().any(|step| matches!(step, Step::Modulate { from, output, to, minimum, maximum, .. }
            if from == "Note# curve" && output == "out" && to == "A CoarsePit knob" && minimum.abs() < 1e-9 && (maximum - 0.8).abs() < 1e-6)));
    }

    /// Where a slot moves the Bandreject's Var, a map of Var multiplies each cutoff by 2^-w and
    /// 2^w, w = 5.3333 (0.01 + 0.99 Var) octaves, its rest the preset's Var, so the reject
    /// widens and narrows with the slot; where none does, the cutoffs' maps hold w as it is.
    #[test]
    fn a_band_reject_s_var_moves_both_cutoffs_where_a_slot_moves_it() {
        let lfo = ModSlot {
            slot: 0,
            source: 5,
            aux: 0,
            destination: index("Fil Var") as u16,
            amount: 0.5,
            output: 1.0,
            bipolar: false,
            aux_mode: AuxMode::Multiply,
        };
        let steps = imported(&bandreject(vec![lfo]));
        let w = |v: f64| 5.3333 * (0.01 + 0.99 * v);
        // The first target's function is named for the knob alone, the second's for where it goes too.
        for (map, sign) in [("Fil Var knob", -1.0), ("Fil Var knob to Filter 2 cutoff", 1.0)] {
            let map = map.to_string();
            let formula = steps
                .iter()
                .find_map(|step| match step {
                    Step::Setting { module, setting, value } if *module == map && setting == "formula" => {
                        Some(value.clone())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{map} is made a function"));
            let table = calmsynth_wavetables::function(&formula).unwrap();
            let places = (table.len() - 1) / 2;
            for place in 0..=places {
                let k = place as f64 / places as f64;
                let out = f64::from(table[places + place]);
                assert!((out - 2f64.powf(sign * w(k))).abs() < 1e-5 * out.max(1.0), "{map} at {k}: {out}");
            }
            let rest = steps.iter().find_map(|step| match step {
                Step::Set { module, input, value } if *module == map && input == "x" => Some(*value),
                _ => None,
            });
            assert!((rest.unwrap() - 0.25).abs() < 1e-6);
            let out = format!("{map} out");
            assert!(
                steps
                    .iter()
                    .any(|step| matches!(step, Step::Combines { modulation, multiplies: true } if *modulation == out)),
                "{out} multiplies"
            );
        }
        // Unmoved, no map of Var: the width is in the cutoffs.
        let still = imported(&bandreject(Vec::new()));
        assert!(
            !still.iter().any(|step| matches!(step, Step::Insert { name, .. } if name.starts_with("Fil Var knob")))
        );
    }

    /// Poly with portamento is smart glide from the last note, with the glide's time, curve,
    /// and Always; poly without it glides not at all; mono with it glides legato.
    #[test]
    fn poly_portamento_glides_from_the_last_note() {
        let mut patch = bandreject(Vec::new());
        patch.params[index("PortTime")] = 0.5;
        patch.params[index("PortCurve")] = 0.25;
        patch.glide_always = true;
        let steps = imported(&patch);
        let glide = steps.iter().position(|step| *step == Step::GlideFromLast).expect("smart glide from the last note");
        assert!(!steps.iter().any(|step| matches!(step, Step::Mono { .. })));
        let after = &steps[glide..];
        assert!(after.iter().any(|step| matches!(step, Step::GlideTime(t) if (t - 0.25).abs() < 1e-6)));
        assert!(after.iter().any(|step| matches!(step, Step::GlideHalfway(h) if (h - 0.0605).abs() < 1e-3)));
        assert!(after.contains(&Step::GlideAlways));
        patch.params[index("PortTime")] = 0.0;
        assert!(!imported(&patch).iter().any(|step| matches!(step, Step::GlideFromLast | Step::GlideTime(_))));
        patch.params[index("PortTime")] = 0.5;
        patch.mono = true;
        let mono = imported(&patch);
        assert!(mono.contains(&Step::Mono { glide: true }) && !mono.contains(&Step::GlideFromLast));
    }
}
