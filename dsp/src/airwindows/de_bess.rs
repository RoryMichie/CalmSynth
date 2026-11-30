//! De-Bess, Airwindows' de-esser, which finds esses by how jagged the waveform is rather than by
//! a filter, ported from Surge's copy (libs/airwindows/src/DeBess.h, DeBess.cpp,
//! DeBessProc.cpp; MIT, Chris Johnson).
//!
//! Each channel keeps its last few samples, takes their slews (differences) and the slews of
//! those, and multiplies together how big the slews of slews are: large only where the wave is
//! jagged and bright for several samples running, as in an ess. That sense drives a ratio, which
//! glides at a speed set by the sharpness; where the ratio is above 1 the sound is pulled
//! towards a one-pole low-passed copy of itself by it, dulling the ess. Two sets of filter and
//! ratio take turns, sample by sample.
//!
//! ```text
//! intensity = A^5 8192 / overallscale
//! sharpness = max(40 B, 2) samples;  speed = 0.1 / sharpness
//! sense = min(1 + intensity^2 product of |slew of slew differences| sharpness^2, intensity)
//! ratio = min(ratio (1 - speed) + sense speed, 1 / (C + 0.0001))
//! low = low (1 - D) + x D
//! y = low + (x - low) / ratio        where ratio > 1
//! monitor: y = x - y                 the esses alone
//! ```
//!
//! Its first four parameters are from 0 to 1, as the plugin takes them (it shows them as
//! percent); monitor is a choice, as Surge has it. The plugin's slip is kept: on the turns of its
//! second set of filter and ratio, whether to dull is decided by the first set's ratio.
//!
//! Tested here (at intensity 0 it passes the sound untouched and monitors silence, and a loud,
//! bright tone is dulled while a low one is not) and with every Airwindows kind in mod.rs.

use super::common;
use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "de-bess",
    name: "De-Bess",
    title: "De-Bess",
    category: "airwindows/filter",
    order: 415,
    about: "Airwindows' De-Bess, ported directly from Surge XT. It's a de-esser that detects esses as a jagged, bright waveform instead of using a filter. It softens only the esses, by pulling the sound towards a duller copy of itself. Intensity sets how easily it detects an ess. Sharpness sets how fast it acts and how fine its detection is. Depth sets how far it can dull the sound, and filter sets how dull the copy is. Monitor plays only what it removes.",
    parameters: &[
        Parameter::plain(
            "intensity",
            0.0,
            "How easily it detects an ess, from 0 (never, so it does nothing) to 1 (most easily).",
        ),
        Parameter::plain(
            "sharpness",
            0.5,
            "From 0 (quick and coarse) to 1 (slow, looking at more than forty samples of the waveform at once).",
        ),
        Parameter::plain("depth", 0.5, "How far it can dull an ess, from 0 (no limit) to 1 (not at all)."),
        Parameter::plain(
            "filter",
            0.5,
            "How bright the copy it pulls the sound towards is, from 0 (very dull) to 1 (the same as the sound).",
        ),
        Parameter::choice(
            "monitor",
            0,
            &["normal", "esses only"],
            "Normal plays the de-essed sound. Esses only plays just what it removes, so you can hear what it is catching.",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(DeBess::new(rate)),
    memory: |_| size_of::<DeBess>(),
};

pub struct DeBess {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    s_l: [f64; 41],
    m_l: [f64; 41],
    s_r: [f64; 41],
    m_r: [f64; 41],
    ratio_al: f64,
    ratio_bl: f64,
    iir_sample_al: f64,
    iir_sample_bl: f64,
    ratio_ar: f64,
    ratio_br: f64,
    iir_sample_ar: f64,
    iir_sample_br: f64,
    flip: bool,
    // What `begin` works out for the loop.
    intensity: f64,
    sharpness: f64,
    speed: f64,
    depth: f64,
    iir_amount: f64,
    monitoring: f32,
}

impl DeBess {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.0,
            b: 0.5,
            c: 0.5,
            d: 0.5,
            e: 0.0,
            s_l: [0.0; 41],
            m_l: [0.0; 41],
            s_r: [0.0; 41],
            m_r: [0.0; 41],
            ratio_al: 1.0,
            ratio_bl: 1.0,
            iir_sample_al: 0.0,
            iir_sample_bl: 0.0,
            ratio_ar: 1.0,
            ratio_br: 1.0,
            iir_sample_ar: 0.0,
            iir_sample_br: 0.0,
            flip: false,
            intensity: 0.0,
            sharpness: 20.0,
            speed: 0.005,
            depth: 2.0,
            iir_amount: 0.5,
            monitoring: 0.0,
        }
    }
}

/// One channel's sense of an ess: its samples shifted along, their slews of slews, multiplied.
#[inline(always)]
fn sense(x: f64, s: &mut [f64; 41], m: &mut [f64; 41], sharpness: f64) -> f64 {
    s[0] = x;
    let mut i = sharpness as i32;
    while i > 0 {
        s[i as usize] = s[i as usize - 1];
        i -= 1;
    }
    m[1] = (s[1] - s[2]) * ((s[1] - s[2]) / 1.3);
    let mut i = (sharpness - 1.0) as i32;
    while i > 1 {
        let x = i as usize;
        m[x] = (s[x] - s[x + 1]) * ((s[x - 1] - s[x]) / 1.3);
        i -= 1;
    }
    let mut sense = (m[1] - m[2]).abs() * sharpness * sharpness;
    let mut i = (sharpness - 1.0) as i32;
    while i > 0 {
        let x = i as usize;
        let mult = (m[x] - m[x + 1]).abs() * sharpness * sharpness;
        if mult < 1.0 {
            sense *= mult;
        }
        i -= 1;
    }
    sense
}

