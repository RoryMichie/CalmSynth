//! Fire Amp, Airwindows' bright, aggressive guitar amp with its 4x12 cabinet, ported from Surge's
//! copy (libs/airwindows/src/FireAmp.h, FireAmp.cpp, FireAmpProc.cpp; MIT, Chris Johnson).
//!
//! Each channel goes through twelve gain stages in pairs, a fixed biquad low pass before each pair
//! to keep ultrasonics out (six in all, at 15 to 25 kHz with the tone, each with its own
//! resonance so that together they make a steep Butterworth-like slope). A stage is the same
//! every time, its gain and its bass cut growing a little from one to the next:
//!
//! ```text
//! x *= level;  level = (7 level + 1) / 8         from gain toward 1
//! iir += (x - iir) EQ;  basscut *= bassfactor    EQ = gain / 16 * 22050 / rate
//! x -= iir basscut                               a high pass, cutting less bass each stage
//! x -= x (0.654 |x|)^2                           overdrive
//! x, last = x + last, x                          a two-sample sum, a gentle low pass
//! ```
//!
//! Then one low pass sets the tone, a 4x12 speaker's room is added (the sound low-passed and read
//! back from a short buffer at three offsets, alternate samples in two buffers), the output
//! saturates through a sine, the low end is filled back in by gain, and a little of the last
//! sample is blended in by the random state. Last the cabinet: an 84-tap impulse whose taps lean
//! on their own level (each tap `b (c - d |b|)`), between two three-sample averages, worked out
//! once every `floor(rate / 44.1 kHz)` samples (at most 4) with the samples between drawn as a
//! line and smoothed, as the plugin does.
//!
//! Its parameters are the plugin's 0 to 1, which it shows as percent.
//!
//! Its random state (`fpdL`, `fpdR`) blends in the last sample and the cabinet's last output and
//! fills in silence, so it is heard faintly, about 40 dB down. Surge seeds `rand()` from the clock
//! (`srand(time)`) before the plugin takes its two seeds from it, so in Surge the state differs
//! from one session to the next; a port takes [`common::seeds`]. With the seeds a Surge render
//! had (found from it), the port matched that render to 122 to 145 dB below its level.
//!
//! Where it differs from the plugin: its arrays are cleared whole, where the constructor clears
//! `lastRef` but its last element, which the plugin never reads before writing.
//!
//! Tested here (fully dry it is the sound, a sound is driven and comes out, and silence settles
//! to nearly nothing) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::common::{self, zeros};
use super::{Effect, Info, Parameter};

/// The length of the speaker buffers, `Odd` and `Even`.
const SPEAKER: usize = 257;

