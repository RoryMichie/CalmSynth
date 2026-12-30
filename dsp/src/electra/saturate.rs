//! Electra X's Saturate (its effect 52), measured from sines through it (E:/pypy/electra-work/
//! sat1.py to sat3.py).
//!
//! - An odd curve set by the first control (CURVES, at x 0 to 1.3 by 0.05 and the first control 0
//!   to 1 by 1/8), the wet sound 4 samples late. The second to fourth controls do nothing. The mix
//!   crossfades from the dry sound, which is not late, so a half mix combs a little at 6 kHz as
//!   Electra's does.
//! - Electra's curve moves with the level: a quiet sound comes out a little louder, a loud one's
//!   small values a little quieter. The curves are those of a sine peaking at 0.69, joined beyond
//!   that to those of one peaking at 1.34.
//!
//! Tested below and in testing/tests/electra.rs.

pub const STEP: f32 = 0.05;
pub const LATE: usize = 4;
pub const CURVES: [[f32; 27]; 9] = [
    [0.0000, 0.0501, 0.1001, 0.1499, 0.2000, 0.2500, 0.3002, 0.3501, 0.4001, 0.4501, 0.5000, 0.5501, 0.6001, 0.6505, 0.7002, 0.7503, 0.8003, 0.8503, 0.9003, 0.9503, 1.0001, 1.0502, 1.1001, 1.1501, 1.2001, 1.2502, 1.3002],
    [0.0000, 0.0495, 0.1003, 0.1475, 0.1899, 0.2280, 0.2630, 0.2949, 0.3244, 0.3519, 0.3775, 0.4016, 0.4244, 0.4460, 0.4668, 0.4867, 0.5057, 0.5237, 0.5409, 0.5574, 0.5732, 0.5884, 0.6030, 0.6171, 0.6307, 0.6439, 0.6566],
    [0.0000, 0.0493, 0.1024, 0.1499, 0.1893, 0.2227, 0.2521, 0.2779, 0.3012, 0.3223, 0.3417, 0.3596, 0.3762, 0.3918, 0.4070, 0.4212, 0.4346, 0.4473, 0.4592, 0.4706, 0.4814, 0.4918, 0.5017, 0.5112, 0.5203, 0.5291, 0.5375],
    [0.0000, 0.0494, 0.1053, 0.1538, 0.1915, 0.2224, 0.2487, 0.2715, 0.2918, 0.3099, 0.3264, 0.3415, 0.3554, 0.3684, 0.3810, 0.3928, 0.4039, 0.4143, 0.4241, 0.4334, 0.4423, 0.4507, 0.4587, 0.4664, 0.4738, 0.4808, 0.4876],
    [0.0000, 0.0495, 0.1083, 0.1580, 0.1948, 0.2240, 0.2485, 0.2694, 0.2878, 0.3043, 0.3190, 0.3326, 0.3450, 0.3565, 0.3678, 0.3782, 0.3880, 0.3972, 0.4059, 0.4141, 0.4218, 0.4292, 0.4362, 0.4429, 0.4494, 0.4555, 0.4614],
    [0.0000, 0.0496, 0.1114, 0.1624, 0.1985, 0.2265, 0.2498, 0.2694, 0.2866, 0.3019, 0.3156, 0.3281, 0.3395, 0.3501, 0.3605, 0.3701, 0.3791, 0.3875, 0.3954, 0.4029, 0.4100, 0.4167, 0.4231, 0.4292, 0.4350, 0.4406, 0.4460],
    [0.0000, 0.0497, 0.1144, 0.1667, 0.2023, 0.2294, 0.2518, 0.2705, 0.2869, 0.3013, 0.3143, 0.3260, 0.3368, 0.3468, 0.3565, 0.3655, 0.3739, 0.3818, 0.3892, 0.3962, 0.4028, 0.4091, 0.4151, 0.4208, 0.4262, 0.4314, 0.4364],
    [0.0000, 0.0498, 0.1174, 0.1708, 0.2060, 0.2326, 0.2542, 0.2723, 0.2880, 0.3018, 0.3142, 0.3254, 0.3357, 0.3452, 0.3545, 0.3631, 0.3711, 0.3786, 0.3856, 0.3923, 0.3985, 0.4045, 0.4101, 0.4155, 0.4207, 0.4256, 0.4304],
    [0.0000, 0.0500, 0.1202, 0.1748, 0.2097, 0.2357, 0.2568, 0.2744, 0.2896, 0.3029, 0.3149, 0.3257, 0.3356, 0.3447, 0.3536, 0.3618, 0.3695, 0.3767, 0.3835, 0.3899, 0.3958, 0.4016, 0.4070, 0.4122, 0.4171, 0.4218, 0.4264],
];

/// The curve at `x` for the first control `drive`.
pub fn shape(drive: f32, x: f32) -> f32 {
    let at = drive.clamp(0.0, 1.0) * 8.0;
    let k = (at.floor() as usize).min(7);
    let f = at - k as f32;
    let one = |row: &[f32; 27]| {
        let a = x.abs() / STEP;
        let i = (a.floor() as usize).min(25);
        let g = a - i as f32;
        row[i] + (row[i + 1] - row[i]) * g
    };
    let y = one(&CURVES[k]) * (1.0 - f) + one(&CURVES[k + 1]) * f;
    if x < 0.0 { -y } else { y }
}

/// Electra's Saturate, stereo.
#[derive(Clone, Debug, Default)]
pub struct Saturate {
    late: [[f32; LATE]; 2],
    at: usize,
}

impl Saturate {
    pub fn new(_rate: f32) -> Self {
        Self::default()
    }

    /// The bytes `new` takes from the heap: none.
    pub fn bytes(_rate: f32) -> usize {
        0
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn next(&mut self, x: [f32; 2], drive: f32, mix: f32) -> [f32; 2] {
        let m = mix.clamp(0.0, 1.0);
        let mut out = [0.0; 2];
        for c in 0..2 {
            let wet = self.late[c][self.at];
            self.late[c][self.at] = shape(drive, x[c]);
            out[c] = (1.0 - m) * x[c] + m * wet;
        }
        self.at = (self.at + 1) % LATE;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_bends_as_electras_does() {
        assert!((shape(0.0, 0.7) - 0.7).abs() < 0.01);
        assert!((shape(0.5, 1.0) - 0.422).abs() < 0.01);
        assert!((shape(0.5, -1.0) + 0.422).abs() < 0.01);
        let mut s = Saturate::new(48_000.0);
        let y: Vec<f32> = (0..6).map(|n| s.next([if n == 0 { 1.0 } else { 0.0 }; 2], 0.5, 1.0)[0]).collect();
        assert!(y[..4].iter().all(|v| *v == 0.0) && (y[4] - 0.422).abs() < 0.01);
    }
}
