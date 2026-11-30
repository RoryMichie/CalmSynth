//! Dub Sub, Airwindows' bass and sub-octave generator for each channel, ported from Surge's copy
//! (libs/airwindows/src/DubSub.h, DubSub.cpp, DubSubProc.cpp; MIT, Chris Johnson).
//!
//! The sound is split at a crossover (three one-pole low passes, alternate samples through two
//! sets): above it, the treble is ground through a soft clip as hard as treble grind says and
//! given back at grind output; below it, the bass goes through 22 one-pole high passes in a row
//! and drives a resonant "head bump", a one-pole whose feedback is cubic so that it saturates as
//! it rings, three of them taken in turn and blended a little at random. That bump, high-passed
//! again, is the bass voice; full-wave rectified and given the sign of a flip-flop that changes at
//! every other upward zero crossing of the bass, it drives a second bump an octave below, the sub
//! voice:
//!
//! ```text
//! bump += x gain                                  gain = drive / 10
//! bump -= bump^3 freq                             freq = (voicing / 10 + 0.0001) / overallscale
//! bump = (1 - r) bump + r/2 (the other two)       r random, 0 to 0.111
//! bump -= clamp sign(bump)                        clamp grows as the input falls silent
//! out = treble (2 grind output - 1) + (bass + last bass) (2 bass output - 1)
//!                                   + (sub + last sub) (2 sub output - 1)
//! ```
//!
//! The grind, bass, and sub outputs are -1 to 1 (the plugin shows them as -100 to 100%): at 0.5
//! a voice is silent, and below it inverted. All its parameters are the plugin's 0 to 1.
//!
//! Its randomness is C's `rand()`, which the plugin calls four times a sample (the blend of each
//! channel's bumps, and each channel's dither); a port draws them from a generator of its own,
//! Microsoft's `rand()` as it begins unseeded ([`Rand`]). Surge seeds `rand()` from the clock
//! (`srand(time)`) and shares it with everything else that calls it, so no port can follow it
//! sample for sample; it was checked against Surge by its spectrograms and level. Its low hiss,
//! the plugin's `noisesource`, is a static counter shared by every Dub Sub in a process; here each
//! has its own.
//!
//! Tested here (fully dry it is the sound, a low tone brings out its bass and sub, and the
//! generator is Microsoft's) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::common;
use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "dub sub",
    name: "Dub Sub",
    title: "Dub Sub",
    category: "airwindows/filter",
    order: 422,
    about: "Airwindows' Dub Sub, ported directly from Surge XT. It's a bass synthesiser driven by the sound. It splits the sound into a ground-up treble, a resonant, saturating bass bump, and a sub-octave an octave below that. Each has its own level, and each channel is processed separately. Use it for deep, heavy dub and electronic low end from a bass line or a kick.",
    parameters: &[
        Parameter::plain(
            "treble grind",
            0.75,
            "How hard the treble above the crossover is driven into its clip, from 0 to 1.",
        ),
        Parameter::plain(
            "grind output",
            0.5,
            "The level of the treble, from 0 (full level, inverted) through 0.5 (silent) to 1 (full level).",
        ),
        Parameter::plain("crossover", 0.5, "Where the treble and bass split, from 0 (low) to 1 (higher)."),
        Parameter::plain("bass drive", 0.5, "How hard the bass drives its resonant bump, from 0 to 1."),
        Parameter::plain("bass voicing", 0.5, "The pitch the bass bump resonates at, from 0 (lowest) to 1 (highest)."),
        Parameter::plain(
            "bass output",
            0.5,
            "The level of the bass voice, from 0 (full level, inverted) through 0.5 (silent) to 1 (full level).",
        ),
        Parameter::plain("sub drive", 0.25, "How hard the sub-octave drives its bump, from 0 to 1."),
        Parameter::plain("sub voicing", 0.25, "The pitch the sub bump resonates at, from 0 (lowest) to 1 (highest)."),
        Parameter::plain(
            "sub output",
            0.75,
            "The level of the sub-octave voice, from 0 (full level, inverted) through 0.5 (silent) to 1 (full level).",
        ),
        Parameter::plain("mix", 0.5, "How much of the effect is in the output, from 0 (dry) to 1 (only the effect)."),
    ],
    flush_denormals: false,
    make: |rate| Box::new(DubSub::new(rate)),
    memory: |_| size_of::<DubSub>(),
};

