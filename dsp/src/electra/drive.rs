//! Electra X's filter distortion, as measured: a waveshaper after each filter, its curve set by
//! its type and its drive, 0 to 1. Its drive does nothing with no type.
//!
//! Each type's curve was fitted to the harmonics Electra makes of a sine at three levels (0.115,
//! 0.459, and 1.378 of its output), at nine drives from 0 to 1, and the curves between are a
//! blend of the two drives either side. Soft and Fuzz are the plain sound faded into a fixed
//! clipper as the drive rises (Soft rounded, at 0.24; Fuzz hard, at 0.117), within 1 to 3 dB of
//! Electra's harmonics. Tube and Asym bend one way further than the other, within about 5 dB.
//! Crush is a quantiser whose step is 0.55 at full drive and shrinks 66 times by none, within
//! 2.5 dB. Shape Sine folds the sound through a sine, 0.414 sin(g x), g 2.48 times 1.453 to
//! eight times the drive, as its level out held to within 0.2 dB at seven levels in, 0.009
//! to 0.45, and eight drives. Tube and Asym hold some memory of the wave, which a curve
//! cannot: their second harmonics come out about 10 dB under Electra's. After every type is
//! Electra's DC blocker, [`DcBlock`].
//!
//! The other shapers (Tri, Asym, Pulse, Warp, Half, Zap, and Sym) are curves read from tables,
//! measured from the ramps of three saws in phase at seventeen drives, the DC blocker undone,
//! each curve set at 0 where the sound is 0, or for Tri, Asym, Pulse and Warp, which make no
//! even harmonics, midway between its ends (shapers.bin; work/electra shp3.py); on a saw their
//! bands come within 1.5 to 8 dB of Electra's. Five types hold a state, so they go through
//! [`Distorter`]: Selfsync multiplies the sound by a sign
//! that turns at each zero it crosses rising, an octave down, faded in by the drive (exact);
//! Degrade holds the sound at a lower rate, 35.3 kHz halved every 0.22 of the drive, 1.5 kHz at
//! all of it; Noise adds a noise 0.34 times the drive squared; and NoiseRM a noise 0.53 times
//! the drive times the sound's level (work/electra dres1.py to dres4.py, deg1.py); Scream rings
//! round the sound, a spring with its speed held (see [`Distorter`]; scr1.py to scr4.py).

/// A distortion type, as DisType has them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Off,
    Tube,
    Soft,
    Fuzz,
    Asym,
    Crush,
    ShapeSine,
    ShapeTri,
    ShapeAsym,
    ShapePulse,
    ShapeWarp,
    ShapeHalf,
    ShapeZap,
    ShapeSym,
    Selfsync,
    Degrade,
    Noise,
    NoiseRm,
    Scream,
}

impl Kind {
    /// The type at DisType's index; those not measured are off.
    pub fn of(index: usize) -> Kind {
        match index {
            2 => Kind::Tube,
            3 => Kind::Soft,
            4 => Kind::Fuzz,
            5 => Kind::Asym,
            7 => Kind::Crush,
            8 => Kind::ShapeSine,
            9 => Kind::ShapeTri,
            10 => Kind::ShapeAsym,
            11 => Kind::ShapePulse,
            12 => Kind::ShapeWarp,
            13 => Kind::ShapeHalf,
            14 => Kind::ShapeZap,
            15 => Kind::ShapeSym,
            17 => Kind::Selfsync,
            18 => Kind::Degrade,
            19 => Kind::Noise,
            20 => Kind::NoiseRm,
            21 => Kind::Scream,
            _ => Kind::Off,
        }
    }

