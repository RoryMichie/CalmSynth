//! Electra X's filter types that are not a low, band, or high pass, each measured from white noise
//! through it at nine cutoffs and five resonances (work/electra fl*.py), and found to be:
//!
//! - EQ LoSh and EQ HiSh: an RBJ low or high shelf of 24 r dB at Q 0.7 + 0.1 r, and the whole
//!   -12 r dB: a tilt about the corner.
//! - EQ Wide: two RBJ peaking sections alike, at Q 0.85 to 0.09 by the resonance (WIDE_Q), their
//!   gain, the whole's level, and the corner's share of EQ_CORNERS from WIDE by the cutoff and
//!   resonance: a bell that becomes a steep band pass. At full resonance and middle cutoffs its
//!   top is sharper than two sections make, by up to 4 dB.
//! - EQ Peak: an RBJ peaking section of 39.5 r dB at Q 3.7 - 2.1 r, and the whole -13.5 r^2 dB.
//! - EQ Notch: an RBJ peaking section of -25 dB at Q 12 e^(-3.95 r), and the whole +2.3 dB.
//!   Both at EQ_CORNERS by the cutoff.
//! - Phaser: half the sound and half of it through N first-order all passes at PHASER_CORNERS,
//!   N = 2 + 2 ceil(6 r - 1), 2 to 12: notches at the corner times tan((2k + 1) 90 / N degrees).
//! - Comb+ and Comb-: w = x + b w[n - D], y = g (w + w[n - D]), D = 1.13 + 320 (1 - cut)^2
//!   samples, b and g by the resonance (COMB). The two measure alike; Comb- is turned over.
//! - Vocals: 0.595 of the sound with two formants, band passes of gain 3.59 at Q 6.65 and 4.17 at
//!   Q 8.6,
//!   at VOWELS by the cutoff, both raised by 2^(1.22 r).
//!
//! - Aliaser: a sample and hold at 150 times 400 to the cutoff Hz, times the rate over 3 kHz
//!   below it; from the rate of sampling on, the sound passes as it is. The resonance does
//!   nothing.
//! - Ringmod: the sound times a sine at 24.8 times 400 to the cutoff Hz (9.92 kHz at the
//!   top), crossfaded with the sound by the resonance.
//!
//! - BP Boobs: a band pass of Q at F / k and a biquad of the same Q at F k whose zeros, of Q Qz,
//!   sit at F, so that two peaks part about a notch at F as the resonance rises:
//!   H = g (s w1 / Q) (s^2 + s w / Qz + w^2) / ((s^2 + s w1 / Q + w1^2)(s^2 + s w2 / Q + w2^2)),
//!   F at BOOBS_CORNERS by the cutoff, k = 2^(e r), and g, Q, Qz, and e from BOOBS by the
//!   resonance. At no resonance the zeros cancel the upper poles and it is one band pass.
//!   Electra's peaks are sharper than two sections make: these are fitted to its peaks, within
//!   about 1 dB, and its skirts and notch come out within 2 to 4 dB while both peaks are under
//!   20 kHz.
//!
//! - FractalL and FractalF: calmsynth_dsp::electra::fractal.
//! - LP FM: a two-pole low pass with no zeros at 0.73 times 50 Hz times 400 to the cutoff, its
//!   Q fitted by the resonance (LP_FM_Q), its level 1 - r / 2; from 0.765 it rings on, a sine at
//!   its corner, as loud at any cutoff (LP_FM_RING).
//! - LP Shape: the same at 1.008 times the cutoff's Hz (LP_SHAPE_Q); from 0.24 it rings at about
//!   -18 dBFS, and it and its ring fall a little under the cutoff as the resonance rises
//!   (LP_SHAPE_RING, LP_SHAPE_PITCH).
//! - Vocals 2: 0.65 of the sound through a one-pole low pass near the first formant, the first
//!   formant taken away, a band pass of gain about -6 at Q 9 to 13, and the second added, gain
//!   about 2.7 at Q 4.4 to 5.8, from VOCALS_2 by the cutoff, all raised by 2^(1.22 r).
//! - M Shape: a high pass and a low pass of Q 2.6, at 50 Hz times 400 to the cutoff less and
//!   more half the resonance, a little sharper at the top (M_SHAPE_SHARP), and the whole 0.72: a
//!   peak of 14 dB at no resonance that opens into a band as it rises. Within about 2 dB where
//!   the high pass is under 2 kHz; above, Electra's high pass lets through a floor of 20 to 40 dB
//!   down that these do not.
//!
//! - FractalL 4: a one-pole low pass and a peaking section, their corners shares of 50 Hz times
//!   400 to the cutoff, and a level, by the cutoff and resonance from FRACTAL_4: the peak rises
//!   from nothing at no resonance to 15 to 30 dB, three to four times the cutoff at low ones.
//! - Vocal AM: a two-pole low pass and two peaking sections, the same shares of the cutoff at any
//!   cutoff, by the resonance from VOCAL_AM: two formants at about 1.5 and 2.3 times the cutoff
//!   that rise and part as the resonance rises.
//! - LP AM: two two-pole low passes, their corners shares of the cutoff and their Q by the
//!   resonance from LP_AM: at high resonance a peak split about the cutoff. Electra's resonance
//!   also rings a third harmonic, about 3.2 times the cutoff, that these leave out.
//!
//! Each holds to within the noise of the measurement (about 1.2 dB), Vocal AM's sharper peaks
//! within 2 to 3.5 dB at full resonance, LP AM's within about 5. r is the resonance, 0 to 1.
//!
//! Tested below and in testing/tests/electra.rs.

use super::fractal::Fractal;

/// The types here: Electra's index for each and its name.
/// New types go at the end: a patch saves the type by its place.
pub const SPECIAL: &[(usize, &str)] = &[
    (20, "EQ Peak"),
    (21, "EQ Notch"),
    (23, "Phaser"),
    (24, "Comb+"),
    (25, "Comb-"),
    (26, "Vocals"),
    (27, "Aliaser"),
    (28, "Ringmod"),
    (17, "EQ LoSh"),
    (18, "EQ HiSh"),
    (19, "EQ Wide"),
    (44, "BP Boobs"),
    // Made by calmsynth_dsp::electra::string, which the filter module runs for it.
    (47, "Phys Str"),
    (48, "Phys Flu"),
    // Made by calmsynth_dsp::electra::fractal: Electra calls the first three FractalL.
    (34, "FractalL"),
    (35, "FractalL 2"),
    (36, "FractalL 3"),
    (38, "FractalF"),
    (45, "M Shape"),
    (41, "Vocals 2"),
    (31, "LP FM"),
    (32, "LP Shape"),
    (37, "FractalL 4"),
    (42, "Vocal AM"),
    (43, "LP AM"),
];

