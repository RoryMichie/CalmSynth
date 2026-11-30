//! Hombre, Airwindows' filter that gives a sound a hollow, boxy, old-recording colour: a few short
//! echoes added and taken away, so that they comb the spectrum, ported from Surge's copy
//! (libs/airwindows/src/Hombre.h, Hombre.cpp, HombreProc.cpp; MIT, Chris Johnson).
//!
//! Each channel is written into a short line (written twice, so a read never needs to wrap).
//! Three taps a sample apart, around a first delay, are added to the sound, and three taps seven
//! samples apart, around a second, longer delay, are taken away; the result is a quarter as
//! loud. The two delays follow the voicing slowly, through a one-pole slide, so that moving it
//! sweeps the colour smoothly.
//!
//! ```text
//! slide = slide 0.9997 + A 0.0003                         per sample
//! first = (77 slide^2 + 3.2) overallscale;  second = (3.85 first + 41) overallscale
//! y = x + 0.274 (0.391 x[first] + x[first + 1] + 0.391 x[first + 2])
//!       - 0.629 (0.918 x[second] + x[second + 7] + 0.918 x[second + 14])
//! out = y / 4 B + x (1 - B)
//! ```
//!
//! (the taps' spacings, 1 and 7, are multiplied by the rate over 44.1 kHz, rounded down.) Its
//! parameters are both from 0 to 1, as the plugin takes them (it shows them as percent).
//!
//! Where it differs from the plugin: at rates past about 200 kHz the plugin's longest taps
//! would read past its line, which this holds at the line's end; and the line is cleared whole,
//! where the constructor clears all but its last sample (which is written before it is read).
//!
//! Tested here (a click comes back at the taps the formula gives, and fully dry it is the sound
//! itself) and with every Airwindows kind in mod.rs.

use super::common::{self, zeros};
use super::{Effect, Info, Parameter};

const LINE: usize = 4001;

