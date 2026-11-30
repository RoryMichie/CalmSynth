//! Chamber, Airwindows' reverb of twelve delay lines whose lengths are all in the golden ratio,
//! ported from Surge's copy (libs/airwindows/src/Chamber.h, Chamber.cpp, ChamberProc.cpp; MIT,
//! Chris Johnson).
//!
//! The sound is high-passed and low-passed by one-pole filters, then goes through three blocks
//! of four delay lines, each block's four outputs mixed by a Householder matrix (each its own
//! less the other three) into the next, the last block's mixed outputs fed back into the first
//! after being smoothed against the last sample's; then the low pass again, and the mix.
//!
//! ```text
//! size = 0.9 A^2 + 0.1;  line E = 19900 size samples, and each next line 0.618 of the last
//! regen = (1 - (1 - B)^6) 0.123        the feedback
//! highpass = C^2 / sqrt(overallscale);  lowpass = (1 - D^2) / sqrt(overallscale)
//! interpolate = 0.382 size             how much the feedback is smoothed
//! wet = min(2 E, 1);  dry = min(2 - 2 E, 1)   at 0.5 both are at full level
//! ```
//!
//! At rates past 44.1 kHz it works out a reverb sample only every `floor(rate / 44.1 kHz)`
//! samples (at most 4), draws a line between them and averages it, as the plugin does.
//! Its parameters are all from 0 to 1, as the plugin takes them (it shows them as percent).
//!
//! Where it differs from the plugin: its arrays are cleared whole, where the plugin's constructor
//! clears all but the last sample of each (which the lines never reach), and the plugin's
//! random states are not kept, as its `processReplacing` never uses them.
//!
//! Tested here (a click comes back as a tail, and at wetness 0 it is the sound itself) and with
//! every Airwindows kind in mod.rs.

use super::common::{self, zeros};
use super::{Effect, Info, Parameter};

/// The lengths of the plugin's arrays, in the order the sound goes through them: I, J, K, L,
/// then A, B, C, D, then E, F, G, H.
const LENGTHS: [usize; 12] = [426, 264, 163, 101, 2916, 1804, 1115, 689, 20000, 12361, 7640, 4722];
/// The first line of each block: I, A, and E.
const I: usize = 0;
const A: usize = 4;
const E: usize = 8;

