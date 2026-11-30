//! Cabs, Airwindows' guitar and bass speaker cabinets, ported from Surge's copy
//! (libs/airwindows/src/Cabs.h, Cabs.cpp, CabsProc.cpp; MIT, Chris Johnson).
//!
//! Each of its six cabinets is a short convolution, 81 to 87 taps from the sample before, whose
//! every coefficient moves with how loud the sound has been lately (a "sag"): each tap is
//! `c1 ± c2 applyconv`, where `applyconv` is a running average of the sound's level over the last
//! 4 to 9 samples, scaled by tone and room. Around the convolution are slew clamps (the sound may
//! rise only by `threshold` and fall only by `rarefaction` a sample, twice), a resonant low "head
//! bump" (a one-pole low pass with a cubic soft limit in its loop, two of them by turns) for the
//! cabinet's thump, and the plugin's antialiasing: everything is run on the sample and on the
//! point halfway back to the last one, and only the differences from the dry sound, smoothed, are
//! added back to it. A last, gentler slew clamp and the output gain end it.
//!
//! ```text
//! type = floor(5.999 A)                       stack, vintage, boutique, large, small, bass amp
//! colour = tone^4                             how much of the cabinet is heard
//! sound = (sound (1 - colour) + cabinet colour) / (1 + 4 colour)
//! threshold = (1 - room)^5 + 0.021            the rise a sample may make; the fall cbrt of it
//! bump = 0.0298 + (1 - size) / 8              the head bump's frequency, as a coefficient
//! heavy = off-axis^3                          how much of the head bump replaces the sound
//! sag = 5 tone^2 room^2                       how far the cabinet moves with the level
//! output = output^2
//! ```
//!
//! At rates past 44.1 kHz it works out a sample only every `floor(rate / 44.1 kHz)` samples (at
//! most 4) and draws a line between them, as the plugin does.
//!
//! The six cabinets' taps are the plugin's own, transcribed mechanically from its code into the
//! tables at the end (each a sign, a constant, a sign, and how it moves with the sag), and summed
//! in the plugin's order with its signs, so that the arithmetic is the plugin's to the bit.
//!
//! Its type is a plain parameter from 0 to 1, as Surge takes it (the plugin does not mark it
//! integral, so Surge glides it like any other): 0 to 0.17 is the high-power stack, to 0.33 the
//! vintage stack, to 0.5 the boutique stack, to 0.67 the large combo, to 0.83 the small combo,
//! and from there to 1 the bass amp.
//!
//! Where it differs from the plugin: nowhere in what it does. Some cabinets read the plugin's
//! convolution buffer past where it shifts the sound (b[83] to b[87]), where it is always 0, as
//! here; its constructor leaves the last of the level buffer and of the steps between samples
//! unset, which nothing reads before writing, and they are cleared here.
//!
//! Tested here (each type is its own cabinet, the last clamp holds a step to the slew it allows,
//! and output at 0 is silence) and with every Airwindows kind in testing/tests/airwindows.rs.
//! Against Surge's own C++ for it, compiled and run with the same parameters, it is the same to
//! the bit; against Surge itself, the same to 140 dB, where the head bump's chatter about 0 on the
//! silence before the note (its DC block steps it by `dcblock` either way a sample) had come out
//! the same, which with a strong head bump it may not.