/// Microsoft's C `rand()`, as it begins unseeded: `state = state * 214013 + 2531011`, giving
/// bits 16 to 30. What the Dub plugins draw their randomness from, here each its own.
#[derive(Clone, Copy, Debug)]
pub struct Rand(u32);

impl Rand {
    /// `RAND_MAX`.
    pub const MAX: i32 = 32767;

    pub const fn new() -> Self {
        Self(1)
    }

    #[inline(always)]
    pub fn next(&mut self) -> i32 {
        self.0 = self.0.wrapping_mul(214013).wrapping_add(2531011);
        ((self.0 >> 16) & 0x7fff) as i32
    }
}

impl Default for Rand {
    fn default() -> Self {
        Self::new()
    }
}

/// The plugin's `noisesource` hiss, one step: a counter squared down through moduli to a residue
/// of 0 to 16, times 1e-16, added to the sample and taken off again where the sample is silence.
/// The squares overflow C's int, and wrap as they do on the plugin's machines.
#[inline(always)]
pub fn hiss(noisesource: &mut i32, mut x: f64) -> f64 {
    *noisesource %= 1700021;
    *noisesource += 1;
    let mut residue = noisesource.wrapping_mul(*noisesource);
    residue %= 170003;
    residue = residue.wrapping_mul(residue);
    residue %= 17011;
    residue = residue.wrapping_mul(residue);
    residue %= 1709;
    residue = residue.wrapping_mul(residue);
    residue %= 173;
    residue = residue.wrapping_mul(residue);
    residue %= 17;
    let mut applyresidue = f64::from(residue);
    applyresidue *= 0.00000001;
    applyresidue *= 0.00000001;
    x += applyresidue;
    if x < 1.2e-38 && -x < 1.2e-38 {
        x -= applyresidue;
    }
    x
}

/// The crossover: three one-poles (the plugin's `iirDriveSample`s `which`), each taken off in
/// turn, giving the treble left and the bass taken, `ataLowpass`.
#[inline(always)]
pub fn crossover(drive: &mut [f64; 6], which: [usize; 3], iir_amount: f64, mut x: f64) -> (f64, f64) {
    let temp = x;
    for n in which {
        drive[n] = (drive[n] * (1.0 - iir_amount)) + (x * iir_amount);
        x -= drive[n];
    }
    (x, temp - x)
}

/// The treble's grind: clipped to 1, then through the soft clip as many times as `driveone`
/// holds `glitch`, and once more for what is left.
#[inline(always)]
pub fn grind(mut x: f64, driveone: f64) -> f64 {
    let glitch = 0.60;
    x = x.clamp(-1.0, 1.0);
    let mut out = driveone;
    while out > glitch {
        out -= glitch;
        x -= x * (x.abs() * glitch) * (x.abs() * glitch);
        x *= 1.0 + glitch;
    }
    x -= x * (x.abs() * out) * (x.abs() * out);
    x *= 1.0 + out;
    x
}

/// The flip-flop of the sub-octave, changed at every other upward zero crossing.
#[inline(always)]
pub fn sub_octave(ata: f64, was_negative: &mut bool, sub_octave: &mut bool) {
    if ata > 0.0 {
        if *was_negative {
            *sub_octave = !*sub_octave;
        }
        *was_negative = false;
    } else {
        *was_negative = true;
    }
}

/// What a bump's turn needs, the same for every one in a sample.
#[derive(Clone, Copy)]
pub struct Turn {
    /// `bflip`, which of the three (1 to 3).
    pub bflip: usize,
    pub randy: f64,
    pub invrandy: f64,
    pub clamp: f64,
}

