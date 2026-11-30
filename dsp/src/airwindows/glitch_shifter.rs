//! Glitch Shifter, Airwindows' crude, characterful pitch shifter, ported from Surge's copy
//! (libs/airwindows/src/GlitchShifter.h, GlitchShifter.cpp, GlitchShifterProc.cpp; MIT, Chris
//! Johnson).
//!
//! Each channel is written as 24-bit integers into a circular buffer, `width` samples long and
//! written twice over so that a read may run past its end, and read back by a tap that moves
//! through it at its own speed: faster or slower than the writing, which is the shift in pitch.
//! When the tap catches up with the writing, or falls a whole buffer behind, it has to jump. The
//! plugin keeps a register of the last 256 places where the sound written crossed zero, each with
//! the samples about it, and jumps the tap to the crossing most like where the tap is now (the
//! sum of the differences of four samples, less a bias towards recent crossings); with no
//! crossings to choose from it jumps by a whole buffer, the glitch. The sample of each jump is
//! half the tap and half the line the last two samples were drawing.
//!
//! ```text
//! note = floor(24.999 pitch) - 12               semitones
//! speed = note / 12 + (2 trim - 1)              halved where it is below 0
//! width = floor(65536 - (1 - (1 - tighten)^2) 65530)   the buffer, 6 to 65536 samples
//! bias = tighten^3                              how much a recent crossing is preferred
//! feedback = feedback / 1.5                     the tap fed back into what is written
//! ```
//!
//! Before the buffer the sound goes through the plugin's "air", a lift of the very highest
//! frequencies alternating between two accumulators, to make up for what the tap's interpolation
//! loses. The output is clipped at 4 and given the plugin's floating-point dither.
//!
//! The pitch is in semitones as the plugin shows it, `pitch = (semitones + 12.5) / 24.999`, so
//! that a whole number of semitones lands in the middle of the plugin's step for it and anything
//! between rounds to the nearest; the trim, from -1 to 1 (shown as a percentage), tunes between
//! them, an octave either way.
//!
//! Where it differs from the plugin: nowhere in what it does. The plugin's casts of doubles to
//! ints are taken as Surge's build does them, a double out of an int's range giving the least
//! int; its constructor leaves the buffers' last two samples, which are never reached, unset,
//! and they are cleared here.
//!
//! Tested here (fully dry it is the sound, unshifted its first buffer is the sound lifted by the
//! air at just under half, and an octave up doubles a sine's frequency) and with every Airwindows
//! kind in testing/tests/airwindows.rs. Against Surge's own C++ for it, compiled and run with the
//! same parameters, it is the same to the bit; against Surge itself, the same to 130 dB, where
//! the splices it made on silence before the note were the same.

use super::common;
use super::{Effect, Info, Parameter, Unit};

/// The length of each channel's buffer, `pL` and `pR`.
const P_LENGTH: usize = 131076;
/// The length of each zero-crossing register.
const CROSSINGS: usize = 258;

pub const INFO: Info = Info {
    key: "glitch shifter",
    name: "Glitch Shifter",
    title: "Glitch Shifter",
    category: "airwindows/pitch",
    order: 500,
    about: "Airwindows' Glitch Shifter, ported directly from Surge XT. It's a pitch shifter that splices its buffer where the sound crosses zero, and picks the crossing that is most similar to its current position. On simple sounds it shifts with surprisingly few artefacts. On everything else it glitches, stutters and warbles. Tighten shortens the buffer for quick, choppy splices. Feedback shifts the sound again and again, so the pitch spirals up or down.",
    parameters: &[
        Parameter {
            name: "pitch",
            rest: 0.5,
            unit: Unit::Natural {
                unit: "semitones",
                lowest: -12.0,
                highest: 12.0,
                to_plain: |semitones| (semitones + 12.5) / 24.999,
                from_plain: |a| a * 24.999 - 12.5,
            },
            about: "How far the pitch is shifted, in semitones, from -12 to 12, rounded to the nearest semitone. Use trim to tune between semitones.",
        },
        Parameter::plain(
            "trim",
            0.5,
            "A fine shift added to the pitch, from 0 to 1. 0.5 is no shift, 0 is an octave down, and 1 is an octave up. It is shown as -100% to 100%.",
        ),
        Parameter::plain(
            "tighten",
            0.5,
            "How short the buffer is and how strongly it prefers recent crossings, from 0 (long and smooth, 65536 samples) to 1 (very short and choppy, 6 samples).",
        ),
        Parameter::plain(
            "feedback",
            0.0,
            "How much of the shifted sound is fed back into the buffer, from 0 (none) to 1 (two thirds). The feedback is shifted again each time, so the pitch spirals.",
        ),
        Parameter::plain(
            "mix",
            0.5,
            "How much of the shifted sound is in the output, from 0 (only the dry sound) to 1 (only the shifted sound).",
        ),
    ],
    flush_denormals: false,
    make: |_| Box::new(GlitchShifter::new()),
    memory: |_| size_of::<GlitchShifter>() + 2 * P_LENGTH * size_of::<i32>(),
};