/// BP Boobs's centre by the cutoff at 0, 1/8, ... 1, in Hz.
const BOOBS_CORNERS: [f32; 9] = [53.0, 105.0, 223.0, 480.0, 1020.0, 2162.0, 4359.0, 9300.0, 19900.0];
/// BP Boobs's g, Q, Qz, and e by the resonance at 0, 1/2, and 1 (fitted).
const BOOBS: [(f32, f32, f32, f32); 3] = [(6.3, 2.29, 2.29, 4.28), (81.6, 2.30, 400.0, 4.51), (1980.0, 1.56, 30.0, 4.6)];

/// A table's value at `x`, evenly between its points (x, value), which run up in x; past its
/// ends, its ends'.
fn between(points: &[(f32, f32)], x: f32) -> f32 {
    let at = points.iter().position(|&(p, _)| p >= x).unwrap_or(points.len());
    if at == 0 {
        points[0].1
    } else if at == points.len() {
        points[at - 1].1
    } else {
        let ((x0, y0), (x1, y1)) = (points[at - 1], points[at]);
        y0 + (y1 - y0) * (x - x0) / (x1 - x0)
    }
}

/// LP FM's and LP Shape's Q by the resonance, fitted to Electra's impulse responses
/// (work/electra fit32.py).
const LP_FM_Q: [(f32, f32); 5] = [(0.0, 1.0), (0.25, 1.48), (0.5, 2.75), (0.75, 8.1), (1.0, 26.0)];
const LP_SHAPE_Q: [(f32, f32); 5] = [(0.0, 0.62), (0.1, 1.11), (0.2, 3.64), (0.5, 8.4), (1.0, 20.7)];
/// LP FM's ring, rms at Electra's output by the resonance: a sine at its corner from 0.765 up,
/// as loud at any cutoff (work/electra ring2.py).
const LP_FM_RING: [(f32, f32); 6] = [(0.765, 0.0), (0.8, 0.0160), (0.85, 0.0355), (0.9, 0.0575), (0.95, 0.0851), (1.0, 0.1122)];
/// LP Shape's ring, rms by the resonance, from 0.24 up, and its pitch as a share of the cutoff
/// (ring2.py, ring3.py).
const LP_SHAPE_RING: [(f32, f32); 6] = [(0.235, 0.0), (0.25, 0.0437), (0.3, 0.116), (0.35, 0.126), (0.6, 0.117), (1.0, 0.111)];
const LP_SHAPE_PITCH: [(f32, f32); 11] = [
    (0.25, 1.006), (0.3, 1.0), (0.35, 0.99), (0.4, 0.975), (0.45, 0.957), (0.5, 0.939),
    (0.6, 0.905), (0.7, 0.877), (0.8, 0.857), (0.9, 0.845), (1.0, 0.841),
];
/// LP Shape's level by the resonance (fit32.py).
const LP_SHAPE_LEVEL: [(f32, f32); 5] = [(0.0, 1.0), (0.1, 0.94), (0.2, 0.89), (0.5, 0.67), (1.0, 0.56)];

/// Vocals 2 by the cutoff at 0, 1/8, ... 1, at no resonance: the sound's share through the
/// one-pole low pass and its corner in Hz; the first formant's gain, Hz, and Q; the second's (a
/// band pass whose peak is 1 times the gain). The resonance raises every frequency by
/// 2^(1.22 r). Fitted to its impulse responses within 0.9 dB (work/electra fit41.py).
#[rustfmt::skip]
const VOCALS_2: [(f32, f32, f32, f32, f32, f32, f32, f32); 9] = [
    (0.661, 320.7, -6.005, 260.7, 11.29, 2.970, 845.3, 5.76),
    (0.654, 418.0, -5.790, 389.1, 10.75, 2.744, 977.0, 5.37),
    (0.649, 527.3, -5.349, 514.3, 9.51, 2.505, 1123.3, 4.89),
    (0.646, 608.5, -5.245, 610.7, 9.17, 2.403, 1284.2, 4.65),
    (0.646, 683.9, -5.480, 650.4, 9.79, 2.535, 1449.4, 4.99),
    (0.647, 711.5, -5.868, 618.0, 10.85, 2.776, 1623.6, 5.48),
    (0.651, 671.7, -6.177, 523.4, 11.75, 2.955, 1816.4, 5.62),
    (0.658, 495.6, -6.328, 394.9, 12.27, 2.972, 2042.5, 5.14),
    (0.667, 304.3, -6.486, 264.6, 12.61, 2.895, 2319.3, 4.58),
];

/// M Shape's high and low passes' Q, its level, and the highest corner it has (fitted to its
/// impulse responses, work/electra fit45c.py).
const M_SHAPE_Q: f32 = 2.6;
const M_SHAPE_LEVEL: f32 = 0.72;
const M_SHAPE_TOP: f32 = 19_500.0;
/// How much sharper than 50 Hz times 400 to its control M Shape's corners are, by the corner in
/// Hz at 300, 1000, 2400, 5300, and 11600 Hz.
const M_SHAPE_SHARP: [(f32, f32); 5] = [(300.0, 1.0), (1000.0, 1.04), (2400.0, 1.12), (5300.0, 1.18), (11600.0, 1.23)];

/// M Shape's corners, its high pass's and its low pass's, in Hz: 50 Hz times 400 to the cutoff
/// less and more half the resonance, sharpened by M_SHAPE_SHARP.
fn m_shape(cut: f32, r: f32) -> (f32, f32) {
    let sharp = |hz: f32| {
        let at = M_SHAPE_SHARP.iter().position(|&(f, _)| f >= hz).unwrap_or(M_SHAPE_SHARP.len());
        let k = if at == 0 {
            1.0
        } else if at == M_SHAPE_SHARP.len() {
            M_SHAPE_SHARP[at - 1].1
        } else {
            let ((f0, k0), (f1, k1)) = (M_SHAPE_SHARP[at - 1], M_SHAPE_SHARP[at]);
            let t = libm::logf(hz / f0) / libm::logf(f1 / f0);
            libm::expf(libm::logf(k0) * (1.0 - t) + libm::logf(k1) * t)
        };
        hz * k
    };
    (sharp(50.0 * libm::powf(400.0, cut - 0.5 * r)), sharp(50.0 * libm::powf(400.0, cut + 0.5 * r)))
}