    /// Its name, as Electra shows it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Off => "off",
            Kind::Tube => "tube",
            Kind::Soft => "soft",
            Kind::Fuzz => "fuzz",
            Kind::Asym => "asym",
            Kind::Crush => "crush",
            Kind::ShapeSine => "shape sine",
            Kind::ShapeTri => "shape tri",
            Kind::ShapeAsym => "shape asym",
            Kind::ShapePulse => "shape pulse",
            Kind::ShapeWarp => "shape warp",
            Kind::ShapeHalf => "shape half",
            Kind::ShapeZap => "shape zap",
            Kind::ShapeSym => "shape sym",
            Kind::Selfsync => "selfsync",
            Kind::Degrade => "degrade",
            Kind::Noise => "noise",
            Kind::NoiseRm => "noise RM",
            Kind::Scream => "scream",
        }
    }

    pub const ALL: [Kind; 19] = [
        Kind::Off,
        Kind::Tube,
        Kind::Soft,
        Kind::Fuzz,
        Kind::Asym,
        Kind::Crush,
        Kind::ShapeSine,
        Kind::ShapeTri,
        Kind::ShapeAsym,
        Kind::ShapePulse,
        Kind::ShapeWarp,
        Kind::ShapeHalf,
        Kind::ShapeZap,
        Kind::ShapeSym,
        Kind::Selfsync,
        Kind::Degrade,
        Kind::Noise,
        Kind::NoiseRm,
        Kind::Scream,
    ];

    /// Its place among the tables, for the types read from one.
    fn table(self) -> Option<usize> {
        match self {
            Kind::ShapeTri => Some(0),
            Kind::ShapeAsym => Some(1),
            Kind::ShapePulse => Some(2),
            Kind::ShapeWarp => Some(3),
            Kind::ShapeHalf => Some(4),
            Kind::ShapeZap => Some(5),
            Kind::ShapeSym => Some(6),
            _ => None,
        }
    }
}

/// A curve w x + m (tanh(g x + b) - tanh b) at each eighth of the drive from 0 to 1: w, m, g, b.
type Curves = [[f32; 4]; 9];

const TUBE: Curves = [
    [1.0, 0.0, 1.0, 0.0],
    [0.7215, 0.1252, 11.1904, 2.9066],
    [0.3039, 0.1615, 8.5614, 0.832],
    [0.1355, 0.2076, 7.6802, 0.2983],
    [0.2577, 0.1016, 22.9483, 1.2893],
    [0.163, 0.1261, 23.7569, 0.4135],
    [0.1948, 0.0954, 34.8965, 0.6863],
    [0.145, 0.1111, 35.403, 0.6389],
    [0.1178, 0.1184, 37.0887, 0.5614],
];

const SOFT: Curves = [
    [1.0, 0.0, 1.0, 0.0],
    [0.8786, 0.0481, 5.2932, 0.0546],
    [0.7702, 0.0886, 5.5662, 0.0288],
    [0.6691, 0.1241, 5.8179, 0.0201],
    [0.573, 0.1554, 6.0611, 0.0158],
    [0.4802, 0.1828, 6.3082, 0.0133],
    [0.3894, 0.2064, 6.5703, 0.0116],
    [0.2995, 0.2264, 6.8568, 0.0105],
    [0.2089, 0.2431, 7.1716, 0.0097],
];

const FUZZ: Curves = [
    [1.0, 0.0, 1.0, 0.0],
    [0.873, 0.0148, 247.9956, 0.0865],
    [0.7474, 0.0294, 273.6202, 0.0486],
    [0.6219, 0.044, 288.9581, 0.036],
    [0.4967, 0.0586, 302.2724, 0.0302],
    [0.3718, 0.0732, 314.3862, 0.0271],
    [0.247, 0.0877, 324.8813, 0.0253],
    [0.1223, 0.1023, 332.5853, 0.0241],
    [0.0, 0.1168, 336.1263, 0.0232],
];

const ASYM: Curves = [
    [1.0, 0.0, 1.0, 0.0],
    [0.5755, 0.1111, 13.4563, 2.0662],
    [0.2624, 0.1054, 23.6937, 1.3288],
    [0.1862, 0.0966, 43.6395, 2.3075],
    [0.096, 0.1216, 44.2558, 2.2616],
    [0.1046, 0.0998, 52.6577, 2.6148],
    [0.0683, 0.1132, 48.703, 2.7052],
    [0.0674, 0.107, 56.6117, 3.5274],
    [0.053, 0.1119, 55.4307, 3.4288],
];

/// Shape Sine's 0.414 sin(g x): its height and g at no drive, and g's growth an eighth of the
/// drive.
const SINE_HEIGHT: f32 = 0.414;
const SINE_FOLD: f32 = 2.48;
const SINE_GROWTH: f32 = 1.453;

fn curve(c: &[f32; 4], x: f32) -> f32 {
    let [w, m, g, b] = *c;
    w * x + m * ((g * x + b).tanh() - b.tanh())
}

