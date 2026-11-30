//! Buss Colors, Airwindows' console colours by dynamic convolution (BussColors4), ported from
//! Surge's copy (libs/airwindows/src/BussColors4.h, BussColors4.cpp, BussColors4Proc.cpp; MIT,
//! Chris Johnson).
//!
//! Each of eight colours is a short impulse of a real console's buss, 33 taps, whose taps move
//! with the level: a sag, the recent average level, adds its own small share to each tap, so that
//! the colour changes as the console is driven. Around the convolution, a sine saturates the sound
//! on the way in and a cosine softens it on the way out.
//!
//! ```text
//! x = x gain 10^((36 B - 18) / 14)                   the colour's own gain, and the input gain
//! slowdyn = 0.999 slowdyn + |x|, at most 1.5
//! x = sin(|x|) with its sign (1 past pi / 2)
//! control = the mean of |x| over offset samples (the colour's, times the rate's share of
//!     44.1 kHz), less 0.000001; sag = control / offset (2.5 + slowdyn)
//! x += sum over taps k of x[n - c(k)] (a_k + b_k sag), with signs as each colour has them
//! x -= (1 - cos|x|) with its sign
//! x = x outgain 10^((36 C - 18 + 3.3) / 14), then mix D
//! ```
//!
//! At rates past 44.1 kHz the taps are spread by the rate's share of 44.1 kHz (up to 4.5), so the
//! impulse lasts as long in time.
//!
//! The colour is a choice of eight: dark (Focusrite), rock (SSL), lush (Neve), vibe (Elation),
//! holo (Precision 8), punch (API), steel (Calibre), and tube (Manley). The input and makeup gains
//! are in dB as the plugin shows them, from -18 to 18: `B = (dB + 18) / 36` (C the same). The
//! plugin turns its dB into gain over 14 where 20 would be true decibels, so its 18 dB is a gain
//! of 10^(18/14), about 25.7 true dB; the port keeps the plugin's dB. The mix is from 0 to 1.
//!
//! Where it differs from the plugin: its arrays are cleared whole, where the plugin's constructor
//! leaves the last element of each unset (which the plugin never reads at these rates). It has
//! no dither, as the plugin has none.
//!
//! Tested here (fully dry it is the sound, a quiet click comes back as the colour's impulse, and
//! the colours differ) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::common;
use super::{Effect, Info, Parameter, Unit};

const COLORS: &[&str] = &["dark", "rock", "lush", "vibe", "holo", "punch", "steel", "tube"];

pub const INFO: Info = Info {
    key: "buss colors",
    name: "Buss Colors",
    title: "Buss Colors",
    category: "airwindows/saturation",
    order: 285,
    about: "Airwindows' Buss Colors, ported directly from Surge XT. It's the sound of the busses of eight real mixing consoles. Each is a short impulse that shifts as the console is driven harder, with a gentle saturation around it. It gives a mix the tone and glue of a mixing desk: dark, rock, lush, vibe, holo, punch, steel, or tube.",
    parameters: &[
        Parameter::choice(
            "color",
            0,
            COLORS,
            "Which console: dark (Focusrite), rock (SSL), lush (Neve), vibe (Elation), holo (Precision 8), punch (API), steel (Calibre), or tube (Manley).",
        ),
        Parameter {
            name: "input gain",
            rest: 0.5,
            unit: Unit::Natural {
                unit: "dB",
                lowest: -18.0,
                highest: 18.0,
                to_plain: |db| (db + 18.0) / 36.0,
                from_plain: |b| b * 36.0 - 18.0,
            },
            about: "How hard the console is driven, in the plugin's dB, from -18 to 18.",
        },
        Parameter {
            name: "makeup gain",
            rest: 0.5,
            unit: Unit::Natural {
                unit: "dB",
                lowest: -18.0,
                highest: 18.0,
                to_plain: |db| (db + 18.0) / 36.0,
                from_plain: |c| c * 36.0 - 18.0,
            },
            about: "The level after the console, in the plugin's dB, from -18 to 18.",
        },
        Parameter::plain("mix", 1.0, "How much of the console sound is in the output, from 0 (dry) to 1."),
    ],
    flush_denormals: false,
    make: |rate| Box::new(BussColors::new(rate)),
    memory: |_| size_of::<BussColors>(),
};