pub const INFO: Info = Info {
    key: "hombre",
    name: "Hombre",
    title: "Hombre",
    category: "airwindows/filter",
    order: 420,
    about: "Airwindows' Hombre, ported directly from Surge XT. It's a hollow, boxy colouring made of a few very short echoes, some added and some subtracted. It sounds like an old recording or a voice through a cardboard tube. Voicing moves the colour slowly and smoothly.",
    parameters: &[
        Parameter::plain(
            "voicing",
            0.421,
            "Where the hollow colour sits, from 0 (the shortest echoes and highest notches) to 1 (the longest echoes and lowest notches). It glides to a new value over a few tenths of a second.",
        ),
        Parameter::plain(
            "mix",
            0.5,
            "How much of the coloured sound is in the output, from 0 (only the dry sound) to 1 (only the coloured sound).",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(Hombre::new(rate)),
    memory: |_| size_of::<Hombre>() + 2 * LINE * size_of::<f64>(),
};

pub struct Hombre {
    sample_rate: f64,
    a: f32,
    b: f32,
    p_l: Box<[f64]>,
    p_r: Box<[f64]>,
    slide: f64,
    gcount: i32,
    // What `begin` works out for the loop.
    overallscale: f64,
    target: f64,
    width_a: i32,
    width_b: i32,
    wet: f64,
    dry: f64,
}

impl Hombre {
    pub fn new(sample_rate: f64) -> Self {
        Self { p_l: zeros(LINE), p_r: zeros(LINE), ..Self::unbuffered(sample_rate) }
    }

    /// Everything as the constructor sets it but the lines, which are empty.
    fn unbuffered(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.421,
            b: 0.5,
            p_l: Box::default(),
            p_r: Box::default(),
            slide: 0.421,
            gcount: 0,
            overallscale: 1.0,
            target: 0.421,
            width_a: 1,
            width_b: 7,
            wet: 0.5,
            dry: 0.5,
        }
    }
}

/// Three taps of a line, `width` apart from `at`, weighted `outer`, 1, `outer`; held at the
/// line's end.
#[inline(always)]
fn taps(line: &[f64], at: i32, width: i32, outer: f64) -> f64 {
    let read = |i: i32| line[(i.max(0) as usize).min(LINE - 1)];
    let mut total = read(at) * outer;
    total += read(at + width);
    total += read(at + width + width) * outer;
    total
}

impl Effect for Hombre {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let overallscale = common::overallscale(self.sample_rate);
        self.overallscale = overallscale;
        self.target = f64::from(self.a);
        self.width_a = (1.0 * overallscale) as i32;
        self.width_b = (7.0 * overallscale) as i32;
        self.wet = f64::from(self.b);
        self.dry = 1.0 - self.wet;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        let dry_l = input_l;
        let dry_r = input_r;

        self.slide = (self.slide * 0.9997) + (self.target * 0.0003);
        let mut offset_a = (libm::pow(self.slide, 2.0) * 77.0) + 3.2;
        let mut offset_b = (3.85 * offset_a) + 41.0;
        offset_a *= self.overallscale;
        offset_b *= self.overallscale;

        if self.gcount < 1 || self.gcount > 2000 {
            self.gcount = 2000;
        }
        let g = self.gcount as usize;
        self.p_l[g] = input_l;
        self.p_l[g + 2000] = input_l;
        self.p_r[g] = input_r;
        self.p_r[g + 2000] = input_r;

        let count = (f64::from(self.gcount) + libm::floor(offset_a)) as i32;
        let total_l = taps(&self.p_l, count, self.width_a, 0.391);
        let total_r = taps(&self.p_r, count, self.width_a, 0.391);
        input_l += total_l * 0.274;
        input_r += total_r * 0.274;

        let count = (f64::from(self.gcount) + libm::floor(offset_b)) as i32;
        let total_l = taps(&self.p_l, count, self.width_b, 0.918);
        let total_r = taps(&self.p_r, count, self.width_b, 0.918);
        input_l -= total_l * 0.629;
        input_r -= total_r * 0.629;

        input_l /= 4.0;
        input_r /= 4.0;

        self.gcount -= 1;

        if self.wet != 1.0 {
            input_l = (input_l * self.wet) + (dry_l * self.dry);
            input_r = (input_r * self.wet) + (dry_r * self.dry);
        }
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let mut fresh = Self::unbuffered(self.sample_rate);
        std::mem::swap(&mut fresh.p_l, &mut self.p_l);
        std::mem::swap(&mut fresh.p_r, &mut self.p_r);
        fresh.p_l.fill(0.0);
        fresh.p_r.fill(0.0);
        (fresh.a, fresh.b) = (self.a, self.b);
        *self = fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut Hombre, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn a_click_comes_back_at_the_taps() {
        // At the rest the slide holds near 0.421: the first delay is floor(77 0.421^2 + 3.2) =
        // 16, the second floor(3.85 16.85 + 41) = 105.
        let mut hombre = Hombre::new(44_100.0);
        hombre.b = 1.0;
        let out = run(&mut hombre, |t| if t == 0 { 1.0 } else { 0.0 }, 200);
        let heard: Vec<(usize, f32)> =
            out.iter().enumerate().filter(|(_, s)| s[0] != 0.0).map(|(t, s)| (t, s[0])).collect();
        let add = |w: f64| ((w * 0.274) / 4.0) as f32;
        let take = |w: f64| ((0.0 - w * 0.629) / 4.0) as f32;
        assert_eq!(
            heard,
            [
                (0, 0.25),
                (16, add(0.391)),
                (17, add(1.0)),
                (18, add(0.391)),
                (105, take(0.918)),
                (112, take(1.0)),
                (119, take(0.918))
            ]
        );
    }

    #[test]
    fn fully_dry_it_is_the_sound() {
        let mut hombre = Hombre::new(48_000.0);
        hombre.b = 0.0;
        let input = |t: usize| libm::sinf(t as f32 * 0.03) * 0.5;
        for (t, s) in run(&mut hombre, input, 4800).iter().enumerate() {
            assert_eq!(s[0], input(t));
        }
    }
}