pub const INFO: Info = Info {
    key: "chamber",
    name: "Chamber",
    title: "Chamber",
    category: "airwindows/ambience",
    order: 223,
    about: "Airwindows' Chamber, ported directly from Surge XT. It's a reverb made of delay lines tuned to the golden ratio. It ranges from a chunky slapback when small and short to a smooth tail that can sustain almost forever. Bigness sets the room size, and longness sets how long it rings. Liteness thins out its lows, and darkness thins out its highs. At a wetness of 0.5 the dry sound and the reverb are both at full level, so it adds a space without removing anything.",
    parameters: &[
        Parameter::plain("bigness", 0.35, "How big the chamber is, from 0 (small and slapback-like) to 1 (large)."),
        Parameter::plain("longness", 0.35, "How long the reverb rings, from 0 (a single pass) to 1 (the longest)."),
        Parameter::plain("liteness", 0.35, "A high pass before the reverb, from 0 (none) to 1 (thin)."),
        Parameter::plain("darkness", 0.35, "A low pass around the reverb, from 0 (open) to 1 (very dark)."),
        Parameter::plain(
            "wetness",
            0.35,
            "From 0 (dry) to 1 (only reverb). At 0.5 the dry sound and the reverb are both at full level.",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(Chamber::new(rate)),
    memory: |_| size_of::<Chamber>() + 2 * LENGTHS.iter().sum::<usize>() * size_of::<f64>(),
};

pub struct Chamber {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    iir_al: f64,
    iir_bl: f64,
    iir_cl: f64,
    iir_ar: f64,
    iir_br: f64,
    iir_cr: f64,
    /// Each channel's twelve lines, in the order of `LENGTHS`.
    left: [Box<[f64]>; 12],
    right: [Box<[f64]>; 12],
    feedback_l: [f64; 4],
    feedback_r: [f64; 4],
    previous_l: [f64; 4],
    previous_r: [f64; 4],
    last_ref_l: [f64; 10],
    last_ref_r: [f64; 10],
    count: [i32; 12],
    delay: [i32; 12],
    cycle: i32,
    // What `begin` works out for the loop.
    cycle_end: i32,
    regen: f64,
    highpass: f64,
    lowpass: f64,
    interpolate: f64,
    wet: f64,
    dry: f64,
}

impl Chamber {
    pub fn new(sample_rate: f64) -> Self {
        Self { left: LENGTHS.map(zeros), right: LENGTHS.map(zeros), ..Self::unbuffered(sample_rate) }
    }

    /// Everything as the constructor sets it but the arrays, which are empty.
    fn unbuffered(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.35,
            b: 0.35,
            c: 0.35,
            d: 0.35,
            e: 0.35,
            iir_al: 0.0,
            iir_bl: 0.0,
            iir_cl: 0.0,
            iir_ar: 0.0,
            iir_br: 0.0,
            iir_cr: 0.0,
            left: std::array::from_fn(|_| Box::default()),
            right: std::array::from_fn(|_| Box::default()),
            feedback_l: [0.0; 4],
            feedback_r: [0.0; 4],
            previous_l: [0.0; 4],
            previous_r: [0.0; 4],
            last_ref_l: [0.0; 10],
            last_ref_r: [0.0; 10],
            count: [1; 12],
            delay: [0; 12],
            cycle: 0,
            cycle_end: 1,
            regen: 0.0,
            highpass: 0.0,
            lowpass: 0.0,
            interpolate: 0.0,
            wet: 0.0,
            dry: 0.0,
        }
    }

    /// Advance line `n`'s place, as the plugin does after writing.
    #[inline(always)]
    fn advance(&mut self, n: usize) {
        self.count[n] += 1;
        if self.count[n] < 0 || self.count[n] > self.delay[n] {
            self.count[n] = 0;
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
        for n in 0..4 {
            self.advance(first + n);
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

impl Effect for Chamber {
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
        let overallscale = common::overallscale(self.sample_rate);
        let cycle_end = (libm::floor(overallscale) as i32).clamp(1, 4);
        if self.cycle > cycle_end - 1 {
            self.cycle = cycle_end - 1;
        }
        self.cycle_end = cycle_end;
        let (a, b, c, d, e) =
            (f64::from(self.a), f64::from(self.b), f64::from(self.c), f64::from(self.d), f64::from(self.e));
        let size = (libm::pow(a, 2.0) * 0.9) + 0.1;
        self.regen = (1.0 - libm::pow(1.0 - b, 6.0)) * 0.123;
        self.highpass = libm::pow(c, 2.0) / libm::sqrt(overallscale);
        self.lowpass = (1.0 - libm::pow(d, 2.0)) / libm::sqrt(overallscale);
        self.interpolate = size * 0.381966011250105;
        let wet = e * 2.0;
        let dry = 2.0 - wet;
        self.wet = wet.clamp(0.0, 1.0);
        self.dry = dry.clamp(0.0, 1.0);

        // E, F, G, H, A, B, C, D, I, J, K, L: each 0.618 of the last, truncated each time.
        let mut delay = (19900.0 * size) as i32;
        for n in [E, E + 1, E + 2, E + 3, A, A + 1, A + 2, A + 3, I, I + 1, I + 2, I + 3] {
            if n != E {
                delay = (f64::from(delay) * 0.618033988749894848204586) as i32;
            }
            self.delay[n] = delay;
        }
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        let mut dry_l = input_l;
        let mut dry_r = input_r;

        let highpass = self.highpass;
        input_l -= one_pole(&mut self.iir_cl, input_l, highpass);
        input_r -= one_pole(&mut self.iir_cr, input_r, highpass);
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
            let regen = self.regen;
            let (fl, fr) = (self.feedback_l, self.feedback_r);
            let (o1l, o1r) = self.block(
                I,
                [input_l + fl[0] * regen, input_l + fl[1] * regen, input_l + fl[2] * regen, input_l + fl[3] * regen],
                [input_r + fr[0] * regen, input_r + fr[1] * regen, input_r + fr[2] * regen, input_r + fr[3] * regen],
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

        // The multi-pole average, falling through from the rate's case to 2: slots 7, 6, 5 at
        // four times 44.1 kHz, 6, 5 at three, 5 at two, none at one.
        for (r, x) in [(&mut self.last_ref_l, &mut input_l), (&mut self.last_ref_r, &mut input_r)] {
            for slot in (5..=(self.cycle_end + 3) as usize).rev() {
                r[8] = *x;
                *x = (*x + r[slot]) * 0.5;
                r[slot] = r[8];
            }
        }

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
        (fresh.a, fresh.b, fresh.c, fresh.d, fresh.e) = (self.a, self.b, self.c, self.d, self.e);
        *self = fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut Chamber, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
        let mut chamber = Chamber::new(44_100.0);
        (chamber.b, chamber.c, chamber.e) = (0.9, 0.0, 1.0);
        let out = run(&mut chamber, |t| if t < 4 { 1.0 } else { 0.0 }, 2 * 44_100);
        let energy = |range: std::ops::Range<usize>| out[range].iter().map(|s| f64::from(s[0]).powi(2)).sum::<f64>();
        let early = energy(0..22_050);
        let late = energy(44_100..66_150);
        assert!(early > 0.0 && late > early * 1e-6, "{early} {late}");
    }

    #[test]
    fn at_wetness_0_it_is_the_sound() {
        let mut chamber = Chamber::new(96_000.0);
        chamber.e = 0.0;
        let input = |t: usize| libm::sinf(t as f32 * 0.03) * 0.5;
        for (t, s) in run(&mut chamber, input, 4800).iter().enumerate() {
            assert_eq!(s[0], input(t));
        }
    }
}