/// A double to an int as Surge's build casts it: truncated, and the least int where it is out of
/// range (what x86's conversion gives).
#[inline(always)]
fn c_int(x: f64) -> i32 {
    if x > -2_147_483_649.0 && x < 2_147_483_648.0 { x as i32 } else { i32::MIN }
}

/// `while (x < 0) x += width; while (x > width) x -= width;`
#[inline(always)]
fn wrap(mut x: i32, width: i32) -> i32 {
    while x < 0 {
        x += width;
    }
    while x > width {
        x -= width;
    }
    x
}

/// One channel's state, in the plugin's names without their L or R.
struct Channel {
    p: Box<[i32]>,
    offset: [i32; CROSSINGS],
    pastzero: [i32; CROSSINGS],
    previous: [i32; CROSSINGS],
    third: [i32; CROSSINGS],
    /// Never written by the plugin: always 0.
    fourth: [i32; CROSSINGS],
    temp: i32,
    lasttemp: i32,
    thirdtemp: i32,
    fourthtemp: i32,
    sincezerocross: i32,
    crosses: i32,
    realzeroes: i32,
    position: f64,
    splicing: bool,
    air_prev: f64,
    air_even: f64,
    air_odd: f64,
    air_factor: f64,
    fpd: u32,
}

impl Channel {
    fn unbuffered(fpd: u32) -> Self {
        Self {
            p: Box::default(),
            offset: [0; CROSSINGS],
            pastzero: [0; CROSSINGS],
            previous: [0; CROSSINGS],
            third: [0; CROSSINGS],
            fourth: [0; CROSSINGS],
            temp: 0,
            lasttemp: 0,
            thirdtemp: 0,
            fourthtemp: 0,
            sincezerocross: 0,
            crosses: 0,
            realzeroes: 0,
            position: 0.0,
            splicing: false,
            air_prev: 0.0,
            air_even: 0.0,
            air_odd: 0.0,
            air_factor: 0.0,
            fpd,
        }
    }

    /// The air: the sound lifted in the highest frequencies, by turns of `flip`.
    #[inline(always)]
    fn air(&mut self, mut input: f64, flip: bool) -> f64 {
        self.air_factor = self.air_prev - input;
        if flip {
            self.air_even += self.air_factor;
            self.air_odd -= self.air_factor;
            self.air_factor = self.air_even;
        } else {
            self.air_odd += self.air_factor;
            self.air_even -= self.air_factor;
            self.air_factor = self.air_odd;
        }
        self.air_odd = (self.air_odd - ((self.air_odd - self.air_even) / 256.0)) / 1.0001;
        self.air_even = (self.air_even - ((self.air_even - self.air_odd) / 256.0)) / 1.0001;
        self.air_prev = input;
        input += self.air_factor;
        input
    }

    /// The tap jumped to the zero crossing most like where it is, as the plugin does when it
    /// meets either end of the buffer with crossings in its register.
    fn splice(&mut self, bias: f64) {
        let mut diff = 99999999.0;
        let mut best = 0usize;
        for scan in (0..self.realzeroes).rev() {
            let mut scanone = scan + self.crosses;
            if scanone > 256 {
                scanone -= 256;
            }
            let s = scanone as usize;
            let mut howdiff = f64::from(
                (self.temp.wrapping_sub(self.pastzero[s]))
                    .wrapping_add(self.lasttemp.wrapping_sub(self.previous[s]))
                    .wrapping_add(self.thirdtemp.wrapping_sub(self.third[s]))
                    .wrapping_add(self.fourthtemp.wrapping_sub(self.fourth[s])),
            );
            howdiff -= f64::from(scan) * bias;
            if howdiff < diff {
                diff = howdiff;
                best = s;
            }
        }
        self.position = f64::from(self.offset[best].wrapping_sub(self.sincezerocross));
        self.crosses = 0;
        self.realzeroes = 0;
        self.splicing = true;
    }

