//! Electra X's master EQ and sound modes, measured from a steady sawtooth (E:/pypy/electra-work/eq1.py,
//! eq2.py, sm1.py):
//!
//! - The EQ is a low shelf (about 150 Hz), a broad peak (about 1.3 kHz), and a high shelf (5.5 kHz),
//!   each up to about 13 to 21 dB either way, by controls centred at a half (eq_tables.rs).
//! - Each sound mode but the last is a fixed curve, a gain and three bands of its own; Dynamic and
//!   the two others like it (modes 1, 2, and 10) also hold a falling sound up, by 5.6 dB times the
//!   hyperbolic tangent of how far it has fallen below its peak over 16 dB: a decay heard at 35 dB a
//!   second is 5.2 dB louder after a second than in Linear, and a steady sound no louder than the
//!   mode's curve makes it.
//!
//! - Electra's Equalizer effect (its effect 20) is this EQ with its mid band's frequency on a
//!   control of its own, from 0.19 to 3.7 times the master's (MID_PLACES), its mix doing nothing
//!   (E:/pypy/electra-work/eq20.py, eq21.py).
//!
//! Tested below and in testing/tests/electra.rs.

use core::f32::consts::PI;

use super::eq_tables::{HIGH, LOW, MID, MODES};

/// The sound modes' names, by Electra's index.
pub const MODE_NAMES: [&str; 11] = [
    "linear",
    "dynamic",
    "dynamic warm",
    "bright",
    "loudness",
    "analog bass",
    "low cut",
    "high cut",
    "scientific",
    "transient",
    "dynamic transient",
];

/// The mid band's frequency as a share of the master EQ's, by the Equalizer effect's third control
/// at 0, 1/8, ... 1 (measured).
pub const MID_PLACES: [f32; 9] = [0.1917, 0.2403, 0.3873, 0.637, 1.0, 1.4877, 2.1009, 2.8316, 3.663];

/// The mid band's share by its place control, between the points measured, in octaves.
pub fn mid_place(control: f32) -> f32 {
    let at = control.clamp(0.0, 1.0) * 8.0;
    let k = (at.floor() as usize).min(7);
    let f = at - k as f32;
    libm::expf(libm::logf(MID_PLACES[k]) * (1.0 - f) + libm::logf(MID_PLACES[k + 1]) * f)
}

/// Whether the mode holds falling sounds up.
pub fn dynamic(mode: usize) -> bool {
    matches!(mode, 1 | 2 | 10)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Low,
    Peak,
    High,
}

/// A biquad's coefficients, b0 b1 b2 a1 a2, a0 divided out (the cookbook's).
pub fn coefficients(shape: Shape, rate: f32, hz: f32, q: f32, db: f32) -> [f32; 5] {
    let a = libm::powf(10.0, db / 40.0);
    let w = 2.0 * PI * hz.clamp(10.0, 0.45 * rate) / rate;
    let (sin, cos) = (libm::sinf(w), libm::cosf(w));
    let alpha = sin / (2.0 * q.max(0.01));
    let s = 2.0 * libm::sqrtf(a) * alpha;
    let (b, d) = match shape {
        Shape::Peak => ([1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a], [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a]),
        Shape::Low => (
            [a * ((a + 1.0) - (a - 1.0) * cos + s), 2.0 * a * ((a - 1.0) - (a + 1.0) * cos), a * ((a + 1.0) - (a - 1.0) * cos - s)],
            [(a + 1.0) + (a - 1.0) * cos + s, -2.0 * ((a - 1.0) + (a + 1.0) * cos), (a + 1.0) + (a - 1.0) * cos - s],
        ),
        Shape::High => (
            [a * ((a + 1.0) + (a - 1.0) * cos + s), -2.0 * a * ((a - 1.0) + (a + 1.0) * cos), a * ((a + 1.0) + (a - 1.0) * cos - s)],
            [(a + 1.0) - (a - 1.0) * cos + s, 2.0 * ((a - 1.0) - (a + 1.0) * cos), (a + 1.0) - (a - 1.0) * cos - s],
        ),
    };
    [b[0] / d[0], b[1] / d[0], b[2] / d[0], d[1] / d[0], d[2] / d[0]]
}

