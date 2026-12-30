//! Electra X's Rotary (its effect 15), measured from sines through it, their loudness and pitch
//! followed over time (E:/pypy/electra-work/rt2.py to rt5.py).
//!
//! - No dry sound. A crossover at 1.87 kHz splits the sound between a drum below and a horn above,
//!   each a delay of 0.9 ms swinging with its rotor's turn (0.4 ms either way for the drum, 0.29 ms
//!   for the horn) and a loudness that swings with it a quarter turn ahead. The right side hears
//!   each rotor half a turn from the left. Together they come out as loud as the dry sound with no
//!   swell, 3 dB below it at half, and 6 dB at full (WET).
//! - The first control sets the drum's speed, 0.62 Hz times 55.4 to its power; the horn turns
//!   1.45 times as fast.
//! - The second sets how far the loudness swings (DRUM_SWELL, HORN_SWELL). The drum also swells the
//!   other way in its top, a highpassed share that turns its loudness swing about at mid depth.
//! - The third and fourth swing the speed up and down, a triangle that starts at its slowest: the
//!   third how fast (WOBBLE_RATES), the fourth how far, 1.42 octaves either way at 1.
//! - The mix crossfades from the dry sound.
//!
//! Tested below and in testing/tests/electra.rs.

use core::f32::consts::{PI, TAU};

use super::chorus::Line;

pub const SLOWEST: f32 = 0.62;
pub const SPAN: f32 = 55.4;
pub const HORN: f32 = 1.448;
pub const CROSSOVER: f32 = 1870.0;
pub const MIDDLE: f32 = 0.0009;
pub const DRUM_SWING: f32 = 0.0004;
pub const HORN_SWING: f32 = 0.000_29;
/// How loud the rotors come out by the second control at 0, 1/2, 1.
pub const WET: [f32; 3] = [1.0, 0.71, 0.5];
/// How far the speed swings at a fourth control of 1, in octaves either way.
pub const WOBBLE: f32 = 1.42;
/// How fast the speed swings in Hz by the third control at 0, 1/4, ... 1 (measured at 1/4, 1/2,
/// and 1; 3/4 between them).
pub const WOBBLE_RATES: [f32; 5] = [0.0, 0.015, 0.125, 0.35, 1.0];
/// The loudness swing by the second control at 0, 1/2, 1, for each rotor.
pub const DRUM_SWELL: [f32; 3] = [0.0, 0.33, 0.95];
pub const HORN_SWELL: [f32; 3] = [-0.15, 0.14, 0.55];
/// The drum's top's swing the other way, and where its highpass turns.
pub const DRUM_TOP: f32 = 0.47;
pub const DRUM_TOP_CORNER: f32 = 1100.0;

/// The drum's speed in Hz by the first control.
pub fn speed(control: f32) -> f32 {
    SLOWEST * libm::powf(SPAN, control.clamp(0.0, 1.0))
}

/// How fast the speed swings, in Hz, by the third control.
pub fn wobble_rate(control: f32) -> f32 {
    let at = control.clamp(0.0, 1.0) * 4.0;
    let k = (at.floor() as usize).min(3);
    let f = at - k as f32;
    WOBBLE_RATES[k] + (WOBBLE_RATES[k + 1] - WOBBLE_RATES[k]) * f
}

fn swell(table: &[f32; 3], depth: f32) -> f32 {
    let at = depth.clamp(0.0, 1.0) * 2.0;
    let k = (at.floor() as usize).min(1);
    table[k] + (table[k + 1] - table[k]) * (at - k as f32)
}

fn length(rate: f32) -> usize {
    (rate * (MIDDLE + DRUM_SWING.max(HORN_SWING) + 0.0005)) as usize + 8
}

/// A second-order Butterworth section, lowpass or highpass.
#[derive(Clone, Copy, Debug, Default)]
struct Section {
    b: [f32; 3],
    a: [f32; 2],
    s: [f32; 2],
}

impl Section {
    fn new(rate: f32, corner: f32, high: bool) -> Self {
        let k = libm::tanf(PI * corner / rate);
        let q = core::f32::consts::FRAC_1_SQRT_2;
        let norm = 1.0 / (1.0 + k / q + k * k);
        let b = if high { [norm, -2.0 * norm, norm] } else { [k * k * norm, 2.0 * k * k * norm, k * k * norm] };
        Self { b, a: [2.0 * (k * k - 1.0) * norm, (1.0 - k / q + k * k) * norm], s: [0.0; 2] }
    }