/// The place in [`SPECIAL`] of Electra's type `index`, where it is made here.
pub fn special(index: usize) -> Option<usize> {
    SPECIAL.iter().position(|&(i, _)| i == index)
}

/// The EQ types' corner by the cutoff at 0, 1/8, ... 1, in Hz.
const EQ_CORNERS: [f32; 9] = [49.0, 103.0, 228.0, 478.0, 1009.0, 2125.0, 4496.0, 9490.0, 19361.0];
/// EQ Wide's Q by the resonance at 0, 1/4, ... 1.
const WIDE_Q: [f32; 5] = [0.85, 0.85, 0.53, 0.25, 0.09];
/// EQ Wide's sections' gain in dB, the whole's level in dB, and the corner as a share of
/// EQ_CORNERS, by the cutoff at 0, 1/8, ... 1 and the resonance at 1/4, 1/2, 3/4, 1 (fitted;
/// none of them at no resonance).
const WIDE: [[(f32, f32, f32); 4]; 9] = [
    [(2.6, -1.3, 1.04), (10.8, -14.5, 1.02), (24.6, -39.0, 1.03), (43.5, -73.5, 1.07)],
    [(2.7, -1.3, 1.07), (11.2, -14.5, 1.01), (24.5, -39.0, 1.04), (41.7, -71.0, 1.03)],
    [(2.9, -1.3, 1.00), (10.9, -14.5, 0.99), (24.4, -38.8, 1.00), (37.4, -64.8, 0.89)],
    [(2.9, -1.3, 1.03), (10.8, -14.5, 1.01), (23.8, -38.0, 1.00), (32.3, -56.8, 0.80)],
    [(2.8, -1.3, 0.97), (10.8, -14.3, 1.00), (22.4, -36.0, 0.98), (33.1, -58.2, 0.93)],
    [(2.8, -1.2, 1.00), (10.5, -13.8, 1.00), (20.1, -32.2, 0.99), (35.9, -62.0, 1.04)],
    [(2.8, -1.0, 1.02), (9.7, -12.4, 1.03), (20.2, -31.7, 1.07), (36.5, -62.3, 1.08)],
    [(2.8, -0.7, 1.04), (10.2, -12.1, 1.06), (22.0, -33.2, 1.07), (37.1, -61.7, 1.09)],
    [(2.5, -1.0, 0.86), (9.9, -13.6, 0.84), (22.2, -36.0, 0.82), (35.9, -61.1, 0.87)],
];

/// EQ Wide's gain, level, and corner share at a cutoff and resonance, going between the table's.
fn wide(cut: f32, r: f32) -> (f32, f32, f32) {
    let v = cut.clamp(0.0, 1.0) * 8.0;
    let i = (v as usize).min(7);
    let f = v - i as f32;
    let at = |row: &[(f32, f32, f32); 4]| {
        let w = r.clamp(0.0, 1.0) * 4.0;
        let j = (w as usize).min(3);
        let g = w - j as f32;
        let below = if j == 0 { (0.0, 0.0, row[0].2) } else { row[j - 1] };
        let above = row[j];
        (below.0 + (above.0 - below.0) * g, below.1 + (above.1 - below.1) * g, below.2 + (above.2 - below.2) * g)
    };
    let (a, b) = (at(&WIDE[i]), at(&WIDE[i + 1]));
    (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f, a.2 + (b.2 - a.2) * f)
}

/// The phaser's corner by the cutoff at 0, 1/16, ... 1, in Hz.
const PHASER_CORNERS: [f32; 17] = [
    52.7, 76.2, 117.2, 164.1, 240.2, 345.7, 509.8, 744.1, 1095.7, 1611.3, 2384.8, 3562.5, 5337.9, 8214.8, 12556.6,
    19716.8, 22248.0,
];
/// The combs' feedback and gain by the resonance at 0, 1/4, ... 1.
const COMB: [(f32, f32); 5] = [(0.0, 0.499), (0.344, 0.471), (0.581, 0.396), (0.718, 0.289), (0.760, 0.189)];
/// The vowels' two formants by the cutoff at 0, 1/8, ... 1, in Hz, at no resonance.
const VOWELS: [(f32, f32); 9] = [
    (273.2, 827.8),
    (413.2, 934.2),
    (561.2, 1049.0),
    (660.5, 1173.9),
    (698.7, 1345.0),
    (650.2, 1548.9),
    (548.6, 1784.2),
    (405.4, 2034.7),
    (269.5, 2291.3),
];