/// A band's frequency, Q, and gain by its control, from its table.
pub fn band(table: &[[f32; 3]; 9], control: f32) -> [f32; 3] {
    let at = control.clamp(0.0, 1.0) * 8.0;
    let k = (at.floor() as usize).min(7);
    let f = at - k as f32;
    let (a, b) = (table[k], table[k + 1]);
    [
        libm::expf(libm::logf(a[0]) * (1.0 - f) + libm::logf(b[0]) * f),
        libm::expf(libm::logf(a[1]) * (1.0 - f) + libm::logf(b[1]) * f),
        a[2] + (b[2] - a[2]) * f,
    ]
}

#[derive(Clone, Copy, Debug, Default)]
struct Biquad {
    c: [f32; 5],
    s: [[f32; 2]; 2],
}

impl Biquad {
    fn next(&mut self, side: usize, x: f32) -> f32 {
        let [b0, b1, b2, a1, a2] = self.c;
        let s = &mut self.s[side];
        let y = b0 * x + s[0];
        s[0] = b1 * x - a1 * y + s[1];
        s[1] = b2 * x - a2 * y;
        y
    }
}

/// The EQ and a sound mode, stereo.
#[derive(Clone, Debug)]
pub struct ElectraEq {
    rate: f32,
    mode: usize,
    held: [f32; 4],
    bands: [Biquad; 6],
    gain: f32,
    level: f32,
    peak: f32,
}

/// The dB a second the dynamic modes' peak falls by, and their level follower's time.
const PEAK_FALL: f32 = 1.0;
const FOLLOW: f32 = 0.01;
/// How far a dynamic mode holds a falling sound up at most, in dB, and over what fall.
const HOLD: f32 = 5.6;
const HOLD_OVER: f32 = 16.0;

impl ElectraEq {
    pub fn new(rate: f32, mode: usize) -> Self {
        let mut eq = Self {
            rate,
            mode: mode.min(10),
            held: [-1.0; 4],
            bands: [Biquad::default(); 6],
            gain: 1.0,
            level: -120.0,
            peak: -120.0,
        };
        if eq.mode > 0 {
            let m = MODES[eq.mode - 1];
            eq.gain = libm::powf(10.0, m[0] / 20.0);
            let shapes = [Shape::Low, Shape::Peak, Shape::High];
            for i in 0..3 {
                eq.bands[3 + i].c = coefficients(shapes[i], rate, m[1 + 3 * i], m[2 + 3 * i], m[3 + 3 * i]);
            }
        } else {
            for b in eq.bands[3..].iter_mut() {
                b.c = [1.0, 0.0, 0.0, 0.0, 0.0];
            }
        }
        eq
    }

    pub fn clear(&mut self) {
        for b in self.bands.iter_mut() {
            b.s = [[0.0; 2]; 2];
        }
        self.level = -120.0;
        self.peak = -120.0;
    }

    /// The next sample of `x` with the EQ's three controls.
    pub fn next(&mut self, x: [f32; 2], low: f32, mid: f32, high: f32) -> [f32; 2] {
        self.next_placed(x, low, mid, 0.5, high)
    }

