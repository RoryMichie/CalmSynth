//! Apicolypse, Airwindows' console saturation after a famous American console's character,
//! ported from Surge's copy (libs/airwindows/src/Apicolypse.h, Apicolypse.cpp,
//! ApicolypseProc.cpp; MIT, Chris Johnson).
//!
//! The sound is raised by the drive and given the console's "personality": a short convolution
//! of 33 taps whose weights shift a little with each tap's own level (so it is a gentle,
//! level-dependent tone colour). Past the threshold set by the hardness it goes over a sine:
//! the flat area up to the threshold is skipped, the rest scaled so that the sine fills the gap
//! up to full scale, and held at `breakup`, where a sine past its peak turns the loudest peaks
//! back down (the console's grungy breakup). Last, each sample is blended with a random share,
//! up to 3.3%, of the previous output, and set by the output level.
//!
//! ```text
//! threshold = A;  hardness = 1 / (1 - A) (10^21 at A = 1);  breakup = (1 - A / 2) pi
//! sqdrive = 3 B, squared past 1, then its square root
//! indrive = 3 C, squared past 1, times 1 - 0.008 sqdrive
//! b[0] = x sqdrive;  x += sum of b[k] (w_k + v_k |b[k]|) for k from 1 to 33
//! |x| > threshold:  x = sign(x) (threshold + sin(min((|x| - threshold) hardness, breakup)) / hardness)
//! x = (x (1 - r) + last r) D,  r = rand() / RAND_MAX 0.033
//! ```
//!
//! Output is a plain level from 0 to 1 (the plugin shows it in dB, minus infinity at 0).
//!
//! The plugin draws two numbers from the C library's `rand()` on every sample, one for each
//! channel's blend. A port draws them from Windows' own `rand()` generator, its own state from 1
//! for each one made, so that it is the same every time; Surge's `rand()` is not, so a port
//! matches Surge in its sound but not to the sample.
//!
//! Tested here (silence stays silence; a loud sound never passes full scale) and with every
//! Airwindows kind in testing/tests/airwindows.rs.

use super::iron_oxide::WindowsRand;
use super::{Effect, Info, Parameter};

/// The convolution's taps 1 to 33: each `(sign, w, v)` adds `sign b[k] (w + v |b[k]|)`.
const TAPS: [(f64, f64, f64); 33] = [
    (1.0, 0.09299870608542582, -0.00009582362368873),
    (-1.0, 0.11947847710741009, -0.00004500891602770),
    (1.0, 0.09071606264761795, 0.00005639498984741),
    (-1.0, 0.08561982770836980, -0.00004964855606916),
    (1.0, 0.06440549220820363, 0.00002428052139507),
    (-1.0, 0.05987991812840746, 0.00000101867082290),
    (1.0, 0.03980233135839382, 0.00003312430049041),
    (-1.0, 0.03648402630896925, -0.00002116186381142),
    (1.0, 0.01826860869525248, 0.00003115110025396),
    (-1.0, 0.01723968622495364, -0.00002450634121718),
    (1.0, 0.00187588812316724, 0.00002838206198968),
    (-1.0, 0.00381796423957237, -0.00003155815499462),
    (-1.0, 0.00852092214496733, -0.00001702651162392),
    (1.0, 0.00315560292270588, 0.00002547861676047),
    (-1.0, 0.01258630914496868, -0.00004555319243213),
    (1.0, 0.00536435648963575, 0.00001812393657101),
    (-1.0, 0.01272975658159178, -0.00004103775306121),
    (1.0, 0.00403818975172755, 0.00003764615492871),
    (-1.0, 0.01042617366897483, -0.00003605210426041),
    (1.0, 0.00126599583390057, 0.00004305458668852),
    (-1.0, 0.00747876207688339, -0.00003731207018977),
    (-1.0, 0.00149873689175324, -0.00005086601800791),
    (-1.0, 0.00503221309488033, -0.00003636086782783),
    (-1.0, 0.00342998224655821, -0.00004103091180506),
    (-1.0, 0.00355585977903117, -0.00003698982145400),
    (-1.0, 0.00437201792934817, -0.00002720235666939),
    (-1.0, 0.00299217874451556, -0.00004446954727956),
    (-1.0, 0.00457924652487249, -0.00003859065778860),
    (-1.0, 0.00298182934892027, -0.00002064710931733),
    (-1.0, 0.00438838441540584, -0.00005223008424866),
    (-1.0, 0.00323984218794705, -0.00003397987535887),
    (-1.0, 0.00407693981307314, -0.00003935772436894),
    (-1.0, 0.00350435348467321, -0.00005525463935338),
];

pub const INFO: Info = Info {
    key: "apicolypse",
    name: "Apicolypse",
    title: "Apicolypse",
    category: "airwindows/saturation",
    order: 270,
    about: "Airwindows' Apicolypse, ported directly from Surge XT. It has the punchy, forward colour of a classic American console channel. Its tone comes from a short level-dependent convolution. Its overdrive is a sine that skips up to a threshold and then breaks up, grungy and saggy, when pushed. Use it on aggressive drums and guitars that need to come forward.",
    parameters: &[
        Parameter::plain(
            "hardness",
            0.7,
            "Where the overdrive starts, from 0 (immediately, and soft) to 1 (only at full scale, and hard).",
        ),
        Parameter::plain("personality", 0.3333333, "How much of the console's tone colour is added, from 0 to 1."),
        Parameter::plain(
            "drive",
            0.3333333,
            "How hard the sound is driven into it, from 0 to 1. One third is unity gain.",
        ),
        Parameter::plain(
            "output",
            1.0,
            "The output level, from 0 (silent) to 1 (unchanged). The plugin shows it in dB.",
        ),
    ],
    flush_denormals: false,
    make: |_| Box::new(Apicolypse::new()),
    memory: |_| size_of::<Apicolypse>(),
};

