//! Nonlinear Space, Airwindows' big reverb of twenty-six slowly pitch-shifting delay tanks, whose
//! feedback can rise or fall with how loud the reverb is, ported from Surge's copy
//! (libs/airwindows/src/NonlinearSpace.h, NonlinearSpace.cpp, NonlinearSpaceProc.cpp; MIT,
//! Chris Johnson).
//!
//! The sound is predelayed; the last sample's reverb is added to it crossed between channels;
//! it goes through allpasses on its mid and side and on each channel; then into twenty-six tanks,
//! thirteen a channel, each a delay line read at three places, one sample apart, with the outer
//! two crossfaded by a slowly sweeping amount (a gentle pitch shift, up and down), fed back into
//! itself, and read back with a touch of saturation. The tanks' sum, an eighth of it, is
//! high-passed, saturated a little again, and low-passed by a chain of one-pole filters (two sets
//! taking turns sample by sample); a share of it is fed back into the next sample's input. The
//! loudness of everything the allpasses and the feedback hold is summed through each call of the
//! plugin and turns the next call's feedback up or down, by the nonlinear setting: so it is
//! "nonlinear", livelier or deader when loud.
//!
//! ```text
//! rate = one of 16, 32, 44.1, 48, 64, 88.2, 96 kHz, by floor(6.999 A)
//! overallscale = rate / 44.1 kHz       (the plugin's own, not the host's rate)
//! feedback = clamp(0.45 + loudness 0.001 (2 E - 1)^3 + B^2 / 20, 0.4, 0.5)
//! treble = ((1 - (1 - C)^2) (1 + 1 / overallscale)) / 2, at most 1.1   the low passes
//! bass = (1 - D^2) 0.09 / overallscale + 0.001, from 0.001 to 1        the high pass
//! sizes: every line 0.203 overallscale of its longest; predelay 0.222 overallscale
//! out = reverb F + dry (1 - F), with the plugin's floating-point dither
//! ```
//!
//! Its parameters are all from 0 to 1, as the plugin takes them: sample rate is shown as one of
//! the rates above (`floor(6.999 A)` choosing), nonlinear as -100 to 100 percent (`(2 E - 1)
//! 100`), the rest as percent. In Surge sample rate is not a choice but a value from 0 to 1, so
//! it is so here. The random states seed the plugin's dither and, where a sample is nearly
//! silent, stand in for it at about 1e-17 times their value, as the plugin has it.
//!
//! Where it differs from the plugin: its arrays are cleared whole, where the plugin's constructor
//! clears all but the last sample of each (which the lines never reach). As the plugin does, the
//! channels' own allpasses are written with the reverb just set to 0, so they hold nothing and
//! only scale the sound by 0.618.
//!
//! Tested here (a click comes back as a long tail, and at mix 0 it is the sound itself, but for
//! the dither) and with every Airwindows kind in mod.rs.

use super::common::{self, zeros};
use super::{Effect, Info, Parameter};

/// The lengths of the tanks A to Z; the longest each delay reaches is 2 less.
const LENGTHS: [usize; 26] = [
    7575, 7309, 7179, 6909, 6781, 6523, 5983, 5565, 5299, 4905, 4761, 4491, 4393, 4231, 4155, 3991, 3661, 3409, 3253,
    3001, 2919, 2751, 2505, 2425, 2148, 2090,
];
/// The mid, side, left, right allpasses' and the predelay's lengths.
const MID: usize = 2348;
const SIDE: usize = 1334;
const LEFT: usize = 5924;
const RIGHT: usize = 5926;
const PRE: usize = 7575;
const CONSTALLPASS: f64 = 0.618033988749894848204586;