/// FractalL 4 (37): its level in dB, one-pole low pass and peak as shares of 50 Hz times 400 to
/// the cutoff, and the peak's gain in dB and Q, by the cutoff at 0, 1/8, ... 1 and the resonance
/// at 0, 1/4, ... 1 (work/electra flfit2.py).
#[rustfmt::skip]
const FRACTAL_4: [[[f32; 5]; 5]; 9] = [
    [[0.017, 0.489, 6.000, -0.273, 0.300], [-12.000, 1.642, 2.856, 29.108, 0.300], [-7.086, 0.931, 5.245, 32.000, 0.300], [-8.967, 1.498, 6.000, 32.000, 0.300], [-10.006, 2.138, 6.000, 32.000, 0.300]],
    [[0.346, 0.473, 6.000, -0.369, 0.300], [-12.000, 1.700, 2.197, 26.193, 0.318], [-12.000, 1.701, 3.429, 31.346, 0.300], [-12.000, 2.082, 4.359, 32.000, 0.300], [-12.000, 2.574, 4.965, 32.000, 0.300]],
    [[-0.177, 0.508, 6.000, -0.326, 0.300], [-7.470, 1.054, 1.894, 21.929, 0.359], [-9.508, 1.435, 2.685, 26.238, 0.312], [-9.972, 1.759, 3.328, 27.790, 0.306], [-8.647, 1.984, 3.966, 27.452, 0.341]],
    [[-0.201, 0.524, 5.741, -0.528, 0.300], [-3.107, 0.690, 1.615, 18.873, 0.479], [-4.086, 0.912, 2.334, 21.976, 0.433], [-3.700, 1.167, 2.880, 22.420, 0.464], [-3.657, 1.454, 3.270, 22.870, 0.489]],
    [[-0.305, 0.544, 4.223, -0.671, 0.300], [-1.438, 0.619, 1.334, 16.225, 0.622], [-1.672, 0.841, 1.882, 18.530, 0.609], [-1.608, 1.136, 2.294, 18.988, 0.656], [-1.516, 1.449, 2.633, 19.084, 0.698]],
    [[0.095, 0.486, 6.000, 0.540, 2.113], [-0.126, 0.598, 1.081, 12.971, 0.738], [-0.423, 0.875, 1.538, 14.960, 0.799], [-0.297, 1.160, 1.838, 15.754, 0.850], [-0.260, 1.493, 2.096, 16.070, 0.904]],
    [[0.081, 0.492, 5.467, 0.714, 0.300], [0.063, 0.658, 0.883, 10.090, 0.802], [-0.032, 0.912, 1.233, 12.528, 0.885], [-0.178, 1.095, 1.516, 14.002, 0.865], [-0.282, 1.311, 1.722, 14.906, 0.861]],
    [[-0.049, 0.563, 1.609, 0.381, 0.967], [0.011, 0.748, 0.725, 7.710, 0.716], [0.007, 1.123, 0.992, 9.927, 0.865], [-0.024, 1.485, 1.205, 11.115, 0.886], [-0.112, 3.000, 1.326, 11.065, 0.897]],
    [[0.003, 0.875, 3.091, -3.000, 0.646], [0.026, 3.000, 0.557, 4.737, 0.665], [0.079, 3.000, 0.814, 7.322, 0.759], [0.004, 3.000, 0.970, 9.619, 0.769], [-0.070, 0.882, 0.937, 12.818, 0.854]],
];
/// Vocal AM (42): its level in dB, its two-pole low pass's corner as a share of 50 Hz times 400
/// to the cutoff and its Q, and two peaks', each its corner as such a share, gain in dB, and Q,
/// by the resonance at 0, 1/4, ... 1, the same at any cutoff (work/electra flfit2.py).
const VOCAL_AM: [[f32; 9]; 5] = [
    [0.078, 0.415, 0.971, 2.282, -0.262, 0.500, 2.608, 0.454, 0.939],
    [1.725, 0.474, 1.678, 1.497, 4.648, 4.623, 2.312, 12.564, 4.571],
    [1.362, 0.553, 2.517, 1.700, 8.543, 5.526, 2.718, 18.366, 5.085],
    [0.320, 0.643, 4.000, 1.946, 14.513, 7.639, 3.186, 24.772, 6.524],
    [-1.399, 0.741, 4.000, 2.234, 25.926, 14.588, 3.708, 35.482, 11.749],
];

/// FractalL 4's numbers at a cutoff and resonance, going evenly between the table's.
fn fractal_4(cut: f32, r: f32) -> [f32; 5] {
    let v = cut.clamp(0.0, 1.0) * 8.0;
    let i = (v as usize).min(7);
    let f = v - i as f32;
    let w = r.clamp(0.0, 1.0) * 4.0;
    let j = (w as usize).min(3);
    let g = w - j as f32;
    let mut out = [0.0; 5];
    for (k, o) in out.iter_mut().enumerate() {
        let at = |row: &[[f32; 5]; 5]| row[j][k] + (row[j + 1][k] - row[j][k]) * g;
        *o = at(&FRACTAL_4[i]) + (at(&FRACTAL_4[i + 1]) - at(&FRACTAL_4[i])) * f;
    }
    out
}

/// LP AM (43): its level in dB, and its two low passes', each its corner as a share of 50 Hz times
/// 400 to the cutoff and its Q, by the resonance at 0, 1/4, ... 1 (work/electra flfit3.py).
const LP_AM: [[f32; 5]; 5] = [
    [0.056, 0.760, 0.726, 1.492, 0.812],
    [-0.305, 0.772, 1.640, 1.510, 1.537],
    [-0.743, 0.870, 4.561, 1.312, 3.048],
    [-2.055, 0.881, 8.850, 1.213, 4.900],
    [-3.073, 0.883, 10.515, 1.174, 5.938],
];

/// Vocal AM's numbers at a resonance, going evenly between the table's.
fn vocal_am(r: f32) -> [f32; 9] {
    let w = r.clamp(0.0, 1.0) * 4.0;
    let j = (w as usize).min(3);
    let g = w - j as f32;
    let mut out = [0.0; 9];
    for (k, o) in out.iter_mut().enumerate() {
        *o = VOCAL_AM[j][k] + (VOCAL_AM[j + 1][k] - VOCAL_AM[j][k]) * g;
    }
    out
}

/// The longest comb, in samples, with room to read between.
const COMB_LENGTH: usize = 328;

/// A value from a table over 0 to 1, going between in octaves.
fn octaves(table: &[f32], x: f32) -> f32 {
    let steps = (table.len() - 1) as f32;
    let v = x.clamp(0.0, 1.0) * steps;
    let i = (v as usize).min(table.len() - 2);
    let f = v - i as f32;
    libm::exp2f(libm::log2f(table[i]) * (1.0 - f) + libm::log2f(table[i + 1]) * f)
}

/// A biquad's coefficients, normalised: b0 b1 b2 a1 a2.
#[derive(Clone, Copy, Debug, Default)]
struct Coefficients([f32; 5]);

impl Coefficients {
    fn peaking(rate: f32, hertz: f32, q: f32, db: f32) -> Self {
        let a = libm::powf(10.0, db / 40.0);
        let w = core::f32::consts::TAU * hertz.min(0.45 * rate) / rate;
        let alpha = libm::sinf(w) / (2.0 * q.max(0.05));
        let c = libm::cosf(w);
        let a0 = 1.0 + alpha / a;
        Self([(1.0 + alpha * a) / a0, -2.0 * c / a0, (1.0 - alpha * a) / a0, -2.0 * c / a0, (1.0 - alpha / a) / a0])
    }