use super::common;
use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "cabs",
    name: "Cabs",
    title: "Cabs",
    category: "airwindows/filter",
    order: 405,
    about: "Airwindows' Cabs, ported directly from Surge XT. It has six guitar and bass speaker cabinets, from a high-power stack to a small combo and a bass amp. Each is a short impulse that sags as the sound gets louder, with the room's slew, the box's low thump and the microphone's off-axis tone. Put it after a distortion or amp to make it sound like it is coming out of a speaker.",
    parameters: &[
        Parameter::plain(
            "type",
            0.0,
            "Which cabinet, from 0 to 1 in six steps: 0 is the high-power stack, 0.17 is the vintage stack, 0.33 is the boutique stack, 0.5 is the large combo, 0.67 is the small combo, and 0.83 to 1 is the bass amp.",
        ),
        Parameter::plain(
            "tone",
            0.66,
            "How much of the cabinet's colour is applied, from 0 (none) to 1 (all of it). Together with room, it also sets how much the cabinet sags with the level.",
        ),
        Parameter::plain(
            "room",
            0.33,
            "How much the slew of the sound is limited, from 0 (not at all) to 1 (tightly), which softens and compresses the attack. Together with tone, it also sets how much the cabinet sags.",
        ),
        Parameter::plain(
            "size",
            0.66,
            "The cabinet's size, from 0 (small, with a higher low thump) to 1 (large, with a lower thump and a slower sag).",
        ),
        Parameter::plain(
            "off-axis",
            0.33,
            "How much of the low thump replaces the sound, from 0 (none) to 1 (all of it). It sounds like moving the microphone off the speaker's axis.",
        ),
        Parameter::plain(
            "output",
            0.5,
            "The output level, from 0 (silent) to 1 (unity gain). The value is squared, so 0.5 is a gain of 0.25.",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(Cabs::new(rate)),
    memory: |_| size_of::<Cabs>(),
};

/// One tap of a cabinet: whether it is added (or taken away), its constant, whether its sag is
/// added to the constant (or taken from it), and its sag; `± b[n] (c1 ± c2 applyconv)`.
type Tap = (bool, f64, bool, f64);

/// The constants `begin` works out for the loop.
#[derive(Clone, Copy, Default)]
struct Settings {
    color_intensity: f64,
    correctboost: f64,
    correctdrygain: f64,
    threshold: f64,
    rarefaction: f64,
    post_threshold: f64,
    post_rarefaction: f64,
    post_trim: f64,
    head_bump_freq: f64,
    lows_pad: f64,
    dcblock: f64,
    heavy: f64,
    output: f64,
    dynamicconv: f64,
    offset_a: i32,
}

/// The slew clamp: `x` held to within `up` above and `down` below `last`, which becomes it.
#[inline(always)]
fn clamped(mut x: f64, last: &mut f64, up: f64, down: f64) -> f64 {
    let clamp = x - *last;
    if clamp > up {
        x = *last + up;
    }
    if -clamp > down {
        x = *last - down;
    }
    *last = x;
    x
}

/// One channel's state, in the plugin's names without their L or R. The plugin's members
/// `ataHalfwaySample`, `ataHalfDrySample` and `ataDrySample` are shadowed by locals of the same
/// names in its loop and never used, so they are not here.
#[derive(Clone)]
struct Channel {
    ata_last3_sample: f64,
    ata_last2_sample: f64,
    ata_last1_sample: f64,
    ata_half_diff_sample: f64,
    ata_a: f64,
    ata_b: f64,
    ata_c: f64,
    ata_diff_sample: f64,
    ata_prev_diff_sample: f64,
    b: [f64; 90],
    last_sample: f64,
    last_half_sample: f64,
    last_post_sample: f64,
    last_post_half_sample: f64,
    post_post_sample: f64,
    d: [f64; 21],
    control: f64,
    iir_head_bump_a: f64,
    iir_head_bump_b: f64,
    iir_half_head_bump_a: f64,
    iir_half_head_bump_b: f64,
    last_ref: [f64; 7],
    fpd: u32,
}

impl Channel {
    fn new(fpd: u32) -> Self {
        Self {
            ata_last3_sample: 0.0,
            ata_last2_sample: 0.0,
            ata_last1_sample: 0.0,
            ata_half_diff_sample: 0.0,
            ata_a: 0.0,
            ata_b: 0.0,
            ata_c: 0.0,
            ata_diff_sample: 0.0,
            ata_prev_diff_sample: 0.0,
            b: [0.0; 90],
            last_sample: 0.0,
            last_half_sample: 0.0,
            last_post_sample: 0.0,
            last_post_half_sample: 0.0,
            post_post_sample: 0.0,
            d: [0.0; 21],
            control: 0.0,
            iir_head_bump_a: 0.0,
            iir_head_bump_b: 0.0,
            iir_half_head_bump_a: 0.0,
            iir_half_head_bump_b: 0.0,
            last_ref: [0.0; 7],
            fpd,
        }
    }

    /// One of the four head bumps (`half` for the halfway sample's, `flip` choosing A or B) fed
    /// `x`: what it gives, all four cleared where it has run away.
    #[inline(always)]
    fn head_bump(&mut self, x: f64, half: bool, flip: bool, s: &Settings) -> f64 {
        let iir = match (half, flip) {
            (false, true) => &mut self.iir_head_bump_a,
            (false, false) => &mut self.iir_head_bump_b,
            (true, true) => &mut self.iir_half_head_bump_a,
            (true, false) => &mut self.iir_half_head_bump_b,
        };
        *iir += x * s.head_bump_freq;
        *iir -= *iir * *iir * *iir * s.head_bump_freq;
        if *iir > 0.0 {
            *iir -= s.dcblock;
        }
        if *iir < 0.0 {
            *iir += s.dcblock;
        }
        if iir.abs() > 100.0 {
            self.iir_head_bump_a = 0.0;
            self.iir_head_bump_b = 0.0;
            self.iir_half_head_bump_a = 0.0;
            self.iir_half_head_bump_b = 0.0;
            return 0.0;
        }
        *iir
    }

    /// The antialiasing's smoothing of a difference from the dry sound, by turns of `flip`.
    #[inline(always)]
    fn smoothed(&mut self, difference: f64, flip: bool) -> f64 {
        self.ata_c = difference;
        if flip {
            self.ata_a *= 0.94;
            self.ata_b *= 0.94;
            self.ata_a += self.ata_c;
            self.ata_b -= self.ata_c;
            self.ata_c = self.ata_a;
        } else {
            self.ata_b *= 0.94;
            self.ata_a *= 0.94;
            self.ata_b += self.ata_c;
            self.ata_a -= self.ata_c;
            self.ata_c = self.ata_b;
        }
        self.ata_c * 0.94
    }

    /// One sample worked out, as the plugin does in the turn of its loop that does so, with the
    /// level buffer at `gcount`: the sample, before it is spread across the cycle.
    #[inline(always)]
    fn work(&mut self, mut input: f64, taps: &[Tap], gcount: usize, flip: bool, s: &Settings) -> f64 {
        let ata_dry_sample = input;
        let mut ata_halfway_sample =
            (input + self.ata_last1_sample + ((-self.ata_last2_sample + self.ata_last3_sample) * 0.05)) / 2.0;
        let ata_half_dry_sample = ata_halfway_sample;
        self.ata_last3_sample = self.ata_last2_sample;
        self.ata_last2_sample = self.ata_last1_sample;
        self.ata_last1_sample = input;

        input = clamped(input, &mut self.last_sample, s.threshold, s.rarefaction);
        ata_halfway_sample = clamped(ata_halfway_sample, &mut self.last_half_sample, s.threshold, s.rarefaction);
        ata_halfway_sample -= input;

        let offset_a = s.offset_a as usize;
        let level = input.abs();
        self.d[gcount + 10] = level;
        self.d[gcount] = level;
        self.control += self.d[gcount] / f64::from(s.offset_a);
        self.control -= self.d[gcount + offset_a] / f64::from(s.offset_a);
        self.control -= 0.0001;
        self.control = self.control.clamp(0.0, 13.0);
        let applyconv = (self.control / f64::from(s.offset_a)) * s.dynamicconv;

        self.b.copy_within(0..82, 1);
        self.b[0] = input;
        let mut temp_sample = 0.0;
        for (n, &(added, c1, sag_added, c2)) in taps.iter().enumerate() {
            let coefficient = if sag_added { c1 + (c2 * applyconv) } else { c1 - (c2 * applyconv) };
            if added {
                temp_sample += self.b[n + 1] * coefficient;
            } else {
                temp_sample -= self.b[n + 1] * coefficient;
            }
        }

        input *= s.correctdrygain;
        input += temp_sample * s.color_intensity;
        input /= s.correctboost;
        ata_halfway_sample += input;

        input = clamped(input, &mut self.last_post_sample, s.threshold, s.rarefaction);
        ata_halfway_sample = clamped(ata_halfway_sample, &mut self.last_post_half_sample, s.threshold, s.rarefaction);

        let mut head_bump = self.head_bump(input, false, flip, s);
        head_bump /= s.lows_pad;
        input = (input * (1.0 - s.heavy)) + (head_bump * s.heavy);
        let mut head_bump = self.head_bump(ata_halfway_sample, true, flip, s);
        head_bump /= s.lows_pad;
        ata_halfway_sample = (ata_halfway_sample * (1.0 - s.heavy)) + (head_bump * s.heavy);

        self.ata_half_diff_sample = self.smoothed(ata_halfway_sample - ata_half_dry_sample, flip);
        self.ata_diff_sample = self.smoothed(input - ata_dry_sample, flip);

        input = ata_dry_sample;
        input += (self.ata_diff_sample + self.ata_half_diff_sample + self.ata_prev_diff_sample) / 1.0;
        self.ata_prev_diff_sample = self.ata_diff_sample / 2.0;

        input = clamped(input, &mut self.post_post_sample, s.post_threshold, s.post_rarefaction);
        input /= s.post_trim;
        input *= s.output;
        input
    }

    /// The sample worked out spread across the cycle of `cycle_end` samples, as the plugin
    /// draws a line from the last.
    #[inline(always)]
    fn spread(&mut self, input: f64, cycle_end: i32) {
        let r = &mut self.last_ref;
        match cycle_end {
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
}

/// The plugin's state, in its names.
pub struct Cabs {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
    left: Channel,
    right: Channel,
    flip: bool,
    gcount: i32,
    cycle: i32,
    // What `begin` works out for the loop.
    cycle_end: i32,
    speaker: i32,
    settings: Settings,
}

impl Cabs {
    pub fn new(sample_rate: f64) -> Self {
        let (fpd_l, fpd_r) = common::seeds();
        Self {
            sample_rate,
            a: 0.0,
            b: 0.66,
            c: 0.33,
            d: 0.66,
            e: 0.33,
            f: 0.5,
            left: Channel::new(fpd_l),
            right: Channel::new(fpd_r),
            flip: false,
            gcount: 0,
            cycle: 0,
            cycle_end: 1,
            speaker: 1,
            settings: Settings::default(),
        }
    }

    /// The taps of the cabinet `speaker`, 1 to 6.
    fn taps(speaker: i32) -> &'static [Tap] {
        match speaker {
            1 => &HIGH_POWER_STACK,
            2 => &VINTAGE_STACK,
            3 => &BOUTIQUE_STACK,
            4 => &LARGE_COMBO,
            5 => &SMALL_COMBO,
            6 => &BASS,
            _ => &[],
        }
    }
}

impl Effect for Cabs {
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
        let overallscale = common::overallscale(self.sample_rate);
        let cycle_end = (libm::floor(overallscale) as i32).clamp(1, 4);
        if self.cycle > cycle_end - 1 {
            self.cycle = cycle_end - 1;
        }
        self.cycle_end = cycle_end;
        let (a, b, c, d, e, f) = (
            f64::from(self.a),
            f64::from(self.b),
            f64::from(self.c),
            f64::from(self.d),
            f64::from(self.e),
            f64::from(self.f),
        );
        self.speaker = (libm::floor(a * 5.999) + 1.0) as i32;
        let color_intensity = libm::pow(b, 4.0);
        let threshold = libm::pow(1.0 - c, 5.0) + 0.021;
        let rarefaction = libm::cbrt(threshold);
        let post_threshold = libm::sqrt(rarefaction);
        let post_rarefaction = libm::cbrt(post_threshold);
        let head_bump_freq = 0.0298 + ((1.0 - d) / 8.0);
        let mut dynamicconv = 5.0;
        dynamicconv *= libm::pow(b, 2.0);
        dynamicconv *= libm::pow(c, 2.0);
        self.settings = Settings {
            color_intensity,
            correctboost: 1.0 + (color_intensity * 4.0),
            correctdrygain: 1.0 - color_intensity,
            threshold,
            rarefaction,
            post_threshold,
            post_rarefaction,
            post_trim: libm::sqrt(post_rarefaction),
            head_bump_freq,
            lows_pad: 0.12 + (head_bump_freq * 12.0),
            dcblock: libm::pow(head_bump_freq, 2.0) / 8.0,
            heavy: libm::pow(e, 3.0),
            output: libm::pow(f, 2.0),
            dynamicconv,
            offset_a: 4 + (d * 5.0) as i32,
        };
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

        self.cycle += 1;
        if self.cycle == self.cycle_end {
            if self.gcount < 0 || self.gcount > 10 {
                self.gcount = 10;
            }
            let gcount = self.gcount as usize;
            let taps = Self::taps(self.speaker);
            let s = self.settings;
            let worked_l = self.left.work(input_l, taps, gcount, self.flip, &s);
            let worked_r = self.right.work(input_r, taps, gcount, self.flip, &s);
            self.gcount -= 1;
            self.flip = !self.flip;
            self.left.spread(worked_l, self.cycle_end);
            self.right.spread(worked_r, self.cycle_end);
            self.cycle = 0;
        }
        let at = self.cycle as usize;
        input_l = self.left.last_ref[at];
        input_r = self.right.last_ref[at];

        [
            common::stepped_dither(input_l, &mut self.left.fpd) as f32,
            common::stepped_dither(input_r, &mut self.right.fpd) as f32,
        ]
    }

    fn clear(&mut self) {
        let (a, b, c, d, e, f) = (self.a, self.b, self.c, self.d, self.e, self.f);
        *self = Self::new(self.sample_rate);
        (self.a, self.b, self.c, self.d, self.e, self.f) = (a, b, c, d, e, f);
    }
}

/// Type 1's taps, b[1] to b[83].
#[allow(clippy::excessive_precision)]
const HIGH_POWER_STACK: [Tap; 83] = [
    (true, 1.29550481610475132, true, 0.19713872057074355),
    (true, 1.42302569895462616, true, 0.30599505521284787),
    (true, 1.28728195804197565, true, 0.23168333460446133),
    (true, 0.88553784290822690, true, 0.14263256172918892),
    (true, 0.37129054918432319, true, 0.00150040944205920),
    (false, 0.12150959412556320, true, 0.32776273620569107),
    (false, 0.44900065463203775, true, 0.74101214925298819),
    (false, 0.54058781908186482, true, 1.07821707459008387),
    (false, 0.49361966401791391, true, 1.23540109014850508),
    (false, 0.39819495093078133, true, 1.11247213730917749),
    (false, 0.31379279985435521, true, 0.80330360359638298),
    (false, 0.30744359242808555, true, 0.42132528876858205),
    (false, 0.33943170284673974, true, 0.09183418349389982),
    (false, 0.33838775119286391, false, 0.06453051658561271),
    (false, 0.30682305697961665, false, 0.09549380253249232),
    (false, 0.23408741339295336, false, 0.08083404732361277),
    (false, 0.10411746814025019, true, 0.00253651281245780),
    (true, 0.00133623776084696, false, 0.04447267870865820),
    (true, 0.02461903992114161, true, 0.07530671732655550),
    (true, 0.02086715842475373, true, 0.22795860236804899),
    (true, 0.02761433637100917, true, 0.26108320417844094),
    (true, 0.04475285369162533, true, 0.19160705011061663),
    (true, 0.09447338372862381, true, 0.03681550508743799),
    (true, 0.13445890343722280, false, 0.13713036462146147),
    (true, 0.13872868945088121, false, 0.22401242373298191),
    (true, 0.14915650097434549, false, 0.26718804981526367),
    (true, 0.12766643217091783, false, 0.27745664795660430),
    (true, 0.03675849788393101, false, 0.18338278173550679),
    (false, 0.06307306864232835, true, 0.06089480869040766),
    (false, 0.14947389348962944, true, 0.04642103054798480),
    (false, 0.25235266566401526, true, 0.08423062596460507),
    (false, 0.33496344048679683, true, 0.09808328256677995),
    (false, 0.36590030482175445, true, 0.10622650888958179),
    (false, 0.35015197011464372, true, 0.08982043516016047),
    (false, 0.26808437585665090, true, 0.00735561860229533),
    (false, 0.11624318543291220, false, 0.07142484314510467),
    (true, 0.05617084165377551, true, 0.11785854050350089),
    (true, 0.20540028692589385, true, 0.20479174663329586),
    (true, 0.30455415003043818, true, 0.29074864580096849),
    (true, 0.33810750937829476, true, 0.29182307921316802),
    (true, 0.31936133365277430, true, 0.26535537727394987),
    (true, 0.27388548321981876, true, 0.19735049990538350),
    (true, 0.21454597517994098, true, 0.06415909270247236),
    (true, 0.15001045817707717, false, 0.03831118543404573),
    (true, 0.07283437284653138, false, 0.09281952429543777),
    (false, 0.03917872184241358, true, 0.14306291461398810),
    (false, 0.16695932032148642, true, 0.19138995946950504),
    (false, 0.27055854466909462, true, 0.22531296466343192),
    (false, 0.33256357307578271, true, 0.23305840475692102),
    (false, 0.33459770116834442, true, 0.24091822618917569),
    (false, 0.27156687236338090, true, 0.24062938573512443),
    (false, 0.17197093288412094, true, 0.19083085091993421),
    (false, 0.06738628195910543, true, 0.10268609751019808),
    (true, 0.00222429218204290, true, 0.01439664435720548),
    (true, 0.01346992803494091, true, 0.15947137113534526),
    (false, 0.02038911881377448, false, 0.26763170752416160),
    (false, 0.08233579178189687, false, 0.29415931086406055),
    (false, 0.15447855089824883, false, 0.26489186990840807),
    (false, 0.20518281113362655, false, 0.16135382257522859),
    (false, 0.22244686050232007, true, 0.00847180390247432),
    (false, 0.21849243134998034, true, 0.14460595245753741),
    (false, 0.20256105734574054, true, 0.18932793221831667),
    (false, 0.18604070054295399, true, 0.17250665610927965),
    (false, 0.17222844322058231, true, 0.12992472027850357),
    (false, 0.14447856616566443, true, 0.09089219002147308),
    (false, 0.10385520794251019, true, 0.08600465834570559),
    (false, 0.07124435678265063, true, 0.09071532210549428),
    (false, 0.05216857461197572, true, 0.06794061706070262),
    (false, 0.05235381920184123, true, 0.02818101717909346),
    (false, 0.07569701245553526, false, 0.00634228544764946),
    (false, 0.10320125382718826, false, 0.02751486906644141),
    (false, 0.12122120969079088, false, 0.05434007312178933),
    (false, 0.13438969117200902, false, 0.09135218559713874),
    (false, 0.13534390437529981, false, 0.10437672041458675),
    (false, 0.11424128854188388, false, 0.08693450726462598),
    (false, 0.08166894518596159, false, 0.06949989431475120),
    (false, 0.04293976378555305, false, 0.05718625137421843),
    (true, 0.00933076320644409, true, 0.01728285211520138),
    (true, 0.06450430362918153, false, 0.02492994833691022),
    (true, 0.10187400687649277, false, 0.03578455940532403),
    (true, 0.11039763294094571, false, 0.03995523517573508),
    (true, 0.08557960776024547, false, 0.03482514309492527),
    (true, 0.02730881850805332, false, 0.00514750108411127),
];
/// Type 2's taps, b[1] to b[84].
#[allow(clippy::excessive_precision)]
const VINTAGE_STACK: [Tap; 84] = [
    (true, 1.31698250313308396, false, 0.08140616497621633),
    (true, 1.47229016949915326, false, 0.27680278993637253),
    (true, 1.30410109086044956, false, 0.35629113432046489),
    (true, 0.81766210474551260, false, 0.26808782337659753),
    (true, 0.19868872545506663, false, 0.11105517193919669),
    (false, 0.39115909132567039, false, 0.12630622002682679),
    (false, 0.76881891559343574, false, 0.40879849500403143),
    (false, 0.87146861782680340, false, 0.59529560488000599),
    (false, 0.79504575932563670, false, 0.60877047551611796),
    (false, 0.61653017622406314, false, 0.47662851438557335),
    (false, 0.40718195794382067, false, 0.24955839378539713),
    (false, 0.31794900040616203, false, 0.04169792259600613),
    (false, 0.41075032540217843, true, 0.00368483996076280),
    (false, 0.56901352922170667, false, 0.11027360805893105),
    (false, 0.62443222391889264, false, 0.22198075154245228),
    (false, 0.53462856723129204, false, 0.22933544545324852),
    (false, 0.34441703361995046, false, 0.12956809502269492),
    (false, 0.13947052337867882, true, 0.00339775055962799),
    (true, 0.03771252648928484, false, 0.10863931549251718),
    (true, 0.18280210770271693, false, 0.17413646599296417),
    (true, 0.24621986701761467, false, 0.14547053270435095),
    (true, 0.22347075142737360, false, 0.02493869490104031),
    (true, 0.14346348482123716, true, 0.11284054747963246),
    (true, 0.00834364862916028, true, 0.24284684053733926),
    (false, 0.11559740296078347, false, 0.32623054435304538),
    (false, 0.18067604561283060, false, 0.32311481551122478),
    (false, 0.22927997789035612, false, 0.26991539052832925),
    (false, 0.28487666578669446, false, 0.22437227250279349),
    (false, 0.31992973037153838, false, 0.15289876100963865),
    (false, 0.35174606303520733, false, 0.05656293023086628),
    (false, 0.36894898011375254, true, 0.04333925421463558),
    (false, 0.32567576055307507, true, 0.14594589410921388),
    (false, 0.27440135050585784, true, 0.15529667398122521),
    (false, 0.21998973785078091, true, 0.05083553737157104),
    (false, 0.10323624876862457, false, 0.04651829594199963),
    (true, 0.02091603687851074, true, 0.12000046818439322),
    (true, 0.11344930914138468, true, 0.17697142512225839),
    (true, 0.22766779627643968, true, 0.13645102964003858),
    (true, 0.38378309953638229, false, 0.01997653307333791),
    (true, 0.52789400804568076, false, 0.21409137428422448),
    (true, 0.55444630296938280, false, 0.32331980931576626),
    (true, 0.42333237669264601, false, 0.26855847463044280),
    (true, 0.21942831522035078, false, 0.12051365248820624),
    (false, 0.00584169427830633, false, 0.03706970171280329),
    (false, 0.24279799124660351, false, 0.17296440491477982),
    (false, 0.40173760787507085, false, 0.21717989835163351),
    (false, 0.43930035724188155, false, 0.16425928481378199),
    (false, 0.41067765934041811, false, 0.10390115786636855),
    (false, 0.34409235547165967, false, 0.07268159377411920),
    (false, 0.26542883122568151, false, 0.05483457497365785),
    (false, 0.22024754776138800, false, 0.06484897950087598),
    (false, 0.20394367993632415, false, 0.08746309731952180),
    (false, 0.17565242431124092, false, 0.07611309538078760),
    (false, 0.10116623231246825, false, 0.00642818706295112),
    (false, 0.00782648272053632, true, 0.08004141267685004),
    (true, 0.05059046006747323, false, 0.12436676387548490),
    (true, 0.06241531553254467, false, 0.11530779547021434),
    (true, 0.04952694587101836, false, 0.08340945324333944),
    (true, 0.00843873294401687, false, 0.03279659052562903),
    (false, 0.05161338949440241, false, 0.03428181149163798),
    (false, 0.08165520146902012, false, 0.08196746092283110),
    (false, 0.06639532849935320, false, 0.09797462781896329),
    (false, 0.02953430910661621, false, 0.09175612938515763),
    (true, 0.00741058547442938, true, 0.05442091048731967),
    (true, 0.01832866125391727, true, 0.00306243693643687),
    (true, 0.00526964230373573, false, 0.04364102661136410),
    (false, 0.00300984373848200, true, 0.09742737841278880),
    (false, 0.00413616769576694, true, 0.14380661694523073),
    (false, 0.00588769034931419, true, 0.16012843578892538),
    (false, 0.00688588239450581, true, 0.14074464279305798),
    (false, 0.02277307992926315, true, 0.07914752191801366),
    (false, 0.04627166091180877, false, 0.00192787268067208),
    (false, 0.05562045897455786, false, 0.05932868727665747),
    (false, 0.05134243784922165, false, 0.08245334798868090),
    (false, 0.04719409472239919, false, 0.07498680629253825),
    (false, 0.05889738914266415, false, 0.06116127018043697),
    (false, 0.09428363535111127, false, 0.06535868867863834),
    (false, 0.15181756953225126, false, 0.08982979655234427),
    (false, 0.20878969456036670, false, 0.10761070891499538),
    (false, 0.22647885581813790, false, 0.08462542510349125),
    (false, 0.19723482443646323, false, 0.02665160920736287),
    (false, 0.16441643451155163, true, 0.02314691954338197),
    (false, 0.15201914054931515, true, 0.04424903493886839),
    (false, 0.15454370641307855, true, 0.04223203797913008),
];
/// Type 3's taps, b[1] to b[85].
#[allow(clippy::excessive_precision)]
const BOUTIQUE_STACK: [Tap; 85] = [
    (true, 1.30406584776167445, false, 0.01410622186823351),
    (true, 1.09350974154373559, true, 0.34478044709202327),
    (true, 0.52285510059938256, true, 0.84225842837363574),
    (false, 0.00018126260714707, false, 1.02446537989058117),
    (false, 0.34943699771860115, false, 0.84094709567790016),
    (false, 0.53068048407937285, false, 0.49231169327705593),
    (false, 0.48631669406792399, false, 0.08965111766223610),
    (false, 0.28099201947014130, true, 0.23921137841068607),
    (false, 0.10333290012666248, true, 0.35058962687321482),
    (false, 0.06605032198166226, true, 0.23447405567823365),
    (false, 0.10485808661261729, true, 0.05025985449763527),
    (false, 0.13231190973014911, false, 0.05484648240248013),
    (false, 0.12926184767180304, false, 0.04054223744746116),
    (false, 0.13802696739839460, true, 0.01876754906568237),
    (false, 0.16548980700926913, true, 0.06772130758771169),
    (false, 0.14469310965751475, true, 0.10590928840978781),
    (false, 0.07838457396093310, true, 0.13120101199677947),
    (false, 0.05123031606187391, true, 0.13883400806512292),
    (false, 0.08906103481939850, true, 0.07840461228402337),
    (false, 0.13939265522625241, true, 0.01194366471800457),
    (false, 0.14957600717294034, true, 0.07687598594361914),
    (false, 0.14112708654047090, true, 0.20118461131186977),
    (false, 0.14961020766492997, true, 0.30005716443826147),
    (false, 0.16130382224652270, true, 0.40459872030013055),
    (false, 0.15679868471080052, true, 0.47292767226083465),
    (false, 0.16456530552807727, true, 0.45182121471666481),
    (false, 0.16852385701909278, true, 0.38272684270752266),
    (false, 0.13317562760966850, true, 0.28829580273670768),
    (false, 0.09396196532150952, true, 0.18886898332071317),
    (false, 0.10133496956734221, true, 0.11158788414137354),
    (false, 0.16097596389376778, true, 0.02621299102374547),
    (false, 0.21419006394821866, false, 0.03585678078834797),
    (false, 0.21273234570555244, false, 0.02574469802924526),
    (false, 0.16934948798707830, true, 0.01354331184333835),
    (false, 0.11970436472852493, true, 0.04242183865883427),
    (false, 0.09329023656747724, true, 0.06890873292358397),
    (false, 0.10255328436608116, true, 0.11482972519137427),
    (false, 0.13883223352796811, true, 0.18016014431438840),
    (false, 0.16532844286979087, true, 0.24521957638633446),
    (false, 0.16254607738965438, true, 0.25669472097572482),
    (false, 0.15353207135544752, true, 0.15048064682912729),
    (false, 0.13039046390746015, false, 0.00200335414623601),
    (false, 0.06707245032180627, false, 0.06498125592578702),
    (true, 0.01427326441869788, true, 0.01940451360783622),
    (true, 0.06151238306578224, false, 0.07335755969763329),
    (true, 0.04685840498892526, false, 0.14258849371688248),
    (false, 0.00950136304466093, true, 0.14379354707665129),
    (false, 0.06245771575493557, true, 0.07639718586346110),
    (false, 0.07159593175777741, false, 0.00595536565276915),
    (false, 0.03167929390245019, false, 0.03856769526301793),
    (true, 0.01890898565110766, true, 0.00760539424271147),
    (true, 0.04926161137832240, false, 0.06411014430053390),
    (true, 0.05768814623421683, false, 0.15068618173358578),
    (true, 0.06144258297076708, false, 0.21200636329120301),
    (true, 0.06348341960185613, false, 0.19620269813094307),
    (true, 0.04877736350310589, false, 0.11864999881200111),
    (true, 0.01010950997574472, false, 0.02630070679113791),
    (false, 0.02929178864801191, false, 0.04439260202207482),
    (false, 0.03484517126321562, false, 0.04508635396034735),
    (false, 0.00547176780437610, false, 0.00205637806941426),
    (true, 0.02278296865283977, false, 0.00063732526427685),
    (true, 0.02688982591366477, true, 0.05333738901586284),
    (true, 0.01942012754957055, true, 0.10942832669749143),
    (true, 0.01572585258756565, true, 0.11189204189054594),
    (true, 0.01490550715016034, true, 0.04449822818925343),
    (true, 0.01715683226376727, false, 0.06944648050933899),
    (true, 0.02822659878011318, false, 0.17843652160132820),
    (true, 0.03758307610456144, false, 0.21986013433664692),
    (true, 0.03275008021608433, false, 0.15869878676112170),
    (true, 0.01855749786752354, false, 0.02337224995718105),
    (true, 0.00217095395782931, true, 0.10971764224593601),
    (false, 0.01851381451105007, false, 0.17214910008793413),
    (false, 0.04722574936345419, false, 0.14341588977845254),
    (false, 0.07151540514482006, false, 0.04684695724814321),
    (false, 0.06827195484995092, true, 0.07022207121861397),
    (false, 0.03290227240464227, true, 0.16328400808152735),
    (true, 0.01043861198275382, false, 0.20184486126076279),
    (true, 0.03236563559476477, false, 0.17125821306380920),
    (true, 0.02040121529932702, false, 0.09103660189829657),
    (false, 0.00509649513318102, true, 0.01170360991547489),
    (false, 0.01388353426600228, false, 0.03588955538451771),
    (false, 0.00523671715033842, false, 0.07068798057534148),
    (true, 0.00665852487721137, true, 0.11666210640054926),
    (true, 0.01593540832939290, true, 0.15844892856402149),
    (true, 0.02080509201836796, true, 0.17186274420065850),
];
/// Type 4's taps, b[1] to b[87].
#[allow(clippy::excessive_precision)]
const LARGE_COMBO: [Tap; 87] = [
    (true, 1.31819680801404560, true, 0.00362521700518292),
    (true, 1.37738284126127919, true, 0.14134596126256205),
    (true, 1.09957637225311622, true, 0.33199581815501555),
    (true, 0.62025358899656258, true, 0.37476042042088142),
    (true, 0.12926194402137478, true, 0.24702655568406759),
    (false, 0.28927985011367602, false, 0.13289168298307708),
    (false, 0.56518146339033448, false, 0.11026641793526121),
    (false, 0.59843200696815069, false, 0.10139909232154271),
    (false, 0.45219971861789204, false, 0.13313355255903159),
    (false, 0.32520490032331351, false, 0.29009061730364216),
    (false, 0.29773131872442909, false, 0.45307495356996669),
    (false, 0.31738895975218867, false, 0.43198591958928922),
    (false, 0.33336150604703757, false, 0.24240412850274029),
    (false, 0.32461638442042151, false, 0.02779297492397464),
    (false, 0.27812829473787770, true, 0.15565718905032455),
    (false, 0.19413454458668097, true, 0.32087693535188599),
    (false, 0.12378036344480114, true, 0.37736575956794161),
    (false, 0.12550494837257106, true, 0.25593811142722300),
    (false, 0.17725736033713696, true, 0.07708896413593636),
    (false, 0.22023699647700670, false, 0.01600371273599124),
    (false, 0.21987645486953747, true, 0.00973336938352798),
    (false, 0.15014276479707978, true, 0.11602269600138954),
    (false, 0.05176520203073560, true, 0.20383164255692698),
    (false, 0.04276687165294867, true, 0.17785002166834518),
    (false, 0.15951546388137597, true, 0.06748854885822464),
    (false, 0.30211952144352616, false, 0.03440494237025149),
    (false, 0.36462803375134506, false, 0.05874284362202409),
    (false, 0.32283960219377539, true, 0.01189623197958362),
    (false, 0.19245178663350720, true, 0.11088858383712991),
    (true, 0.00681589563349590, false, 0.16314250963457660),
    (true, 0.20927798345622584, false, 0.16952981620487462),
    (true, 0.25638846543430976, false, 0.11462562122281153),
    (true, 0.04584495673888605, true, 0.04669671229804190),
    (false, 0.25221561978187662, false, 0.19250758741703761),
    (false, 0.35662801992424953, false, 0.12244680002787561),
    (false, 0.21498114329314663, true, 0.12152120956991189),
    (true, 0.00968605571673376, false, 0.30597812512858558),
    (true, 0.18029119870614621, false, 0.31569386468576782),
    (true, 0.22744437185251629, false, 0.18028438460422197),
    (true, 0.09725687638959078, true, 0.05479918522830433),
    (false, 0.17970389267353537, false, 0.29222750363124067),
    (false, 0.42371969704763018, false, 0.34924957781842314),
    (false, 0.43313266755788055, false, 0.11503731970288061),
    (false, 0.22178165627851801, true, 0.25002925550036226),
    (false, 0.00410198176852576, true, 0.43283281457037676),
    (true, 0.09072426344812032, false, 0.35318250460706446),
    (true, 0.08405839183965140, false, 0.16936391987143717),
    (false, 0.01110419756114383, false, 0.01247164991313877),
    (false, 0.18593334646855278, false, 0.14513260199423966),
    (false, 0.33665010871497486, false, 0.14456206192169668),
    (false, 0.32644968491439380, true, 0.01594380759082303),
    (false, 0.14855437679485431, true, 0.23555511219002742),
    (true, 0.05113019250820622, false, 0.35556617126595202),
    (true, 0.12915754942362243, false, 0.28571671825750300),
    (true, 0.07406865846069306, false, 0.10543886479975995),
    (false, 0.03669573814193980, false, 0.03194267657582078),
    (false, 0.13429103278009327, false, 0.06145796486786051),
    (false, 0.17884021749974641, false, 0.00156626902982124),
    (false, 0.16138212225178239, true, 0.09402070836837134),
    (false, 0.10867028245257521, true, 0.15407963447815898),
    (false, 0.06312416389213464, true, 0.11241095544179526),
    (false, 0.05826376574081994, false, 0.03635253545701986),
    (false, 0.07991631148258237, false, 0.18041947557579863),
    (false, 0.07777397532506500, false, 0.20817156738202205),
    (false, 0.03812528734394271, false, 0.13679963125162486),
    (true, 0.00204900323943951, true, 0.04009000730101046),
    (true, 0.01779599498119764, false, 0.04218637577942354),
    (true, 0.00950301949319113, false, 0.07908911305044238),
    (false, 0.04283600714814891, true, 0.02716262334097985),
    (false, 0.14478320837041933, false, 0.08823515277628832),
    (false, 0.23250267035795688, false, 0.15334197814956568),
    (false, 0.22369031446225857, false, 0.08550989980799503),
    (false, 0.11142757883989868, true, 0.08321482928259660),
    (true, 0.02752318631713307, false, 0.25252906099212968),
    (true, 0.11940028414727490, false, 0.34358127205009553),
    (true, 0.12702057126698307, false, 0.31808560130583663),
    (true, 0.03639067777025356, false, 0.17970282734717846),
    (false, 0.11389848143835518, true, 0.00470616711331971),
    (false, 0.23024072979374310, false, 0.09772245468884058),
    (false, 0.24389015061112601, false, 0.09600959885615798),
    (false, 0.16680269075295703, false, 0.05194978963662898),
    (false, 0.05108041495077725, false, 0.01796071525570735),
    (true, 0.06489835353859555, false, 0.00808013770331126),
    (true, 0.15481511440233464, false, 0.02674063848284838),
    (true, 0.18620867857907253, false, 0.01786423699465214),
    (true, 0.13879832139055756, true, 0.01584446839973597),
    (true, 0.04878235109120615, true, 0.02962866516075816),
];
/// Type 5's taps, b[1] to b[82].
#[allow(clippy::excessive_precision)]
const SMALL_COMBO: [Tap; 82] = [
    (true, 1.42133070619855229, false, 0.18270903813104500),
    (true, 1.47209686171873821, false, 0.27954009590498585),
    (true, 1.34648011331265294, false, 0.47178343556301960),
    (true, 0.82133804036124580, false, 0.41060189990353935),
    (true, 0.21628057120466901, false, 0.26062442734317454),
    (false, 0.30306716082877883, true, 0.10067648425439185),
    (false, 0.69484313178531876, false, 0.09655574841702286),
    (false, 0.88320822356980833, false, 0.26501644327144314),
    (false, 0.81326147029423723, false, 0.31115926837054075),
    (false, 0.56728759049069222, false, 0.23304233545561287),
    (false, 0.33340326645198737, false, 0.12361361388240180),
    (false, 0.20280263733605616, false, 0.03531960962500105),
    (false, 0.15864533788751345, true, 0.00355160825317868),
    (false, 0.12544767480555119, true, 0.01979010423176500),
    (false, 0.06666788902658917, true, 0.00188830739903378),
    (true, 0.02977793355081072, true, 0.02304216615605394),
    (true, 0.12821526330916558, true, 0.02636238376777800),
    (true, 0.19933812710210136, false, 0.02932657234709721),
    (true, 0.18346460191225772, false, 0.12859581955080629),
    (false, 0.00088697526755385, true, 0.15855257539277415),
    (false, 0.28904286712096761, true, 0.06226286786982616),
    (false, 0.49133546282552537, false, 0.06512851581813534),
    (false, 0.52908013030763046, false, 0.13606992188523465),
    (false, 0.45897241332311706, false, 0.15527194946346906),
    (false, 0.35535938629924352, false, 0.13634771941703441),
    (false, 0.26185269405237693, false, 0.08736651482771546),
    (false, 0.19997351944186473, false, 0.01714565029656306),
    (false, 0.18894054145105646, true, 0.04557612705740050),
    (false, 0.24043993691153928, true, 0.05267500387081067),
    (false, 0.29191852873822671, true, 0.01922151122971644),
    (false, 0.29399783430587761, false, 0.02238952856106585),
    (false, 0.26662219155294159, false, 0.07760819463416335),
    (false, 0.20881206667122221, false, 0.11930017354479640),
    (false, 0.12916658879944876, false, 0.11798638949823513),
    (false, 0.07678815166012012, false, 0.06826864734598684),
    (false, 0.08568505484529348, false, 0.00510459741104792),
    (false, 0.13613615872486634, true, 0.02288223583971244),
    (false, 0.17426657494209266, true, 0.02723737220296440),
    (false, 0.17343619261009030, true, 0.01412920547179825),
    (false, 0.14548368977428555, false, 0.02640418940455951),
    (false, 0.10485295885802372, false, 0.06334665781931498),
    (false, 0.06632268974717079, false, 0.05960343688612868),
    (false, 0.06915692039882040, false, 0.03541337869596061),
    (false, 0.11889611687783583, false, 0.02250608307287119),
    (false, 0.14598456370320673, true, 0.00280345943128246),
    (false, 0.12312084125613143, true, 0.04947283933434576),
    (false, 0.11379940289994711, true, 0.06590080966570636),
    (false, 0.12963290754003182, true, 0.02597647654256477),
    (false, 0.12723837402978638, false, 0.04942071966927938),
    (false, 0.09185015882996231, false, 0.10420810015956679),
    (false, 0.04011592913036545, false, 0.10234174227772008),
    (true, 0.00992597785057113, true, 0.05674042373836896),
    (true, 0.04921452178306781, false, 0.00222698867111080),
    (true, 0.06096504883783566, false, 0.04040426549982253),
    (true, 0.04113530718724200, false, 0.04190143593049960),
    (true, 0.01292699017654650, false, 0.01121994018532499),
    (false, 0.00437123132431870, false, 0.02482497612289103),
    (false, 0.02090571264211918, false, 0.03732746039260295),
    (false, 0.04749751678612051, false, 0.02960060937328099),
    (false, 0.07675095194206227, false, 0.02241927084099648),
    (false, 0.08879414028581609, false, 0.01144281133042115),
    (false, 0.07378854974999530, true, 0.02518742701599147),
    (false, 0.04677309194488959, true, 0.08984657372223502),
    (false, 0.02911874044176449, true, 0.14202665940555093),
    (false, 0.02103564720234969, true, 0.14640411976171003),
    (false, 0.01940626429101940, true, 0.10867274382865903),
    (false, 0.03965401793931531, true, 0.04775225375522835),
    (false, 0.08102486457314527, false, 0.03204447425666343),
    (false, 0.11794849372825778, false, 0.12755667382696789),
    (false, 0.11946469076758266, false, 0.20151394599125422),
    (false, 0.07404630324668053, false, 0.21300634351769704),
    (false, 0.00477584437144086, false, 0.16864707684978708),
    (true, 0.05924822014377220, true, 0.09394651445109450),
    (true, 0.10060989907457370, true, 0.00419196431884887),
    (true, 0.10817907203844988, false, 0.07459664480796091),
    (true, 0.08701102204768002, false, 0.11129477437630560),
    (true, 0.05673785623180162, false, 0.10638640242375266),
    (true, 0.02944190197442081, false, 0.08499792583420167),
    (true, 0.01570145445652971, false, 0.06190456843465320),
    (true, 0.02770233032476748, false, 0.04573713136865480),
    (true, 0.05417160459175360, false, 0.03965651064634598),
    (true, 0.06080831637644498, false, 0.02909500789113911),
];
/// Type 6's taps, b[1] to b[81].
#[allow(clippy::excessive_precision)]
const BASS: [Tap; 81] = [
    (true, 1.35472031405494242, true, 0.00220914099195157),
    (true, 1.63534207755253003, false, 0.11406232654509685),
    (true, 1.82334575691525869, false, 0.42647194712964054),
    (true, 1.86156386235405868, false, 0.76744187887586590),
    (true, 1.67332739338852599, false, 0.95161997324293013),
    (true, 1.25054130794899021, false, 0.98410433514572859),
    (true, 0.70049121047281737, false, 0.87375612110718992),
    (true, 0.15291791448081560, false, 0.61195266024519046),
    (false, 0.37301992914152693, true, 0.16755422915252094),
    (false, 0.76568539228498433, false, 0.28554435228965386),
    (false, 0.95726568749937369, false, 0.61659719162806048),
    (false, 1.01273552193911032, false, 0.81827288407943954),
    (false, 0.93920108117234447, false, 0.80077111864205874),
    (false, 0.79831898832953974, false, 0.65814750339694406),
    (false, 0.64200088100452313, false, 0.46135833001232618),
    (false, 0.48807302802822128, false, 0.15506178974799034),
    (false, 0.36545171501947982, true, 0.16126103769376721),
    (false, 0.31469581455759105, true, 0.32250870039053953),
    (false, 0.36893534817945800, true, 0.25409418897237473),
    (false, 0.41092557722975687, true, 0.13114730488878301),
    (false, 0.38584044480710594, true, 0.06825323739722661),
    (false, 0.33378434007178670, true, 0.04144255489164217),
    (false, 0.26144203061699706, true, 0.06031313105098152),
    (false, 0.25818342000920502, true, 0.03642289242586355),
    (false, 0.28096018498822661, true, 0.00976973667327174),
    (false, 0.25845682019095384, true, 0.02749015358080831),
    (false, 0.26655607865953096, false, 0.00329839675455690),
    (false, 0.30590085026938518, false, 0.07375043215328811),
    (false, 0.32875683916470899, false, 0.12454134857516502),
    (false, 0.38166643180506560, false, 0.19973911428609989),
    (false, 0.49068186937289598, false, 0.34785166842136384),
    (false, 0.60274753867622777, false, 0.48685038872711034),
    (false, 0.65944678627090636, false, 0.49844657885975518),
    (false, 0.64488955808717285, false, 0.40514406499806987),
    (false, 0.55818730353434354, false, 0.28029870614987346),
    (false, 0.43110859113387556, false, 0.15373504582939335),
    (false, 0.37726894966096269, false, 0.11570983506028532),
    (false, 0.39953242355200935, false, 0.17879231130484088),
    (false, 0.36726676379100875, false, 0.22013553023983223),
    (false, 0.27187029469227386, false, 0.18461171768478427),
    (false, 0.21109334552321635, false, 0.14497481318083569),
    (false, 0.19808797405293213, false, 0.14916579928186940),
    (false, 0.16287926785495671, false, 0.15146098461120627),
    (false, 0.11086621477163359, false, 0.13182973443924018),
    (false, 0.07531043236890560, false, 0.08062172796472888),
    (false, 0.01747364473230771, true, 0.02201865873632456),
    (true, 0.03080279125662693, false, 0.08721756240972101),
    (true, 0.02354148659185142, false, 0.06376361763053796),
    (false, 0.02835772372098715, true, 0.00589978513642627),
    (false, 0.08983370744565244, false, 0.02350960427706536),
    (false, 0.14148947620055380, false, 0.03329826628693369),
    (false, 0.17576502674572581, false, 0.06507546651241880),
    (false, 0.17168865666573860, false, 0.07734801128437317),
    (false, 0.14107027738292105, false, 0.03136459344220402),
    (false, 0.12287163395380074, true, 0.01933408169185258),
    (false, 0.12276622398112971, true, 0.01983508766241737),
    (false, 0.12349721440213673, false, 0.01111031415304768),
    (false, 0.08649454142716655, true, 0.02252815645513927),
    (false, 0.00953083685474757, true, 0.13778878548343007),
    (true, 0.06045983158868478, false, 0.23966318224935096),
    (true, 0.09053229817093242, false, 0.27190119941572544),
    (true, 0.08112662178843048, false, 0.22456862606452327),
    (true, 0.07503525686243730, false, 0.14330154410548213),
    (true, 0.07372595404399729, false, 0.06185193766408734),
    (true, 0.06073789200080433, true, 0.01261857435786178),
    (true, 0.04616712695742254, true, 0.05851771967084609),
    (true, 0.01036235510345900, true, 0.08286534414423796),
    (false, 0.03708389413229191, false, 0.06695282381039531),
    (false, 0.07092204876981217, false, 0.01915829199112784),
    (false, 0.09443579589460312, true, 0.01210082455316246),
    (false, 0.07824038577769601, true, 0.06121988546065113),
    (false, 0.00854730633079399, true, 0.14468518752295506),
    (true, 0.06845589924191028, false, 0.18902431382592944),
    (true, 0.10351569998375465, false, 0.13204443060279647),
    (true, 0.10513368758532179, false, 0.02993199294485649),
    (true, 0.08896978950235003, true, 0.04074499273825906),
    (true, 0.03697537734050980, true, 0.09217751130846838),
    (false, 0.04014322441280276, false, 0.14062297149365666),
    (false, 0.10505934581398618, false, 0.16988861157275814),
    (false, 0.13937661651676272, false, 0.15083294570551492),
    (false, 0.13183458845108439, false, 0.06657454442471208),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut Cabs, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn each_type_is_its_own_cabinet() {
        // A click through each type at full tone: six different impulses, each ringing on past
        // the click, and the same in both channels but for the noise of their silence.
        let mut impulses = Vec::new();
        for kind in 0..6 {
            let mut cabs = Cabs::new(44_100.0);
            cabs.set(0, kind as f32 / 6.0 + 0.05);
            cabs.set(1, 1.0);
            cabs.begin();
            assert_eq!(cabs.speaker, kind + 1);
            let out = run(&mut cabs, |t| if t == 8 { 0.5 } else { 0.0 }, 200);
            let most = out.iter().map(|s| (s[0] - s[1]).abs()).fold(0.0, f32::max);
            // Apart only by how each channel's head bump chatters about 0 by its DC block, a few
            // hundred-thousandths, on its own tiny noise.
            assert!(most < 1e-4, "{most}");
            assert!(out[40..].iter().any(|s| s[0].abs() > 1e-4), "type {kind} rings on");
            impulses.push(out.iter().map(|s| s[0]).collect::<Vec<f32>>());
        }
        for i in 0..6 {
            for j in i + 1..6 {
                let apart: f32 = impulses[i].iter().zip(&impulses[j]).map(|(x, y)| (x - y).abs()).sum();
                assert!(apart > 1e-3, "{i} {j}");
            }
        }
    }

    #[test]
    fn the_last_clamp_holds_a_step_to_its_slew() {
        // With no colour and no head bump, a step of 0.9 comes up no faster than the last clamp
        // lets it, sqrt(cbrt(threshold)) a sample before the trim, and gets there; the
        // antialiasing, which adds back what the first clamps took, dips it below 0 first.
        let mut cabs = Cabs::new(44_100.0);
        cabs.set(1, 0.0);
        cabs.set(2, 0.5);
        cabs.set(4, 0.0);
        cabs.set(5, 1.0);
        cabs.begin();
        let most = cabs.settings.post_threshold / cabs.settings.post_trim;
        assert!(most < 0.8, "{most}");
        let out = run(&mut cabs, |t| if t >= 100 { 0.9 } else { 0.0 }, 400);
        for t in 1..400 {
            let rise = f64::from(out[t][0] - out[t - 1][0]);
            assert!(rise <= most + 1e-6, "{t} {rise} {most}");
        }
        assert!(out[399][0] > 0.8, "{}", out[399][0]);
    }

    #[test]
    fn output_at_zero_is_silence() {
        let mut cabs = Cabs::new(48_000.0);
        cabs.set(5, 0.0);
        let out = run(&mut cabs, |t| libm::sinf(t as f32 * 0.05) * 0.5, 2000);
        // Only the dither of a sample at 0, far below anything heard.
        assert!(out.iter().all(|s| s[0].abs() < 1e-7 && s[1].abs() < 1e-7));
    }
}