/// One of a bump's three, the turn's, driven by `x` and blended with the other two.
#[inline(always)]
pub fn bump(iir: &mut [f64; 3], turn: Turn, x: f64, gain: f64, freq: f64) -> f64 {
    let n = turn.bflip - 1;
    iir[n] += x * gain;
    iir[n] -= iir[n] * iir[n] * iir[n] * freq;
    let w = |m: usize| if m == n { turn.invrandy } else { turn.randy };
    iir[n] = (w(0) * iir[0]) + (w(1) * iir[1]) + (w(2) * iir[2]);
    if iir[n] > 0.0 {
        iir[n] -= turn.clamp;
    }
    if iir[n] < 0.0 {
        iir[n] += turn.clamp;
    }
    iir[n]
}

/// A one-pole high pass, `x` less its low pass, as the plugin runs its `iirSample`s.
#[inline(always)]
pub fn high_pass(iir: &mut f64, x: f64, alt: f64, amount: f64) -> f64 {
    *iir = (*iir * alt) + (x * amount);
    x - *iir
}

/// The noise's weights for the bumps, `randy / 2` and `1 - randy`, from one draw.
#[inline(always)]
pub fn randy(rand: &mut Rand) -> (f64, f64) {
    let randy = (f64::from(rand.next()) / f64::from(Rand::MAX)) * 0.111;
    (randy / 2.0, 1.0 - randy)
}

/// The plugin's dither, "made small and tidy": a random value at the sample's precision, less the
/// last one.
#[inline(always)]
pub fn dither(x: f64, rand: &mut Rand, fp_n_shape: &mut f64) -> f64 {
    let (_, expon) = libm::frexpf(x as f32);
    let dither =
        (f64::from(rand.next()) / (f64::from(Rand::MAX) * 7.737125245533627e+25)) * libm::ldexp(1.0, expon + 62);
    let y = x + (dither - *fp_n_shape);
    *fp_n_shape = dither;
    y
}

/// What the Dub plugins work out from their parameters before the loop, in the plugin's names.
#[derive(Clone, Copy, Default)]
pub struct Settings {
    pub driveone: f64,
    pub driveoutput: f64,
    pub iir_amount: f64,
    pub bass_gain: f64,
    pub head_bump_freq: f64,
    pub iir_bmount: f64,
    pub alt_bmount: f64,
    pub bass_out_gain: f64,
    pub sub_gain: f64,
    pub sub_bump_freq: f64,
    pub iir_cmount: f64,
    pub alt_cmount: f64,
    pub sub_out_gain: f64,
    pub wet: f64,
    pub dry: f64,
}

impl Settings {
    pub fn new(params: [f32; 10], sample_rate: f64) -> Self {
        let overallscale = common::overallscale(sample_rate);
        let [a, b, c, d, e, f, g, h, i, j] = params.map(f64::from);
        let head_bump_freq = ((e * 0.1) + 0.0001) / overallscale;
        let iir_bmount = head_bump_freq / 44.1;
        let sub_bump_freq = ((h * 0.1) + 0.0001) / overallscale;
        let iir_cmount = sub_bump_freq / 44.1;
        Self {
            driveone: libm::pow(a * 3.0, 2.0),
            driveoutput: (b * 2.0) - 1.0,
            iir_amount: ((c * 0.33) + 0.1) / overallscale,
            bass_gain: d * 0.1,
            head_bump_freq,
            iir_bmount,
            alt_bmount: 1.0 - iir_bmount,
            bass_out_gain: (f * 2.0) - 1.0,
            sub_gain: g * 0.1,
            sub_bump_freq,
            iir_cmount,
            alt_cmount: 1.0 - iir_cmount,
            sub_out_gain: (i * 2.0) - 1.0,
            wet: j,
            dry: 1.0 - j,
        }
    }
}

/// The bass path from `ataLowpass` on, with its own filters, bumps, and flip-flop, as each
/// channel of Dub Sub has it and Dub Center once for both.
#[derive(Clone, Copy)]
pub struct Bass {
    pub was_negative: bool,
    pub sub_octave: bool,
    pub iir_head_bump: [f64; 3],
    pub iir_sub_bump: [f64; 3],
    pub last_head_bump: f64,
    pub last_sub_bump: f64,
    /// `iirSampleA` to `Z`.
    pub iir_sample: [f64; 26],
}