fn blended(curves: &Curves, drive: f32, x: f32) -> f32 {
    let at = drive.clamp(0.0, 1.0) * 8.0;
    let k = (at.floor() as usize).min(7);
    let f = at - k as f32;
    let a = curve(&curves[k], x);
    if f <= 0.0 { a } else { a + (curve(&curves[k + 1], x) - a) * f }
}

/// The measured curves: for each table type, 17 drives from 0 to 1, each [`POINTS`] values of the
/// sound in from -[`REACH`] to [`REACH`], as i16 of 1/8192, little-endian.
static SHAPERS: &[u8] = include_bytes!("shapers.bin");
const DRIVES: usize = 17;
const POINTS: usize = 577;
const REACH: f32 = 1.44;

fn shaper_point(table: usize, drive: usize, point: usize) -> f32 {
    let at = 2 * ((table * DRIVES + drive) * POINTS + point);
    f32::from(i16::from_le_bytes([SHAPERS[at], SHAPERS[at + 1]])) / 8192.0
}

/// A table type's curve at `x`, between the drives and points either side in a line; past the
/// reach it holds the ends.
fn read_shaper(table: usize, drive: f32, x: f32) -> f32 {
    let at = drive.clamp(0.0, 1.0) * (DRIVES - 1) as f32;
    let d = (at.floor() as usize).min(DRIVES - 2);
    let fd = at - d as f32;
    let place = ((x.clamp(-REACH, REACH) + REACH) / (2.0 * REACH)) * (POINTS - 1) as f32;
    let p = (place.floor() as usize).min(POINTS - 2);
    let fp = place - p as f32;
    let row = |d: usize| {
        let a = shaper_point(table, d, p);
        a + (shaper_point(table, d, p + 1) - a) * fp
    };
    let a = row(d);
    a + (row(d + 1) - a) * fd
}

/// What one side of a distortion keeps from sample to sample, for the types that hold a state.
#[derive(Clone, Copy, Debug)]
pub struct Distorter {
    rate: f32,
    /// Selfsync's sign, and the sound before.
    sign: f32,
    last: f32,
    /// Degrade's count towards its next sample, and the sample held.
    count: f32,
    held: f32,
    /// NoiseRM's level of the sound, its square followed.
    level: f32,
    seed: u32,
    /// Scream's place and speed.
    place: f32,
    speed: f32,
}

impl Distorter {
    /// Degrade's rate at no drive, and the octaves it falls over all of it.
    const DEGRADE_RATE: f32 = 35_300.0;
    const DEGRADE_OCTAVES: f32 = 4.55;
    const NOISE: f32 = 0.34;
    const NOISE_RM: f32 = 0.53;
    /// Seconds NoiseRM's level follows the sound's square over.
    const LEVEL_SECONDS: f32 = 0.05;

    /// Scream's spring at half drive, how fast it stiffens with the drive and where it stops,
    /// the sound's reach where the spring is stiffest, and its clip.
    const SCREAM_PULL: f32 = 0.6;
    const SCREAM_RISE: f32 = 11.09;
    const SCREAM_MOST: f32 = 3.5;
    const SCREAM_EDGE: f32 = 0.45;
    const SCREAM_CLIP: f32 = 0.42;
    const SCREAM_SLEW: f32 = 0.0012;

    /// Scream's top speed past the drive cubed: all of it to 0.44 of the drive, 0.3 of it from
    /// 0.75 (work/electra scr4.py).
    fn scream_speed(d: f32) -> f32 {
        const AT: [(f32, f32); 4] = [(0.4375, 1.0), (0.5, 0.7), (0.625, 0.5), (0.75, 0.3)];
        if d <= AT[0].0 {
            return AT[0].1;
        }
        for w in AT.windows(2) {
            if d <= w[1].0 {
                return w[0].1 + (w[1].1 - w[0].1) * (d - w[0].0) / (w[1].0 - w[0].0);
            }
        }
        AT[3].1
    }

    pub fn new(rate: f64, seed: u32) -> Self {
        Self {
            rate: rate as f32,
            sign: 1.0,
            last: 0.0,
            count: 0.0,
            held: 0.0,
            level: 0.0,
            seed: seed | 1,
            place: 0.0,
            speed: 0.0,
        }
    }