/// The plugin's state, in its names.
pub struct BussColors {
    sample_rate: f64,
    a: f32,
    b: f32,
    c_param: f32,
    d: f32,
    b_l: [f64; 175],
    b_r: [f64; 175],
    d_l: [f64; 100],
    d_r: [f64; 100],
    c: [i32; 35],
    g: [f64; 9],
    outg: [f64; 9],
    control_l: f64,
    control_r: f64,
    slowdyn_l: f64,
    slowdyn_r: f64,
    gcount: i32,
    // What `begin` works out for the loop.
    max_convolution_buffer_size: i32,
    console: i32,
    offset_a: i32,
    gain: f64,
    outgain: f64,
    wet: f64,
    dry: f64,
}

impl BussColors {
    pub fn new(sample_rate: f64) -> Self {
        let mut c = [0; 35];
        for (count, tap) in c.iter_mut().enumerate().take(34) {
            *tap = count as i32;
        }
        let mut g = [0.0; 9];
        let mut outg = [0.0; 9];
        for (k, (input, output)) in
            [(-5.2, -0.3), (-6.2, 0.5), (-2.9, -0.7), (-1.1, -0.6), (-5.1, -0.2), (-3.6, 0.3), (-2.3, 0.1), (-2.9, 0.9)]
                .into_iter()
                .enumerate()
        {
            g[k + 1] = libm::pow(10.0, input / 14.0);
            outg[k + 1] = libm::pow(10.0, output / 14.0);
        }
        Self {
            sample_rate,
            a: 0.0,
            b: 0.5,
            c_param: 0.5,
            d: 1.0,
            b_l: [0.0; 175],
            b_r: [0.0; 175],
            d_l: [0.0; 100],
            d_r: [0.0; 100],
            c,
            g,
            outg,
            control_l: 0.0,
            control_r: 0.0,
            slowdyn_l: 0.0,
            slowdyn_r: 0.0,
            gcount: 0,
            max_convolution_buffer_size: 34,
            console: 1,
            offset_a: 3,
            gain: 0.436,
            outgain: 1.0,
            wet: 1.0,
            dry: 0.0,
        }
    }
}

/// The saturation on the way in, and the slow level it drives, in one channel.
#[inline(always)]
fn saturate(x: f64, slowdyn: &mut f64) -> (f64, f64) {
    let mut bridgerectifier = x.abs();
    *slowdyn *= 0.999;
    *slowdyn += bridgerectifier;
    if *slowdyn > 1.5 {
        *slowdyn = 1.5;
    }
    let dynamicconv = 2.5 + *slowdyn;
    if bridgerectifier > 1.57079633 {
        bridgerectifier = 1.0;
    } else {
        bridgerectifier = libm::sin(bridgerectifier);
    }
    (if x > 0.0 { bridgerectifier } else { -bridgerectifier }, dynamicconv)
}

/// The sag in one channel: `d[gcount]` written with `level`, the running mean moved.
#[inline(always)]
fn sag(d: &mut [f64; 100], control: &mut f64, gcount: i32, offset_a: i32, level: f64, dynamicconv: f64) -> f64 {
    let at = gcount as usize;
    d[at] = level;
    d[at + 44] = level;
    let offset = f64::from(offset_a);
    *control += d[at] / offset;
    *control -= d[at + offset_a as usize] / offset;
    *control -= 0.000001;
    if *control < 0.0 {
        *control = 0.0;
    }
    if *control > 100.0 {
        *control = 100.0;
    }
    (*control / offset) * dynamicconv
}

/// The console's convolution over `b`, its newest sample `b[0]`, on `x`.
#[inline(always)]
fn convolve(x: f64, b: &[f64; 175], c: &[i32; 35], taps: &[(bool, f64, bool, f64); 33], applyconv: f64) -> f64 {
    let mut x = x;
    for (k, &(add, coefficient, more, share)) in taps.iter().enumerate() {
        let weight = if more { coefficient + (share * applyconv) } else { coefficient - (share * applyconv) };
        let term = b[c[k + 1] as usize] * weight;
        if add {
            x += term;
        } else {
            x -= term;
        }
    }
    x
}