    /// An RBJ shelf, low or high.
    fn shelf(rate: f32, hertz: f32, q: f32, db: f32, low: bool) -> Self {
        let a = libm::powf(10.0, db / 40.0);
        let w = core::f32::consts::TAU * hertz.min(0.45 * rate) / rate;
        let alpha = libm::sinf(w) / (2.0 * q.max(0.05));
        let c = libm::cosf(w);
        let s = 2.0 * libm::sqrtf(a) * alpha;
        let (b0, b1, b2, a0, a1, a2) = if low {
            (
                a * ((a + 1.0) - (a - 1.0) * c + s),
                2.0 * a * ((a - 1.0) - (a + 1.0) * c),
                a * ((a + 1.0) - (a - 1.0) * c - s),
                (a + 1.0) + (a - 1.0) * c + s,
                -2.0 * ((a - 1.0) + (a + 1.0) * c),
                (a + 1.0) + (a - 1.0) * c - s,
            )
        } else {
            (
                a * ((a + 1.0) + (a - 1.0) * c + s),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * c),
                a * ((a + 1.0) + (a - 1.0) * c - s),
                (a + 1.0) - (a - 1.0) * c + s,
                2.0 * ((a - 1.0) - (a + 1.0) * c),
                (a + 1.0) - (a - 1.0) * c - s,
            )
        };
        Self([b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0])
    }

    /// The analog (b2 s^2 + b1 s + b0) / (a2 s^2 + a1 s + a0) by the bilinear transform, s at
    /// 2 rate (1 - 1/z) / (1 + 1/z); its frequencies are to be warped already.
    fn analog(rate: f32, b: [f32; 3], a: [f32; 3]) -> Self {
        let k = 2.0 * rate;
        let k2 = k * k;
        let at = |c: [f32; 3]| [c[2] * k2 + c[1] * k + c[0], 2.0 * (c[0] - c[2] * k2), c[2] * k2 - c[1] * k + c[0]];
        let (n, d) = (at(b), at(a));
        Self([n[0] / d[0], n[1] / d[0], n[2] / d[0], d[1] / d[0], d[2] / d[0]])
    }

    /// An RBJ low or high pass.
    fn pass(rate: f32, hertz: f32, q: f32, high: bool) -> Self {
        let w = core::f32::consts::TAU * hertz.min(0.45 * rate) / rate;
        let alpha = libm::sinf(w) / (2.0 * q);
        let c = libm::cosf(w);
        let a0 = 1.0 + alpha;
        let (b0, b1) = if high { ((1.0 + c) / 2.0, -(1.0 + c)) } else { ((1.0 - c) / 2.0, 1.0 - c) };
        Self([b0 / a0, b1 / a0, b0 / a0, -2.0 * c / a0, (1.0 - alpha) / a0])
    }

    /// A one-pole low pass by the bilinear transform, its corner warped.
    fn one_pole(rate: f32, hertz: f32) -> Self {
        let w = 2.0 * rate * libm::tanf(core::f32::consts::PI * hertz.min(0.45 * rate) / rate);
        Self::analog(rate, [w, 0.0, 0.0], [w, 1.0, 0.0])
    }

    /// Passing the sound as it is.
    const THROUGH: Self = Self([1.0, 0.0, 0.0, 0.0, 0.0]);

    /// A two-pole low pass with no zeros, its poles where the analog one's map, its gain 1 at
    /// no frequency: Electra's LP FM and LP Shape, whose tops fall on to the rate's half.
    fn poles(rate: f32, hertz: f32, q: f32) -> Self {
        let w = core::f32::consts::TAU * hertz.min(0.45 * rate) / rate;
        let radius = libm::expf(-w / (2.0 * q));
        let turn = w * libm::sqrtf((1.0 - 1.0 / (4.0 * q * q)).max(0.0));
        let (a1, a2) = (-2.0 * radius * libm::cosf(turn), radius * radius);
        Self([1.0 + a1 + a2, 0.0, 0.0, a1, a2])
    }

    /// A band pass whose peak is 1.
    fn band(rate: f32, hertz: f32, q: f32) -> Self {
        let w = core::f32::consts::TAU * hertz.min(0.45 * rate) / rate;
        let alpha = libm::sinf(w) / (2.0 * q);
        let c = libm::cosf(w);
        let a0 = 1.0 + alpha;
        Self([alpha / a0, 0.0, -alpha / a0, -2.0 * c / a0, (1.0 - alpha) / a0])
    }
}

/// A biquad, transposed direct form II.
#[derive(Clone, Copy, Debug, Default)]
struct Biquad {
    s1: f32,
    s2: f32,
}

impl Biquad {
    #[inline]
    fn run(&mut self, x: f32, k: &Coefficients) -> f32 {
        let [b0, b1, b2, a1, a2] = k.0;
        let y = b0 * x + self.s1;
        self.s1 = b1 * x - a1 * y + self.s2;
        self.s2 = b2 * x - a2 * y;
        y
    }
}

/// What a type needs at a cutoff and resonance, worked out when they change.
#[derive(Clone, Copy, Debug, Default)]
struct Settings {
    first: Coefficients,
    second: Coefficients,
    third: Coefficients,
    level: f32,
    /// The phaser's all-pass coefficient and stages.
    allpass: f32,
    stages: usize,
    /// The comb's length, feedback, and gain.
    length: f32,
    feedback: f32,
    gain: f32,
    /// The aliaser's rate of sampling, and the ring modulator's sine, each a share of the rate.
    step: f32,
    /// Vocals 2's one-pole coefficient and its formants' gains.
    pole: f32,
    formants: (f32, f32),
    /// LP FM's and LP Shape's ring: its peak, and its step a sample as a share of a cycle.
    ring: f32,
}

/// One voice's filter of one of these types.
#[derive(Clone, Debug)]
pub struct Special {
    rate: f32,
    was: (usize, f32, f32),
    settings: Settings,
    a: Biquad,
    b: Biquad,
    c: Biquad,
    allpasses: [f32; 12],
    comb: [f32; COMB_LENGTH],
    at: usize,
    /// The aliaser's or the sine's phase, and the value held.
    phase: f32,
    held: f32,
    fractal: Fractal,
    /// Vocals 2's one-pole low pass.
    low: f32,
}