    fn next(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.s[0];
        self.s[0] = self.b[1] * x - self.a[0] * y + self.s[1];
        self.s[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

#[derive(Clone, Debug)]
struct Side {
    low: [Section; 2],
    high: [Section; 2],
    top: f32,
    drum: Line,
    horn: Line,
}

/// Electra's Rotary, stereo.
#[derive(Clone, Debug)]
pub struct Rotary {
    rate: f32,
    drum: f32,
    horn: f32,
    wobble: f32,
    top: f32,
    sides: [Side; 2],
}

impl Rotary {
    pub fn new(rate: f32) -> Self {
        let n = length(rate);
        let side = Side {
            low: [Section::new(rate, CROSSOVER, false); 2],
            high: [Section::new(rate, CROSSOVER, true); 2],
            top: 0.0,
            drum: Line::new(n),
            horn: Line::new(n),
        };
        let top = libm::expf(-TAU * DRUM_TOP_CORNER / rate);
        Self { rate, drum: 0.0, horn: 0.0, wobble: 0.0, top, sides: [side.clone(), side] }
    }

    /// The bytes `new` takes from the heap.
    pub fn bytes(rate: f32) -> usize {
        4 * 4 * length(rate).max(8)
    }

    pub fn clear(&mut self) {
        for side in self.sides.iter_mut() {
            side.low.iter_mut().chain(side.high.iter_mut()).for_each(|s| s.s = [0.0; 2]);
            side.top = 0.0;
            side.drum.clear();
            side.horn.clear();
        }
        (self.drum, self.horn, self.wobble) = (0.0, 0.0, 0.0);
    }

    /// The next sample of `x` at the drum's `hz`, the swell's depth, the wobble's rate in Hz and
    /// depth, and the mix.
    pub fn next(&mut self, x: [f32; 2], hz: f32, depth: f32, wobble_hz: f32, wobble: f32, mix: f32) -> [f32; 2] {
        let tri = 1.0 - 4.0 * (self.wobble - 0.5).abs();
        let hz = hz.max(0.0) * libm::exp2f(WOBBLE * wobble.clamp(0.0, 1.0) * tri);
        let (drum_swell, horn_swell) = (swell(&DRUM_SWELL, depth), swell(&HORN_SWELL, depth));
        let (sd, sh) = (libm::sinf(self.drum), libm::sinf(self.horn));
        let m = mix.clamp(0.0, 1.0);
        let level = swell(&WET, depth);
        let mut out = [0.0; 2];
        for (c, side) in self.sides.iter_mut().enumerate() {
            // The right side hears each rotor half a turn on.
            let (sd, sh) = if c == 0 { (sd, sh) } else { (-sd, -sh) };
            let low = side.low[0].next(x[c]);
            let low = side.low[1].next(low);
            let high = side.high[0].next(x[c]);
            let high = side.high[1].next(high);
            let d = side.drum.read((MIDDLE - DRUM_SWING * sd) * self.rate);
            let h = side.horn.read((MIDDLE - HORN_SWING * sh) * self.rate);
            side.drum.push(low);
            side.horn.push(high);
            // A one-pole highpass of the drum for its top.
            side.top = d + self.top * (side.top - d);
            let top = d - side.top;
            let wet = d * (1.0 - drum_swell * sd) + DRUM_TOP * top * sd + h * (1.0 - horn_swell * sh);
            out[c] = (1.0 - m) * x[c] + m * level * wet;
        }
        self.drum = (self.drum + TAU * hz / self.rate) % TAU;
        self.horn = (self.horn + TAU * HORN * hz / self.rate) % TAU;
        self.wobble = (self.wobble + wobble_hz.max(0.0) / self.rate) % 1.0;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_rotors_turn_at_the_measured_speeds() {
        assert!((speed(0.5) - 4.615).abs() < 0.05, "{}", speed(0.5));
        // Still rotors at half swell: the sound comes through 3 dB down, whatever its pitch.
        let sr = 48_000.0;
        for hz in [200.0, 3000.0] {
            let mut r = Rotary::new(sr);
            let w = TAU * hz / sr;
            let y: Vec<f32> = (0..24_000).map(|n| r.next([libm::sinf(w * n as f32); 2], 0.0, 0.5, 0.0, 0.0, 1.0)[0]).collect();
            let peak = y[12_000..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.5 && peak < 0.85, "{hz} {peak}");
        }
    }
}