impl Bass {
    pub const fn new() -> Self {
        Self {
            was_negative: false,
            sub_octave: false,
            iir_head_bump: [0.0; 3],
            iir_sub_bump: [0.0; 3],
            last_head_bump: 0.0,
            last_sub_bump: 0.0,
            iir_sample: [0.0; 26],
        }
    }

    /// The 22 high passes and the bass and sub bumps on `ata`, giving `HeadBump` and `SubBump`.
    /// In `bflip` 0, the very first sample, neither bump turns, as in the plugin: the bass bump is
    /// 0 there and the sub bump what came into it.
    #[inline(always)]
    pub fn voices(&mut self, mut ata: f64, turn: Turn, s: &Settings) -> (f64, f64) {
        for n in 0..22 {
            ata = high_pass(&mut self.iir_sample[n], ata, s.alt_bmount, s.iir_bmount);
        }
        let turning = (1..=3).contains(&turn.bflip);
        let mut head_bump = 0.0;
        if turning {
            head_bump = bump(&mut self.iir_head_bump, turn, ata, s.bass_gain, s.head_bump_freq);
        }
        head_bump = high_pass(&mut self.iir_sample[22], head_bump, s.alt_bmount, s.iir_bmount);
        head_bump = high_pass(&mut self.iir_sample[23], head_bump, s.alt_bmount, s.iir_bmount);
        let mut sub_bump = high_pass(&mut self.iir_sample[24], head_bump, s.alt_cmount, s.iir_cmount).abs();
        if !self.sub_octave {
            sub_bump = -sub_bump;
        }
        if turning {
            sub_bump = bump(&mut self.iir_sub_bump, turn, sub_bump, s.sub_gain, s.sub_bump_freq);
        }
        sub_bump = high_pass(&mut self.iir_sample[25], sub_bump, s.alt_cmount, s.iir_cmount);
        (head_bump, sub_bump)
    }
}

impl Default for Bass {
    fn default() -> Self {
        Self::new()
    }
}

/// One channel's state, the plugin's members ending in L or R.
#[derive(Clone, Copy)]
struct Side {
    /// `iirDriveSampleA` to `F`.
    iir_drive_sample: [f64; 6],
    bass: Bass,
    osc_gate: f64,
    fp_n_shape: f64,
    noisesource: i32,
}

impl Side {
    const fn new(noisesource: i32) -> Self {
        Self { iir_drive_sample: [0.0; 6], bass: Bass::new(), osc_gate: 1.0, fp_n_shape: 0.0, noisesource }
    }
}

/// The parameters' defaults, A to J.
pub const DEFAULTS: [f32; 10] = [0.75, 0.5, 0.5, 0.5, 0.5, 0.5, 0.25, 0.25, 0.75, 0.5];

/// The plugin's state, in its names.
pub struct DubSub {
    sample_rate: f64,
    params: [f32; 10],
    sides: [Side; 2],
    flip: bool,
    bflip: i32,
    rand: Rand,
    settings: Settings,
}

impl DubSub {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            params: DEFAULTS,
            sides: [Side::new(0), Side::new(850010)],
            flip: false,
            bflip: 0,
            rand: Rand::new(),
            settings: Settings::default(),
        }
    }
}

impl Effect for DubSub {
    fn set(&mut self, index: usize, value: f32) {
        if let Some(p) = self.params.get_mut(index) {
            *p = value;
        }
    }

