//! Verbity, Airwindows' dual-mono reverb of twelve delay lines in three Householder blocks, with
//! a "thunder" of low end fed back into it, ported from Surge's copy
//! (libs/airwindows/src/Verbity.h, Verbity.cpp, VerbityProc.cpp; MIT, Chris Johnson).
//!
//! The sound is low-passed by a one-pole filter, then goes through three blocks of four delay
//! lines, each block's four outputs mixed by a Householder matrix (each its own less the other
//! three) into the next, the last block's mixed outputs fed back into the first after being
//! smoothed against the last; the first line also takes a slowly leaking sum of its own feedback
//! (the thunder), which deepens the low end. Then the low pass again, and the mix. The two
//! channels never meet.
//!
//! ```text
//! size = 1.77 A + 0.1                  every line's length a multiple of it
//! regen = 0.0625 + B / 32              the feedback
//! lowpass = (1 - C^2) / sqrt(overallscale);  interpolate = 0.618 C^2
//! thunder = thunder 0.99 - feedback_A (0.3 - 0.22 B) C / 10
//! wet = min(2 D, 1);  dry = min(2 - 2 D, 1)   at 0.5 both are at full level
//! ```
//!
//! At rates past 44.1 kHz it works out a reverb sample only every `floor(rate / 44.1 kHz)`
//! samples (at most 4) and draws a line between them, as the plugin does. Its parameters are
//! all from 0 to 1, as the plugin takes them (it shows them as percent).
//!
//! Where it differs from the plugin: its arrays are cleared whole, where the plugin's constructor
//! clears all but the last sample of each (which the lines never reach), and the plugin's
//! random states are not kept, as its `processReplacing` never uses them.
//!
//! Tested here (a click comes back as a tail, and at mix 0 it is the sound itself) and with
//! every Airwindows kind in mod.rs.

use super::common::{self, zeros};
use super::{Effect, Info, Parameter};

/// The lengths of the plugin's arrays, in the order the sound goes through them: I, J, K, L,
/// then A, B, C, D, then E, F, G, H.
const LENGTHS: [usize; 12] = [6480, 3660, 1720, 680, 9700, 6000, 2320, 940, 15220, 8460, 4540, 3200];
/// Their lengths at size 1.
const DELAYS: [f64; 12] = [3407.0, 1823.0, 859.0, 331.0, 4801.0, 2909.0, 1153.0, 461.0, 7607.0, 4217.0, 2269.0, 1597.0];
/// The first line of each block: I, A, and E.
const I: usize = 0;
const A: usize = 4;
const E: usize = 8;

