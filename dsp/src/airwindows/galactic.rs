//! Galactic, Airwindows' huge, dark, modulated reverb, ported from Surge's copy
//! (libs/airwindows/src/Galactic.h, Galactic.cpp, GalacticProc.cpp; MIT, Chris Johnson).
//!
//! The sound goes through a short delay swept by a slow sine, which is its vibrato, and a one-pole
//! low pass; then through three blocks of four delay lines, each block's four mixed by a
//! Householder-like matrix (each output is its own line less the other three), the last block's
//! outputs fed back into the first, crossed between left and right; then the low pass again, and
//! the mix.
//!
//! ```text
//! regen = 1/16 + (1 - replace) / 16     feedback; replace turns the tail over faster
//! attenuate = (1 - regen / 0.125) * 1.333
//! lowpass = (brightness + 0.00001)^2 / sqrt(overallscale)
//! drift = modulation^3 / 1000           the vibrato's speed
//! size = 1.77 size + 0.1                every line's length a multiple of it
//! wet = 1 - (1 - mix)^3
//! ```
//!
//! At rates past 44.1 kHz it works out a reverb sample only every `floor(rate / 44.1 kHz)`
//! samples (at most 4) and draws a line between them, as the plugin does. The vibrato's speed is
//! set by the left random state (`oldfpd`), which the plugin never steps here, so it is the
//! seed's: [`common::seeds`].
//!
//! Where it differs from the plugin: its arrays are cleared whole, where the plugin's constructor
//! clears all but the last sample of each (which the lines never reach at the largest size).
//!
//! Tested here (a short click comes back as a long tail, and fully dry it is the sound itself)
//! and with every Airwindows kind in testing/tests/airwindows.rs.

use super::common::{self, zeros};
use super::{Effect, Info, Parameter};

/// The lengths of the plugin's arrays: I, J, K, L, A, B, C, D, E, F, G, H in each channel, and
/// the vibrato's M.
const LENGTHS: [usize; 12] = [6480, 3660, 1720, 680, 9700, 6000, 2320, 940, 15220, 8460, 4540, 3200];
const M_LENGTH: usize = 3111;

pub const INFO: Info = Info {
    key: "galactic",
    name: "Galactic",
    title: "Galactic",
    category: "airwindows/ambience",
    order: 227,
    about: "Airwindows' Galactic, ported directly from Surge XT. It's a huge, dark reverb made of twelve delay lines in three blocks with feedback. Its predelay is swept slowly, which adds a gentle chorus to the tail. The tail lasts a very long time and fills the space behind a sound. Replace sets how soon new sound replaces the tail, and size sets how large the space is.",
    parameters: &[
        Parameter::plain(
            "replace",
            0.5,
            "How soon new sound replaces the tail, from 0 to 1. At 0 the tail lasts longest, and at 1 it is replaced fastest.",
        ),
        Parameter::plain(
            "brightness",
            0.5,
            "The low pass before and after the reverb, from 0 (very dark) to 1 (open).",
        ),
        Parameter::plain(
            "modulation",
            0.5,
            "How fast the predelay's vibrato sweeps, from 0 (no movement) to 1. It adds a slow pitch drift to the tail.",
        ),
        Parameter::plain(
            "size",
            1.0,
            "How long the delay lines are, from 0 (a small room) to 1 (the plugin's largest space).",
        ),
        Parameter::plain(
            "mix",
            1.0,
            "How much of the reverb is in the output, from 0 (only the dry sound) to 1 (only the reverb).",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(Galactic::new(rate)),
    memory: |_| size_of::<Galactic>() + (2 * LENGTHS.iter().sum::<usize>() + 2 * M_LENGTH) * size_of::<f64>(),
};

/// The plugin's state, in its names.
pub struct Galactic {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    iir_al: f64,
    iir_bl: f64,
    iir_ar: f64,
    iir_br: f64,
    /// Each channel's twelve lines, I, J, K, L, A, B, C, D, E, F, G, H.
    left: [Box<[f64]>; 12],
    right: [Box<[f64]>; 12],
    aml: Box<[f64]>,
    amr: Box<[f64]>,
    feedback_l: [f64; 4],
    feedback_r: [f64; 4],
    last_ref_l: [f64; 7],
    last_ref_r: [f64; 7],
    /// Each line's place and length, in the order of `left`.
    count: [i32; 12],
    delay: [i32; 12],
    count_m: i32,
    delay_m: i32,
    cycle: i32,
    vib_m: f64,
    oldfpd: f64,
    fpd_l: u32,
    // What `begin` works out for the loop.
    cycle_end: i32,
    regen: f64,
    attenuate: f64,
    lowpass: f64,
    drift: f64,
    wet: f64,
}

/// The first line of each block in `left`, `right`, `count`, and `delay`: I (then J, K, L), A
/// (B, C, D), and E (F, G, H).
const I: usize = 0;
const A: usize = 4;
const E: usize = 8;

impl Galactic {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            left: LENGTHS.map(zeros),
            right: LENGTHS.map(zeros),
            aml: zeros(M_LENGTH),
            amr: zeros(M_LENGTH),
            ..Self::unbuffered(sample_rate)
        }
    }

    /// Line `n`'s sample at its place, as the plugin reads it.
    #[inline(always)]
    fn read(line: &[f64], count: i32, delay: i32) -> f64 {
        line[(count - if count > delay { delay + 1 } else { 0 }) as usize]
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
            out_l[n] = Self::read(&self.left[first + n], count, delay);
            out_r[n] = Self::read(&self.right[first + n], count, delay);
        }
        (out_l, out_r)
    }
}

