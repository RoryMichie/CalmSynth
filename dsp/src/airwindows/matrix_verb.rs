//! MatrixVerb, Airwindows' wildly adjustable reverb of eight modulated delay lines in two
//! Householder matrices, ported from Surge's copy (libs/airwindows/src/MatrixVerb.h,
//! MatrixVerb.cpp, MatrixVerbProc.cpp; MIT, Chris Johnson).
//!
//! The sound is delayed a little (the predelay), low-passed by a biquad, scaled by the mix and
//! put through a sine, which softens it; four allpasses in parallel diffuse it; then it feeds
//! eight delay lines in two blocks of four, each line's read point swept by a sine of its own
//! speed, each block's outputs mixed by a Householder matrix (each its own less the other three)
//! and fed back into it. The lines' sum is low-passed again, held to plus or minus 1 and put
//! through an arcsine (undoing the sine), and low-passed a third time.
//!
//! ```text
//! cutoff = (9000 A + 1000) Hz          the three biquads, Q 1.618, 0.618, and 0.5
//! speed = 0.06 + C;  depth = (0.027 + D^3) 100 samples
//! size = 90 E^2 + 10                   each line's length a multiple of it
//! regen = (1 - (0.18 + B/2 + size/500)^4) (0.5 - 0.031 |crossmod|)
//! crossmod = ((F - 0.5) 2)^3 / 2       flavour: blends line A with E, both ways
//! out = reverb + dry (1 - G)           the reverb is scaled by G going in
//! ```
//!
//! Its parameters are all from 0 to 1, as the plugin takes them (it shows them as percent).
//!
//! The plugin starts each of its sixteen sweeps at a phase from rand(), `rand() * -2147483647`
//! taken modulo 2^32 as an int, and never wraps them: this draws them from Windows' rand() as
//! [`common::seeds`] does, its first numbers unseeded (41, 18467, ...), in the plugin's order,
//! and its random states, which it seeds after them, are never used here. Its constructor clears all but the last sample of each line,
//! where this clears them whole (the last is never reached).
//!
//! Tested here (a click comes back as a long tail, and with no reverb it is the sound itself)
//! and with every Airwindows kind in mod.rs.

use super::{Effect, Info, Parameter};

/// The lengths of the plugin's eight lines A to H, its four allpasses I to L, and its predelay M.
const LENGTHS: [usize; 8] = [8111, 7511, 7311, 6911, 6311, 6111, 5511, 4911];
const ALLPASS_LENGTHS: [usize; 4] = [4511, 4311, 3911, 3311];
const M_LENGTH: usize = 3111;
/// The lines' lengths at size 1, and their sweeps' speeds.
const DELAYS: [f64; 8] = [79.0, 73.0, 71.0, 67.0, 61.0, 59.0, 53.0, 47.0];
const ALLPASS_DELAYS: [f64; 4] = [43.0, 41.0, 37.0, 31.0];
const DEPTHS: [f64; 8] = [0.003251, 0.002999, 0.002917, 0.002749, 0.002503, 0.002423, 0.002146, 0.002088];