pub const INFO: Info = Info {
    key: "nonlinear space",
    name: "Nonlinear Space",
    title: "Nonlinear Space",
    category: "airwindows/ambience",
    order: 245,
    about: "Airwindows' Nonlinear Space, ported directly from Surge XT. It's a big, lush reverb made of twenty-six tanks with gentle pitch shifting. It can bloom when the sound is loud, or choke back like a gated or compressed room. Sample rate changes the size and colour of the whole space. Liveness sets how long it rings. Treble and bass set its tone. Nonlinear sets whether loudness makes it livelier or deader.",
    parameters: &[
        Parameter::plain(
            "sample rate",
            0.5,
            "The sample rate the reverb is built for, which scales its size and its filters. It has seven steps: from 0 (16 kHz, small and dark) through 32, 44.1, 48, 64, and 88.2 kHz to 1 (96 kHz, large).",
        ),
        Parameter::plain("liveness", 0.5, "How long it rings, from 0 (shorter) to 1 (longer)."),
        Parameter::plain("treble", 0.5, "How bright the reverb is, from 0 (dark) to 1 (bright)."),
        Parameter::plain("bass", 0.5, "How much low end the reverb keeps, from 0 (thin) to 1 (full)."),
        Parameter::plain(
            "nonlinear",
            0.5,
            "How loudness changes the reverb. At 0 (-100%), louder sound makes it deader, like a gated room. At 0.5, loudness has no effect. At 1 (100%), louder sound makes it livelier.",
        ),
        Parameter::plain(
            "mix",
            0.5,
            "How much of the reverb is in the output, from 0 (only the dry sound) to 1 (only the reverb).",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(NonlinearSpace::new(rate)),
    memory: |_| {
        size_of::<NonlinearSpace>()
            + (LENGTHS.iter().sum::<usize>() + MID + SIDE + LEFT + RIGHT + 2 * PRE) * size_of::<f64>()
    },
};

/// An allpass's line and its place and length.
struct Allpass {
    line: Box<[f64]>,
    one: i32,
    delay: i32,
    maxdelay: i32,
}

impl Allpass {
    fn unbuffered(maxdelay: i32) -> Self {
        Self { line: Box::default(), one: 1, delay: maxdelay, maxdelay }
    }

    /// One sample through, the line written with `write` (the sound itself where `None`);
    /// what it read back is added to `nonlin`.
    #[inline(always)]
    fn run(&mut self, mut x: f64, write: Option<f64>, nonlin: &mut f64) -> f64 {
        let mut allpasstemp = self.one - 1;
        if allpasstemp < 0 || allpasstemp > self.delay {
            allpasstemp = self.delay;
        }
        x -= self.line[allpasstemp as usize] * CONSTALLPASS;
        self.line[self.one as usize] = write.unwrap_or(x);
        x *= CONSTALLPASS;
        self.one -= 1;
        if self.one < 0 || self.one > self.delay {
            self.one = self.delay;
        }
        x += self.line[self.one as usize];
        *nonlin += self.line[self.one as usize].abs();
        x
    }
}

pub struct NonlinearSpace {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
    verbout_l: f64,
    verbout_r: f64,
    iir_cc_sample_l: f64,
    iir_cc_sample_r: f64,
    iir_sample_l: f64,
    iir_sample_r: f64,
    mid: Allpass,
    side: Allpass,
    left: Allpass,
    right: Allpass,
    dpre_l: Box<[f64]>,
    dpre_r: Box<[f64]>,
    onepre: i32,
    delaypre: i32,
    maxdelaypre: i32,
    /// The tanks A to Z: the even ones the left's, the odd the right's.
    tanks: [Box<[f64]>; 26],
    interpol: [f64; 26],
    pitchshift: [f64; 26],
    one: [i32; 26],
    two: [i32; 26],
    tre: [i32; 26],
    delay: [i32; 26],
    maxdelay: [i32; 26],
    /// lowpassSampleAA, AB, BA, BB, CA, CB, DA, DB, E, F, G; and the right's, rowpass.
    lowpass: [f64; 11],
    rowpass: [f64; 11],
    flip: bool,
    nonlin: f64,
    fpd_l: u32,
    fpd_r: u32,
    // What `begin` works out for the loop.
    tankfeedback: f64,
    iir_amount_c: f64,
    iir_amount: f64,
    wetness: f64,
    dryness: f64,
    outcouple: f64,
}

impl NonlinearSpace {
    pub fn new(sample_rate: f64) -> Self {
        let mut space = Self::unbuffered(sample_rate);
        space.fill();
        space
    }

    /// Its lines made, empty.
    fn fill(&mut self) {
        self.mid.line = zeros(MID);
        self.side.line = zeros(SIDE);
        self.left.line = zeros(LEFT);
        self.right.line = zeros(RIGHT);
        self.dpre_l = zeros(PRE);
        self.dpre_r = zeros(PRE);
        self.tanks = LENGTHS.map(zeros);
    }

    /// Everything as the constructor sets it but the lines, which are empty.
    fn unbuffered(sample_rate: f64) -> Self {
        let maxdelay = LENGTHS.map(|n| n as i32 - 2);
        let (fpd_l, fpd_r) = common::seeds();
        Self {
            sample_rate,
            a: 0.5,
            b: 0.5,
            c: 0.5,
            d: 0.5,
            e: 0.5,
            f: 0.5,
            verbout_l: 0.0,
            verbout_r: 0.0,
            iir_cc_sample_l: 0.0,
            iir_cc_sample_r: 0.0,
            iir_sample_l: 0.0,
            iir_sample_r: 0.0,
            mid: Allpass::unbuffered(MID as i32 - 2),
            side: Allpass::unbuffered(SIDE as i32 - 2),
            left: Allpass::unbuffered(LEFT as i32 - 2),
            right: Allpass::unbuffered(RIGHT as i32 - 2),
            dpre_l: Box::default(),
            dpre_r: Box::default(),
            onepre: 1,
            delaypre: PRE as i32 - 2,
            maxdelaypre: PRE as i32 - 2,
            tanks: std::array::from_fn(|_| Box::default()),
            interpol: [0.0; 26],
            pitchshift: maxdelay.map(|m| 1.0 / f64::from(m)),
            one: [1; 26],
            two: [2; 26],
            tre: [3; 26],
            delay: maxdelay,
            maxdelay,
            lowpass: [0.0; 11],
            rowpass: [0.0; 11],
            flip: true,
            nonlin: 0.0,
            fpd_l,
            fpd_r,
            tankfeedback: 0.45,
            iir_amount_c: 0.0,
            iir_amount: 0.0,
            wetness: 0.0,
            dryness: 0.0,
            outcouple: 0.0,
        }
    }

    /// Tank `k` fed `input`: its three places read and moved on, what it gives back.
    #[inline(always)]
    fn tank(&mut self, k: usize, input: f64, invlean: f64, lean: f64) -> f64 {
        let d = &mut self.tanks[k];
        let interpol = self.interpol[k];
        let (one, two, tre) = (self.one[k] as usize, self.two[k] as usize, self.tre[k] as usize);
        let mut temp = d[one] * interpol;
        temp += d[tre] * (1.0 - interpol);
        temp += d[two];
        d[tre] = temp * self.tankfeedback;
        d[tre] += input;
        let delay = self.delay[k];
        for place in [&mut self.one[k], &mut self.two[k], &mut self.tre[k]] {
            *place -= 1;
            if *place < 0 || *place > delay {
                *place = delay;
            }
        }
        let (one, two, tre) = (self.one[k] as usize, self.two[k] as usize, self.tre[k] as usize);
        let mut temp = d[one] * interpol;
        temp += d[tre] * (1.0 - interpol);
        temp *= invlean + (lean * d[two].abs());
        temp
    }
}

/// One channel's chain of low passes: the set for this turn (`flip`), then the shared last one,
/// applied as the plugin has it.
#[inline(always)]
fn low_passes(state: &mut [f64; 11], mut x: f64, flip: bool, amount: f64) -> f64 {
    let set = if flip { [0, 2, 4, 6, 8] } else { [1, 3, 5, 7, 9] };
    for i in set {
        state[i] = (state[i] * (1.0 - amount)) + (x * amount);
        x = state[i];
    }
    state[10] = (state[10] * (1.0 - amount)) + (x * amount);
    (state[10] * (1.0 - amount)) + (x * amount)
}

impl Effect for NonlinearSpace {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            3 => self.d = value,
            4 => self.e = value,
            5 => self.f = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let mut overallscale = 1.0;
        let samplerate = (f64::from(self.a) * 6.999) as i32 + 1;
        match samplerate {
            1 => overallscale *= 16.0 / 44.1,
            2 => overallscale *= 32.0 / 44.1,
            3 => overallscale *= 1.0,
            4 => overallscale *= 48.0 / 44.1,
            5 => overallscale *= 64.0 / 44.1,
            6 => overallscale *= 2.0,
            7 => overallscale *= 96.0 / 44.1,
            _ => {}
        }
        self.nonlin *= 0.001;
        let basefeedback = 0.45 + (self.nonlin * libm::pow((f64::from(self.e) * 2.0) - 1.0, 3.0));
        self.nonlin = 0.0;
        let mut tankfeedback = basefeedback + (libm::pow(f64::from(self.b), 2.0) * 0.05);
        tankfeedback = tankfeedback.clamp(0.4, 0.5);
        self.tankfeedback = tankfeedback;
        let mut iir_amount_c = 1.0 - libm::pow(1.0 - f64::from(self.c), 2.0);
        iir_amount_c += iir_amount_c / overallscale;
        iir_amount_c /= 2.0;
        if iir_amount_c > 1.1 {
            iir_amount_c = 1.1;
        }
        self.iir_amount_c = iir_amount_c;
        let mut iir_amount = (((1.0 - libm::pow(f64::from(self.d), 2.0)) * 0.09) / overallscale) + 0.001;
        iir_amount = iir_amount.clamp(0.001, 1.0);
        self.iir_amount = iir_amount;
        self.wetness = f64::from(self.f);
        self.dryness = 1.0 - self.wetness;
        let roomsize = overallscale * 0.203;
        self.outcouple = 0.5 - tankfeedback;
        let predelay = 0.222 * overallscale;
        for (delay, maxdelay) in self.delay.iter_mut().zip(self.maxdelay) {
            *delay = (f64::from(maxdelay) * roomsize) as i32;
        }
        for allpass in [&mut self.mid, &mut self.side, &mut self.left, &mut self.right] {
            allpass.delay = (f64::from(allpass.maxdelay) * roomsize) as i32;
        }
        self.delaypre = (f64::from(self.maxdelaypre) * predelay) as i32;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        if input_l.abs() < 1.18e-23 {
            input_l = f64::from(self.fpd_l) * 1.18e-17;
        }
        if input_r.abs() < 1.18e-23 {
            input_r = f64::from(self.fpd_r) * 1.18e-17;
        }
        let mut dry_l = input_l;
        let mut dry_r = input_r;

        let pre = self.onepre as usize;
        self.dpre_l[pre] = input_l;
        self.dpre_r[pre] = input_r;
        self.onepre -= 1;
        if self.onepre < 0 || self.onepre > self.delaypre {
            self.onepre = self.delaypre;
        }
        input_l = self.dpre_l[self.onepre as usize];
        input_r = self.dpre_r[self.onepre as usize];

        // The tanks' sweeps, each turned back where it passes 1 or 0.
        let pspeed = 0.145;
        for k in 0..26 {
            self.interpol[k] += self.pitchshift[k] * pspeed;
        }
        for k in 0..26 {
            if self.interpol[k] > 1.0 {
                self.pitchshift[k] = -self.pitchshift[k].abs();
                self.interpol[k] += self.pitchshift[k] * pspeed;
            }
        }
        for k in 0..26 {
            if self.interpol[k] < 0.0 {
                self.pitchshift[k] = self.pitchshift[k].abs();
                self.interpol[k] += self.pitchshift[k] * pspeed;
            }
        }

        self.verbout_r = self.verbout_r.clamp(-1.0, 1.0);
        self.verbout_l = self.verbout_l.clamp(-1.0, 1.0);
        input_l += self.verbout_r;
        input_r += self.verbout_l;
        self.verbout_l = 0.0;
        self.verbout_r = 0.0;

        let mut nonlin = self.nonlin;
        let mut mid = input_l + input_r;
        let mut side = input_l - input_r;
        mid = self.mid.run(mid, None, &mut nonlin);
        side = self.side.run(side, None, &mut nonlin);
        input_l = self.left.run(input_l, Some(self.verbout_l), &mut nonlin);
        input_r = self.right.run(input_r, Some(self.verbout_r), &mut nonlin);
        input_l += (mid + side) / 2.0;
        input_r += (mid - side) / 2.0;

        let lean = 0.125;
        let invlean = 1.0 - lean;
        let mut verbout_l = 0.0;
        for k in (0..26).step_by(2) {
            verbout_l += self.tank(k, input_l, invlean, lean);
        }
        let mut verbout_r = 0.0;
        for k in (1..26).step_by(2) {
            verbout_r += self.tank(k, input_r, invlean, lean);
        }
        verbout_l /= 8.0;
        verbout_r /= 8.0;

        let iir_amount = self.iir_amount;
        self.iir_sample_l = (self.iir_sample_l * (1.0 - iir_amount)) + (verbout_l * iir_amount);
        verbout_l -= self.iir_sample_l;
        self.iir_sample_r = (self.iir_sample_r * (1.0 - iir_amount)) + (verbout_r * iir_amount);
        verbout_r -= self.iir_sample_r;
        verbout_l *= invlean + (lean * verbout_l.abs());
        verbout_r *= invlean + (lean * verbout_r.abs());
        input_l = verbout_l;
        input_r = verbout_r;

        input_l = low_passes(&mut self.lowpass, input_l, self.flip, self.iir_amount_c);
        input_r = low_passes(&mut self.rowpass, input_r, self.flip, self.iir_amount_c);

        // The plugin high-passes and saturates the reverb again here, but sets it anew from the
        // low passes straight after, so only its filters' state moves.
        self.iir_cc_sample_l = (self.iir_cc_sample_l * (1.0 - iir_amount)) + (verbout_l * iir_amount);
        self.iir_cc_sample_r = (self.iir_cc_sample_r * (1.0 - iir_amount)) + (verbout_r * iir_amount);
        self.verbout_l = input_l * self.outcouple;
        self.verbout_r = input_r * self.outcouple;
        nonlin += self.verbout_l.abs();
        nonlin += self.verbout_r.abs();
        self.nonlin = nonlin;

        dry_l *= self.dryness;
        dry_r *= self.dryness;
        input_l *= self.wetness;
        input_r *= self.wetness;
        input_l += dry_l;
        input_r += dry_r;
        input_l = common::stepped_dither(input_l, &mut self.fpd_l);
        input_r = common::stepped_dither(input_r, &mut self.fpd_r);
        self.flip = !self.flip;
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let mut fresh = Self::unbuffered(self.sample_rate);
        std::mem::swap(&mut fresh.mid.line, &mut self.mid.line);
        std::mem::swap(&mut fresh.side.line, &mut self.side.line);
        std::mem::swap(&mut fresh.left.line, &mut self.left.line);
        std::mem::swap(&mut fresh.right.line, &mut self.right.line);
        std::mem::swap(&mut fresh.dpre_l, &mut self.dpre_l);
        std::mem::swap(&mut fresh.dpre_r, &mut self.dpre_r);
        std::mem::swap(&mut fresh.tanks, &mut self.tanks);
        for line in fresh
            .tanks
            .iter_mut()
            .chain([&mut fresh.mid.line, &mut fresh.side.line, &mut fresh.left.line, &mut fresh.right.line])
            .chain([&mut fresh.dpre_l, &mut fresh.dpre_r])
        {
            line.fill(0.0);
        }
        (fresh.a, fresh.b, fresh.c, fresh.d, fresh.e, fresh.f) = (self.a, self.b, self.c, self.d, self.e, self.f);
        *self = fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut NonlinearSpace, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
        let mut space = NonlinearSpace::new(44_100.0);
        (space.b, space.f) = (1.0, 1.0);
        let out = run(&mut space, |t| if t < 4 { 0.5 } else { 0.0 }, 3 * 44_100);
        let energy = |range: std::ops::Range<usize>| out[range].iter().map(|s| f64::from(s[0]).powi(2)).sum::<f64>();
        let early = energy(0..22_050);
        let late = energy(44_100..66_150);
        assert!(early > 1e-6 && late > early * 1e-4, "{early} {late}");
    }

    #[test]
    fn at_mix_0_it_is_the_sound_but_for_the_dither() {
        let mut space = NonlinearSpace::new(48_000.0);
        space.f = 0.0;
        let input = |t: usize| libm::sinf(t as f32 * 0.03) * 0.5;
        for (t, s) in run(&mut space, input, 4800).iter().enumerate() {
            assert!((s[0] - input(t)).abs() <= 1e-6 * input(t).abs() + 1e-7, "{t}");
        }
    }
}
