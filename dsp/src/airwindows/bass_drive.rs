//! Bass Drive, Airwindows' bass amplifier distortion (BassDrive), ported from Surge's copy
//! (libs/airwindows/src/BassDrive.h, BassDrive.cpp, BassDriveProc.cpp; MIT, Chris Johnson).
//!
//! The sound is split four ways through six-pole band filters (presence, high, mid, and low),
//! each fed its own level: presence plain, the other three through a sine saturator scaled by
//! the band's level and then scaled again. The presence and high bands are saturated by a sine
//! once more after their filters. The four are summed and the sum driven into a last sine, which
//! is the amplifier's overdrive. Even and odd samples take turns through two copies of the
//! filters.
//!
//! ```text
//! presence = 8 A^5;  high = 4 B^3;  mid = C^2;  low = D / 4;  drive = 2 E
//! each band, in its turn:
//!     out = (in[0] + in[6]) + k1 (in[1] + in[5]) - (in[2] + in[4]) + k3 in[3]
//!           + b2 out[2] + b3 out[3] + b4 out[4] + b5 out[5]
//! y = sign(sum) sin(min(|sum| drive, pi/2))
//! ```
//!
//! The filters' coefficients are the plugin's, for 44.1 kHz; it does not scale them with the
//! sample rate, and neither does a port.
//!
//! Tested here (silence stays silence; the output never passes full scale; with only the low
//! band up, a low tone comes through and a high one is stopped) and with every Airwindows kind
//! in testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

/// A band filter's coefficients: `k1`, `k3`, and `b2` to `b5`.
struct Band {
    k1: f64,
    k3: f64,
    b: [f64; 4],
}

const PRESENCE: Band =
    Band { k1: 1.9152966321, k3: -3.8305932641, b: [-0.2828214615, 0.2613069963, -0.8628193852, 0.5387164389] };
const HIGH: Band =
    Band { k1: -0.5141967433, k3: 1.0283934866, b: [-0.2828214615, 1.0195930909, -1.9633013869, 2.1020162751] };
const MID: Band =
    Band { k1: -1.1790257790, k3: 2.3580515580, b: [-0.6292082828, 2.7785843605, -4.6638295236, 3.5142515802] };
const LOW: Band =
    Band { k1: -1.9193504547, k3: 3.8387009093, b: [-0.9195964462, 3.7538173833, -5.7487775603, 3.9145559258] };

pub const INFO: Info = Info {
    key: "bass drive",
    name: "Bass Drive",
    title: "Bass Drive",
    category: "airwindows/saturation",
    order: 280,
    about: "Airwindows' Bass Drive, ported directly from Surge XT. It's a bass amplifier's overdrive. The sound is split into presence, high, mid, and low bands, each driven separately, then summed into a final stage of sine clipping. It adds growl and grind to a bass while keeping its low end solid.",
    parameters: &[
        Parameter::plain("presence", 0.5, "The level of the presence band, which is the bite at the top, from 0 to 1."),
        Parameter::plain("high", 0.5, "The level of the driven high band, from 0 to 1."),
        Parameter::plain("mid", 0.5, "The level of the driven mid band, from 0 to 1."),
        Parameter::plain("low", 0.5, "The level of the driven low band, from 0 to 1."),
        Parameter::plain("drive", 0.5, "How hard the summed bands are driven into the final overdrive, from 0 to 1."),
    ],
    flush_denormals: false,
    make: |_| Box::new(BassDrive::new()),
    memory: |_| size_of::<BassDrive>(),
};

/// One band filter's state: its last seven inputs and its last outputs (2 to 6).
#[derive(Clone, Copy, Default)]
struct Filter {
    input: [f64; 7],
    output: [f64; 7],
}

impl Filter {
    #[inline(always)]
    fn run(&mut self, x: f64, band: &Band) -> f64 {
        let i = &mut self.input;
        i.copy_within(1..7, 0);
        i[6] = x;
        let o = &mut self.output;
        o.copy_within(3..7, 2);
        o[6] = (i[0] + i[6]) + band.k1 * (i[1] + i[5]) - (i[2] + i[4])
            + band.k3 * i[3]
            + (band.b[0] * o[2])
            + (band.b[1] * o[3])
            + (band.b[2] * o[4])
            + (band.b[3] * o[5]);
        o[6]
    }
}

/// The plugin's sine saturator.
#[inline(always)]
fn saturate(x: f64) -> f64 {
    let mut bridgerectifier = x.abs();
    if bridgerectifier > 1.57079633 {
        bridgerectifier = 1.57079633;
    }
    bridgerectifier = libm::sin(bridgerectifier);
    if x > 0.0 { bridgerectifier } else { -bridgerectifier }
}