pub const INFO: Info = Info {
    key: "matrixverb",
    name: "MatrixVerb",
    title: "MatrixVerb",
    category: "airwindows/ambience",
    order: 235,
    about: "Airwindows' MatrixVerb, ported directly from Surge XT. It's a reverb made of eight slowly swept delay lines. It can be anything from a natural room to a metallic, chorused, artificial space. Filter and damping darken it. Speed and modulation set how much the tail's pitch wavers. Size sets the space. Flavor changes the matrix from smooth towards ringing and strange.",
    parameters: &[
        Parameter::plain(
            "filter",
            1.0,
            "The cutoff of the low passes before and after the reverb, from 0 (1 kHz) to 1 (10 kHz).",
        ),
        Parameter::plain("damping", 0.0, "How quickly the tail fades, from 0 (longest) to 1 (shortest)."),
        Parameter::plain("speed", 0.0, "How fast the delay lines are swept, from 0 (slow) to 1 (fast)."),
        Parameter::plain(
            "modulation",
            0.0,
            "How far the delay lines are swept, from 0 (a few samples) to 1 (about a hundred samples). Low values give a steady tail, and high values give a chorused, wavering one.",
        ),
        Parameter::plain("size", 0.5, "How big the space is, from 0 (a small room) to 1 (a large hall)."),
        Parameter::plain(
            "flavor",
            0.5,
            "Changes the delay matrix. 0.5 is a natural space, and moving towards 0 or 1 makes it ringing and artificial. Away from the middle, the predelay also gets shorter.",
        ),
        Parameter::plain(
            "mix",
            1.0,
            "How much of the reverb is in the output, from 0 (only the dry sound) to 1 (only the reverb). Higher values also drive the reverb harder.",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(MatrixVerb::new(rate)),
    memory: |_| {
        size_of::<MatrixVerb>()
            + (2 * LENGTHS.iter().sum::<usize>() + 2 * ALLPASS_LENGTHS.iter().sum::<usize>() + 2 * M_LENGTH)
                * size_of::<f64>()
    },
};

/// Windows' rand(), unseeded: an LCG whose first numbers are 41, 18467, 6334...
struct WindowsRand(u32);

impl WindowsRand {
    fn next(&mut self) -> i32 {
        self.0 = self.0.wrapping_mul(214013).wrapping_add(2531011);
        ((self.0 >> 16) & 0x7fff) as i32
    }
}

pub struct MatrixVerb {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
    g: f32,
    biquad_a: [f64; 11],
    biquad_b: [f64; 11],
    biquad_c: [f64; 11],
    /// Each channel's lines A to H, allpasses I to L, and predelay M.
    lines: [[Box<[f64]>; 8]; 2],
    allpasses: [[Box<[f64]>; 4]; 2],
    am: [Box<[f64]>; 2],
    count: [i32; 8],
    delay: [i32; 8],
    count_ap: [i32; 4],
    delay_ap: [i32; 4],
    count_m: i32,
    delay_m: i32,
    feedback: [[f64; 8]; 2],
    vib: [[f64; 8]; 2],
    // What `begin` works out for the loop.
    vib_speed: f64,
    vib_depth: f64,
    blend: f64,
    crossmod: f64,
    regen: f64,
    wet: f64,
}

impl MatrixVerb {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            lines: std::array::from_fn(|_| LENGTHS.map(super::common::zeros)),
            allpasses: std::array::from_fn(|_| ALLPASS_LENGTHS.map(super::common::zeros)),
            am: std::array::from_fn(|_| super::common::zeros(M_LENGTH)),
            ..Self::unbuffered(sample_rate)
        }
    }

    /// Everything as the constructor sets it but the lines, which are empty.
    fn unbuffered(sample_rate: f64) -> Self {
        let mut rand = WindowsRand(1);
        // `vib = rand() * -2147483647`, an int product wrapping, in the plugin's order: the
        // left's A to H, then the right's.
        let mut vib = [[0.0; 8]; 2];
        for channel in &mut vib {
            for v in channel.iter_mut() {
                *v = f64::from(rand.next().wrapping_mul(-2147483647));
            }
        }
        Self {
            sample_rate,
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 0.0,
            e: 0.5,
            f: 0.5,
            g: 1.0,
            biquad_a: [0.0; 11],
            biquad_b: [0.0; 11],
            biquad_c: [0.0; 11],
            lines: std::array::from_fn(|_| std::array::from_fn(|_| Box::default())),
            allpasses: std::array::from_fn(|_| std::array::from_fn(|_| Box::default())),
            am: std::array::from_fn(|_| Box::default()),
            count: [1; 8],
            delay: [79, 73, 71, 67, 61, 59, 53, 47],
            count_ap: [1; 4],
            delay_ap: [43, 41, 37, 31],
            count_m: 1,
            delay_m: 29,
            feedback: [[0.0; 8]; 2],
            vib,
            vib_speed: 0.0,
            vib_depth: 0.0,
            blend: 0.0,
            crossmod: 0.0,
            regen: 0.0,
            wet: 0.0,
        }
    }
}

/// A low pass biquad's coefficients, at `biquad[0]` (the cutoff over the rate) and `biquad[1]`
/// (its Q), into `biquad[2..7]`.
fn lowpass(biquad: &mut [f64; 11]) {
    let k = libm::tan(std::f64::consts::PI * biquad[0]);
    let norm = 1.0 / (1.0 + k / biquad[1] + k * k);
    biquad[2] = k * k * norm;
    biquad[3] = 2.0 * biquad[2];
    biquad[4] = biquad[2];
    biquad[5] = 2.0 * (k * k - 1.0) * norm;
    biquad[6] = (1.0 - k / biquad[1] + k * k) * norm;
}

