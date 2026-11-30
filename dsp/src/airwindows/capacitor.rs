//! Capacitor, Airwindows' low pass and high pass of simple one-pole filters, ported from Surge's
//! copy (libs/airwindows/src/Capacitor.h, Capacitor.cpp, CapacitorProc.cpp; MIT, Chris Johnson).
//!
//! Each channel goes through three stages, each a one-pole high pass taken away and then a
//! one-pole low pass. The first stage is always the same filter; the second and third come from
//! a set of five that it cycles through over six samples (a "gearbox"), so that each filter runs
//! at a fraction of the rate and the slope is steeper and softer than three poles at full rate:
//!
//! ```text
//! sample n:    first   second               third
//!              A       B if n even, else C  D, E, F as n mod 3 is 0, 1, 2
//! hp = hp (1 - highpass) + x highpass;  x -= hp
//! lp = lp (1 - lowpass) + x lowpass;    x = lp
//! ```
//!
//! The coefficients are the controls squared, `lowpass = A^2` and `highpass = B^2`, not scaled
//! with the sample rate (at 1 the low pass passes everything), and each glides to where it is set
//! at a speed of its own, `300 / (|last - new| + 1)` samples' worth of smoothing, worked out
//! once for each call of the plugin. The mix glides the same way.
//!
//! Tested here (at its defaults it passes the sound untouched; the low pass dulls a high sine
//! and the high pass a low one) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "capacitor",
    name: "Capacitor",
    title: "Capacitor",
    category: "airwindows/filter",
    order: 410,
    about: "Airwindows' Capacitor, ported directly from Surge XT. It's a low pass and a high pass made of plain one-pole filters, run alternately so that they roll off softly, like the simple capacitor filters of old consoles. It's gentle and natural for removing harshness or mud from a sound. With the low pass at its top and the high pass at its bottom, it does nothing.",
    parameters: &[
        Parameter::plain(
            "lowpass",
            1.0,
            "How much the low pass lets through, from 0 (almost nothing) to 1 (everything).",
        ),
        Parameter::plain(
            "highpass",
            0.0,
            "How much the high pass removes from the low end, from 0 (nothing) to 1 (everything except the highs).",
        ),
        Parameter::plain("mix", 1.0, "How much of the filtered sound is in the output, from 0 (dry) to 1."),
    ],
    flush_denormals: false,
    make: |_| Box::new(Capacitor::new()),
    memory: |_| size_of::<Capacitor>(),
};

/// The plugin's state, in its names: each channel's filters A to F.
pub struct Capacitor {
    a: f32,
    b: f32,
    c: f32,
    iir_highpass_l: [f64; 6],
    iir_lowpass_l: [f64; 6],
    iir_highpass_r: [f64; 6],
    iir_lowpass_r: [f64; 6],
    count: i32,
    lowpass_chase: f64,
    highpass_chase: f64,
    wet_chase: f64,
    lowpass_amount: f64,
    highpass_amount: f64,
    wet: f64,
    last_lowpass: f64,
    last_highpass: f64,
    last_wet: f64,
    // What `begin` works out for the loop.
    lowpass_speed: f64,
    highpass_speed: f64,
    wet_speed: f64,
}

impl Capacitor {
    pub fn new() -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 1.0,
            iir_highpass_l: [0.0; 6],
            iir_lowpass_l: [0.0; 6],
            iir_highpass_r: [0.0; 6],
            iir_lowpass_r: [0.0; 6],
            count: 0,
            lowpass_chase: 0.0,
            highpass_chase: 0.0,
            wet_chase: 0.0,
            lowpass_amount: 1.0,
            highpass_amount: 0.0,
            wet: 1.0,
            last_lowpass: 1000.0,
            last_highpass: 1000.0,
            last_wet: 1000.0,
            lowpass_speed: 0.0,
            highpass_speed: 0.0,
            wet_speed: 0.0,
        }
    }
}

impl Default for Capacitor {
    fn default() -> Self {
        Self::new()
    }
}