/// A band's input: `x` through the sine scaled by `level`, and scaled again.
#[inline(always)]
fn driven(x: f64, level: f64) -> f64 {
    let mut bridgerectifier = x.abs() * level;
    if bridgerectifier > 1.57079633 {
        bridgerectifier = 1.57079633;
    }
    bridgerectifier = libm::sin(bridgerectifier);
    let y = if x > 0.0 { bridgerectifier } else { -bridgerectifier };
    y * level
}

/// One channel's four filters, presence, high, mid, low, in each of the two sets.
type Set = [Filter; 4];

/// The plugin's state.
pub struct BassDrive {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    set_al: Set,
    set_bl: Set,
    set_ar: Set,
    set_br: Set,
    flip: bool,
    // What `begin` works out for the loop.
    presence: f64,
    high: f64,
    mid: f64,
    low: f64,
    drive: f64,
}

impl BassDrive {
    pub fn new() -> Self {
        Self {
            a: 0.5,
            b: 0.5,
            c: 0.5,
            d: 0.5,
            e: 0.5,
            set_al: Set::default(),
            set_bl: Set::default(),
            set_ar: Set::default(),
            set_br: Set::default(),
            flip: false,
            presence: 0.0,
            high: 0.0,
            mid: 0.0,
            low: 0.0,
            drive: 0.0,
        }
    }

    #[inline(always)]
    fn channel(&self, set: &mut Set, x: f64) -> f64 {
        let mut sum = 0.0;
        sum += saturate(set[0].run(x * self.presence, &PRESENCE));
        sum += saturate(set[1].run(driven(x, self.high), &HIGH));
        sum += set[2].run(driven(x, self.mid), &MID);
        sum += set[3].run(driven(x, self.low), &LOW);
        let mut y = sum.abs() * self.drive;
        if y > 1.57079633 {
            y = 1.57079633;
        }
        y = libm::sin(y);
        if sum < 0.0 { -y } else { y }
    }
}

impl Default for BassDrive {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for BassDrive {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            3 => self.d = value,
            4 => self.e = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        self.presence = libm::pow(f64::from(self.a), 5.0) * 8.0;
        self.high = libm::pow(f64::from(self.b), 3.0) * 4.0;
        self.mid = libm::pow(f64::from(self.c), 2.0);
        self.low = f64::from(self.d) / 4.0;
        self.drive = f64::from(self.e) * 2.0;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let (x_l, x_r) = (f64::from(left), f64::from(right));
        let (l, r) = if self.flip {
            let (mut sl, mut sr) = (self.set_al, self.set_ar);
            let out = (self.channel(&mut sl, x_l), self.channel(&mut sr, x_r));
            (self.set_al, self.set_ar) = (sl, sr);
            out
        } else {
            let (mut sl, mut sr) = (self.set_bl, self.set_br);
            let out = (self.channel(&mut sl, x_l), self.channel(&mut sr, x_r));
            (self.set_bl, self.set_br) = (sl, sr);
            out
        };
        self.flip = !self.flip;
        [l as f32, r as f32]
    }

    fn clear(&mut self) {
        let (a, b, c, d, e) = (self.a, self.b, self.c, self.d, self.e);
        *self = Self::new();
        (self.a, self.b, self.c, self.d, self.e) = (a, b, c, d, e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(drive: &mut BassDrive, w: f32, n: usize) -> f64 {
        let mut sum = 0.0;
        for t in 0..n {
            if t % 4 == 0 {
                drive.begin();
            }
            let x = libm::sinf(t as f32 * w) * 0.1;
            let y = drive.sample(x, x)[0];
            assert!(y.abs() <= 1.0);
            if t >= n / 2 {
                sum += f64::from(y).powi(2);
            }
        }
        sum / (n / 2) as f64
    }

    #[test]
    fn silence_stays_silence_and_the_low_band_passes_lows() {
        let mut drive = BassDrive::new();
        drive.begin();
        for _ in 0..1000 {
            assert_eq!(drive.sample(0.0, 0.0), [0.0, 0.0]);
        }
        // Only the low band: a tone at about 100 Hz against one at about 7 kHz.
        let only_low = || {
            let mut drive = BassDrive::new();
            for i in 0..3 {
                drive.set(i, 0.0);
            }
            drive.set(3, 1.0);
            drive
        };
        let low = level(&mut only_low(), 0.0142, 40_000);
        let high = level(&mut only_low(), 1.0, 40_000);
        assert!(low > high * 100.0, "{low} {high}");
    }
}