/// One sample through a biquad, its state for the channel at `biquad[s]` and `biquad[s + 1]`
/// (7 the left, 9 the right).
#[inline(always)]
fn biquad(biquad: &mut [f64; 11], s: usize, x: f64) -> f64 {
    let temp = (x * biquad[2]) + biquad[s];
    biquad[s] = (x * biquad[3]) - (temp * biquad[5]) + biquad[s + 1];
    biquad[s + 1] = (x * biquad[4]) - (temp * biquad[6]);
    temp
}

impl Effect for MatrixVerb {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            3 => self.d = value,
            4 => self.e = value,
            5 => self.f = value,
            6 => self.g = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let cutoff = ((f64::from(self.a) * 9000.0) + 1000.0) / self.sample_rate;
        self.biquad_c[0] = cutoff;
        self.biquad_b[0] = cutoff;
        self.biquad_a[0] = cutoff;
        self.biquad_a[1] = 1.618033988749894848204586;
        self.biquad_b[1] = 0.618033988749894848204586;
        self.biquad_c[1] = 0.5;
        lowpass(&mut self.biquad_a);
        lowpass(&mut self.biquad_b);
        lowpass(&mut self.biquad_c);

        self.vib_speed = 0.06 + f64::from(self.c);
        self.vib_depth = (0.027 + libm::pow(f64::from(self.d), 3.0)) * 100.0;
        let size = (libm::pow(f64::from(self.e), 2.0) * 90.0) + 10.0;
        let depth_factor = 1.0 - libm::pow(1.0 - (0.82 - ((f64::from(self.b) * 0.5) + (size * 0.002))), 4.0);
        self.blend = 0.955 - (size * 0.007);
        let mut crossmod = (f64::from(self.f) - 0.5) * 2.0;
        crossmod = libm::pow(crossmod, 3.0) * 0.5;
        self.crossmod = crossmod;
        self.regen = depth_factor * (0.5 - (crossmod.abs() * 0.031));
        self.wet = f64::from(self.g);

        for (delay, base) in self.delay.iter_mut().zip(DELAYS) {
            *delay = (base * size) as i32;
        }
        for (delay, base) in self.delay_ap.iter_mut().zip(ALLPASS_DELAYS) {
            *delay = (base * size) as i32;
        }
        self.delay_m = ((29.0 * size) - (56.0 * size * crossmod.abs())) as i32;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let dry = [f64::from(left), f64::from(right)];
        let wet = self.wet;

        // The predelay.
        let m = self.count_m as usize;
        self.am[0][m] = dry[0];
        self.am[1][m] = dry[1];
        self.count_m += 1;
        if self.count_m < 0 || self.count_m > self.delay_m {
            self.count_m = 0;
        }
        let mut input = [self.am[0][self.count_m as usize], self.am[1][self.count_m as usize]];

        for (c, x) in input.iter_mut().enumerate() {
            *x = biquad(&mut self.biquad_a, 7 + 2 * c, *x);
            *x *= wet;
            *x = libm::sin(*x);
        }

        // The four allpasses in parallel, in front of everything.
        let mut allpass = [[input[0]; 4], [input[1]; 4]];
        for n in 0..4 {
            let mut allpasstemp = self.count_ap[n] + 1;
            if allpasstemp < 0 || allpasstemp > self.delay_ap[n] {
                allpasstemp = 0;
            }
            let at = self.count_ap[n] as usize;
            for c in 0..2 {
                let line = &mut self.allpasses[c][n];
                allpass[c][n] -= line[allpasstemp as usize] * 0.5;
                line[at] = allpass[c][n];
                allpass[c][n] *= 0.5;
            }
            self.count_ap[n] += 1;
            if self.count_ap[n] < 0 || self.count_ap[n] > self.delay_ap[n] {
                self.count_ap[n] = 0;
            }
            for c in 0..2 {
                allpass[c][n] += self.allpasses[c][n][self.count_ap[n] as usize];
            }
        }

        // Lines A to H are fed the allpasses L, K, J, I, I, J, K, L.
        for c in 0..2 {
            let [i, j, k, l] = allpass[c];
            for (n, x) in [l, k, j, i, i, j, k, l].into_iter().enumerate() {
                self.lines[c][n][self.count[n] as usize] = x + self.feedback[c][n];
            }
        }
        for n in 0..8 {
            self.count[n] += 1;
            if self.count[n] < 0 || self.count[n] > self.delay[n] {
                self.count[n] = 0;
            }
        }
        for c in 0..2 {
            for n in 0..8 {
                self.vib[c][n] += DEPTHS[n] * self.vib_speed;
            }
        }