impl Special {
    pub fn new(rate: f64) -> Self {
        Self {
            rate: rate as f32,
            was: (usize::MAX, f32::NAN, f32::NAN),
            settings: Settings::default(),
            a: Biquad::default(),
            b: Biquad::default(),
            c: Biquad::default(),
            allpasses: [0.0; 12],
            comb: [0.0; COMB_LENGTH],
            at: 0,
            phase: 0.0,
            held: 0.0,
            fractal: Fractal::new(rate),
            low: 0.0,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new(f64::from(self.rate));
    }

    fn settle(&mut self, t: usize, cut: f32, r: f32) {
        let rate = self.rate;
        let mut s = Settings { level: 1.0, ..Settings::default() };
        match SPECIAL[t].0 {
            // Its own arithmetic, settled as it runs.
            34 | 35 | 36 | 38 => {}
            31 => {
                let hz = 0.73 * 50.0 * libm::powf(400.0, cut);
                let q = between(&LP_FM_Q, r);
                s.first = Coefficients::poles(rate, hz, q);
                s.level = 1.0 - 0.5 * r;
                s.ring = core::f32::consts::SQRT_2 * between(&LP_FM_RING, r);
                s.step = hz.min(0.45 * rate) / rate;
            }
            32 => {
                // LP Shape: its filter and its ring a little under the cutoff as the resonance
                // rises.
                let hz = 50.0 * libm::powf(400.0, cut);
                let q = between(&LP_SHAPE_Q, r);
                s.first = Coefficients::poles(rate, 1.008 * hz * between(&LP_SHAPE_PITCH, r), q);
                s.level = between(&LP_SHAPE_LEVEL, r);
                s.ring = core::f32::consts::SQRT_2 * between(&LP_SHAPE_RING, r);
                s.step = (hz * between(&LP_SHAPE_PITCH, r)).min(0.45 * rate) / rate;
            }
            41 => {
                let v = cut * 8.0;
                let i = (v as usize).min(7);
                let f = v - i as f32;
                let (p, q) = (VOCALS_2[i], VOCALS_2[i + 1]);
                let even = |a: f32, b: f32| a + (b - a) * f;
                let octave = |a: f32, b: f32| libm::exp2f(libm::log2f(a) * (1.0 - f) + libm::log2f(b) * f);
                let lift = libm::exp2f(1.22 * r);
                s.level = even(p.0, q.0);
                let corner = (octave(p.1, q.1) * lift).min(0.45 * rate);
                s.pole = 1.0 - libm::expf(-core::f32::consts::TAU * corner / rate);
                s.formants = (even(p.2, q.2), even(p.5, q.5));
                s.first = Coefficients::band(rate, octave(p.3, q.3) * lift, even(p.4, q.4));
                s.second = Coefficients::band(rate, octave(p.6, q.6) * lift, even(p.7, q.7));
            }
            45 => {
                let (low, high) = m_shape(cut, r);
                s.first = Coefficients::pass(rate, low.min(M_SHAPE_TOP), M_SHAPE_Q, true);
                s.second = if high < M_SHAPE_TOP { Coefficients::pass(rate, high, M_SHAPE_Q, false) } else { Coefficients::THROUGH };
                s.level = M_SHAPE_LEVEL;
            }
            37 => {
                let hz = 50.0 * libm::powf(400.0, cut);
                let [level, low, peak, gain, q] = fractal_4(cut, r);
                s.first = Coefficients::one_pole(rate, low * hz);
                s.second = Coefficients::peaking(rate, peak * hz, q, gain);
                s.level = libm::powf(10.0, level / 20.0);
            }
            42 => {
                let hz = 50.0 * libm::powf(400.0, cut);
                let v = vocal_am(r);
                s.first = Coefficients::pass(rate, v[1] * hz, v[2], false);
                s.second = Coefficients::peaking(rate, v[3] * hz, v[5], v[4]);
                s.third = Coefficients::peaking(rate, v[6] * hz, v[8], v[7]);
                s.level = libm::powf(10.0, v[0] / 20.0);
            }
            43 => {
                let hz = 50.0 * libm::powf(400.0, cut);
                let w = r.clamp(0.0, 1.0) * 4.0;
                let j = (w as usize).min(3);
                let g = w - j as f32;
                let v: [f32; 5] = core::array::from_fn(|k| LP_AM[j][k] + (LP_AM[j + 1][k] - LP_AM[j][k]) * g);
                s.first = Coefficients::pass(rate, v[1] * hz, v[2], false);
                s.second = Coefficients::pass(rate, v[3] * hz, v[4], false);
                s.level = libm::powf(10.0, v[0] / 20.0);
            }
            17 | 18 => {
                s.first = Coefficients::shelf(rate, octaves(&EQ_CORNERS, cut), 0.7 + 0.1 * r, 24.0 * r, SPECIAL[t].0 == 17);
                s.level = libm::powf(10.0, -12.0 * r / 20.0);
            }
            19 => {
                let (gain, level, share) = wide(cut, r);
                let w = r.clamp(0.0, 1.0) * 4.0;
                let j = (w as usize).min(3);
                let q = libm::exp2f(libm::log2f(WIDE_Q[j]) * (1.0 + j as f32 - w) + libm::log2f(WIDE_Q[j + 1]) * (w - j as f32));
                s.first = Coefficients::peaking(rate, octaves(&EQ_CORNERS, cut) * share, q, gain);
                s.level = libm::powf(10.0, level / 20.0);
            }
            20 => {
                s.first = Coefficients::peaking(rate, octaves(&EQ_CORNERS, cut), 3.7 - 2.1 * r, 39.5 * r);
                s.level = libm::powf(10.0, -13.5 * r * r / 20.0);
            }
            21 => {
                s.first = Coefficients::peaking(rate, octaves(&EQ_CORNERS, cut), 12.0 * libm::expf(-3.95 * r), -25.0);
                s.level = libm::powf(10.0, 2.3 / 20.0);
            }
            23 => {
                let k = libm::tanf(core::f32::consts::PI * octaves(&PHASER_CORNERS, cut).min(0.49 * rate) / rate);
                s.allpass = (k - 1.0) / (k + 1.0);
                s.stages = 2 + 2 * (libm::ceilf(6.0 * r - 1.0).max(0.0) as usize).min(5);
            }
            24 | 25 => {
                s.length = (1.13 + 320.0 * (1.0 - cut) * (1.0 - cut)) * rate / 48000.0;
                let v = r * 4.0;
                let i = (v as usize).min(3);
                let f = v - i as f32;
                s.feedback = COMB[i].0 + (COMB[i + 1].0 - COMB[i].0) * f;
                s.gain = COMB[i].1 + (COMB[i + 1].1 - COMB[i].1) * f;
                if SPECIAL[t].0 == 25 {
                    s.gain = -s.gain;
                }
            }
            27 => {
                let hertz = 150.0 * libm::powf(400.0, cut);
                s.step = hertz / rate;
                s.level = (hertz / 3000.0).min(1.0);
            }
            28 => {
                s.step = 24.8 * libm::powf(400.0, cut) / rate;
                s.gain = 1.0;
                s.level = r;
            }
            44 => {
                // Warped below 0.45 of the rate and in proportion above it, so that the upper
                // section's zeros and poles keep their ratio past the top.
                let warp = |hertz: f32| {
                    let top = 0.45 * rate;
                    2.0 * rate * libm::tanf(core::f32::consts::PI * hertz.min(top) / rate) * (hertz / top).max(1.0)
                };
                let f = octaves(&BOOBS_CORNERS, cut);
                let g = octaves(&[BOOBS[0].0, BOOBS[1].0, BOOBS[2].0], r);
                let q = octaves(&[BOOBS[0].1, BOOBS[1].1, BOOBS[2].1], r);
                let qz = octaves(&[BOOBS[0].2, BOOBS[1].2, BOOBS[2].2], r);
                let e = octaves(&[BOOBS[0].3, BOOBS[1].3, BOOBS[2].3], r);
                let k = libm::exp2f(e * r);
                let w = warp(f);
                let w1 = warp(f / k);
                let w2 = warp(f * k);
                s.first = Coefficients::analog(rate, [0.0, w1 / q, 0.0], [w1 * w1, w1 / q, 1.0]);
                s.second = Coefficients::analog(rate, [w * w, w / qz, 1.0], [w2 * w2, w2 / q, 1.0]);
                s.level = g;
            }
            _ => {
                let v = cut * 8.0;
                let i = (v as usize).min(7);
                let f = v - i as f32;
                let between = |p: f32, q: f32| libm::exp2f(libm::log2f(p) * (1.0 - f) + libm::log2f(q) * f);
                let lift = libm::exp2f(1.22 * r);
                s.first = Coefficients::band(rate, between(VOWELS[i].0, VOWELS[i + 1].0) * lift, 6.65);
                s.second = Coefficients::band(rate, between(VOWELS[i].1, VOWELS[i + 1].1) * lift, 8.6);
            }
        }
        self.settings = s;
    }

    /// The comb line `back` samples ago, between samples.
    #[inline]
    fn back(&self, back: f32) -> f32 {
        let whole = back as usize;
        let f = back - whole as f32;
        let n = COMB_LENGTH;
        let a = self.comb[(self.at + n - whole.min(n - 2)) % n];
        let b = self.comb[(self.at + n - (whole + 1).min(n - 1)) % n];
        a + (b - a) * f
    }

    /// The next sample of type `t` (its place in [`SPECIAL`]) by the cutoff and resonance controls.
    pub fn next(&mut self, t: usize, x: f32, cut: f32, reso: f32) -> f32 {
        let (cut, reso) = (cut.clamp(0.0, 1.0), reso.clamp(0.0, 1.0));
        if (t, cut, reso) != self.was {
            self.settle(t, cut, reso);
            self.was = (t, cut, reso);
        }
        let s = self.settings;
        let y = match SPECIAL[t].0 {
            i @ (34 | 35 | 36 | 38) => self.fractal.next(i, x, cut, reso),
            17 | 18 | 20 | 21 => s.level * self.a.run(x, &s.first),
            19 => {
                let y = self.a.run(x, &s.first);
                s.level * self.b.run(y, &s.first)
            }
            23 => {
                let mut u = x;
                for state in self.allpasses.iter_mut().take(s.stages) {
                    let y = s.allpass * u + *state;
                    *state = u - s.allpass * y;
                    u = y;
                }
                0.5 * (x + u)
            }
            24 | 25 => {
                let delayed = self.back(s.length);
                let w = x + s.feedback * delayed;
                self.at = (self.at + 1) % COMB_LENGTH;
                self.comb[self.at] = w;
                s.gain * (w + delayed)
            }
            31 | 32 => {
                let y = s.level * self.a.run(x, &s.first);
                if s.ring > 0.0 {
                    self.phase += s.step;
                    if self.phase >= 1.0 {
                        self.phase -= 1.0;
                    }
                    y + s.ring * libm::sinf(core::f32::consts::TAU * self.phase)
                } else {
                    y
                }
            }
            41 => {
                self.low += s.pole * (x - self.low);
                s.level * self.low + s.formants.0 * self.a.run(x, &s.first) + s.formants.1 * self.b.run(x, &s.second)
            }
            37 | 43 | 44 | 45 => {
                let y = self.a.run(x, &s.first);
                s.level * self.b.run(y, &s.second)
            }
            42 => {
                let y = self.a.run(x, &s.first);
                let y = self.b.run(y, &s.second);
                s.level * self.c.run(y, &s.third)
            }
            27 => {
                if s.step >= 1.0 {
                    x
                } else {
                    self.phase += s.step;
                    if self.phase >= 1.0 {
                        self.phase -= 1.0;
                        self.held = x;
                    }
                    s.level * self.held
                }
            }
            28 => {
                self.phase += s.step;
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                }
                let ring = x * s.gain * libm::sinf(core::f32::consts::TAU * self.phase);
                (1.0 - s.level) * x + s.level * ring
            }
            _ => 0.595 * x + 3.59 * self.a.run(x, &s.first) + 4.17 * self.b.run(x, &s.second),
        };
        if y.is_finite() {
            y
        } else {
            self.reset();
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gain(index: usize, cut: f32, reso: f32, hertz: f32) -> f32 {
        let t = special(index).unwrap();
        let mut f = Special::new(48_000.0);
        let w = core::f32::consts::TAU * hertz / 48_000.0;
        let (mut a, mut b) = (0.0f64, 0.0f64);
        for i in 0..96_000 {
            let x = libm::sinf(w * i as f32);
            let y = f.next(t, x, cut, reso);
            if i >= 48_000 {
                a += f64::from(x * x);
                b += f64::from(y * y);
            }
        }
        (10.0 * (b / a).log10()) as f32
    }

    #[test]
    fn each_is_as_electra_measured() {
        // Electra, from white noise: the EQ peak at cutoff 0.5 lifts 1 kHz 16 dB at half resonance.
        assert!((gain(20, 0.5, 0.5, 1009.0) - 16.2).abs() < 1.0);
        // The notch takes 1 kHz down 22 dB with its +2.3.
        assert!((gain(21, 0.5, 0.5, 1004.0) + 22.7).abs() < 1.5);
        // The phaser's notch at its corner, the sound untouched an octave and more away.
        assert!(gain(23, 0.5, 0.0, 1096.0) < -25.0);
        assert!(gain(23, 0.5, 0.0, 8000.0).abs() < 1.0);
        // The comb's notches at odd multiples of half 591.6 Hz.
        assert!(gain(24, 0.5, 0.0, 295.8) < -20.0);
        assert!(gain(24, 0.5, 0.0, 591.6).abs() < 0.5);
        // The aliaser leaves 880 Hz alone from cutoff 0.9; at 0.375 Electra's 880 Hz and what it
        // folds to come to 6.5 dB under it.
        assert!(gain(27, 0.9, 0.0, 880.0).abs() < 0.1);
        assert!((gain(27, 0.375, 0.0, 880.0) + 6.5).abs() < 1.5);
        // The ring modulator at full: two sidebands each 6 dB under, 3 dB in all.
        assert!((gain(28, 0.0, 1.0, 220.0) + 3.0).abs() < 0.5);
        // The vocal's first formant at the middle, 698.7 Hz, 14.5 dB up (12.5 to 14.7 across
        // Electra's settings, which one shape holds within the noise).
        assert!((gain(26, 0.5, 0.0, 698.7) - 14.5).abs() < 2.5);
        // The shelves at cutoff 0.5, full resonance: Electra's +12.6 dB at 100 Hz and -13.1 at
        // 14 kHz for the low one, and the other way about for the high one.
        assert!((gain(17, 0.5, 1.0, 100.0) - 12.6).abs() < 1.5);
        assert!((gain(17, 0.5, 1.0, 14_000.0) + 13.1).abs() < 1.5);
        assert!((gain(18, 0.5, 1.0, 100.0) + 12.0).abs() < 1.5);
        assert!((gain(18, 0.5, 1.0, 14_000.0) - 12.0).abs() < 1.5);
        // EQ Wide at cutoff 0.5: Electra's +6.7 dB at 1 kHz and -13.9 at 100 Hz at half
        // resonance. At full, +12.1 and -26.9, where two sections round its sharp top 4 dB low.
        assert!((gain(19, 0.5, 0.5, 1000.0) - 6.7).abs() < 1.5);
        assert!((gain(19, 0.5, 0.5, 100.0) + 13.9).abs() < 1.5);
        assert!((gain(19, 0.5, 1.0, 1000.0) - 12.1).abs() < 4.5);
        assert!((gain(19, 0.5, 1.0, 100.0) + 26.9).abs() < 5.0);
    }

    #[test]
    fn the_later_types_are_as_electra_measured() {
        // Electra's impulse responses (work/electra irgrid.py), dB at these points.
        for (index, cut, reso, hertz, db) in [
            (45, 0.25, 0.5, 993.0, 5.5),
            (45, 0.0, 0.5, 220.0, 5.5),
            (45, 0.5, 0.5, 1000.0, -2.2),
            (41, 0.5, 0.0, 669.0, 13.8),
            (41, 0.5, 0.0, 5000.0, -15.1),
            (41, 0.25, 1.0, 1221.0, 13.8),
            (31, 0.25, 0.5, 163.0, 6.6),
            (31, 0.25, 0.0, 1000.0, -31.3),
            (31, 0.5, 0.5, 3000.0, -26.6),
            (32, 0.25, 0.0, 1000.0, -25.9),
            // Electra's noise responses (work/electra flfit.py).
            (37, 0.25, 0.0, 1000.0, -19.4),
            (37, 0.5, 0.5, 1500.0, 9.6),
            (37, 0.625, 1.0, 3500.0, 7.8),
            (42, 0.25, 0.0, 1000.0, -41.5),
            (42, 0.5, 0.0, 1000.0, -13.3),
            (42, 0.5, 0.5, 500.0, 9.8),
            (43, 0.5, 0.0, 1200.0, -8.6),
            (43, 0.5, 0.0, 3000.0, -35.2),
            (43, 0.25, 0.0, 1000.0, -48.9),
        ] {
            let g = gain(index, cut, reso, hertz);
            assert!((g - db).abs() < 1.5, "{index} at {cut} {reso}, {hertz} Hz: {g} against {db}");
        }
    }

    #[test]
    fn lp_fm_and_lp_shape_ring_as_electras() {
        let ring = |index: usize, reso: f32| {
            let t = special(index).unwrap();
            let mut f = Special::new(48_000.0);
            let y: Vec<f32> = (0..48_000).map(|_| f.next(t, 0.0, 0.5, reso)).collect();
            (y.iter().map(|v| v * v).sum::<f32>() / y.len() as f32).sqrt()
        };
        assert!((ring(31, 1.0) - 0.112).abs() < 0.005);
        assert_eq!(ring(31, 0.5), 0.0);
        assert!((ring(32, 0.5) - 0.117).abs() < 0.005);
        assert_eq!(ring(32, 0.1), 0.0);
    }

    #[test]
    fn bp_boobs_parts_about_a_notch() {
        // Electra, through noise: one peak of 16 dB at 1020 Hz at no resonance; at half resonance
        // peaks of 10 to 11 dB near 223 Hz and 4.4 kHz, and -28.5 dB at 1 kHz.
        assert!((gain(44, 0.5, 0.0, 1020.0) - 16.0).abs() < 1.5, "{}", gain(44, 0.5, 0.0, 1020.0));
        assert!(gain(44, 0.5, 0.5, 1000.0) < -20.0, "{}", gain(44, 0.5, 0.5, 1000.0));
        let top = [3800.0, 4100.0, 4400.0, 4700.0, 5000.0].map(|h| gain(44, 0.5, 0.5, h)).into_iter().fold(f32::MIN, f32::max);
        let bottom = [200.0, 215.0, 230.0, 245.0, 260.0].map(|h| gain(44, 0.5, 0.5, h)).into_iter().fold(f32::MIN, f32::max);
        assert!((top - 10.9).abs() < 1.5 && (bottom - 9.6).abs() < 1.5, "{top} {bottom}");
    }

    #[test]
    fn they_stay_finite_at_their_ends() {
        for t in 0..SPECIAL.len() {
            let mut f = Special::new(44_100.0);
            for &(cut, reso) in &[(0.0, 1.0), (1.0, 1.0), (0.5, 1.0), (1.0, 0.0), (0.0, 0.0)] {
                for i in 0..20_000 {
                    let x = if i % 100 < 50 { 1.0 } else { -1.0 };
                    let y = f.next(t, x, cut, reso);
                    assert!(y.is_finite() && y.abs() < 1e3, "{} {cut} {reso}: {y}", SPECIAL[t].1);
                }
            }
        }
    }
}