    /// One sample written at `count` (with `countone` and `counttwo` behind it), the tap moved by
    /// `speed` and read into `temp`.
    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn shift(
        &mut self,
        input: f64,
        (count, countone, counttwo): (i32, i32, i32),
        gcount: i32,
        width: i32,
        speed: f64,
        bias: f64,
        feedback: f64,
    ) {
        let (c, c1, c2) = (count as usize, countone as usize, counttwo as usize);
        let written = c_int((input * 8388352.0) + (f64::from(self.lasttemp) * feedback));
        self.p[c] = written;
        self.p[c + width as usize] = written;

        if (self.p[c1] > 0 && self.p[c] < 0) || (self.p[c1] < 0 && self.p[c] > 0) {
            self.crosses += 1;
            self.realzeroes += 1;
            if self.crosses > 256 {
                self.crosses = 0;
            }
            if self.realzeroes > 256 {
                self.realzeroes = 256;
            }
            let at = self.crosses as usize;
            self.offset[at] = count;
            self.pastzero[at] = self.p[c];
            self.previous[at] = self.p[c1];
            self.third[at] = self.p[c2];
        }

        self.position -= speed;

        if self.position > f64::from(width) {
            if self.realzeroes > 0 {
                self.splice(bias);
            } else {
                self.position -= f64::from(width);
                self.crosses = 0;
                self.realzeroes = 0;
                self.splicing = true;
            }
        }

        if self.position < 0.0 {
            if self.realzeroes > 0 {
                self.splice(bias);
            } else {
                self.position += f64::from(width);
                self.crosses = 0;
                self.realzeroes = 0;
                self.splicing = true;
            }
        }

        // The plugin works out the next two places too, wrapped, but reads past this one
        // directly.
        let floor = libm::floor(self.position);
        let at = wrap(gcount.wrapping_sub(c_int(floor)), width) as usize;
        let frac = self.position - floor;
        let (p0, p1, p2) = (self.p[at], self.p[at + 1], self.p[at + 2]);
        let mut temp: i32 = 0;
        temp = temp.wrapping_add(c_int(f64::from(p0) * (1.0 - frac)));
        temp = temp.wrapping_add(p1);
        temp = temp.wrapping_add(c_int(f64::from(p2) * frac));
        temp = temp.wrapping_sub((p0.wrapping_sub(p1).wrapping_sub(p1.wrapping_sub(p2))) / 50);
        temp /= 2;
        if f64::from(temp.wrapping_abs()) > 8388352.0 {
            temp = self.lasttemp.wrapping_add(self.lasttemp.wrapping_sub(self.thirdtemp));
        }

        self.sincezerocross += 1;
        if self.sincezerocross < 0 || self.sincezerocross > width {
            self.sincezerocross = 0;
        }
        if self.splicing {
            temp = (temp.wrapping_add(self.lasttemp.wrapping_add(self.lasttemp.wrapping_sub(self.thirdtemp)))) / 2;
            self.splicing = false;
        }

        if (self.lasttemp > 0 && temp < 0) || (self.lasttemp < 0 && temp > 0) {
            self.sincezerocross = 0;
        }
        self.temp = temp;
    }

    /// The tap's samples moved along, after both channels are shifted, as the plugin does.
    #[inline(always)]
    fn advance(&mut self) {
        self.fourthtemp = self.thirdtemp;
        self.thirdtemp = self.lasttemp;
        self.lasttemp = self.temp;
    }

    /// The tap mixed with `dry`, clipped and dithered.
    #[inline(always)]
    fn out(&mut self, dry: f64, wet: f64) -> f32 {
        let sample = ((dry * (1.0 - wet)) + ((f64::from(self.temp) / 8388352.0) * wet)).clamp(-4.0, 4.0);
        common::stepped_dither(sample, &mut self.fpd) as f32
    }
}

/// The plugin's state, in its names.
pub struct GlitchShifter {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    left: Channel,
    right: Channel,
    gcount: i32,
    lastwidth: i32,
    flip: bool,
    // What `begin` works out for the loop.
    speed: f64,
    width: i32,
    bias: f64,
    feedback: f64,
    wet: f64,
}

impl GlitchShifter {
    pub fn new() -> Self {
        let mut fresh = Self::unbuffered();
        fresh.left.p = vec![0; P_LENGTH].into_boxed_slice();
        fresh.right.p = vec![0; P_LENGTH].into_boxed_slice();
        fresh
    }

    /// Everything as the constructor sets it but the buffers, which are empty.
    fn unbuffered() -> Self {
        let (fpd_l, fpd_r) = common::seeds();
        Self {
            a: 0.5,
            b: 0.5,
            c: 0.5,
            d: 0.0,
            e: 0.5,
            left: Channel::unbuffered(fpd_l),
            right: Channel::unbuffered(fpd_r),
            gcount: 0,
            lastwidth: 16386,
            flip: false,
            speed: 0.0,
            width: 16386,
            bias: 0.0,
            feedback: 0.0,
            wet: 0.0,
        }
    }
}