    /// Where a note begins.
    pub fn reset(&mut self) {
        self.sign = 1.0;
        self.last = 0.0;
        self.count = 0.0;
        self.held = 0.0;
        self.level = 0.0;
        self.place = 0.0;
        self.speed = 0.0;
    }

    /// A noise of power 1, four draws summed, as Electra's is near a bell's shape.
    fn noise(&mut self) -> f32 {
        let mut sum = 0.0;
        for _ in 0..4 {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 17;
            self.seed ^= self.seed << 5;
            sum += self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
        }
        sum * (3.0f32 / 4.0).sqrt()
    }

    /// The sound `x` through the type at `drive`.
    pub fn next(&mut self, kind: Kind, drive: f32, x: f32) -> f32 {
        if !x.is_finite() {
            return 0.0;
        }
        let d = drive.clamp(0.0, 1.0);
        match kind {
            Kind::Selfsync => {
                if self.last < 0.0 && x >= 0.0 {
                    self.sign = -self.sign;
                }
                self.last = x;
                x * ((1.0 - d) + d * self.sign)
            }
            Kind::Degrade => {
                let step = self.rate / (Self::DEGRADE_RATE * libm::exp2f(-Self::DEGRADE_OCTAVES * d));
                self.count += 1.0;
                if step <= 1.0 || self.count >= step {
                    self.count = if step <= 1.0 { 0.0 } else { self.count - step };
                    self.held = x;
                }
                self.held
            }
            Kind::Noise => x + Self::NOISE * d * d * self.noise(),
            Kind::Scream => {
                // A place pulled towards the sound by a spring stiffer near the edges, its speed
                // held to the drive cubed, the place moved by the speed before the pull: it rings,
                // as Electra's does, faster and smaller the louder the sound.
                // With no drive it leaves the sound alone; with a little, it slews at 0.0012.
                if d <= 0.0 {
                    self.place = x;
                    self.speed = 0.0;
                    return x;
                }
                let r = 48_000.0 / self.rate;
                let most = (d * d * d * Self::scream_speed(d)).max(Self::SCREAM_SLEW) * r;
                let pull = (Self::SCREAM_PULL * libm::expf(Self::SCREAM_RISE * (d - 0.5))).min(Self::SCREAM_MOST) * r * r;
                let edge = (1.0 - x.abs() / Self::SCREAM_EDGE).max(0.02);
                let next = (self.place + self.speed).clamp(-Self::SCREAM_CLIP, Self::SCREAM_CLIP);
                self.speed = (self.speed + pull / (edge * edge) * (x - self.place)).clamp(-most, most);
                self.place = next;
                self.place
            }
            Kind::NoiseRm => {
                let k = 1.0 - libm::expf(-1.0 / (Self::LEVEL_SECONDS * self.rate));
                self.level += (x * x - self.level) * k;
                x + Self::NOISE_RM * d * self.level.max(0.0).sqrt() * self.noise()
            }
            _ => match kind.table() {
                Some(table) => read_shaper(table, drive, x),
                None => shape(kind, drive, x),
            },
        }
    }
}

/// The sound `x` through the type at `drive`, 0 to 1, for the types with no state; those with
/// one pass it as it is here (see [`Distorter`]).
pub fn shape(kind: Kind, drive: f32, x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    match kind {
        Kind::Off => x,
        // Tube's and Asym's curves come out 2 dB and 1 dB under Electra's level: made up, from
        // the first eighth of the drive.
        Kind::Tube => blended(&TUBE, drive, x) * (1.0 + 0.26 * (8.0 * drive).clamp(0.0, 1.0)),
        Kind::Soft => blended(&SOFT, drive, x),
        Kind::Fuzz => blended(&FUZZ, drive, x),
        Kind::Asym => blended(&ASYM, drive, x) * (1.0 + 0.12 * (8.0 * drive).clamp(0.0, 1.0)),
        Kind::Crush => {
            if drive <= 0.05 {
                return x;
            }
            let step = 0.55 * (4.2 * (drive.min(1.0) - 1.0)).exp();
            step * ((x / step).floor() + 0.5)
        }
        Kind::ShapeSine => {
            let g = SINE_FOLD * libm::powf(SINE_GROWTH, 8.0 * drive.clamp(0.0, 1.0));
            SINE_HEIGHT * libm::sinf(g * x)
        }
        _ => match kind.table() {
            Some(table) => read_shaper(table, drive, x),
            None => x,
        },
    }
}

