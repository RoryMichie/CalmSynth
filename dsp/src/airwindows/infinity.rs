//! Infinity, Airwindows' reverb that never dies away: eight delay lines in two Householder
//! matrices fed back at full strength, held back from overloading by a gentle compression of
//! the feedback, ported from Surge's copy (libs/airwindows/src/Infinity.h, Infinity.cpp,
//! InfinityProc.cpp; MIT, Chris Johnson), with the "clear reverb" switch Surge adds.
//!
//! The sound is low-passed by a biquad, scaled by the mix and halved; four allpasses in parallel
//! diffuse it; then it feeds eight delay lines in two blocks of four, each block's outputs mixed
//! by a Householder matrix (each its own less the other three) and fed back into it at half
//! level, which in such a matrix neither grows nor fades. Where a line's output or the dry sound
//! is louder than 0.4, the feedback is turned down a little, so that new sound can keep coming
//! in without the tail running away. Lines A and E are read between two samples by the damping,
//! which dulls the tail a touch. The lines' sum is low-passed again, held to plus or minus 1 and
//! put through an arcsine, and low-passed a third time.
//!
//! ```text
//! cutoff = (9900 A^2 + 100) Hz          the three biquads, Q 0.618, 0.5 A + 0.118, and 0.5
//! damping = B^2 / 2                     how far between samples lines A and E are read
//! size = 90 C^2 + 10                    each line's length a multiple of it
//! dial back = 0.5 - (|x| - 0.4) / 5     where |x| > 0.4: the feedback
//! out = reverb + dry (1 - D)            the reverb is scaled by D going in, and again coming out
//! ```
//!
//! Its first four parameters are from 0 to 1, as the plugin takes them (it shows them as
//! percent). The fifth, clear reverb, is Surge's: shown "Off" below 0.5 and "On" from 0.5, it
//! fades the reverb out over 20 ms and clears it each time it goes from off to on (it starts on,
//! so a first setting on does nothing). When the plugin clears the reverb it also sets its
//! parameters back to their defaults, which Surge sets again before its next call, as the
//! engine does.
//!
//! Where it differs from the plugin: its arrays are cleared whole, where the plugin clears all
//! but the last sample of each (which the lines never reach), and its random states and its
//! predelay's line, which its `processReplacing` never uses, are not kept.
//!
//! Tested here (a click rings on undiminished, fully dry it is the sound itself, and the switch
//! clears it) and with every Airwindows kind in mod.rs.

use super::{Effect, Info, Parameter};

/// The lengths of the plugin's eight lines A to H and its four allpasses I to L.
const LENGTHS: [usize; 8] = [8111, 7511, 7311, 6911, 6311, 6111, 5511, 4911];
const ALLPASS_LENGTHS: [usize; 4] = [4511, 4311, 3911, 3311];
/// The lines' lengths at size 1.
const DELAYS: [f64; 8] = [79.0, 73.0, 71.0, 67.0, 61.0, 59.0, 53.0, 47.0];
const ALLPASS_DELAYS: [f64; 4] = [43.0, 41.0, 37.0, 31.0];