/// Each of four less the other three, as the plugin mixes a block's outputs.
#[inline(always)]
fn mixed(o: [f64; 4]) -> [f64; 4] {
    [o[0] - (o[1] + o[2] + o[3]), o[1] - (o[0] + o[2] + o[3]), o[2] - (o[0] + o[1] + o[3]), o[3] - (o[0] + o[1] + o[2])]
}

impl Effect for Galactic {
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
        let mut cycle_end = libm::floor(overallscale) as i32;
        cycle_end = cycle_end.clamp(1, 4);
        if self.cycle > cycle_end - 1 {
            self.cycle = cycle_end - 1;
        }
        self.cycle_end = cycle_end;
        let (a, b, c, d, e) =
            (f64::from(self.a), f64::from(self.b), f64::from(self.c), f64::from(self.d), f64::from(self.e));
        self.regen = 0.0625 + ((1.0 - a) * 0.0625);
        self.attenuate = (1.0 - (self.regen / 0.125)) * 1.333;
        self.lowpass = libm::pow(1.00001 - (1.0 - b), 2.0) / libm::sqrt(overallscale);
        self.drift = libm::pow(c, 3.0) * 0.001;
        let size = (d * 1.77) + 0.1;
        self.wet = 1.0 - libm::pow(1.0 - e, 3.0);
        for (delay, base) in self
            .delay
            .iter_mut()
            .zip([3407.0, 1823.0, 859.0, 331.0, 4801.0, 2909.0, 1153.0, 461.0, 7607.0, 4217.0, 2269.0, 1597.0])
        {
            *delay = (base * size) as i32;
        }
        self.delay_m = 256;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        let dry_l = input_l;
        let dry_r = input_r;

        self.vib_m += self.oldfpd * self.drift;
        if self.vib_m > (std::f64::consts::PI * 2.0) {
            self.vib_m = 0.0;
            self.oldfpd = 0.4294967295 + (f64::from(self.fpd_l) * 0.0000000000618);
        }

        let m = self.count_m as usize;
        self.aml[m] = input_l * self.attenuate;
        self.amr[m] = input_r * self.attenuate;
        self.count_m += 1;
        if self.count_m < 0 || self.count_m > self.delay_m {
            self.count_m = 0;
        }

        let offset_ml = (libm::sin(self.vib_m) + 1.0) * 127.0;
        let offset_mr = (libm::sin(self.vib_m + (std::f64::consts::PI / 2.0)) + 1.0) * 127.0;
        let working_ml = (f64::from(self.count_m) + offset_ml) as i32;
        let working_mr = (f64::from(self.count_m) + offset_mr) as i32;
        let dm = self.delay_m;
        let wrap = |w: i32| (w - if w > dm { dm + 1 } else { 0 }) as usize;
        let frac_l = offset_ml - libm::floor(offset_ml);
        let frac_r = offset_mr - libm::floor(offset_mr);
        let mut interpol_ml = self.aml[wrap(working_ml)] * (1.0 - frac_l);
        interpol_ml += self.aml[wrap(working_ml + 1)] * frac_l;
        let mut interpol_mr = self.amr[wrap(working_mr)] * (1.0 - frac_r);
        interpol_mr += self.amr[wrap(working_mr + 1)] * frac_r;
        input_l = interpol_ml;
        input_r = interpol_mr;