/// The softening on the way out.
#[inline(always)]
fn soften(mut x: f64) -> f64 {
    let mut bridgerectifier = x.abs();
    bridgerectifier = 1.0 - libm::cos(bridgerectifier);
    if x > 0.0 {
        x -= bridgerectifier;
    } else {
        x += bridgerectifier;
    }
    x
}

impl Effect for BussColors {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c_param = value,
            3 => self.d = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let mut overallscale = common::overallscale(self.sample_rate);
        if overallscale < 1.0 {
            overallscale = 1.0;
        }
        if overallscale > 4.5 {
            overallscale = 4.5;
        }
        self.max_convolution_buffer_size = (34.0 * overallscale) as i32;
        for (count, tap) in self.c.iter_mut().enumerate().take(34) {
            *tap = (count as f64 * overallscale) as i32;
        }
        self.console = (f64::from(self.a) * 7.999) as i32 + 1;
        let (mut offset_a, mut gain, mut outgain) = (3, 0.436, 1.0);
        if (1..=8).contains(&self.console) {
            let k = self.console as usize;
            offset_a = [4, 3, 5, 8, 5, 7, 7, 6][k - 1];
            gain = self.g[k];
            outgain = self.outg[k];
        }
        offset_a = (f64::from(offset_a) * overallscale) as i32;
        if offset_a < 3 {
            offset_a = 3;
        }
        self.offset_a = offset_a;
        gain *= libm::pow(10.0, ((f64::from(self.b) * 36.0) - 18.0) / 14.0);
        outgain *= libm::pow(10.0, (((f64::from(self.c_param) * 36.0) - 18.0) + 3.3) / 14.0);
        self.gain = gain;
        self.outgain = outgain;
        self.wet = f64::from(self.d);
        self.dry = 1.0 - self.wet;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        let dry_l = input_l;
        let dry_r = input_r;
        if self.gain != 1.0 {
            input_l *= self.gain;
            input_r *= self.gain;
        }
        let (saturated_l, dynamicconv_l) = saturate(input_l, &mut self.slowdyn_l);
        let (saturated_r, dynamicconv_r) = saturate(input_r, &mut self.slowdyn_r);
        input_l = saturated_l;
        input_r = saturated_r;

        if self.gcount < 0 || self.gcount > 44 {
            self.gcount = 44;
        }
        let applyconv_l =
            sag(&mut self.d_l, &mut self.control_l, self.gcount, self.offset_a, input_l.abs(), dynamicconv_l);
        let applyconv_r =
            sag(&mut self.d_r, &mut self.control_r, self.gcount, self.offset_a, input_r.abs(), dynamicconv_r);
        self.gcount -= 1;

        let most = self.max_convolution_buffer_size as usize;
        self.b_l.copy_within(0..most, 1);
        self.b_l[0] = input_l;
        self.b_r.copy_within(0..most, 1);
        self.b_r[0] = input_r;

        if (1..=8).contains(&self.console) {
            let taps = &CONVOLUTIONS[self.console as usize - 1];
            input_l = convolve(input_l, &self.b_l, &self.c, taps, applyconv_l);
            input_r = convolve(input_r, &self.b_r, &self.c, taps, applyconv_r);
        }

        input_l = soften(input_l);
        input_r = soften(input_r);