/// The plugin's state, in its names.
pub struct Apicolypse {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    b_r: [f64; 35],
    last_sample_r: f64,
    b_l: [f64; 35],
    last_sample_l: f64,
    rand: WindowsRand,
    // What `begin` works out for the loop.
    threshold: f64,
    hardness: f64,
    breakup: f64,
    sqdrive: f64,
    indrive: f64,
    outlevel: f64,
}

impl Apicolypse {
    pub fn new() -> Self {
        Self {
            a: 0.70,
            b: 0.3333333,
            c: 0.3333333,
            d: 1.0,
            b_r: [0.0; 35],
            last_sample_r: 0.0,
            b_l: [0.0; 35],
            last_sample_l: 0.0,
            rand: WindowsRand(1),
            threshold: 0.0,
            hardness: 1.0,
            breakup: 0.0,
            sqdrive: 0.0,
            indrive: 0.0,
            outlevel: 1.0,
        }
    }
}

impl Default for Apicolypse {
    fn default() -> Self {
        Self::new()
    }
}

/// The convolution of one channel: `b` its taps, shifted along and fed `x sqdrive`.
#[inline(always)]
fn convolve(b: &mut [f64; 35], x: f64, sqdrive: f64) -> f64 {
    b.copy_within(0..33, 1);
    b[0] = x * sqdrive;
    let mut x = x;
    for (k, &(sign, w, v)) in TAPS.iter().enumerate() {
        let tap = b[k + 1];
        let term = tap * (w + (v * tap.abs()));
        if sign > 0.0 {
            x += term;
        } else {
            x -= term;
        }
    }
    x
}

impl Apicolypse {
    /// The overdrive past the threshold.
    #[inline(always)]
    fn overdrive(&self, x: f64) -> f64 {
        if x.abs() > self.threshold {
            let mut bridgerectifier = (x.abs() - self.threshold) * self.hardness;
            if bridgerectifier > self.breakup {
                bridgerectifier = self.breakup;
            }
            bridgerectifier = libm::sin(bridgerectifier) / self.hardness;
            if x > 0.0 { bridgerectifier + self.threshold } else { -(bridgerectifier + self.threshold) }
        } else {
            x
        }
    }
}

impl Effect for Apicolypse {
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
        self.threshold = f64::from(self.a);
        self.breakup = (1.0 - (self.threshold / 2.0)) * 3.14159265358979;
        let mut sqdrive = f64::from(self.b) * 3.0;
        if sqdrive > 1.0 {
            sqdrive *= sqdrive;
        }
        self.sqdrive = libm::sqrt(sqdrive);
        let mut indrive = f64::from(self.c) * 3.0;
        if indrive > 1.0 {
            indrive *= indrive;
        }
        indrive *= 1.0 - (0.008 * self.sqdrive);
        self.indrive = indrive;
        self.outlevel = f64::from(self.d);
        self.hardness = if self.threshold < 1.0 { 1.0 / (1.0 - self.threshold) } else { 999999999999999999999.0 };
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left) * self.indrive;
        let mut input_r = f64::from(right) * self.indrive;
        if self.sqdrive > 0.0 {
            input_l = convolve(&mut self.b_l, input_l, self.sqdrive);
            input_r = convolve(&mut self.b_r, input_r, self.sqdrive);
        }
        input_l = self.overdrive(input_l);
        input_r = self.overdrive(input_r);

        let randy = (f64::from(self.rand.next()) / WindowsRand::MAX) * 0.033;
        input_l = ((input_l * (1.0 - randy)) + (self.last_sample_l * randy)) * self.outlevel;
        self.last_sample_l = input_l;
        let randy = (f64::from(self.rand.next()) / WindowsRand::MAX) * 0.033;
        input_r = ((input_r * (1.0 - randy)) + (self.last_sample_r * randy)) * self.outlevel;
        self.last_sample_r = input_r;
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b, c, d) = (self.a, self.b, self.c, self.d);
        *self = Self::new();
        (self.a, self.b, self.c, self.d) = (a, b, c, d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_stays_silence_and_loud_sound_is_held_under_full_scale() {
        let mut api = Apicolypse::new();
        api.begin();
        for _ in 0..1000 {
            assert_eq!(api.sample(0.0, 0.0), [0.0, 0.0]);
        }
        // Driven hard with no personality, the sine fills the gap above the threshold and no
        // more: never past 1.
        let mut api = Apicolypse::new();
        api.set(1, 0.0);
        api.set(2, 1.0);
        let mut most = 0.0f32;
        for t in 0..20_000 {
            if t % 4 == 0 {
                api.begin();
            }
            let x = libm::sinf(t as f32 * 0.01);
            most = most.max(api.sample(x, x)[0].abs());
        }
        assert!(most <= 1.0 && most > 0.9, "{most}");
    }
}