    fn begin(&mut self) {
        self.settings = Settings::new(self.params, self.sample_rate);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let s = self.settings;
        let mut x = [f64::from(left), f64::from(right)];
        let mut dry = [0.0; 2];
        let mut ata = [0.0; 2];
        let mut clamp = [0.0; 2];
        let which = if self.flip { [0, 2, 4] } else { [1, 3, 5] };
        for c in 0..2 {
            let side = &mut self.sides[c];
            x[c] = hiss(&mut side.noisesource, x[c]);
            dry[c] = x[c];
            side.osc_gate += (x[c] * 10.0).abs();
            side.osc_gate -= 0.001;
            if side.osc_gate > 1.0 {
                side.osc_gate = 1.0;
            }
            if side.osc_gate < 0.0 {
                side.osc_gate = 0.0;
            }
            clamp[c] = 1.0 - side.osc_gate;
            clamp[c] *= 0.00001;
        }
        for c in 0..2 {
            (x[c], ata[c]) = crossover(&mut self.sides[c].iir_drive_sample, which, s.iir_amount, x[c]);
        }
        for c in 0..2 {
            x[c] = grind(x[c], s.driveone);
        }
        for c in 0..2 {
            let bass = &mut self.sides[c].bass;
            sub_octave(ata[c], &mut bass.was_negative, &mut bass.sub_octave);
        }
        let weights = [randy(&mut self.rand), randy(&mut self.rand)];
        for c in 0..2 {
            let turn =
                Turn { bflip: self.bflip as usize, randy: weights[c].0, invrandy: weights[c].1, clamp: clamp[c] };
            let bass = &mut self.sides[c].bass;
            let (head_bump, sub_bump) = bass.voices(ata[c], turn, &s);
            x[c] *= s.driveoutput;
            x[c] += (head_bump + bass.last_head_bump) * s.bass_out_gain;
            x[c] += (sub_bump + bass.last_sub_bump) * s.sub_out_gain;
            bass.last_head_bump = head_bump;
            bass.last_sub_bump = sub_bump;
        }
        if s.wet != 1.0 {
            for c in 0..2 {
                x[c] = (x[c] * s.wet) + (dry[c] * s.dry);
            }
        }
        self.flip = !self.flip;
        self.bflip += 1;
        if self.bflip < 1 || self.bflip > 3 {
            self.bflip = 1;
        }
        for c in 0..2 {
            x[c] = dither(x[c], &mut self.rand, &mut self.sides[c].fp_n_shape);
        }
        [x[0] as f32, x[1] as f32]
    }

    fn clear(&mut self) {
        let params = self.params;
        *self = Self::new(self.sample_rate);
        self.params = params;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut impl Effect, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
        (0..n)
            .map(|t| {
                if t % 4 == 0 {
                    effect.begin();
                }
                let x = input(t);
                effect.sample(x, -x)
            })
            .collect()
    }

    #[test]
    fn the_generator_is_microsofts_rand() {
        let mut rand = Rand::new();
        let first: Vec<i32> = (0..5).map(|_| rand.next()).collect();
        assert_eq!(first, [41, 18467, 6334, 26500, 19169]);
    }

    #[test]
    fn fully_dry_it_is_the_sound() {
        let mut dub = DubSub::new(48_000.0);
        dub.set(9, 0.0);
        let input = |t: usize| libm::sinf(t as f32 * 0.03) * 0.5;
        for (t, s) in run(&mut dub, input, 4800).iter().enumerate() {
            let x = input(t);
            assert!((s[0] - x).abs() <= 1e-6, "{t} {} {x}", s[0]);
            assert!((s[1] + x).abs() <= 1e-6, "{t} {} {x}", s[1]);
        }
    }

    #[test]
    fn a_low_tone_brings_out_its_bass_and_sub() {
        // The treble and bass silent (their outputs at 0.5) and all effect: what is left is the
        // sub voice, from a 55 Hz tone, there when its output is up and gone at 0.5.
        let level = |sub_output: f32| {
            let mut dub = DubSub::new(48_000.0);
            dub.set(1, 0.5);
            dub.set(5, 0.5);
            dub.set(8, sub_output);
            dub.set(9, 1.0);
            let tone = |t: usize| libm::sinf(t as f32 * 55.0 * std::f32::consts::TAU / 48_000.0) * 0.5;
            let out = run(&mut dub, tone, 96_000);
            (out[48_000..].iter().map(|s| f64::from(s[0]).powi(2)).sum::<f64>() / 48_000.0).sqrt()
        };
        let silent = level(0.5);
        let sub = level(1.0);
        assert!(silent < 1e-6, "{silent}");
        assert!(sub > 1e-3, "{sub}");
    }
}