        let lowpass = self.lowpass;
        if self.iir_al.abs() < 1.18e-37 {
            self.iir_al = 0.0;
        }
        self.iir_al = (self.iir_al * (1.0 - lowpass)) + (input_l * lowpass);
        input_l = self.iir_al;
        if self.iir_ar.abs() < 1.18e-37 {
            self.iir_ar = 0.0;
        }
        self.iir_ar = (self.iir_ar * (1.0 - lowpass)) + (input_r * lowpass);
        input_r = self.iir_ar;

        self.cycle += 1;
        if self.cycle == self.cycle_end {
            let regen = self.regen;
            let (fl, fr) = (self.feedback_l, self.feedback_r);
            // Each channel's first block is fed the other's feedback.
            let (o1l, o1r) = self.block(
                I,
                [input_l + fr[0] * regen, input_l + fr[1] * regen, input_l + fr[2] * regen, input_l + fr[3] * regen],
                [input_r + fl[0] * regen, input_r + fl[1] * regen, input_r + fl[2] * regen, input_r + fl[3] * regen],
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

        if self.iir_bl.abs() < 1.18e-37 {
            self.iir_bl = 0.0;
        }
        self.iir_bl = (self.iir_bl * (1.0 - lowpass)) + (input_l * lowpass);
        input_l = self.iir_bl;
        if self.iir_br.abs() < 1.18e-37 {
            self.iir_br = 0.0;
        }
        self.iir_br = (self.iir_br * (1.0 - lowpass)) + (input_r * lowpass);
        input_r = self.iir_br;

        if self.wet < 1.0 {
            input_l = (input_l * self.wet) + (dry_l * (1.0 - self.wet));
            input_r = (input_r * self.wet) + (dry_r * (1.0 - self.wet));
        }
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let mut fresh = Self::unbuffered(self.sample_rate);
        std::mem::swap(&mut fresh.left, &mut self.left);
        std::mem::swap(&mut fresh.right, &mut self.right);
        std::mem::swap(&mut fresh.aml, &mut self.aml);
        std::mem::swap(&mut fresh.amr, &mut self.amr);
        for line in fresh.left.iter_mut().chain(fresh.right.iter_mut()).chain([&mut fresh.aml, &mut fresh.amr]) {
            line.fill(0.0);
        }
        (fresh.a, fresh.b, fresh.c, fresh.d, fresh.e) = (self.a, self.b, self.c, self.d, self.e);
        *self = fresh;
    }
}

impl Galactic {
    /// Everything as the constructor sets it but the arrays, which are empty: what `new` fills
    /// in, and what `clear` gives the arrays it has, cleared, without allocating.
    fn unbuffered(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.5,
            b: 0.5,
            c: 0.5,
            d: 1.0,
            e: 1.0,
            iir_al: 0.0,
            iir_bl: 0.0,
            iir_ar: 0.0,
            iir_br: 0.0,
            left: std::array::from_fn(|_| Box::default()),
            right: std::array::from_fn(|_| Box::default()),
            aml: Box::default(),
            amr: Box::default(),
            feedback_l: [0.0; 4],
            feedback_r: [0.0; 4],
            last_ref_l: [0.0; 7],
            last_ref_r: [0.0; 7],
            count: [1; 12],
            delay: [0; 12],
            count_m: 1,
            delay_m: 256,
            cycle: 0,
            vib_m: 3.0,
            oldfpd: 429496.7295,
            fpd_l: common::seeds().0,
            cycle_end: 1,
            regen: 0.0,
            attenuate: 0.0,
            lowpass: 0.0,
            drift: 0.0,
            wet: 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut Galactic, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn a_click_comes_back_as_a_long_tail() {
        let mut galactic = Galactic::new(44_100.0);
        let out = run(&mut galactic, |t| if t < 4 { 1.0 } else { 0.0 }, 4 * 44_100);
        let energy = |range: std::ops::Range<usize>| out[range].iter().map(|s| f64::from(s[0]).powi(2)).sum::<f64>();
        let early = energy(0..44_100);
        let late = energy(2 * 44_100..3 * 44_100);
        assert!(early > 0.0 && late > 0.0, "{early} {late}");
        assert!(late > early * 1e-4, "still ringing seconds later: {early} {late}");
    }

    #[test]
    fn fully_dry_it_is_the_sound() {
        let mut galactic = Galactic::new(48_000.0);
        galactic.set(4, 0.0);
        let input = |t: usize| libm::sinf(t as f32 * 0.03) * 0.5;
        let out = run(&mut galactic, input, 4800);
        for (t, s) in out.iter().enumerate() {
            assert_eq!(s[0], input(t));
        }
    }
}