/// Electra's DC blocker after the distortion, there whatever the type: a one-pole high pass whose
/// time constant is 533 samples at 48 kHz, 14.3 Hz, measured as the droop of a square through it
/// with and without a distortion (work/electra dc2.py). It takes away the offset Tube's
/// and Asym's lopsided curves make, which is how a square passes Asym at full drive at the level
/// it went in, as in Electra.
#[derive(Clone, Copy, Debug)]
pub struct DcBlock {
    pole: f32,
    was_in: f32,
    was_out: f32,
}

impl DcBlock {
    pub const SECONDS: f64 = 533.0 / 48_000.0;

    pub fn new(rate: f64) -> Self {
        Self { pole: (-1.0 / (Self::SECONDS * rate)).exp() as f32, was_in: 0.0, was_out: 0.0 }
    }

    pub fn reset(&mut self) {
        self.was_in = 0.0;
        self.was_out = 0.0;
    }

    pub fn next(&mut self, x: f32) -> f32 {
        let y = x - self.was_in + self.pole * self.was_out;
        self.was_in = x;
        self.was_out = if y.is_finite() { y } else { 0.0 };
        self.was_out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dc_blocker_droops_a_held_level_as_electras() {
        // A held 1 falls to 1/e in 533 samples at 48 kHz.
        let mut d = DcBlock::new(48_000.0);
        let y: Vec<f32> = (0..1000).map(|_| d.next(1.0)).collect();
        assert!((y[533] - (-1.0f32).exp()).abs() < 0.01, "{}", y[533]);
    }

    #[test]
    fn with_no_drive_the_clippers_leave_the_sound_alone_and_with_it_they_clip() {
        for kind in [Kind::Tube, Kind::Soft, Kind::Fuzz, Kind::Asym, Kind::Crush] {
            for x in [-0.9, -0.2, 0.0, 0.3, 1.1] {
                assert!((shape(kind, 0.0, x) - x).abs() < 1e-6, "{kind:?} at {x}");
            }
            // Driven hard, a loud sound comes out quieter than it went in; Crush only steps it.
            if kind != Kind::Crush {
                assert!(shape(kind, 1.0, 1.2).abs() < 1.0, "{kind:?}");
            }
        }
        // Fitted at full drive: Soft holds under half at 1.2 in, Fuzz 0.117.
        assert!((shape(Kind::Soft, 1.0, 1.2) - 0.47).abs() < 0.05);
        assert!((shape(Kind::Fuzz, 1.0, 1.2) - 0.117).abs() < 0.01);
    }

    #[test]
    fn the_measured_shapers_leave_the_sound_alone_with_no_drive() {
        for kind in [Kind::ShapeAsym, Kind::ShapePulse, Kind::ShapeWarp, Kind::ShapeHalf, Kind::ShapeZap, Kind::ShapeSym] {
            for x in [-0.9f32, -0.2, 0.0, 0.3, 1.1] {
                assert!((shape(kind, 0.0, x) - x).abs() < 0.02, "{kind:?} at {x}: {}", shape(kind, 0.0, x));
            }
        }
        // Tri folds back past 0.4 even with no drive; Warp at half drive is all but a square.
        assert!(shape(Kind::ShapeTri, 0.0, 0.6) < 0.3);
        assert!((shape(Kind::ShapeWarp, 0.5, -0.8) - 0.43).abs() < 0.05);
        assert!((shape(Kind::ShapeWarp, 0.5, 0.8) + 0.42).abs() < 0.05);
    }

    #[test]
    fn selfsync_turns_the_sign_at_each_rising_zero() {
        let mut d = Distorter::new(48_000.0, 1);
        let wave: Vec<f32> = (0..400).map(|n| libm::sinf(n as f32 * core::f32::consts::TAU / 100.0 + 0.1)).collect();
        let out: Vec<f32> = wave.iter().map(|&x| d.next(Kind::Selfsync, 1.0, x)).collect();
        // The first cycle as it was, the second turned over, the third as it was.
        assert!((out[20] - wave[20]).abs() < 1e-6);
        assert!((out[120] + wave[120]).abs() < 1e-6);
        assert!((out[220] - wave[220]).abs() < 1e-6);
        // At half drive the turned cycle is gone: (1 - 0.5) - 0.5.
        let mut d = Distorter::new(48_000.0, 1);
        let half: Vec<f32> = wave.iter().map(|&x| d.next(Kind::Selfsync, 0.5, x)).collect();
        assert!(half[120].abs() < 1e-6);
    }

    #[test]
    fn degrade_holds_the_sound_at_its_rate() {
        let mut d = Distorter::new(48_000.0, 1);
        let out: Vec<f32> = (0..960).map(|n| d.next(Kind::Degrade, 1.0, n as f32)).collect();
        // 1.5 kHz at full drive: a new value every 32 samples or so.
        let changes = out.windows(2).filter(|w| w[0] != w[1]).count();
        assert!((28..=32).contains(&changes), "{changes}");
        // With no drive, still 35.3 kHz: 1471 new values in 2000 samples.
        let mut d = Distorter::new(48_000.0, 1);
        let out: Vec<f32> = (0..2000).map(|n| d.next(Kind::Degrade, 0.0, n as f32)).collect();
        let changes = out.windows(2).filter(|w| w[0] != w[1]).count();
        assert!((1465..=1475).contains(&changes), "{changes}");
    }

    #[test]
    fn the_noises_are_as_loud_as_electras() {
        let mut d = Distorter::new(48_000.0, 3);
        let n = 200_000;
        let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
        let noise: Vec<f32> = (0..n).map(|_| d.next(Kind::Noise, 1.0, 0.0)).collect();
        assert!((rms(&noise) - 0.34).abs() < 0.01, "{}", rms(&noise));
        // NoiseRM, silent on silence, and with a sound of level 0.25 at half drive, 0.066.
        assert!((0..1000).all(|_| d.next(Kind::NoiseRm, 1.0, 0.0) == 0.0));
        let sine: Vec<f32> = (0..n).map(|k| 0.25 * 2f32.sqrt() * libm::sinf(k as f32 * 0.01)).collect();
        let added: Vec<f32> = sine.iter().map(|&x| d.next(Kind::NoiseRm, 0.5, x) - x).collect();
        assert!((rms(&added[10_000..]) - 0.066).abs() < 0.006, "{}", rms(&added[10_000..]));
    }

    #[test]
    fn scream_rings_round_a_slow_sound() {
        // At 0.44 of the drive Electra rings round a slow sine near its zero at about 3.5 kHz,
        // some 0.16 loud, and sits still at its clip where the sine is loudest.
        let mut d = Distorter::new(48_000.0, 1);
        let wave: Vec<f32> = (0..48_000).map(|n| 0.46 * libm::sinf(n as f32 * core::f32::consts::TAU * 32.7 / 48_000.0)).collect();
        let out: Vec<f32> = wave.iter().map(|&x| d.next(Kind::Scream, 0.4375, x)).collect();
        let near: Vec<usize> = (1000..48_000).filter(|&n| wave[n].abs() < 0.05).collect();
        let rms = (near.iter().map(|&n| (out[n] - wave[n]).powi(2)).sum::<f32>() / near.len() as f32).sqrt();
        assert!((0.1..0.22).contains(&rms), "{rms}");
        let crossings = near.windows(2).filter(|w| w[1] == w[0] + 1 && out[w[0]] - wave[w[0]] < 0.0 && out[w[1]] - wave[w[1]] >= 0.0).count();
        let seconds = near.len() as f32 / 48_000.0;
        let hz = crossings as f32 / seconds;
        assert!((2500.0..5000.0).contains(&hz), "{hz}");
        assert!(out.iter().all(|y| y.abs() <= 0.42 + 1e-6));
    }

    #[test]
    fn shape_sine_folds_as_electras_does() {
        // Measured: a gain for quiet sounds of 1.41 at an eighth of the drive and 20.5 at all of
        // it, and nothing past 0.414.
        assert!((shape(Kind::ShapeSine, 0.125, 0.001) / 0.001 - 1.48).abs() < 0.05);
        assert!((shape(Kind::ShapeSine, 1.0, 0.001) / 0.001 - 20.5).abs() < 0.5);
        assert!((0..200).all(|i| shape(Kind::ShapeSine, 0.7, i as f32 / 100.0 - 1.0).abs() <= 0.4141));
    }
}
