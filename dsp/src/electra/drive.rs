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
        }
    }

    pub const ALL: [Kind; 7] = [Kind::Off, Kind::Tube, Kind::Soft, Kind::Fuzz, Kind::Asym, Kind::Crush, Kind::ShapeSine];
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

/// The sound `x` through the type at `drive`, 0 to 1.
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
    }
}

/// Electra's DC blocker after the distortion, there whatever the type: a one-pole high pass whose
/// time constant is 533 samples at 48 kHz, 14.3 Hz, measured as the droop of a square through it
/// with and without a distortion (E:/pypy/electra-work/dc2.py). It takes away the offset Tube's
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
    fn shape_sine_folds_as_electras_does() {
        // Measured: a gain for quiet sounds of 1.41 at an eighth of the drive and 20.5 at all of
        // it, and nothing past 0.414.
        assert!((shape(Kind::ShapeSine, 0.125, 0.001) / 0.001 - 1.48).abs() < 0.05);
        assert!((shape(Kind::ShapeSine, 1.0, 0.001) / 0.001 - 20.5).abs() < 0.5);
        assert!((0..200).all(|i| shape(Kind::ShapeSine, 0.7, i as f32 / 100.0 - 1.0).abs() <= 0.4141));
    }
}