pub const INFO: Info = Info {
    key: "infinity",
    name: "Infinity",
    title: "Infinity",
    category: "airwindows/ambience",
    order: 230,
    about: "Airwindows' Infinity, ported directly from Surge XT. It's a reverb with a tail that never fades. Everything played into it builds into an endless pad that keeps getting thicker, and a gentle compression stops it from overloading. Filter and damping darken it, and size sets the space. Switching clear reverb on fades out and empties the tail so it can start again.",
    parameters: &[
        Parameter::plain(
            "filter",
            1.0,
            "The cutoff of the low passes before and after the reverb, from 0 (100 Hz) to 1 (10 kHz). It also sets how resonant the second low pass is.",
        ),
        Parameter::plain("damping", 0.0, "How dull the tail becomes, from 0 (bright) to 1 (duller)."),
        Parameter::plain("size", 0.5, "How big the space is, from 0 (a small room) to 1 (a large hall)."),
        Parameter::plain(
            "mix",
            1.0,
            "How much of the reverb is in the output, from 0 (only the dry sound) to 1 (only the reverb). Higher values also send more sound into the reverb.",
        ),
        Parameter::plain(
            "clear reverb",
            0.0,
            "Off below 0.5, and on from 0.5. Each time it is switched on, the reverb fades out over 20 ms and is emptied.",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(Infinity::new(rate)),
    memory: |_| {
        size_of::<Infinity>()
            + (2 * LENGTHS.iter().sum::<usize>() + 2 * ALLPASS_LENGTHS.iter().sum::<usize>()) * size_of::<f64>()
    },
};

pub struct Infinity {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    biquad_a: [f64; 11],
    biquad_b: [f64; 11],
    biquad_c: [f64; 11],
    /// Each channel's lines A to H and allpasses I to L.
    lines: [[Box<[f64]>; 8]; 2],
    allpasses: [[Box<[f64]>; 4]; 2],
    count: [i32; 8],
    delay: [i32; 8],
    count_ap: [i32; 4],
    delay_ap: [i32; 4],
    feedback: [[f64; 8]; 2],
    clear_state: bool,
    tail_fade_out_len: i32,
    tail_fade_out_counter: i32,
    // What `begin` works out for the loop.
    damping: f64,
    wet: f64,
}

impl Infinity {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            lines: std::array::from_fn(|_| LENGTHS.map(super::common::zeros)),
            allpasses: std::array::from_fn(|_| ALLPASS_LENGTHS.map(super::common::zeros)),
            ..Self::unbuffered(sample_rate)
        }
    }

    /// Everything as the constructor sets it but the lines, which are empty.
    fn unbuffered(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 1.0,
            b: 0.0,
            c: 0.5,
            d: 1.0,
            e: 0.0,
            biquad_a: [0.0; 11],
            biquad_b: [0.0; 11],
            biquad_c: [0.0; 11],
            lines: std::array::from_fn(|_| std::array::from_fn(|_| Box::default())),
            allpasses: std::array::from_fn(|_| std::array::from_fn(|_| Box::default())),
            count: [1; 8],
            delay: [79, 73, 71, 67, 61, 59, 53, 47],
            count_ap: [1; 4],
            delay_ap: [43, 41, 37, 31],
            feedback: [[0.0; 8]; 2],
            clear_state: true,
            tail_fade_out_len: 44100,
            tail_fade_out_counter: -1,
            damping: 0.0,
            wet: 0.0,
        }
    }

    /// The plugin's `resetTail`: the filters, feedback, and lines emptied, the lines' places and
    /// lengths and the parameters as the constructor has them.
    fn reset_tail(&mut self) {
        self.biquad_a = [0.0; 11];
        self.biquad_b = [0.0; 11];
        self.biquad_c = [0.0; 11];
        self.feedback = [[0.0; 8]; 2];
        for line in self.lines.iter_mut().flatten().chain(self.allpasses.iter_mut().flatten()) {
            line.fill(0.0);
        }
        self.count = [1; 8];
        self.delay = [79, 73, 71, 67, 61, 59, 53, 47];
        self.count_ap = [1; 4];
        self.delay_ap = [43, 41, 37, 31];
        (self.a, self.b, self.c, self.d, self.e) = (1.0, 0.0, 0.5, 1.0, 0.0);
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

/// How far the feedback is turned down for a sample `x`.
#[inline(always)]
fn dial_back(x: f64) -> f64 {
    let mut dial = 0.5;
    if x.abs() > 0.4 {
        dial -= (x.abs() - 0.4) * 0.2;
    }
    dial
}

impl Effect for Infinity {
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
        // Surge's switch, taken before anything else, and not while a fade is under way.
        if self.tail_fade_out_counter == -1 {
            if self.clear_state {
                if self.e < 0.5 {
                    self.clear_state = false;
                }
            } else if self.e >= 0.5 {
                self.clear_state = true;
                self.tail_fade_out_counter = 0;
                self.tail_fade_out_len = (self.sample_rate * 0.02) as i32;
            }
        }

        let a = f64::from(self.a);
        let cutoff = ((libm::pow(a, 2.0) * 9900.0) + 100.0) / self.sample_rate;
        self.biquad_c[0] = cutoff;
        self.biquad_b[0] = cutoff;
        self.biquad_a[0] = cutoff;
        self.biquad_a[1] = 0.618033988749894848204586;
        self.biquad_b[1] = (a * 0.5) + 0.118033988749894848204586;
        self.biquad_c[1] = 0.5;
        lowpass(&mut self.biquad_a);
        lowpass(&mut self.biquad_b);
        lowpass(&mut self.biquad_c);

        self.damping = libm::pow(f64::from(self.b), 2.0) * 0.5;
        let size = (libm::pow(f64::from(self.c), 2.0) * 90.0) + 10.0;
        self.wet = f64::from(self.d);
        for (delay, base) in self.delay.iter_mut().zip(DELAYS) {
            *delay = (base * size) as i32;
        }
        for (delay, base) in self.delay_ap.iter_mut().zip(ALLPASS_DELAYS) {
            *delay = (base * size) as i32;
        }
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let dry = [f64::from(left), f64::from(right)];
        let wet = self.wet;

        let mut input = dry;
        for (c, x) in input.iter_mut().enumerate() {
            *x = biquad(&mut self.biquad_a, 7 + 2 * c, *x);
            *x *= wet;
            *x *= 0.5;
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

        let damping = self.damping;
        let frac = damping - libm::floor(damping);
        let mut output = [0.0; 2];
        for c in 0..2 {
            let mut infinite = [0.0; 8];
            for n in 0..8 {
                let (count, delay) = (self.count[n], self.delay[n]);
                let wrap = |w: i32| (w - if w > delay { delay + 1 } else { 0 }) as usize;
                let line = &self.lines[c][n];
                infinite[n] = if n == 0 || n == 4 {
                    let mut x = line[wrap(count)] * (1.0 - frac);
                    x += line[wrap(count + 1)] * frac;
                    x
                } else {
                    line[wrap(count)]
                };
            }
            let i = infinite;
            let dial_a = dial_back(i[0]);
            let dial_e = dial_back(i[4]);
            let dial_dry = dial_back(dry[c]);
            let feedback = &mut self.feedback[c];
            for (block, dial_first) in [(0, dial_a), (4, dial_e)] {
                let o = [i[block], i[block + 1], i[block + 2], i[block + 3]];
                feedback[block] = (o[0] - (o[1] + o[2] + o[3])) * dial_first;
                feedback[block + 1] = (o[1] - (o[0] + o[2] + o[3])) * dial_dry;
                feedback[block + 2] = (o[2] - (o[0] + o[1] + o[3])) * dial_dry;
                feedback[block + 3] = (o[3] - (o[0] + o[1] + o[2])) * dial_dry;
            }
            output[c] = (i[0] + i[1] + i[2] + i[3] + i[4] + i[5] + i[6] + i[7]) / 8.0;
        }

        for (c, x) in output.iter_mut().enumerate() {
            *x = biquad(&mut self.biquad_b, 7 + 2 * c, *x);
            *x = x.clamp(-1.0, 1.0);
            *x = libm::asin(*x);
            *x = biquad(&mut self.biquad_c, 7 + 2 * c, *x);
        }

        if self.tail_fade_out_counter >= 0 {
            let fade_gain = 1.0f32 - 1.0f32 / self.tail_fade_out_len as f32 * self.tail_fade_out_counter as f32;
            for (c, x) in output.iter_mut().enumerate() {
                *x = (*x * wet * f64::from(fade_gain)) + (dry[c] * (1.0 - wet));
            }
            self.tail_fade_out_counter += 1;
            if self.tail_fade_out_counter == self.tail_fade_out_len {
                self.tail_fade_out_counter = -1;
                self.reset_tail();
            }
        } else if wet != 1.0 {
            for (c, x) in output.iter_mut().enumerate() {
                *x = (*x * wet) + (dry[c] * (1.0 - wet));
            }
        }
        [output[0] as f32, output[1] as f32]
    }

    fn clear(&mut self) {
        let mut fresh = Self::unbuffered(self.sample_rate);
        std::mem::swap(&mut fresh.lines, &mut self.lines);
        std::mem::swap(&mut fresh.allpasses, &mut self.allpasses);
        for line in fresh.lines.iter_mut().flatten().chain(fresh.allpasses.iter_mut().flatten()) {
            line.fill(0.0);
        }
        (fresh.a, fresh.b, fresh.c, fresh.d, fresh.e) = (self.a, self.b, self.c, self.d, self.e);
        *self = fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut Infinity, input: impl Fn(usize) -> f32, n: usize, clear_at: Option<usize>) -> Vec<[f32; 2]> {
        (0..n)
            .map(|t| {
                if t % 4 == 0 {
                    if let Some(at) = clear_at {
                        effect.set(4, if t >= at { 1.0 } else { 0.0 });
                    } else {
                        effect.set(4, 0.0);
                    }
                    effect.begin();
                }
                let x = input(t);
                effect.sample(x, x)
            })
            .collect()
    }

    fn energy(out: &[[f32; 2]], range: std::ops::Range<usize>) -> f64 {
        out[range].iter().map(|s| f64::from(s[0]).powi(2)).sum::<f64>()
    }

    #[test]
    fn a_click_rings_on_undiminished_and_the_switch_clears_it() {
        let burst = |t: usize| if t < 400 { libm::sinf(t as f32 * 0.1) * 0.3 } else { 0.0 };
        let mut infinity = Infinity::new(44_100.0);
        let out = run(&mut infinity, burst, 6 * 44_100, None);
        let second = energy(&out, 44_100..2 * 44_100);
        let sixth = energy(&out, 5 * 44_100..6 * 44_100);
        assert!(second > 0.0 && sixth > second * 0.5, "it rings on: {second} {sixth}");

        let mut infinity = Infinity::new(44_100.0);
        let out = run(&mut infinity, burst, 3 * 44_100, Some(2 * 44_100));
        // Faded over 882 samples and emptied: nothing after.
        assert!(energy(&out, 2 * 44_100 - 4000..2 * 44_100) > 0.0);
        assert!(out[2 * 44_100 + 900..].iter().all(|s| s[0] == 0.0 && s[1] == 0.0));
    }

    #[test]
    fn fully_dry_it_is_the_sound() {
        let mut infinity = Infinity::new(48_000.0);
        infinity.d = 0.0;
        let input = |t: usize| libm::sinf(t as f32 * 0.03) * 0.5;
        for (t, s) in run(&mut infinity, input, 4800, None).iter().enumerate() {
            assert_eq!(s[0], input(t));
        }
    }
}