/// One stage: filter `n`'s high pass taken away, then its low pass.
#[inline(always)]
fn stage(hp: &mut [f64; 6], lp: &mut [f64; 6], n: usize, x: f64, coefficients: [f64; 4]) -> f64 {
    let [highpass, inv_highpass, lowpass, inv_lowpass] = coefficients;
    hp[n] = (hp[n] * inv_highpass) + (x * highpass);
    let x = x - hp[n];
    lp[n] = (lp[n] * inv_lowpass) + (x * lowpass);
    lp[n]
}

impl Effect for Capacitor {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        self.lowpass_chase = libm::pow(f64::from(self.a), 2.0);
        self.highpass_chase = libm::pow(f64::from(self.b), 2.0);
        self.wet_chase = f64::from(self.c);
        self.lowpass_speed = 300.0 / ((self.last_lowpass - self.lowpass_chase).abs() + 1.0);
        self.highpass_speed = 300.0 / ((self.last_highpass - self.highpass_chase).abs() + 1.0);
        self.wet_speed = 300.0 / ((self.last_wet - self.wet_chase).abs() + 1.0);
        self.last_lowpass = self.lowpass_chase;
        self.last_highpass = self.highpass_chase;
        self.last_wet = self.wet_chase;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        let dry_l = left;
        let dry_r = right;

        self.lowpass_amount =
            ((self.lowpass_amount * self.lowpass_speed) + self.lowpass_chase) / (self.lowpass_speed + 1.0);
        let inv_lowpass = 1.0 - self.lowpass_amount;
        self.highpass_amount =
            ((self.highpass_amount * self.highpass_speed) + self.highpass_chase) / (self.highpass_speed + 1.0);
        let inv_highpass = 1.0 - self.highpass_amount;
        self.wet = ((self.wet * self.wet_speed) + self.wet_chase) / (self.wet_speed + 1.0);
        let dry = 1.0 - self.wet;

        self.count += 1;
        if self.count > 5 {
            self.count = 0;
        }
        let coefficients = [self.highpass_amount, inv_highpass, self.lowpass_amount, inv_lowpass];
        // A always, then B or C, then D, E, or F.
        let stages = [0, if self.count % 2 == 0 { 1 } else { 2 }, 3 + (self.count % 3) as usize];
        for n in stages {
            input_l = stage(&mut self.iir_highpass_l, &mut self.iir_lowpass_l, n, input_l, coefficients);
        }
        for n in stages {
            input_r = stage(&mut self.iir_highpass_r, &mut self.iir_lowpass_r, n, input_r, coefficients);
        }

        input_l = (f64::from(dry_l) * dry) + (input_l * self.wet);
        input_r = (f64::from(dry_r) * dry) + (input_r * self.wet);
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b, c) = (self.a, self.b, self.c);
        *self = Self::new();
        (self.a, self.b, self.c) = (a, b, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut Capacitor, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
        (0..n)
            .map(|t| {
                if t % 4 == 0 {
                    effect.begin();
                }
                let x = input(t);
                effect.sample(x, x)
            })
            .collect()
    }

    fn level(out: &[[f32; 2]]) -> f64 {
        out.iter().map(|s| f64::from(s[0]).powi(2)).sum::<f64>() / out.len() as f64
    }

    #[test]
    fn at_its_defaults_it_is_the_sound() {
        let mut capacitor = Capacitor::new();
        let input = |t: usize| libm::sinf(t as f32 * 0.3) * 0.5;
        for (t, s) in run(&mut capacitor, input, 4800).iter().enumerate() {
            assert_eq!(s[0], input(t));
        }
    }

    #[test]
    fn the_low_pass_dulls_highs_and_the_high_pass_lows() {
        let high = |t: usize| libm::sinf(t as f32 * 2.0) * 0.5;
        let low = |t: usize| libm::sinf(t as f32 * 0.005) * 0.5;
        let mut capacitor = Capacitor::new();
        capacitor.set(0, 0.2);
        let dulled = level(&run(&mut capacitor, high, 20_000)[10_000..]);
        assert!(dulled < 0.125 * 0.01, "{dulled}");
        let mut capacitor = Capacitor::new();
        capacitor.set(1, 0.5);
        let thinned = level(&run(&mut capacitor, low, 40_000)[20_000..]);
        assert!(thinned < 0.125 * 0.01, "{thinned}");
    }
}