pub const INFO: Info = Info {
    key: "fire amp",
    name: "Fire Amp",
    title: "Fire Amp",
    category: "airwindows/saturation",
    order: 312,
    about: "Airwindows' Fire Amp, ported directly from Surge XT. It's a bright, fierce lead guitar amp with a four-by-twelve cabinet. It has a dozen gain stages that each cut a little bass and overdrive a little, which gives a tight, cutting distortion that stays clear rather than muddy. Use it for leads and hard rhythm parts, or for any synth that needs to scream.",
    parameters: &[
        Parameter::plain(
            "gain",
            0.5,
            "How hard the stages are driven, and how much low end is filled back in, from 0 to 1.",
        ),
        Parameter::plain(
            "tone",
            0.5,
            "The amp's low pass, from 0 (dark) to 1 (open). It also sets the ultrasonic filters.",
        ),
        Parameter::plain(
            "output",
            0.5,
            "The output level of the amp and cabinet, from 0 to 1. It also sets how hard the last saturation stage is driven and how much of the speakers' room you hear.",
        ),
        Parameter::plain(
            "mix",
            1.0,
            "How much of the amp is in the output, from 0 (only the dry sound) to 1 (only the amp).",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(FireAmp::new(rate)),
    memory: |_| size_of::<FireAmp>() + 4 * SPEAKER * size_of::<f64>(),
};

/// The cabinet's 84 taps after the first, `b[1]` to `b[84]`: each adds `sign * b (c + d |b|)`,
/// as the plugin's `x += b (c - d' |b|)` or `x -= b (c + d' |b|)` (the signs folded in, which is
/// exact).
const CAB: [(f64, f64, f64); 84] = [
    (1.0, 1.31698250313308396, -0.08140616497621633),
    (1.0, 1.47229016949915326, -0.27680278993637253),
    (1.0, 1.30410109086044956, -0.35629113432046489),
    (1.0, 0.81766210474551260, -0.26808782337659753),
    (1.0, 0.19868872545506663, -0.11105517193919669),
    (-1.0, 0.39115909132567039, -0.12630622002682679),
    (-1.0, 0.76881891559343574, -0.40879849500403143),
    (-1.0, 0.87146861782680340, -0.59529560488000599),
    (-1.0, 0.79504575932563670, -0.60877047551611796),
    (-1.0, 0.61653017622406314, -0.47662851438557335),
    (-1.0, 0.40718195794382067, -0.24955839378539713),
    (-1.0, 0.31794900040616203, -0.04169792259600613),
    (-1.0, 0.41075032540217843, 0.00368483996076280),
    (-1.0, 0.56901352922170667, -0.11027360805893105),
    (-1.0, 0.62443222391889264, -0.22198075154245228),
    (-1.0, 0.53462856723129204, -0.22933544545324852),
    (-1.0, 0.34441703361995046, -0.12956809502269492),
    (-1.0, 0.13947052337867882, 0.00339775055962799),
    (1.0, 0.03771252648928484, -0.10863931549251718),
    (1.0, 0.18280210770271693, -0.17413646599296417),
    (1.0, 0.24621986701761467, -0.14547053270435095),
    (1.0, 0.22347075142737360, -0.02493869490104031),
    (1.0, 0.14346348482123716, 0.11284054747963246),
    (1.0, 0.00834364862916028, 0.24284684053733926),
    (-1.0, 0.11559740296078347, -0.32623054435304538),
    (-1.0, 0.18067604561283060, -0.32311481551122478),
    (-1.0, 0.22927997789035612, -0.26991539052832925),
    (-1.0, 0.28487666578669446, -0.22437227250279349),
    (-1.0, 0.31992973037153838, -0.15289876100963865),
    (-1.0, 0.35174606303520733, -0.05656293023086628),
    (-1.0, 0.36894898011375254, 0.04333925421463558),
    (-1.0, 0.32567576055307507, 0.14594589410921388),
    (-1.0, 0.27440135050585784, 0.15529667398122521),
    (-1.0, 0.21998973785078091, 0.05083553737157104),
    (-1.0, 0.10323624876862457, -0.04651829594199963),
    (1.0, 0.02091603687851074, 0.12000046818439322),
    (1.0, 0.11344930914138468, 0.17697142512225839),
    (1.0, 0.22766779627643968, 0.13645102964003858),
    (1.0, 0.38378309953638229, -0.01997653307333791),
    (1.0, 0.52789400804568076, -0.21409137428422448),
    (1.0, 0.55444630296938280, -0.32331980931576626),
    (1.0, 0.42333237669264601, -0.26855847463044280),
    (1.0, 0.21942831522035078, -0.12051365248820624),
    (-1.0, 0.00584169427830633, -0.03706970171280329),
    (-1.0, 0.24279799124660351, -0.17296440491477982),
    (-1.0, 0.40173760787507085, -0.21717989835163351),
    (-1.0, 0.43930035724188155, -0.16425928481378199),
    (-1.0, 0.41067765934041811, -0.10390115786636855),
    (-1.0, 0.34409235547165967, -0.07268159377411920),
    (-1.0, 0.26542883122568151, -0.05483457497365785),
    (-1.0, 0.22024754776138800, -0.06484897950087598),
    (-1.0, 0.20394367993632415, -0.08746309731952180),
    (-1.0, 0.17565242431124092, -0.07611309538078760),
    (-1.0, 0.10116623231246825, -0.00642818706295112),
    (-1.0, 0.00782648272053632, 0.08004141267685004),
    (1.0, 0.05059046006747323, -0.12436676387548490),
    (1.0, 0.06241531553254467, -0.11530779547021434),
    (1.0, 0.04952694587101836, -0.08340945324333944),
    (1.0, 0.00843873294401687, -0.03279659052562903),
    (-1.0, 0.05161338949440241, -0.03428181149163798),
    (-1.0, 0.08165520146902012, -0.08196746092283110),
    (-1.0, 0.06639532849935320, -0.09797462781896329),
    (-1.0, 0.02953430910661621, -0.09175612938515763),
    (1.0, 0.00741058547442938, 0.05442091048731967),
    (1.0, 0.01832866125391727, 0.00306243693643687),
    (1.0, 0.00526964230373573, -0.04364102661136410),
    (-1.0, 0.00300984373848200, 0.09742737841278880),
    (-1.0, 0.00413616769576694, 0.14380661694523073),
    (-1.0, 0.00588769034931419, 0.16012843578892538),
    (-1.0, 0.00688588239450581, 0.14074464279305798),
    (-1.0, 0.02277307992926315, 0.07914752191801366),
    (-1.0, 0.04627166091180877, -0.00192787268067208),
    (-1.0, 0.05562045897455786, -0.05932868727665747),
    (-1.0, 0.05134243784922165, -0.08245334798868090),
    (-1.0, 0.04719409472239919, -0.07498680629253825),
    (-1.0, 0.05889738914266415, -0.06116127018043697),
    (-1.0, 0.09428363535111127, -0.06535868867863834),
    (-1.0, 0.15181756953225126, -0.08982979655234427),
    (-1.0, 0.20878969456036670, -0.10761070891499538),
    (-1.0, 0.22647885581813790, -0.08462542510349125),
    (-1.0, 0.19723482443646323, -0.02665160920736287),
    (-1.0, 0.16441643451155163, 0.02314691954338197),
    (-1.0, 0.15201914054931515, 0.04424903493886839),
    (-1.0, 0.15454370641307855, 0.04223203797913008),
];

/// The resonances of the six fixed biquads, `fixA` to `fixF`.
const RESONANCES: [f64; 6] = [4.46570214, 1.51387132, 0.93979296, 0.70710678, 0.52972649, 0.50316379];

// The places in a fixed biquad's array, the plugin's `fix_` enum.
const FIX_FREQ: usize = 0;
const FIX_RESO: usize = 1;
const FIX_A0: usize = 2;
const FIX_A1: usize = 3;
const FIX_A2: usize = 4;
const FIX_B1: usize = 5;
const FIX_B2: usize = 6;
/// `fix_sL1`; `fix_sL2` follows, then `fix_sR1` and `fix_sR2`: channel `c`'s two are at
/// `FIX_S + 2 c` and the next.
const FIX_S: usize = 7;
const FIX_TOTAL: usize = 11;

/// One channel's state, the plugin's members ending in L or R.
struct Side {
    store_sample: f64,
    /// `smoothAL` to `smoothLL`, a stage's two-sample sum.
    smooth: [f64; 12],
    /// `iirSampleAL` to `iirSampleLL`, a stage's high pass.
    iir_sample: [f64; 12],
    iir_lowpass: f64,
    iir_spk_a: f64,
    iir_spk_b: f64,
    iir_sub: f64,
    odd: Box<[f64]>,
    even: Box<[f64]>,
    b: [f64; 90],
    last_cab_sample: f64,
    smooth_cab_a: f64,
    smooth_cab_b: f64,
    last_ref: [f64; 10],
}

impl Side {
    fn unbuffered() -> Self {
        Self {
            store_sample: 0.0,
            smooth: [0.0; 12],
            iir_sample: [0.0; 12],
            iir_lowpass: 0.0,
            iir_spk_a: 0.0,
            iir_spk_b: 0.0,
            iir_sub: 0.0,
            odd: Box::default(),
            even: Box::default(),
            b: [0.0; 90],
            last_cab_sample: 0.0,
            smooth_cab_a: 0.0,
            smooth_cab_b: 0.0,
            last_ref: [0.0; 10],
        }
    }
}

/// The plugin's state, in its names.
pub struct FireAmp {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    sides: [Side; 2],
    flip: bool,
    count: i32,
    cycle: i32,
    /// `fixA` to `fixF`.
    fix: [[f64; FIX_TOTAL]; 6],
    fpd: [u32; 2],
    // What `begin` works out for the loop.
    bassfill: f64,
    outputlevel: f64,
    wet: f64,
    cycle_end: i32,
    startlevel: f64,
    tone_eq: f64,
    eq: f64,
    bleed: f64,
    bassfactor: f64,
    beq: f64,
    diagonal: i32,
    side: i32,
    down: i32,
}

impl FireAmp {
    pub fn new(sample_rate: f64) -> Self {
        let mut fire = Self::unbuffered(sample_rate);
        for side in &mut fire.sides {
            side.odd = zeros(SPEAKER);
            side.even = zeros(SPEAKER);
        }
        fire
    }

    /// Everything as the constructor sets it but the speaker buffers, which are empty.
    fn unbuffered(sample_rate: f64) -> Self {
        let (l, r) = common::seeds();
        Self {
            sample_rate,
            a: 0.5,
            b: 0.5,
            c: 0.5,
            d: 1.0,
            sides: [Side::unbuffered(), Side::unbuffered()],
            flip: false,
            count: 0,
            cycle: 0,
            fix: [[0.0; FIX_TOTAL]; 6],
            fpd: [l, r],
            bassfill: 0.0,
            outputlevel: 0.0,
            wet: 0.0,
            cycle_end: 1,
            startlevel: 0.0,
            tone_eq: 0.0,
            eq: 0.0,
            bleed: 0.0,
            bassfactor: 0.0,
            beq: 0.0,
            diagonal: 0,
            side: 0,
            down: 0,
        }
    }

    /// Fixed biquad `n` on channel `c`'s sample.
    #[inline(always)]
    fn biquad(&mut self, n: usize, c: usize, x: f64) -> f64 {
        let f = &mut self.fix[n];
        let s1 = FIX_S + 2 * c;
        let out = (x * f[FIX_A0]) + f[s1];
        f[s1] = (x * f[FIX_A1]) - (out * f[FIX_B1]) + f[s1 + 1];
        f[s1 + 1] = (x * f[FIX_A2]) - (out * f[FIX_B2]);
        out
    }

    /// Gain stage `k` on channel `c`'s sample, its level and bass cut carried from stage to stage.
    #[inline(always)]
    fn stage(&mut self, k: usize, c: usize, mut x: f64, level: &mut f64, basscut: &mut f64) -> f64 {
        let eq = self.eq;
        let side = &mut self.sides[c];
        x *= *level;
        *level = ((*level * 7.0) + 1.0) / 8.0;
        side.iir_sample[k] = (side.iir_sample[k] * (1.0 - eq)) + (x * eq);
        *basscut *= self.bassfactor;
        x -= side.iir_sample[k] * *basscut;
        x -= x * (x.abs() * 0.654) * (x.abs() * 0.654);
        let bridgerectifier = side.smooth[k] + x;
        side.smooth[k] = x;
        bridgerectifier
    }

    /// Channel `c` from the input through the stages and the tone, which it returns, and the
    /// first speaker low pass (`iir_spk_a`), which it keeps.
    #[inline(always)]
    fn amp(&mut self, c: usize, mut x: f64) -> f64 {
        x = self.biquad(0, c, x);
        x = x.clamp(-1.0, 1.0);
        let mut basscut = 0.98;
        let mut level = self.startlevel;
        for pair in 0..6 {
            if pair > 0 {
                x = self.biquad(pair, c, x);
            }
            x = self.stage(2 * pair, c, x, &mut level, &mut basscut);
            x = self.stage(2 * pair + 1, c, x, &mut level, &mut basscut);
        }
        let (tone_eq, beq) = (self.tone_eq, self.beq);
        let side = &mut self.sides[c];
        side.iir_lowpass = (side.iir_lowpass * (1.0 - tone_eq)) + (x * tone_eq);
        x = side.iir_lowpass;
        side.iir_spk_a = (side.iir_spk_a * (1.0 - beq)) + (x * beq);
        x
    }

    /// Channel `c`'s cabinet, on the amp's sample and the dry sample; gives the new dry sample,
    /// as the plugin keeps it.
    #[inline(always)]
    fn cab(&mut self, c: usize, mut x: f64, dry: f64) -> f64 {
        let (wet, outputlevel, fpd) = (self.wet, self.outputlevel, self.fpd[c]);
        let side = &mut self.sides[c];
        let temp = (x + side.smooth_cab_a) / 3.0;
        side.smooth_cab_a = x;
        x = temp;
        side.b.copy_within(0..84, 1);
        side.b[0] = x;
        for (n, &(sign, k, d)) in CAB.iter().enumerate() {
            let b = side.b[n + 1];
            x += sign * (b * (k + (d * b.abs())));
        }
        let temp = (x + side.smooth_cab_b) / 3.0;
        side.smooth_cab_b = x;
        x = temp / 4.0;
        let randy = (f64::from(fpd) / f64::from(u32::MAX)) * 0.057;
        let dry = ((((x * (1.0 - randy)) + (side.last_cab_sample * randy)) * wet) + (dry * (1.0 - wet))) * outputlevel;
        side.last_cab_sample = x;
        dry
    }
}

impl Effect for FireAmp {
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
        self.bassfill = f64::from(self.a);
        self.outputlevel = f64::from(self.c);
        self.wet = f64::from(self.d);
        let overallscale = common::overallscale(self.sample_rate);
        self.cycle_end = (libm::floor(overallscale) as i32).clamp(1, 4);
        if self.cycle > self.cycle_end - 1 {
            self.cycle = self.cycle_end - 1;
        }
        self.startlevel = self.bassfill;
        let samplerate = self.sample_rate;
        let basstrim = self.bassfill / 16.0;
        self.tone_eq = (f64::from(self.b) / samplerate) * 22050.0;
        self.eq = (basstrim / samplerate) * 22050.0;
        self.bleed = self.outputlevel / 16.0;
        self.bassfactor = 1.0 - (basstrim * basstrim);
        self.beq = (self.bleed / samplerate) * 22050.0;
        self.diagonal = ((0.000861678 * samplerate) as i32).min(127);
        self.side = (f64::from(self.diagonal) / 1.4142135623730951) as i32;
        self.down = (self.side + self.diagonal) / 2;

        let cutoff = ((15000.0 + (f64::from(self.b) * 10000.0)) / self.sample_rate).clamp(0.001, 0.49);
        for (f, resonance) in self.fix.iter_mut().zip(RESONANCES) {
            f[FIX_FREQ] = cutoff;
            f[FIX_RESO] = resonance;
            let k = libm::tan(std::f64::consts::PI * f[FIX_FREQ]);
            let norm = 1.0 / (1.0 + k / f[FIX_RESO] + k * k);
            f[FIX_A0] = k * k * norm;
            f[FIX_A1] = 2.0 * f[FIX_A0];
            f[FIX_A2] = f[FIX_A0];
            f[FIX_B1] = 2.0 * (k * k - 1.0) * norm;
            f[FIX_B2] = (1.0 - k / f[FIX_RESO] + k * k) * norm;
        }
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut x = [f64::from(left), f64::from(right)];
        for c in 0..2 {
            if x[c].abs() < 1.18e-23 {
                x[c] = f64::from(self.fpd[c]) * 1.18e-17;
            }
        }
        let mut dry = x;
        let mut spk = [0.0; 2];
        for c in 0..2 {
            spk[c] = self.amp(c, x[c]);
        }

        if self.count < 0 || self.count > 128 {
            self.count = 128;
        }
        let at = self.count as usize;
        let (down, side, diagonal) = (self.down as usize, self.side as usize, self.diagonal as usize);
        let mut result_b = [0.0; 2];
        for c in 0..2 {
            let s = &mut self.sides[c];
            let spk_a = s.iir_spk_a;
            let buffer = if self.flip { &mut s.odd } else { &mut s.even };
            buffer[at] = spk_a;
            buffer[at + 128] = spk_a;
            result_b[c] = buffer[at + down] + buffer[at + side] + buffer[at + diagonal];
        }
        self.count -= 1;

        let (bleed, beq, outputlevel, bassfill, wet) =
            (self.bleed, self.beq, self.outputlevel, self.bassfill, self.wet);
        for c in 0..2 {
            let s = &mut self.sides[c];
            let mut y = spk[c];
            s.iir_spk_b = (s.iir_spk_b * (1.0 - beq)) + (result_b[c] * beq);
            y += s.iir_spk_b * bleed;

            let mut bridgerectifier = (y * outputlevel).abs();
            if bridgerectifier > 1.57079633 {
                bridgerectifier = 1.57079633;
            }
            bridgerectifier = libm::sin(bridgerectifier);
            y = if y > 0.0 { bridgerectifier } else { -bridgerectifier };

            s.iir_sub = (s.iir_sub * (1.0 - beq)) + (y * beq);
            y += s.iir_sub * bassfill * outputlevel;

            let randy = (f64::from(self.fpd[c]) / f64::from(u32::MAX)) * 0.053;
            y = ((y * (1.0 - randy)) + (s.store_sample * randy)) * outputlevel;
            s.store_sample = y;
            x[c] = y;
        }
        self.flip = !self.flip;

        if wet != 1.0 {
            for c in 0..2 {
                x[c] = (x[c] * wet) + (dry[c] * (1.0 - wet));
            }
        }

        self.cycle += 1;
        if self.cycle == self.cycle_end {
            for c in 0..2 {
                dry[c] = self.cab(c, x[c], dry[c]);
                x[c] = dry[c];
            }
            for c in 0..2 {
                let r = &mut self.sides[c].last_ref;
                let input = x[c];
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
        for c in 0..2 {
            let r = &mut self.sides[c].last_ref;
            let mut y = r[self.cycle as usize];
            // The multi-pole average, each case falling through to the next.
            for pole in (5..=7).rev() {
                if self.cycle_end >= (pole - 3) as i32 {
                    r[8] = y;
                    y = (y + r[pole]) * 0.5;
                    r[pole] = r[8];
                }
            }
            x[c] = common::stepped_dither(y, &mut self.fpd[c]);
        }
        [x[0] as f32, x[1] as f32]
    }

    fn clear(&mut self) {
        let mut fresh = Self::unbuffered(self.sample_rate);
        for (new, old) in fresh.sides.iter_mut().zip(self.sides.iter_mut()) {
            std::mem::swap(&mut new.odd, &mut old.odd);
            std::mem::swap(&mut new.even, &mut old.even);
            new.odd.fill(0.0);
            new.even.fill(0.0);
        }
        (fresh.a, fresh.b, fresh.c, fresh.d) = (self.a, self.b, self.c, self.d);
        *self = fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut FireAmp, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn fully_dry_it_is_the_sound_at_44_1_khz() {
        // At 44.1 kHz the cabinet runs every sample, and at mix 0 and output 1 it hands back the
        // dry sample, dithered far below it.
        let mut fire = FireAmp::new(44_100.0);
        fire.set(2, 1.0);
        fire.set(3, 0.0);
        let input = |t: usize| libm::sinf(t as f32 * 0.03) * 0.5;
        for (t, s) in run(&mut fire, input, 4410).iter().enumerate() {
            let x = input(t);
            assert!((s[0] - x).abs() <= x.abs() * 1e-6 + 1e-7, "{t} {} {x}", s[0]);
            assert!((s[1] + x).abs() <= x.abs() * 1e-6 + 1e-7, "{t} {} {x}", s[1]);
        }
    }

    #[test]
    fn a_tone_is_driven_and_silence_settles() {
        let mut fire = FireAmp::new(48_000.0);
        fire.set(0, 1.0);
        let out = run(&mut fire, |t| if t < 24_000 { libm::sinf(t as f32 * 0.02) * 0.5 } else { 0.0 }, 96_000);
        let rms = |r: std::ops::Range<usize>| {
            (out[r.clone()].iter().map(|s| f64::from(s[0]).powi(2)).sum::<f64>() / r.len() as f64).sqrt()
        };
        let loud = rms(12_000..24_000);
        let quiet = rms(84_000..96_000);
        assert!(loud > 0.01, "{loud}");
        assert!(quiet < loud * 1e-4, "{loud} {quiet}");
    }
}