pub const INFO: Info = Info {
    key: "verbity",
    name: "Verbity",
    title: "Verbity",
    category: "airwindows/ambience",
    order: 265,
    about: "Airwindows' Verbity, ported directly from Surge XT. It's a smooth, dense reverb with a deep, rumbling low end, and each channel has its own reverb. Size sets the space, decay sets how long it rings, and brightness sets how open the top end is. At mix 0.5 the dry sound and the reverb are both at full level, so it adds a space without removing anything.",
    parameters: &[
        Parameter::plain("size", 0.25, "How big the space is, from 0 (small) to 1 (large)."),
        Parameter::plain("decay", 0.0, "How long the reverb rings, from 0 (shorter) to 1 (longer)."),
        Parameter::plain(
            "brightness",
            0.25,
            "From 0 (open and bright) to 1 (dark and smeared, with more of the low rumble).",
        ),
        Parameter::plain(
            "mix",
            0.25,
            "0 is dry, 0.5 is the dry sound and the reverb both at full level, and 1 is all reverb.",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(Verbity::new(rate)),
    memory: |_| size_of::<Verbity>() + 2 * LENGTHS.iter().sum::<usize>() * size_of::<f64>(),
};

pub struct Verbity {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    iir_al: f64,
    iir_bl: f64,
    iir_ar: f64,
    iir_br: f64,
    /// Each channel's twelve lines, in the order of `LENGTHS`.
    left: [Box<[f64]>; 12],
    right: [Box<[f64]>; 12],
    feedback_l: [f64; 4],
    feedback_r: [f64; 4],
    previous_l: [f64; 4],
    previous_r: [f64; 4],
    last_ref_l: [f64; 7],
    last_ref_r: [f64; 7],
    thunder_l: f64,
    thunder_r: f64,
    count: [i32; 12],
    delay: [i32; 12],
    cycle: i32,
    // What `begin` works out for the loop.
    cycle_end: i32,
    regen: f64,
    lowpass: f64,
    interpolate: f64,
    thunder_amount: f64,
    wet: f64,
    dry: f64,
}

impl Verbity {
    pub fn new(sample_rate: f64) -> Self {
        Self { left: LENGTHS.map(zeros), right: LENGTHS.map(zeros), ..Self::unbuffered(sample_rate) }
    }

    /// Everything as the constructor sets it but the arrays, which are empty.
    fn unbuffered(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.25,
            b: 0.0,
            c: 0.25,
            d: 0.25,
            iir_al: 0.0,
            iir_bl: 0.0,
            iir_ar: 0.0,
            iir_br: 0.0,
            left: std::array::from_fn(|_| Box::default()),
            right: std::array::from_fn(|_| Box::default()),
            feedback_l: [0.0; 4],
            feedback_r: [0.0; 4],
            previous_l: [0.0; 4],
            previous_r: [0.0; 4],
            last_ref_l: [0.0; 7],
            last_ref_r: [0.0; 7],
            thunder_l: 0.0,
            thunder_r: 0.0,
            count: [1; 12],
            delay: [0; 12],
            cycle: 0,
            cycle_end: 1,
            regen: 0.0,
            lowpass: 0.0,
            interpolate: 0.0,
            thunder_amount: 0.0,
            wet: 0.0,
            dry: 0.0,
        }
    }

    /// One block of four lines, `first` to `first + 3`, written with `inputs` and read back.
    #[inline(always)]
    fn block(&mut self, first: usize, inputs_l: [f64; 4], inputs_r: [f64; 4]) -> ([f64; 4], [f64; 4]) {
        for n in 0..4 {
            let at = self.count[first + n] as usize;
            self.left[first + n][at] = inputs_l[n];
            self.right[first + n][at] = inputs_r[n];
        }
        for n in first..first + 4 {
            self.count[n] += 1;
            if self.count[n] < 0 || self.count[n] > self.delay[n] {
                self.count[n] = 0;
            }
        }
        let mut out_l = [0.0; 4];
        let mut out_r = [0.0; 4];
        for n in 0..4 {
            let (count, delay) = (self.count[first + n], self.delay[first + n]);
            let at = (count - if count > delay { delay + 1 } else { 0 }) as usize;
            out_l[n] = self.left[first + n][at];
            out_r[n] = self.right[first + n][at];
        }
        (out_l, out_r)
    }
}

/// Each of four less the other three, as the plugin mixes a block's outputs.
#[inline(always)]
fn mixed(o: [f64; 4]) -> [f64; 4] {
    [o[0] - (o[1] + o[2] + o[3]), o[1] - (o[0] + o[2] + o[3]), o[2] - (o[0] + o[1] + o[3]), o[3] - (o[0] + o[1] + o[2])]
}

/// A one-pole low pass, flushed near nothing as the plugin does.
#[inline(always)]
fn one_pole(iir: &mut f64, x: f64, coefficient: f64) -> f64 {
    if iir.abs() < 1.18e-37 {
        *iir = 0.0;
    }
    *iir = (*iir * (1.0 - coefficient)) + (x * coefficient);
    *iir
}

impl Effect for Verbity {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            3 => self.d = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let overallscale = common::overallscale(self.sample_rate);
        let cycle_end = (libm::floor(overallscale) as i32).clamp(1, 4);
        if self.cycle > cycle_end - 1 {
            self.cycle = cycle_end - 1;
        }
        self.cycle_end = cycle_end;
        let (a, b, c, d) = (f64::from(self.a), f64::from(self.b), f64::from(self.c), f64::from(self.d));
        let size = (a * 1.77) + 0.1;
        self.regen = 0.0625 + (b * 0.03125);
        self.lowpass = (1.0 - libm::pow(c, 2.0)) / libm::sqrt(overallscale);
        self.interpolate = libm::pow(c, 2.0) * 0.618033988749894848204586;
        self.thunder_amount = (0.3 - (b * 0.22)) * c * 0.1;
        let wet = d * 2.0;
        let dry = 2.0 - wet;
        self.wet = wet.clamp(0.0, 1.0);
        self.dry = dry.clamp(0.0, 1.0);
        for (delay, base) in self.delay.iter_mut().zip(DELAYS) {
            *delay = (base * size) as i32;
        }
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        let mut dry_l = input_l;
        let mut dry_r = input_r;

        let lowpass = self.lowpass;
        input_l = one_pole(&mut self.iir_al, input_l, lowpass);
        input_r = one_pole(&mut self.iir_ar, input_r, lowpass);

        self.cycle += 1;
        if self.cycle == self.cycle_end {
            let interpolate = self.interpolate;
            for (feedback, previous) in
                [(&mut self.feedback_l, &mut self.previous_l), (&mut self.feedback_r, &mut self.previous_r)]
            {
                for n in 0..4 {
                    feedback[n] = (feedback[n] * (1.0 - interpolate)) + (previous[n] * interpolate);
                    previous[n] = feedback[n];
                }
            }
            self.thunder_l = (self.thunder_l * 0.99) - (self.feedback_l[0] * self.thunder_amount);
            self.thunder_r = (self.thunder_r * 0.99) - (self.feedback_r[0] * self.thunder_amount);
            let regen = self.regen;
            let (fl, fr) = (self.feedback_l, self.feedback_r);
            let (o1l, o1r) = self.block(
                I,
                [
                    input_l + ((fl[0] + self.thunder_l) * regen),
                    input_l + (fl[1] * regen),
                    input_l + (fl[2] * regen),
                    input_l + (fl[3] * regen),
                ],
                [
                    input_r + ((fr[0] + self.thunder_r) * regen),
                    input_r + (fr[1] * regen),
                    input_r + (fr[2] * regen),
                    input_r + (fr[3] * regen),
                ],
            );
            let (o2l, o2r) = self.block(A, mixed(o1l), mixed(o1r));
            let (o3l, o3r) = self.block(E, mixed(o2l), mixed(o2r));
            self.feedback_l = mixed(o3l);
            self.feedback_r = mixed(o3r);
            input_l = (o3l[0] + o3l[1] + o3l[2] + o3l[3]) / 8.0;
            input_r = (o3r[0] + o3r[1] + o3r[2] + o3r[3]) / 8.0;
            for (r, input) in [(&mut self.last_ref_l, input_l), (&mut self.last_ref_r, input_r)] {
                match self.cycle_end {
                    4 => {
                        r[0] = r[4];
                        r[2] = (r[0] + input) / 2.0;
                        r[1] = (r[0] + r[2]) / 2.0;
                        r[3] = (r[2] + input) / 2.0;
                        r[4] = input;
                    }
                    3 => {
                        r[0] = r[3];
                        r[2] = (r[0] + r[0] + input) / 3.0;
                        r[1] = (r[0] + input + input) / 3.0;
                        r[3] = input;
                    }
                    2 => {
                        r[0] = r[2];
                        r[1] = (r[0] + input) / 2.0;
                        r[2] = input;
                    }
                    _ => r[0] = input,
                }
            }
            self.cycle = 0;
        }
        input_l = self.last_ref_l[self.cycle as usize];
        input_r = self.last_ref_r[self.cycle as usize];

        input_l = one_pole(&mut self.iir_bl, input_l, lowpass);
        input_r = one_pole(&mut self.iir_br, input_r, lowpass);

        if self.wet < 1.0 {
            input_l *= self.wet;
            input_r *= self.wet;
        }
        if self.dry < 1.0 {
            dry_l *= self.dry;
            dry_r *= self.dry;
        }
        input_l += dry_l;
        input_r += dry_r;
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let mut fresh = Self::unbuffered(self.sample_rate);
        std::mem::swap(&mut fresh.left, &mut self.left);
        std::mem::swap(&mut fresh.right, &mut self.right);
        for line in fresh.left.iter_mut().chain(fresh.right.iter_mut()) {
            line.fill(0.0);
        }
        (fresh.a, fresh.b, fresh.c, fresh.d) = (self.a, self.b, self.c, self.d);
        *self = fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut Verbity, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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

    #[test]
    fn a_click_comes_back_as_a_tail() {
        let mut verbity = Verbity::new(44_100.0);
        (verbity.a, verbity.b, verbity.d) = (1.0, 1.0, 1.0);
        let out = run(&mut verbity, |t| if t < 4 { 1.0 } else { 0.0 }, 2 * 44_100);
        let energy = |range: std::ops::Range<usize>| out[range].iter().map(|s| f64::from(s[0]).powi(2)).sum::<f64>();
        let early = energy(0..22_050);
        let late = energy(44_100..66_150);
        assert!(early > 0.0 && late > early * 1e-6, "{early} {late}");
        // Nothing comes back before the shortest path through the three blocks.
        let shortest = ((331.0 + 461.0 + 1597.0) * 1.87) as usize;
        assert!(out[..shortest - 10].iter().all(|s| s[0].abs() < 1e-6));
    }

    #[test]
    fn at_mix_0_it_is_the_sound() {
        let mut verbity = Verbity::new(96_000.0);
        verbity.d = 0.0;
        let input = |t: usize| libm::sinf(t as f32 * 0.03) * 0.5;
        for (t, s) in run(&mut verbity, input, 4800).iter().enumerate() {
            assert_eq!(s[0], input(t));
        }
    }
}