impl Default for GlitchShifter {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for GlitchShifter {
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
        let note = (f64::from(self.a) * 24.999) as i32 - 12;
        let trim = (f64::from(self.b) * 2.0) - 1.0;
        let mut speed = ((1.0 / 12.0) * f64::from(note)) + trim;
        if speed < 0.0 {
            speed *= 0.5;
        }
        self.speed = speed;
        // `1 - C` is a float's arithmetic in the plugin, an int less a float.
        self.width = (65536.0 - ((1.0 - libm::pow(f64::from(1.0 - self.c), 2.0)) * 65530.0)) as i32;
        self.bias = libm::pow(f64::from(self.c), 3.0);
        self.feedback = f64::from(self.d) / 1.5;
        self.wet = f64::from(self.e);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        if input_l.abs() < 1.18e-23 {
            input_l = f64::from(self.left.fpd) * 1.18e-17;
        }
        if input_r.abs() < 1.18e-23 {
            input_r = f64::from(self.right.fpd) * 1.18e-17;
        }
        let dry_l = input_l;
        let dry_r = input_r;

        input_l = self.left.air(input_l, self.flip);
        input_r = self.right.air(input_r, self.flip);
        self.flip = !self.flip;

        let width = self.width;
        if self.lastwidth != width {
            self.left.crosses = 0;
            self.left.realzeroes = 0;
            self.right.crosses = 0;
            self.right.realzeroes = 0;
            self.lastwidth = width;
        }

        self.gcount += 1;
        if self.gcount < 0 || self.gcount > width {
            self.gcount = 0;
        }
        let gcount = self.gcount;
        let counts = (wrap(gcount, width), wrap(gcount - 1, width), wrap(gcount - 2, width));

        let (speed, bias, feedback) = (self.speed, self.bias, self.feedback);
        self.left.shift(input_l, counts, gcount, width, speed, bias, feedback);
        self.right.shift(input_r, counts, gcount, width, speed, bias, feedback);
        self.left.advance();
        self.right.advance();

        [self.left.out(dry_l, self.wet), self.right.out(dry_r, self.wet)]
    }

    fn clear(&mut self) {
        let mut fresh = Self::unbuffered();
        std::mem::swap(&mut fresh.left.p, &mut self.left.p);
        std::mem::swap(&mut fresh.right.p, &mut self.right.p);
        fresh.left.p.fill(0);
        fresh.right.p.fill(0);
        (fresh.a, fresh.b, fresh.c, fresh.d, fresh.e) = (self.a, self.b, self.c, self.d, self.e);
        *self = fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut GlitchShifter, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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

    /// The plugin's air on its own, for one channel.
    fn aired(input: impl Fn(usize) -> f32, n: usize) -> Vec<f64> {
        let mut channel = Channel::unbuffered(0);
        let mut flip = false;
        (0..n)
            .map(|t| {
                let y = channel.air(f64::from(input(t)), flip);
                flip = !flip;
                y
            })
            .collect()
    }

    #[test]
    fn fully_dry_it_is_the_sound() {
        let mut shifter = GlitchShifter::new();
        shifter.set(4, 0.0);
        let input = |t: usize| libm::sinf(t as f32 * 0.03) * 0.5;
        let out = run(&mut shifter, input, 4800);
        for (t, s) in out.iter().enumerate() {
            // Only the dither, far below the sample.
            assert!((s[0] - input(t)).abs() <= input(t).abs() * 1e-6 + 1e-7, "{t} {} {}", s[0], input(t));
        }
    }

    #[test]
    fn unshifted_the_first_buffer_is_the_sound_lifted_at_just_under_half() {
        // At no shift the tap reads where it has just written and the sample after, which is a
        // whole buffer old, silent in the first buffer: (p - p / 50) / 2 of what was written,
        // the sound through the air, as 24-bit integers.
        let mut shifter = GlitchShifter::new();
        shifter.set(4, 1.0);
        let input = |t: usize| libm::sinf(t as f32 * 0.01) * 0.5;
        let n = 4000;
        let out = run(&mut shifter, input, n);
        let lifted = aired(input, n);
        for t in 100..n {
            assert!((f64::from(out[t][0]) - 0.49 * lifted[t]).abs() < 1e-5, "{t} {} {}", out[t][0], lifted[t]);
        }
    }

    #[test]
    fn an_octave_up_doubles_a_sines_frequency() {
        // Made at an octave up, the tap starts a whole buffer behind, in silence, and reaches the
        // sound after a few thousand samples; from there a sine of 220 Hz comes out at 440 Hz,
        // as many zero crossings, splices and all.
        let mut shifter = GlitchShifter::new();
        shifter.set(0, (12.0 + 12.5) / 24.999);
        shifter.set(4, 1.0);
        let input = |t: usize| libm::sinf(t as f32 * std::f32::consts::TAU * 220.0 / 44_100.0) * 0.5;
        let out = run(&mut shifter, input, 44_100);
        let crossings = out[10_000..].windows(2).filter(|w| (w[0][0] > 0.0) != (w[1][0] > 0.0)).count();
        let expected = 2.0 * 440.0 * (34_100.0 / 44_100.0);
        assert!((crossings as f64 - expected).abs() < expected * 0.05, "{crossings} {expected}");
    }
}