    /// The next sample of `x` with the EQ's three controls and the mid band's place, as the
    /// Equalizer effect has it (0.5 is the master EQ's).
    pub fn next_placed(&mut self, x: [f32; 2], low: f32, mid: f32, place: f32, high: f32) -> [f32; 2] {
        let controls = [low, mid, high, place];
        if controls != self.held {
            self.held = controls;
            let tables = [(&LOW, Shape::Low), (&MID, Shape::Peak), (&HIGH, Shape::High)];
            for (i, (table, shape)) in tables.iter().enumerate() {
                let [mut hz, q, db] = band(table, controls[i]);
                if i == 1 {
                    hz *= mid_place(place);
                }
                self.bands[i].c = coefficients(*shape, self.rate, hz, q, db);
            }
        }
        let mut out = [0.0; 2];
        for (side, o) in out.iter_mut().enumerate() {
            let mut v = x[side];
            for b in self.bands.iter_mut() {
                v = b.next(side, v);
            }
            *o = v * self.gain;
        }
        if dynamic(self.mode) {
            let power = 0.5 * (out[0] * out[0] + out[1] * out[1]);
            let db = 10.0 * libm::log10f(power + 1e-12);
            let k = 1.0 - libm::expf(-1.0 / (FOLLOW * self.rate));
            self.level += k * (db - self.level);
            self.peak = (self.peak - PEAK_FALL / self.rate).max(self.level);
            let lift = HOLD * libm::tanhf((self.peak - self.level).max(0.0) / HOLD_OVER);
            let g = libm::powf(10.0, lift / 20.0);
            out = [out[0] * g, out[1] * g];
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(eq: &mut ElectraEq, hz: f32, controls: [f32; 3]) -> f32 {
        let rate = 48_000.0;
        let y: Vec<f32> = (0..24_000)
            .map(|n| eq.next([libm::sinf(2.0 * PI * hz * n as f32 / rate); 2], controls[0], controls[1], controls[2])[0])
            .collect();
        20.0 * y[12_000..].iter().fold(0.0f32, |m, v| m.max(v.abs())).log10()
    }

    #[test]
    fn its_bands_are_where_electras_are() {
        let mut eq = ElectraEq::new(48_000.0, 0);
        assert!(level(&mut eq, 1000.0, [0.5; 3]).abs() < 0.1);
        let mut eq = ElectraEq::new(48_000.0, 0);
        assert!((level(&mut eq, 50.0, [1.0, 0.5, 0.5]) - 10.9).abs() < 1.0);
        let mut eq = ElectraEq::new(48_000.0, 0);
        assert!((level(&mut eq, 12_000.0, [0.5, 0.5, 0.0]) + 10.3).abs() < 1.0);
    }

    #[test]
    fn the_equalizers_mid_moves_with_its_place() {
        // Electra's Equalizer, its mid at full: at a place of 0, 250 Hz; at 1, 4.75 kHz.
        let run = |hz: f32, place: f32| {
            let mut eq = ElectraEq::new(48_000.0, 0);
            let y: Vec<f32> = (0..24_000)
                .map(|n| eq.next_placed([libm::sinf(2.0 * PI * hz * n as f32 / 48_000.0); 2], 0.5, 1.0, place, 0.5)[0])
                .collect();
            20.0 * y[12_000..].iter().fold(0.0f32, |m, v| m.max(v.abs())).log10()
        };
        assert!(run(250.0, 0.0) > 11.0 && run(4750.0, 1.0) > 11.0 && run(4750.0, 0.0) < 4.0);
    }

    #[test]
    fn dynamic_holds_a_falling_sound_up() {
        let rate = 48_000.0;
        // After a second of falling at 35 dB a second, about 5 dB more than its steady lift.
        let mut lin2 = ElectraEq::new(rate, 0);
        let mut dy2 = ElectraEq::new(rate, 1);
        let (mut a, mut b) = (0.0f32, 0.0f32);
        for n in 0..48_000 {
            let env = libm::powf(10.0, -35.0 * n as f32 / rate / 20.0);
            let x = env * libm::sinf(2.0 * PI * 1000.0 * n as f32 / rate);
            let (p, q) = (lin2.next([x; 2], 0.5, 0.5, 0.5)[0], dy2.next([x; 2], 0.5, 0.5, 0.5)[0]);
            if n > 46_000 {
                a = a.max(p.abs());
                b = b.max(q.abs());
            }
        }
        let lift = 20.0 * (b / a).log10();
        assert!(lift > 4.0 && lift < 7.5, "{lift}");
    }
}