impl Effect for DeBess {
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
        self.intensity = libm::pow(f64::from(self.a), 5.0) * (8192.0 / overallscale);
        let mut sharpness = f64::from(self.b) * 40.0;
        if sharpness < 2.0 {
            sharpness = 2.0;
        }
        self.sharpness = sharpness;
        self.speed = 0.1 / sharpness;
        self.depth = 1.0 / (f64::from(self.c) + 0.0001);
        self.iir_amount = f64::from(self.d);
        self.monitoring = self.e;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        let (intensity, sharpness, speed, depth, iir_amount) =
            (self.intensity, self.sharpness, self.speed, self.depth, self.iir_amount);

        let mut sense_l = sense(input_l, &mut self.s_l, &mut self.m_l, sharpness);
        let mut sense_r = sense(input_r, &mut self.s_r, &mut self.m_r, sharpness);
        sense_l = 1.0 + (intensity * intensity * sense_l);
        if sense_l > intensity {
            sense_l = intensity;
        }
        sense_r = 1.0 + (intensity * intensity * sense_r);
        if sense_r > intensity {
            sense_r = intensity;
        }

        if self.flip {
            self.iir_sample_al = (self.iir_sample_al * (1.0 - iir_amount)) + (input_l * iir_amount);
            self.iir_sample_ar = (self.iir_sample_ar * (1.0 - iir_amount)) + (input_r * iir_amount);
            self.ratio_al = (self.ratio_al * (1.0 - speed)) + (sense_l * speed);
            self.ratio_ar = (self.ratio_ar * (1.0 - speed)) + (sense_r * speed);
            if self.ratio_al > depth {
                self.ratio_al = depth;
            }
            if self.ratio_ar > depth {
                self.ratio_ar = depth;
            }
            if self.ratio_al > 1.0 {
                input_l = self.iir_sample_al + ((input_l - self.iir_sample_al) / self.ratio_al);
            }
            if self.ratio_ar > 1.0 {
                input_r = self.iir_sample_ar + ((input_r - self.iir_sample_ar) / self.ratio_ar);
            }
        } else {
            self.iir_sample_bl = (self.iir_sample_bl * (1.0 - iir_amount)) + (input_l * iir_amount);
            self.iir_sample_br = (self.iir_sample_br * (1.0 - iir_amount)) + (input_r * iir_amount);
            self.ratio_bl = (self.ratio_bl * (1.0 - speed)) + (sense_l * speed);
            self.ratio_br = (self.ratio_br * (1.0 - speed)) + (sense_r * speed);
            if self.ratio_bl > depth {
                self.ratio_bl = depth;
            }
            if self.ratio_br > depth {
                self.ratio_br = depth;
            }
            // The plugin's slip: the first set's ratios decide.
            if self.ratio_al > 1.0 {
                input_l = self.iir_sample_bl + ((input_l - self.iir_sample_bl) / self.ratio_bl);
            }
            if self.ratio_ar > 1.0 {
                input_r = self.iir_sample_br + ((input_r - self.iir_sample_br) / self.ratio_br);
            }
        }
        self.flip = !self.flip;

        if self.monitoring > 0.49999 {
            input_l = f64::from(left) - input_l;
            input_r = f64::from(right) - input_r;
        }
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let mut fresh = Self::new(self.sample_rate);
        (fresh.a, fresh.b, fresh.c, fresh.d, fresh.e) = (self.a, self.b, self.c, self.d, self.e);
        *self = fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut DeBess, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn at_intensity_0_it_passes_the_sound_and_monitors_silence() {
        let input = |t: usize| libm::sinf(t as f32 * 0.9) * 0.8;
        let mut debess = DeBess::new(44_100.0);
        for (t, s) in run(&mut debess, input, 4800).iter().enumerate() {
            assert_eq!(s[0], input(t));
        }
        let mut debess = DeBess::new(44_100.0);
        debess.e = Parameter::choice_value(&["normal", "esses only"], 1);
        assert!(run(&mut debess, input, 4800).iter().all(|s| s[0] == 0.0));
    }

    #[test]
    fn a_loud_bright_tone_is_dulled_and_a_low_one_is_not() {
        let rms =
            |out: &[[f32; 2]]| (out.iter().map(|s| f64::from(s[0]).powi(2)).sum::<f64>() / out.len() as f64).sqrt();
        let level = |w: f32| {
            let mut debess = DeBess::new(44_100.0);
            (debess.a, debess.b, debess.c) = (1.0, 0.1, 0.0);
            let out = run(&mut debess, |t| libm::sinf(t as f32 * w) * 0.7, 8820);
            rms(&out[4410..]) / (0.7 / 2.0f64.sqrt())
        };
        let bright = level(2.0);
        let low = level(0.01);
        assert!(bright < 0.7, "{bright}");
        assert!((low - 1.0).abs() < 0.02, "{low}");
    }
}