        let (blend, crossmod, regen) = (self.blend, self.crossmod, self.regen);
        let mut output = [0.0; 2];
        for c in 0..2 {
            let mut interpol = [0.0; 8];
            for n in 0..8 {
                let offset = (libm::sin(self.vib[c][n]) + 1.0) * self.vib_depth;
                let working = (f64::from(self.count[n]) + offset) as i32;
                let delay = self.delay[n];
                let wrap = |w: i32| (w - if w > delay { delay + 1 } else { 0 }) as usize;
                let line = &self.lines[c][n];
                let frac = offset - libm::floor(offset);
                let mut x = line[wrap(working)] * (1.0 - frac);
                x += line[wrap(working + 1)] * frac;
                interpol[n] = ((1.0 - blend) * x) + (line[wrap(working)] * blend);
            }
            interpol[0] = (interpol[0] * (1.0 - crossmod.abs())) + (interpol[4] * crossmod);
            interpol[4] = (interpol[4] * (1.0 - crossmod.abs())) + (interpol[0] * crossmod);
            let i = interpol;
            let feedback = &mut self.feedback[c];
            for block in [0, 4] {
                let o = [i[block], i[block + 1], i[block + 2], i[block + 3]];
                feedback[block] = (o[0] - (o[1] + o[2] + o[3])) * regen;
                feedback[block + 1] = (o[1] - (o[0] + o[2] + o[3])) * regen;
                feedback[block + 2] = (o[2] - (o[0] + o[1] + o[3])) * regen;
                feedback[block + 3] = (o[3] - (o[0] + o[1] + o[2])) * regen;
            }
            output[c] = (i[0] + i[1] + i[2] + i[3] + i[4] + i[5] + i[6] + i[7]) / 8.0;
        }

        for (c, x) in output.iter_mut().enumerate() {
            *x = biquad(&mut self.biquad_b, 7 + 2 * c, *x);
            *x = x.clamp(-1.0, 1.0);
            *x = libm::asin(*x);
            *x = biquad(&mut self.biquad_c, 7 + 2 * c, *x);
            if wet != 1.0 {
                *x += dry[c] * (1.0 - wet);
            }
        }
        [output[0] as f32, output[1] as f32]
    }

    fn clear(&mut self) {
        let mut fresh = Self::unbuffered(self.sample_rate);
        std::mem::swap(&mut fresh.lines, &mut self.lines);
        std::mem::swap(&mut fresh.allpasses, &mut self.allpasses);
        std::mem::swap(&mut fresh.am, &mut self.am);
        for line in fresh.lines.iter_mut().flatten().chain(fresh.allpasses.iter_mut().flatten()).chain(&mut fresh.am) {
            line.fill(0.0);
        }
        (fresh.a, fresh.b, fresh.c, fresh.d, fresh.e, fresh.f, fresh.g) =
            (self.a, self.b, self.c, self.d, self.e, self.f, self.g);
        *self = fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut MatrixVerb, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
        let mut verb = MatrixVerb::new(44_100.0);
        verb.e = 1.0;
        let out = run(&mut verb, |t| if t < 4 { 0.5 } else { 0.0 }, 3 * 44_100);
        let energy = |range: std::ops::Range<usize>| out[range].iter().map(|s| f64::from(s[0]).powi(2)).sum::<f64>();
        let early = energy(0..22_050);
        let late = energy(44_100..66_150);
        assert!(early > 0.0 && late > early * 1e-6, "still ringing a second later: {early} {late}");
        // Nothing comes out before the predelay and the shortest line have passed.
        assert!(out[..100].iter().all(|s| s[0] == 0.0));
    }

    #[test]
    fn with_no_reverb_it_is_the_sound() {
        let mut verb = MatrixVerb::new(48_000.0);
        verb.g = 0.0;
        let input = |t: usize| libm::sinf(t as f32 * 0.03) * 0.5;
        for (t, s) in run(&mut verb, input, 4800).iter().enumerate() {
            assert_eq!(s[0], input(t));
        }
    }

    #[test]
    fn the_sweeps_start_where_rand_puts_them() {
        // 41 is odd, so -2147483647 * 41 wraps to 41 - 2^31; 18467 is odd too; 6334 even, itself.
        let verb = MatrixVerb::new(44_100.0);
        assert_eq!(verb.vib[0][0], 41.0 - 2147483648.0);
        assert_eq!(verb.vib[0][1], 18467.0 - 2147483648.0);
        assert_eq!(verb.vib[0][2], 6334.0);
    }
}