        if self.outgain != 1.0 {
            input_l *= self.outgain;
            input_r *= self.outgain;
        }
        if self.wet != 1.0 {
            input_l = (input_l * self.wet) + (dry_l * self.dry);
            input_r = (input_r * self.wet) + (dry_r * self.dry);
        }
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b, c, d) = (self.a, self.b, self.c_param, self.d);
        *self = Self::new(self.sample_rate);
        (self.a, self.b, self.c_param, self.d) = (a, b, c, d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut BussColors, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn fully_dry_it_is_the_sound() {
        let mut effect = BussColors::new(48_000.0);
        effect.set(3, 0.0);
        let input = |t: usize| libm::sinf(t as f32 * 0.03) * 0.7;
        for (t, s) in run(&mut effect, input, 4800).iter().enumerate() {
            assert_eq!(s[0], input(t));
        }
    }

    #[test]
    fn a_quiet_click_comes_back_as_the_colours_impulse() {
        let fresh = BussColors::new(44_100.0);
        for colour in 0..8 {
            let mut effect = BussColors::new(44_100.0);
            effect.set(0, Parameter::choice_value(COLORS, colour));
            let x = 1e-4f32;
            let out = run(&mut effect, |t| if t == 0 { x } else { 0.0 }, 40);
            // So quiet that the saturations and the sag hardly touch it: the click itself comes
            // through at the gains, and a sample later its first tap, by the colour's coefficient.
            let gain = fresh.g[colour + 1] * fresh.outg[colour + 1] * libm::pow(10.0, 3.3 / 14.0);
            let (add, coefficient, _, _) = CONVOLUTIONS[colour][0];
            let expected = f64::from(x) * gain * coefficient * if add { 1.0 } else { -1.0 };
            let got = f64::from(out[1][0]);
            assert!(((got - expected) / expected).abs() < 1e-3, "{colour} {got} {expected}");
            assert!(((f64::from(out[0][0]) / (f64::from(x) * gain)) - 1.0).abs() < 1e-3, "{colour}");
        }
    }

    #[test]
    fn the_colours_differ() {
        let input = |t: usize| libm::sinf(t as f32 * 0.02) * 0.5;
        let outs: Vec<Vec<[f32; 2]>> = (0..8)
            .map(|colour| {
                let mut effect = BussColors::new(48_000.0);
                effect.set(0, Parameter::choice_value(COLORS, colour));
                run(&mut effect, input, 2000)
            })
            .collect();
        for i in 0..8 {
            for j in i + 1..8 {
                assert_ne!(outs[i], outs[j], "{i} {j}");
            }
        }
    }
}

/// Each console's convolution, as the plugin writes it: for taps 1 to 33, whether the tap is added
/// (or taken away), its coefficient, whether the sag's share is added to it (or taken away), and
/// the sag's share.
#[rustfmt::skip]
const CONVOLUTIONS: [[(bool, f64, bool, f64); 33]; 8] = [
    [
        (true, 0.61283288942201319, true, 0.00024011410669522),
        (false, 0.24036380659761222, false, 0.00020789518206241),
        (true, 0.09104669761717916, true, 0.00012829642741548),
        (false, 0.02378290768554025, false, 0.00017673646470440),
        (false, 0.02832818490275965, false, 0.00013536187747384),
        (true, 0.03268797679215937, true, 0.00015035126653359),
        (false, 0.04024464202655586, false, 0.00015034923056735),
        (true, 0.01864890074318696, true, 0.00014513281680642),
        (false, 0.01632731954100322, false, 0.00015509089075614),
        (false, 0.00318907090555589, false, 0.00014784812076550),
        (false, 0.00208573465221869, false, 0.00015350520779465),
        (false, 0.00907033901519614, false, 0.00015442964157250),
        (false, 0.00199458794148013, false, 0.00015595640046297),
        (false, 0.00705979153201755, false, 0.00015730069418051),
        (false, 0.00429488975412722, false, 0.00015743697943505),
        (false, 0.00497724878704936, false, 0.00016014760011861),
        (false, 0.00506059305562353, false, 0.00016194824072466),
        (false, 0.00483432223285621, false, 0.00016329050124225),
        (false, 0.00495100420886005, false, 0.00016297509798749),
        (false, 0.00489319520555115, false, 0.00016472839684661),
        (false, 0.00489177657970308, false, 0.00016791875866630),
        (false, 0.00487900894707044, false, 0.00016755993898534),
        (false, 0.00486234009335561, false, 0.00016968157345446),
        (false, 0.00485737490288736, false, 0.00017180713324431),
        (false, 0.00484106070563455, false, 0.00017251073661092),
        (false, 0.00483219429408410, false, 0.00017321683790891),
        (false, 0.00482013597437550, false, 0.00017392186866488),
        (false, 0.00480949628051497, false, 0.00017569098775602),
        (false, 0.00479992055604049, false, 0.00017746046369449),
        (false, 0.00478750757986987, false, 0.00017745630047554),
        (false, 0.00477828651185740, false, 0.00017958043287604),
        (false, 0.00476906544384494, false, 0.00018170456527653),
        (false, 0.00475700712413634, false, 0.00018099144598088),
    ],
    [
        (true, 0.67887916185274055, true, 0.00068787552301086),
        (false, 0.25671050678827934, true, 0.00017691749454490),
        (true, 0.15135839896615280, true, 0.00007481480365043),
        (false, 0.11813512969090802, true, 0.00005191138121359),
        (true, 0.08329104347166429, true, 0.00001871054659794),
        (false, 0.07663817456103936, true, 0.00002751359071705),
        (true, 0.05477586152148759, true, 0.00000744843212679),
        (false, 0.05547314737187786, true, 0.00001025289931145),
        (true, 0.03822948356540711, false, 0.00000249791561457),
        (false, 0.04199383340841713, false, 0.00000067328840674),
        (true, 0.02695796542339694, false, 0.00000796704606548),
        (false, 0.03228715059431878, false, 0.00000579711816722),
        (true, 0.01846929689819187, false, 0.00000984017804950),
        (false, 0.02528050435045951, false, 0.00000701189792484),
        (true, 0.01207844846859765, false, 0.00001522630289356),
        (false, 0.01894464378378515, false, 0.00001205456372080),
        (true, 0.00667804407593324, false, 0.00001343604283817),
        (false, 0.01408418045473130, false, 0.00001246443581504),
        (true, 0.00228696509481569, false, 0.00001506764046927),
        (false, 0.01006277891348454, false, 0.00000970723079112),
        (false, 0.00132368373546377, true, 0.00001188847238761),
        (false, 0.00676615715578373, false, 0.00001209129844861),
        (false, 0.00426288438418556, true, 0.00001286836943559),
        (false, 0.00408897698639688, false, 0.00001102542567911),
        (false, 0.00662040619382751, true, 0.00001206328529063),
        (false, 0.00196101294183599, false, 0.00000950703614981),
        (false, 0.00845620581010342, true, 0.00001279970295678),
        (false, 0.00032595215043616, false, 0.00000920518241371),
        (false, 0.00982957737435458, true, 0.00001177745362317),
        (true, 0.00086920573760513, true, 0.00000913758382404),
        (false, 0.01079020871452061, true, 0.00000900750153697),
        (true, 0.00167613606334460, true, 0.00000732769151038),
        (false, 0.01138050011044332, true, 0.00000946908207442),
    ],
    [
        (true, 0.20641602693167951, false, 0.00078952185394898),
        (false, 0.07601816702459827, true, 0.00022786334179951),
        (true, 0.03929765560019285, false, 0.00054517993246352),
        (true, 0.00298333157711103, false, 0.00033083756545638),
        (false, 0.00724006282304610, true, 0.00045483683460812),
        (true, 0.03073108963506036, false, 0.00038190060537423),
        (false, 0.02332434692533051, true, 0.00040347288688932),
        (true, 0.03792606869061214, false, 0.00039673687335892),
        (false, 0.02437059376675688, true, 0.00037221210539535),
        (true, 0.03416764311979521, false, 0.00040314850796953),
        (false, 0.01761669868102127, true, 0.00035989484330131),
        (true, 0.02538237753523052, false, 0.00040149119125394),
        (false, 0.00770737340728377, true, 0.00035462118723555),
        (true, 0.01580706228482803, false, 0.00037563141307594),
        (true, 0.00055119240005586, false, 0.00035409299268971),
        (true, 0.00818552143438768, false, 0.00036507661042180),
        (true, 0.00661842703548304, false, 0.00034550528559056),
        (true, 0.00362447476272098, false, 0.00035553012761240),
        (true, 0.00957098027225745, false, 0.00034091691045338),
        (true, 0.00193621774016660, false, 0.00034554529131668),
        (true, 0.01005433027357935, false, 0.00033878223153845),
        (true, 0.00221712428802004, false, 0.00033481410137711),
        (true, 0.00911255639207995, false, 0.00033263425232666),
        (true, 0.00339667169034909, false, 0.00032634428038430),
        (true, 0.00774096948249924, false, 0.00032599868802996),
        (true, 0.00463907626773794, false, 0.00032131993173361),
        (true, 0.00658222997260378, false, 0.00032014977430211),
        (true, 0.00550347079924993, false, 0.00031557153256653),
        (true, 0.00588754981375325, false, 0.00032041307242303),
        (true, 0.00590293898419892, false, 0.00030457857428714),
        (true, 0.00558952010441800, false, 0.00030448053548086),
        (true, 0.00598183557634295, false, 0.00030715064323181),
        (true, 0.00555223929714115, false, 0.00030319367948553),
    ],
    [
        (false, 0.25867935358656502, false, 0.00045755657070112),
        (true, 0.11509367290253694, false, 0.00017494270657228),
        (false, 0.06709853575891785, false, 0.00058913102597723),
        (true, 0.01871006356851681, false, 0.00003387358004645),
        (false, 0.00794797957360465, false, 0.00044224784691203),
        (false, 0.01956921817394220, false, 0.00006718936750076),
        (true, 0.01682120257195205, true, 0.00032857446292230),
        (false, 0.03401069039824205, false, 0.00013634182872897),
        (true, 0.02369950268232634, true, 0.00023112685751657),
        (false, 0.03477071178117132, false, 0.00018029792231600),
        (true, 0.02024369717958201, true, 0.00017337813374202),
        (false, 0.02819087729102172, false, 0.00021438538665420),
        (true, 0.01147946743141303, true, 0.00014424066034649),
        (false, 0.01894777011468867, false, 0.00021549146262408),
        (true, 0.00301370330346873, true, 0.00013527460148394),
        (false, 0.01067147835815486, false, 0.00020960689910868),
        (false, 0.00402715397506384, false, 0.00014421582712470),
        (false, 0.00502221703392005, false, 0.00019805767015024),
        (false, 0.00808788533308497, false, 0.00016095444141931),
        (false, 0.00232696588842683, false, 0.00018384470981829),
        (false, 0.00943950821324531, false, 0.00017098987347593),
        (false, 0.00193709517200834, false, 0.00018151995939591),
        (false, 0.00899713952612659, false, 0.00017385835059948),
        (false, 0.00280584331659089, false, 0.00017742164162470),
        (false, 0.00780381001954970, false, 0.00018002500755708),
        (false, 0.00400370310490333, false, 0.00017471691087957),
        (false, 0.00661527728186928, false, 0.00018137323370347),
        (false, 0.00496545526864518, false, 0.00017681872601767),
        (false, 0.00580728820997532, false, 0.00018186220389790),
        (false, 0.00549309984725666, false, 0.00017722985399075),
        (false, 0.00542194777529239, false, 0.00018486900185338),
        (false, 0.00565992080998939, false, 0.00018005824393118),
        (false, 0.00532121562846656, false, 0.00018643189636216),
    ],
    [
        (true, 0.59188440274551890, false, 0.00008361469668405),
        (false, 0.24439750948076133, true, 0.00002651678396848),
        (true, 0.14109876103205621, false, 0.00000840487181372),
        (false, 0.10053507128157971, true, 0.00001768100964598),
        (true, 0.05859287880626238, false, 0.00000361398065989),
        (false, 0.04337406889823660, true, 0.00000735941182117),
        (true, 0.01589900680531097, true, 0.00000207347387987),
        (false, 0.01087234854973281, true, 0.00000732123412029),
        (false, 0.00845782429679176, false, 0.00000133058605071),
        (true, 0.00662278586618295, false, 0.00000424594730611),
        (false, 0.02000592193760155, true, 0.00000632896879068),
        (true, 0.01321157777167565, false, 0.00001421171592570),
        (false, 0.02249955362988238, true, 0.00000163937127317),
        (true, 0.01196492077581504, false, 0.00000535385220676),
        (false, 0.01905917427000097, true, 0.00000121672882030),
        (true, 0.00761909482108073, false, 0.00000326242895115),
        (false, 0.01362744780256239, true, 0.00000359274216003),
        (true, 0.00200183122683721, false, 0.00000089207452791),
        (false, 0.00833042637239315, true, 0.00000946767677294),
        (false, 0.00258481175207224, false, 0.00000087429351464),
        (false, 0.00459744479712244, false, 0.00000049519758701),
        (false, 0.00534277030993820, true, 0.00000397547847155),
        (false, 0.00272332919605675, true, 0.00000040077229097),
        (false, 0.00637243782359372, false, 0.00000139419072176),
        (false, 0.00233001590327504, true, 0.00000420129915747),
        (false, 0.00623296727793041, true, 0.00000019010664856),
        (false, 0.00276177096376805, true, 0.00000580301901385),
        (false, 0.00559184754866264, true, 0.00000080597287792),
        (false, 0.00343180144395919, false, 0.00000243701142085),
        (false, 0.00493325428861701, true, 0.00000300985740900),
        (false, 0.00396140827680823, false, 0.00000051459681789),
        (false, 0.00448497879902493, true, 0.00000744412841743),
        (false, 0.00425146888772076, false, 0.00000082346016542),
    ],
    [
        (true, 0.09299870608542582, false, 0.00009582362368873),
        (false, 0.11947847710741009, false, 0.00004500891602770),
        (true, 0.09071606264761795, true, 0.00005639498984741),
        (false, 0.08561982770836980, false, 0.00004964855606916),
        (true, 0.06440549220820363, true, 0.00002428052139507),
        (false, 0.05987991812840746, true, 0.00000101867082290),
        (true, 0.03980233135839382, true, 0.00003312430049041),
        (false, 0.03648402630896925, false, 0.00002116186381142),
        (true, 0.01826860869525248, true, 0.00003115110025396),
        (false, 0.01723968622495364, false, 0.00002450634121718),
        (true, 0.00187588812316724, true, 0.00002838206198968),
        (false, 0.00381796423957237, false, 0.00003155815499462),
        (false, 0.00852092214496733, false, 0.00001702651162392),
        (true, 0.00315560292270588, true, 0.00002547861676047),
        (false, 0.01258630914496868, false, 0.00004555319243213),
        (true, 0.00536435648963575, true, 0.00001812393657101),
        (false, 0.01272975658159178, false, 0.00004103775306121),
        (true, 0.00403818975172755, true, 0.00003764615492871),
        (false, 0.01042617366897483, false, 0.00003605210426041),
        (true, 0.00126599583390057, true, 0.00004305458668852),
        (false, 0.00747876207688339, false, 0.00003731207018977),
        (false, 0.00149873689175324, false, 0.00005086601800791),
        (false, 0.00503221309488033, false, 0.00003636086782783),
        (false, 0.00342998224655821, false, 0.00004103091180506),
        (false, 0.00355585977903117, false, 0.00003698982145400),
        (false, 0.00437201792934817, false, 0.00002720235666939),
        (false, 0.00299217874451556, false, 0.00004446954727956),
        (false, 0.00457924652487249, false, 0.00003859065778860),
        (false, 0.00298182934892027, false, 0.00002064710931733),
        (false, 0.00438838441540584, false, 0.00005223008424866),
        (false, 0.00323984218794705, false, 0.00003397987535887),
        (false, 0.00407693981307314, false, 0.00003935772436894),
        (false, 0.00350435348467321, false, 0.00005525463935338),
    ],
    [
        (false, 0.23505923670562212, false, 0.00028312859289245),
        (true, 0.08188436704577637, false, 0.00008817721351341),
        (false, 0.05075798481700617, false, 0.00018817166632483),
        (false, 0.00455811821873093, true, 0.00001922902995296),
        (false, 0.00027610521433660, false, 0.00013252525469291),
        (false, 0.03529246280346626, false, 0.00002772989223299),
        (true, 0.01784111585586136, true, 0.00010230276997291),
        (false, 0.04394950700298298, false, 0.00005910607126944),
        (true, 0.01990770780547606, true, 0.00007640328340556),
        (false, 0.04073629569741782, false, 0.00007712327117090),
        (true, 0.01349648572795252, true, 0.00005959130575917),
        (false, 0.03191590248003717, false, 0.00008418000575151),
        (true, 0.00348795527924766, true, 0.00005489156318238),
        (false, 0.02198496281481767, false, 0.00008471601187581),
        (false, 0.00504771152505089, false, 0.00005525060587917),
        (false, 0.01391075698598491, false, 0.00007929630732607),
        (false, 0.01142762504081717, false, 0.00005967036737742),
        (false, 0.00893541815021255, false, 0.00007535697758141),
        (false, 0.01459704973464936, false, 0.00005969199602841),
        (false, 0.00694755135226282, false, 0.00006930127097865),
        (false, 0.01516695630808575, false, 0.00006365800069826),
        (false, 0.00705917318113651, false, 0.00006497209096539),
        (false, 0.01420501209177591, false, 0.00006555654576113),
        (false, 0.00815905656808701, false, 0.00006105622534761),
        (false, 0.01274326525552961, false, 0.00006542652857017),
        (false, 0.00937146927845488, false, 0.00006051267868722),
        (false, 0.01146573981165209, false, 0.00006381511607749),
        (false, 0.01021294359409007, false, 0.00005930397856398),
        (false, 0.01065217095323532, false, 0.00006371505438319),
        (false, 0.01058751196699751, false, 0.00006042857480233),
        (false, 0.01026557827762401, false, 0.00006007776163871),
        (false, 0.01060929183604604, false, 0.00006114703012726),
        (false, 0.01014533525058528, false, 0.00005963567932887),
    ],
    [
        (false, 0.20641602693167951, false, 0.00078952185394898),
        (true, 0.07601816702459827, true, 0.00022786334179951),
        (false, 0.03929765560019285, false, 0.00054517993246352),
        (false, 0.00298333157711103, false, 0.00033083756545638),
        (true, 0.00724006282304610, true, 0.00045483683460812),
        (false, 0.03073108963506036, false, 0.00038190060537423),
        (true, 0.02332434692533051, true, 0.00040347288688932),
        (false, 0.03792606869061214, false, 0.00039673687335892),
        (true, 0.02437059376675688, true, 0.00037221210539535),
        (false, 0.03416764311979521, false, 0.00040314850796953),
        (true, 0.01761669868102127, true, 0.00035989484330131),
        (false, 0.02538237753523052, false, 0.00040149119125394),
        (true, 0.00770737340728377, true, 0.00035462118723555),
        (false, 0.01580706228482803, false, 0.00037563141307594),
        (false, 0.00055119240005586, false, 0.00035409299268971),
        (false, 0.00818552143438768, false, 0.00036507661042180),
        (false, 0.00661842703548304, false, 0.00034550528559056),
        (false, 0.00362447476272098, false, 0.00035553012761240),
        (false, 0.00957098027225745, false, 0.00034091691045338),
        (false, 0.00193621774016660, false, 0.00034554529131668),
        (false, 0.01005433027357935, false, 0.00033878223153845),
        (false, 0.00221712428802004, false, 0.00033481410137711),
        (false, 0.00911255639207995, false, 0.00033263425232666),
        (false, 0.00339667169034909, false, 0.00032634428038430),
        (false, 0.00774096948249924, false, 0.00032599868802996),
        (false, 0.00463907626773794, false, 0.00032131993173361),
        (false, 0.00658222997260378, false, 0.00032014977430211),
        (false, 0.00550347079924993, false, 0.00031557153256653),
        (false, 0.00588754981375325, false, 0.00032041307242303),
        (false, 0.00590293898419892, false, 0.00030457857428714),
        (false, 0.00558952010441800, false, 0.00030448053548086),
        (false, 0.00598183557634295, false, 0.00030715064323181),
        (false, 0.00555223929714115, false, 0.00030319367948553),
    ],
];
