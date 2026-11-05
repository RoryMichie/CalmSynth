//! The sixteen FX slots: each as the SXT effect or Airwindows module of its type, its parameters
//! mapped as each module's header says, in Surge's places (docs/surge.md, section 6).
//!
//! Every effect of Surge's mixes its own dry sound, and so does every module made for one, so a
//! slot's module takes the place of the sound it is fed: its output is the slot's. Each parameter
//! an input stands for is a target (`Builder::target`), with the conversion from Surge's stored
//! value to the input's, so that Surge's routings reach it; one that Surge has deactivated, where
//! the module has a switch for it instead, is set but not a target.
//!
//! Tempo sync: a module with a tempo-sync setting (the delays, chorus, flanger, phaser, rotary
//! speaker, and ensemble, whose every hertz input that is not a pitch is a rate) is synced where
//! any of its Surge parameters is, as Surge scales a synced value by the tempo over 120 and the
//! module every rate and time alike; a parameter of it Surge does not sync is then held at its
//! value at the patch's tempo. Elsewhere a synced value is taken at the patch's tempo.

use super::{Builder, Conv, number, option};
use crate::patch::{FX_TYPES, Param, Patch};

/// The rate Surge's damping coefficients are per sample at, which the reverbs' hertz stand for.
const SURGE_RATE: f64 = 48_000.0;

/// The effect in a slot (0 to 15, fx1 to fx16), fed from `input`: gives its sound's last module
/// and output, None where there is no effect (the slot empty, disabled, or bypassed).
pub(super) fn slot(b: &mut Builder, slot: usize, input: &(String, String)) -> Option<(String, String)> {
    let patch = b.patch;
    let kind = patch.fx(slot).kind();
    if kind <= 0 {
        return None;
    }
    let name = crate::patch::FX_SLOTS[slot];
    let type_name = FX_TYPES.get(kind as usize).copied().unwrap_or("?");
    if patch.param("fx_disable").is_some_and(|p| p.value.i() & (1 << slot) != 0) {
        b.say(format!("{name}: {type_name}, disabled in Surge, left out."));
        return None;
    }
    if patch.param("fx_bypass").is_some_and(|p| p.value.i() == 3) {
        return None;
    }
    let (kind_key, label) = match kind {
        1 => ("delay xt", "the delay XT".to_string()),
        2 => ("classic reverb", "the classic reverb".to_string()),
        3 => ("phaser xt", "the phaser XT".to_string()),
        4 => ("rotary speaker", "the rotary speaker".to_string()),
        5 => ("distortion xt", "the distortion XT".to_string()),
        6 => ("eq xt", "the EQ XT".to_string()),
        7 => ("frequency shifter xt", "the frequency shifter XT".to_string()),
        8 => ("conditioner", "the conditioner".to_string()),
        9 => ("chorus xt", "the chorus XT".to_string()),
        10 => ("vocoder xt", "the vocoder XT".to_string()),
        11 => ("lush reverb", "the lush reverb".to_string()),
        12 => ("flanger xt", "the flanger XT".to_string()),
        13 => ("ring modulator xt", "the ring modulator XT".to_string()),
        14 => {
            let streamed = patch.fx(slot).param(0).value.i();
            match airwindows_effect(streamed) {
                Some(info) => (info.key, format!("Airwindows {}", info.title)),
                None => {
                    b.say(format!(
                        "{name}: Airwindows, its effect {streamed} not one Surge plays (a NoOp), so the sound passes."
                    ));
                    return None;
                }
            }
        }
        15 => ("neuron", "the neuron".to_string()),
        16 => ("graphic eq", "the graphic EQ".to_string()),
        17 => ("resonator xt", "the resonator XT".to_string()),
        18 => ("chow", "the chow".to_string()),
        19 => ("exciter", "the exciter".to_string()),
        20 => ("ensemble", "the ensemble".to_string()),
        21 => ("combulator", "the combulator".to_string()),
        22 => ("nimbus", "Nimbus".to_string()),
        23 => ("tape xt", "the tape XT".to_string()),
        24 => ("treemonster", "the treemonster".to_string()),
        25 => ("waveshaper effect", "the waveshaper effect".to_string()),
        26 => ("mid-side tool", "the mid-side tool".to_string()),
        27 => ("spring reverb", "the spring reverb".to_string()),
        28 => ("bonsai", "the bonsai".to_string()),
        29 => {
            b.say(format!(
                "{name}: Audio Input, which brings the host's input into the chain, has no CalmSynth module; the sound passes."
            ));
            return None;
        }
        30 => ("floaty delay", "the floaty delay".to_string()),
        31 => ("convolution", "the convolution".to_string()),
        _ => {
            b.say(format!("{name}: effect type {kind}, unknown, left out."));
            return None;
        }
    };
    let stem = format!("{} {type_name}", name.replace("FX ", ""));
    let module = b.fresh(&stem);
    b.add(kind_key, &module, None);
    b.voicing(&module, false);
    b.connect(&input.0, &input.1, &module, "audio");
    b.say(format!("{name}: {type_name}, as {label}."));
    let tempo = if patch.tempo > 0.0 { patch.tempo } else { 120.0 };
    let fx = Fx { patch, slot, m: module.clone(), slot_name: name, tempo };
    match kind {
        1 => delay(b, &fx),
        2 => reverb1(b, &fx),
        3 => phaser(b, &fx),
        4 => rotary(b, &fx),
        5 => distortion(b, &fx),
        6 => eq(b, &fx),
        7 => frequency_shifter(b, &fx),
        8 => conditioner(b, &fx),
        9 => chorus(b, &fx),
        10 => vocoder(b, &fx),
        11 => reverb2(b, &fx),
        12 => flanger(b, &fx),
        13 => ring_modulator(b, &fx),
        14 => airwindows(b, &fx, kind_key),
        15 => neuron(b, &fx),
        16 => graphic_eq(b, &fx),
        17 => resonator(b, &fx),
        18 => chow(b, &fx),
        19 => exciter(b, &fx),
        20 => ensemble(b, &fx),
        21 => combulator(b, &fx),
        22 => nimbus(b, &fx),
        23 => tape(b, &fx),
        24 => treemonster(b, &fx),
        25 => waveshaper(b, &fx),
        26 => ms_tool(b, &fx),
        27 => spring(b, &fx),
        28 => bonsai(b, &fx),
        30 => floaty_delay(b, &fx),
        31 => convolution(b, &fx),
        _ => {}
    }
    Some((module, "audio".into()))
}

/// A slot being made: the patch, the slot, its module, and the patch's tempo.
struct Fx<'a> {
    patch: &'a Patch,
    slot: usize,
    m: String,
    slot_name: &'static str,
    tempo: f64,
}

impl<'a> Fx<'a> {
    /// A parameter's streaming name: "fx1_p3".
    fn name(&self, k: usize) -> String {
        format!("fx{}_p{k}", self.slot + 1)
    }

    fn p(&self, k: usize) -> &'a Param {
        self.patch.fx(self.slot).param(k)
    }

    fn f(&self, k: usize) -> f64 {
        self.p(k).value.f() as f64
    }

    fn i(&self, k: usize) -> i32 {
        self.p(k).value.i()
    }

    /// The parameter's extension: `by` where it is extended, else 1.
    fn ext(&self, k: usize, by: f64) -> f64 {
        if self.p(k).extend_range { by } else { 1.0 }
    }

    /// Sets an input from a parameter and keeps it as the parameter's target.
    fn t(&self, b: &mut Builder, k: usize, input: &str, conv: Conv) {
        b.target(&self.name(k), &self.m, input, conv);
    }

    /// As `t`, `base` added to Surge's value before the conversion.
    fn tb(&self, b: &mut Builder, k: usize, input: &str, conv: Conv, base: f64) {
        b.target_from(&self.name(k), &self.m, input, conv, base);
    }

    /// Sets an input from a parameter through a conversion no `Conv` is: the input rests at
    /// `f(v)`, and a routing moves it along the line tangent there.
    fn bent(&self, b: &mut Builder, k: usize, input: &str, f: impl Fn(f64) -> f64) {
        let conv = tangent(&f, self.f(k));
        self.t(b, k, input, conv);
    }

    fn set(&self, b: &mut Builder, input: &str, v: f64) {
        b.set(&self.m, input, v);
    }

    fn switch(&self, b: &mut Builder, setting: &str, on: bool) {
        b.setting(&self.m, setting, if on { "on" } else { "off" });
    }

    /// A choice setting by the option's index, as the module of `kind` names it.
    fn choice(&self, b: &mut Builder, kind: &str, setting: &str, at: i32) {
        b.setting(&self.m, setting, &option(kind, &[], setting, at.max(0) as usize));
    }

    /// Whether any of these parameters is tempo-synced in Surge.
    fn any_synced(&self, ks: &[usize]) -> bool {
        ks.iter().any(|&k| self.p(k).temposync)
    }

    /// Turns the module's tempo sync on where any of its time and rate parameters `ks` is synced
    /// in Surge, saying where one that is not is held at the patch's tempo. Gives whether it did.
    fn module_sync(&self, b: &mut Builder, ks: &[usize]) -> bool {
        let synced = self.any_synced(ks);
        if synced {
            b.setting(&self.m, "tempo sync", "on");
            if ks.iter().any(|&k| !self.p(k).temposync) {
                b.say(format!(
                    "{}: tempo sync is the module's whole; its times and rates Surge does not sync are held at the patch's tempo, {} BPM.",
                    self.slot_name,
                    number(self.tempo)
                ));
            }
        }
        synced
    }

    /// What is added to a log2 time or rate parameter's value for the module: 0 where the
    /// module and Surge agree on syncing it; where Surge syncs it and the module does not, its
    /// value at the patch's tempo; where the module syncs it and Surge does not, its value at the
    /// patch's tempo undone by the module's scaling.
    fn sync_base(&self, k: usize, module_synced: bool, rate: bool) -> f64 {
        sync_base(module_synced, self.p(k).temposync, rate, self.tempo)
    }

    /// Says where a synced parameter of a module with no tempo sync was taken at the tempo.
    fn say_tempo(&self, b: &mut Builder, ks: &[usize]) {
        if self.any_synced(ks) {
            b.say(format!(
                "{}: its tempo-synced times and rates are taken at the patch's tempo, {} BPM.",
                self.slot_name,
                number(self.tempo)
            ));
        }
    }
}

/// See `Fx::sync_base`. `rate` is a rate in hertz (scaled by tempo / 120 when synced), else a
/// time in seconds (scaled by 120 / tempo).
fn sync_base(module_synced: bool, param_synced: bool, rate: bool, tempo: f64) -> f64 {
    let r = (tempo / 120.0).log2();
    match (module_synced, param_synced) {
        (false, true) => {
            if rate {
                r
            } else {
                -r
            }
        }
        (true, false) => {
            if rate {
                -r
            } else {
                r
            }
        }
        _ => 0.0,
    }
}

/// The line tangent to `f` at `v`, as a conversion.
fn tangent(f: &impl Fn(f64) -> f64, v: f64) -> Conv {
    let h = 1e-4;
    let slope = (f(v + h) - f(v - h)) / (2.0 * h);
    let slope = if slope.is_finite() { slope } else { 0.0 };
    Conv::Line(slope, f(v) - slope * v)
}

/// a 2^(k v), as `Conv::Exp2(k)` with Surge's value offset by the base this gives.
fn exp_base(a: f64, k: f64) -> f64 {
    a.log2() / k
}

/// Hertz of a one-pole low pass whose pole is `c` per sample at Surge's rate: the reverbs'
/// damping, which Surge gives as a coefficient. Held where the ports hold the pole, 0.01 to 0.99.
fn pole_hertz(c: f64) -> f64 {
    -c.clamp(0.01, 0.99).ln() * SURGE_RATE / std::f64::consts::TAU
}

/// A frequency past half the rate, where a filter switched off in Surge passes everything.
const OPEN: f64 = 30_000.0;

// ---- Each effect ----

/// Dual Delay (sst-effects' Delay.h): p0 left, p1 right, p2 feedback, p3 crossfeed, p4 low cut,
/// p5 high cut, p6 rate, p7 depth, p8 channel, p10 mix, p11 width.
fn delay(b: &mut Builder, fx: &Fx) {
    let linked = fx.p(1).deactivated;
    let times: &[usize] = if linked { &[0, 6] } else { &[0, 1, 6] };
    let synced = fx.module_sync(b, times);
    let kind = "delay xt";
    fx.tb(b, 0, "left time", Conv::Exp2(1.0), fx.sync_base(0, synced, false));
    fx.choice(b, kind, "left mode", fx.p(0).deform_type.clamp(0, 1));
    fx.switch(b, "linked", linked);
    if !linked {
        fx.tb(b, 1, "right time", Conv::Exp2(1.0), fx.sync_base(1, synced, false));
        fx.choice(b, kind, "right mode", fx.p(1).deform_type.clamp(0, 1));
    }
    if fx.p(2).extend_range {
        fx.t(b, 2, "feedback", Conv::Line(2.0, -1.0));
    } else {
        fx.t(b, 2, "feedback", Conv::Line(1.0, 0.0));
    }
    // Surge takes the magnitude of a plain feedback modulated below 0.
    fx.switch(b, "feedback inverts", fx.p(2).extend_range);
    fx.choice(b, kind, "clipping", fx.p(2).deform_type.clamp(0, 4));
    if fx.p(3).extend_range {
        // Surge's extension reaches below 0 only to be silent there.
        let v = fx.f(3);
        fx.set(b, "crossfeed", (2.0 * v - 1.0).max(0.0));
        b.mark(&fx.name(3), &fx.m, "crossfeed", Conv::Line(2.0, -1.0), 0.0);
    } else {
        fx.t(b, 3, "crossfeed", Conv::Line(1.0, 0.0));
    }
    cut(b, fx, 4, "low cut", 0.0);
    cut(b, fx, 5, "high cut", OPEN);
    fx.tb(b, 6, "rate", Conv::Exp2(1.0), fx.sync_base(6, synced, true));
    fx.t(b, 7, "depth", Conv::Line(100.0 * fx.ext(7, 6.0), 0.0));
    fx.t(b, 8, "channel", Conv::Line(1.0, 0.0));
    fx.t(b, 10, "mix", Conv::Line(1.0, 0.0));
    fx.t(b, 11, "width", Conv::Line(1.0, 0.0));
}

/// A deactivatable cut in semitones from 440 Hz: hertz, or `off` where Surge has it off.
fn cut(b: &mut Builder, fx: &Fx, k: usize, input: &str, off: f64) {
    if fx.p(k).deactivated {
        fx.set(b, input, off);
    } else {
        fx.t(b, k, input, Conv::Hertz);
    }
}

/// A deactivatable band or cut whose module has a switch: the input in hertz (or as `conv`),
/// and the switch on where Surge's is not deactivated.
fn switched(b: &mut Builder, fx: &Fx, k: usize, input: &str, setting: &str, conv: Conv) {
    let on = !fx.p(k).deactivated;
    fx.switch(b, setting, on);
    if on {
        fx.t(b, k, input, conv);
    } else {
        fx.set(b, input, conv.natural(fx.f(k)));
    }
}

/// Chorus: p0 time, p1 rate, p2 depth, p3 feedback, p4 low cut, p5 high cut, p6 mix, p7 width.
fn chorus(b: &mut Builder, fx: &Fx) {
    let synced = fx.module_sync(b, &[0, 1]);
    fx.tb(b, 0, "time", Conv::Exp2(1.0), fx.sync_base(0, synced, false));
    fx.tb(b, 1, "rate", Conv::Exp2(1.0), fx.sync_base(1, synced, true));
    fx.t(b, 2, "depth", Conv::Line(1.0, 0.0));
    fx.t(b, 3, "feedback", Conv::Line(1.0, 0.0));
    cut(b, fx, 4, "low cut", 0.0);
    cut(b, fx, 5, "high cut", OPEN);
    fx.t(b, 6, "mix", Conv::Line(1.0, 0.0));
    fx.t(b, 7, "width", Conv::Line(1.0, 0.0));
}

/// Flanger: p0 mode, p1 wave, p2 rate, p3 depth, p4 count, p5 base pitch, p6 spacing,
/// p7 feedback, p8 damping, p9 width, p10 mix.
fn flanger(b: &mut Builder, fx: &Fx) {
    let kind = "flanger xt";
    let synced = fx.module_sync(b, &[2]);
    fx.choice(b, kind, "mode", fx.i(0));
    fx.choice(b, kind, "wave", fx.i(1));
    fx.tb(b, 2, "rate", Conv::Exp2(1.0), fx.sync_base(2, synced, true));
    fx.t(b, 3, "depth", Conv::Line(1.0, 0.0));
    fx.t(b, 4, "voices", Conv::Line(1.0, 0.0));
    fx.tb(b, 5, "base pitch", Conv::Hertz, -69.0);
    fx.t(b, 6, "spacing", Conv::Line(1.0, 0.0));
    fx.t(b, 7, "feedback", Conv::Line(1.0, 0.0));
    fx.t(b, 8, "damping", Conv::Line(1.0, 0.0));
    fx.t(b, 9, "width", Conv::Line(1.0, 0.0));
    fx.t(b, 10, "mix", Conv::Line(1.0, 0.0));
}

/// Phaser: p0 center, p1 feedback, p2 sharpness, p3 rate, p4 depth, p5 stereo, p6 mix, p7 width,
/// p8 count, p9 spread, p10 wave, p11 tone.
fn phaser(b: &mut Builder, fx: &Fx) {
    let kind = "phaser xt";
    let stopped = fx.p(3).deactivated;
    let synced = if stopped { false } else { fx.module_sync(b, &[3]) };
    b.setting(&fx.m, "stages", &fx.i(8).clamp(1, 16).to_string());
    fx.choice(b, kind, "wave", fx.i(10));
    fx.t(b, 0, "center", Conv::Line(1.0, 0.0));
    fx.t(b, 1, "feedback", Conv::Line(1.0, 0.0));
    fx.t(b, 2, "sharpness", Conv::Line(1.0, 0.0));
    fx.switch(b, "rate off", stopped);
    if stopped {
        // Surge reads the rate's place in its range, -7 to 9, as the LFO's phase.
        fx.t(b, 3, "phase", Conv::Line(1.0 / 16.0, 7.0 / 16.0));
    } else {
        fx.tb(b, 3, "rate", Conv::Exp2(1.0), fx.sync_base(3, synced, true));
    }
    fx.t(b, 4, "depth", Conv::Line(1.0, 0.0));
    fx.t(b, 5, "stereo", Conv::Line(1.0, 0.0));
    fx.t(b, 6, "mix", Conv::Line(1.0, 0.0));
    fx.t(b, 7, "width", Conv::Line(1.0, 0.0));
    fx.t(b, 9, "spread", Conv::Line(1.0, 0.0));
    switched(b, fx, 11, "tone", "tone filter", Conv::Line(1.0, 0.0));
}

/// Rotary Speaker: p0 horn rate, p1 doppler, p2 tremolo, p3 rotor rate, p4 drive, p5 model,
/// p6 width, p7 mix.
fn rotary(b: &mut Builder, fx: &Fx) {
    let synced = fx.module_sync(b, &[0]);
    fx.tb(b, 0, "horn rate", Conv::Exp2(1.0), fx.sync_base(0, synced, true));
    fx.t(b, 1, "doppler", Conv::Line(1.0, 0.0));
    fx.t(b, 2, "tremolo", Conv::Line(1.0, 0.0));
    fx.t(b, 3, "rotor rate", Conv::Line(1.0, 0.0));
    switched(b, fx, 4, "drive", "drive on", Conv::Line(1.0, 0.0));
    fx.choice(b, "rotary speaker", "model", fx.i(5));
    fx.t(b, 6, "width", Conv::Line(1.0, 0.0));
    fx.t(b, 7, "mix", Conv::Line(1.0, 0.0));
}

/// Distortion: p0..p3 the pre-EQ's gain, frequency, bandwidth, and high cut, p4 drive,
/// p5 feedback, p6..p9 the post-EQ's, p10 gain, p11 model.
fn distortion(b: &mut Builder, fx: &Fx) {
    fx.choice(b, "distortion xt", "model", fx.i(11));
    for (at, side) in [(0usize, "pre"), (6, "post")] {
        fx.t(b, at, &format!("{side} gain"), Conv::Line(fx.ext(at, 3.0), 0.0));
        fx.t(b, at + 1, &format!("{side} frequency"), Conv::Hertz);
        fx.t(b, at + 2, &format!("{side} bandwidth"), Conv::Line(1.0, 0.0));
        let cut = format!("{side} high cut");
        switched(b, fx, at + 3, &cut, &cut, Conv::Hertz);
    }
    fx.t(b, 4, "drive", Conv::Line(fx.ext(4, 5.0), 0.0));
    fx.t(b, 5, "feedback", Conv::Line(1.0, 0.0));
    fx.t(b, 10, "gain", Conv::Line(1.0, 0.0));
}

/// EQ: p0..p8 three bands of gain, frequency, and bandwidth, p9 gain, p10 mix.
fn eq(b: &mut Builder, fx: &Fx) {
    for band in 0..3 {
        let at = band * 3;
        let on = !fx.p(at).deactivated;
        fx.switch(b, &format!("band {}", band + 1), on);
        if on {
            fx.t(b, at, &format!("gain {}", band + 1), Conv::Line(1.0, 0.0));
            fx.t(b, at + 1, &format!("frequency {}", band + 1), Conv::Hertz);
            fx.t(b, at + 2, &format!("bandwidth {}", band + 1), Conv::Line(1.0, 0.0));
        }
    }
    fx.t(b, 9, "gain", Conv::Line(1.0, 0.0));
    fx.t(b, 10, "mix", Conv::Line(1.0, 0.0));
}

/// The Graphic EQ's bands, in its order.
const GRAPHIC_BANDS: [&str; 11] =
    ["30 Hz", "60 Hz", "120 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "4 kHz", "8 kHz", "12 kHz", "16 kHz"];

/// Graphic EQ: p0..p10 the bands, p11 gain.
fn graphic_eq(b: &mut Builder, fx: &Fx) {
    for (k, band) in GRAPHIC_BANDS.iter().enumerate() {
        switched(b, fx, k, band, band, Conv::Line(1.0, 0.0));
    }
    fx.t(b, 11, "gain", Conv::Line(1.0, 0.0));
}

/// Frequency Shifter: p0 shift, p1 right, p2 delay, p3 feedback, p4 mix.
fn frequency_shifter(b: &mut Builder, fx: &Fx) {
    // Its shift is hertz too, which the module's tempo sync would move: a synced delay is taken
    // at the patch's tempo.
    fx.say_tempo(b, &[2]);
    fx.t(b, 0, "shift", Conv::Line(fx.ext(0, 100.0) * 10.0, 0.0));
    fx.t(b, 1, "right", Conv::Line(1.0, 0.0));
    fx.tb(b, 2, "delay", Conv::Exp2(1.0), fx.sync_base(2, false, false));
    fx.t(b, 3, "feedback", Conv::Line(1.0, 0.0));
    fx.t(b, 4, "mix", Conv::Line(1.0, 0.0));
}

/// Conditioner: p0 bass, p1 treble, p2 width, p3 balance, p4 threshold, p5 attack, p6 release,
/// p7 gain, p8 side low cut.
fn conditioner(b: &mut Builder, fx: &Fx) {
    switched(b, fx, 0, "bass", "bass", Conv::Line(1.0, 0.0));
    switched(b, fx, 1, "treble", "treble", Conv::Line(1.0, 0.0));
    fx.t(b, 2, "width", Conv::Line(1.0, 0.0));
    fx.t(b, 3, "balance", Conv::Line(1.0, 0.0));
    fx.t(b, 4, "threshold", Conv::Line(1.0, 0.0));
    fx.t(b, 5, "attack rate", Conv::Line(1.0, 0.0));
    fx.t(b, 6, "release rate", Conv::Line(1.0, 0.0));
    fx.t(b, 7, "gain", Conv::Line(1.0, 0.0));
    switched(b, fx, 8, "side low cut", "side low cut", Conv::Hertz);
}

/// Vocoder: p0 gain, p1 gate, p2 env follow, p3 Q, p5 bands, p6 min and p7 max frequency,
/// p8 modulator input, p9 range, p10 center, p11 mix.
fn vocoder(b: &mut Builder, fx: &Fx) {
    fx.t(b, 0, "gain", Conv::Line(1.0, 0.0));
    fx.t(b, 1, "gate", Conv::Line(1.0, 0.0));
    fx.t(b, 2, "env follow", Conv::Line(1.0, 0.0));
    fx.t(b, 3, "Q", Conv::Line(1.0, 0.0));
    b.setting(&fx.m, "bands", &fx.i(5).clamp(4, 20).to_string());
    fx.t(b, 6, "min frequency", Conv::Hertz);
    fx.t(b, 7, "max frequency", Conv::Hertz);
    fx.choice(b, "vocoder xt", "modulator input", fx.i(8));
    fx.t(b, 9, "range", Conv::Line(1.0, 0.0));
    fx.t(b, 10, "center", Conv::Line(1.0, 0.0));
    fx.t(b, 11, "mix", Conv::Line(1.0, 0.0));
    b.say(format!(
        "{}: the vocoder's modulator, Surge's audio input, is left unconnected, as a patch has no input.",
        fx.slot_name
    ));
}

/// Ring Modulator: p0 shape, p1 frequency, p2 detune, p3 voices, p4 forward bias,
/// p5 linear region, p6 low cut, p7 high cut, p8 mix.
fn ring_modulator(b: &mut Builder, fx: &Fx) {
    fx.choice(b, "ring modulator xt", "shape", fx.i(0));
    if fx.i(0) == 32 {
        b.say(format!("{}: its carrier is Audio In, the module's carrier input, left unconnected.", fx.slot_name));
    }
    // A MIDI note: 8.1758 2^(v / 12) Hz, 440 Hz at note 69.
    fx.tb(b, 1, "frequency", Conv::Hertz, -69.0);
    fx.t(b, 2, "unison detune", Conv::Line(100.0 * fx.ext(2, 12.0), 0.0));
    fx.switch(b, "absolute", fx.p(2).absolute);
    b.setting(&fx.m, "unison voices", &fx.i(3).clamp(1, 16).to_string());
    fx.t(b, 4, "forward bias", Conv::Line(1.0, 0.0));
    fx.t(b, 5, "linear region", Conv::Line(1.0, 0.0));
    switched(b, fx, 6, "low cut", "low cut", Conv::Hertz);
    switched(b, fx, 7, "high cut", "high cut", Conv::Hertz);
    fx.t(b, 8, "mix", Conv::Line(1.0, 0.0));
}

/// Reverb 1 (sst-effects' Reverb1.h): p0 pre-delay, p1 shape, p2 size, p3 decay, p4 damping,
/// p5 low cut, p6 peak frequency, p7 peak gain, p8 high cut, p9 mix, p10 width.
fn reverb1(b: &mut Builder, fx: &Fx) {
    fx.say_tempo(b, &[0]);
    fx.choice(b, "classic reverb", "shape", fx.i(1).clamp(0, 3));
    // Surge's size of 0 to 1 multiplies its lengths by twice it.
    let size = (2.0 * fx.f(2)).clamp(0.0, 2.0);
    b.setting(&fx.m, "size", &number(size));
    let pre = fx.sync_base(0, false, false);
    if (fx.f(0) + pre).exp2() > 1.0 {
        b.say(format!("{}: its pre-delay held to the module's longest, a second.", fx.slot_name));
    }
    fx.tb(b, 0, "pre-delay", Conv::Exp2(1.0), pre);
    fx.t(b, 3, "decay", Conv::Exp2(1.0));
    // A one-pole low pass keeping the damping of what it held, per sample at Surge's rate.
    fx.bent(b, 4, "damping", pole_hertz);
    cut(b, fx, 5, "low cut", 0.0);
    fx.t(b, 6, "peak frequency", Conv::Hertz);
    fx.t(b, 7, "peak gain", Conv::Line(1.0, 0.0));
    cut(b, fx, 8, "high cut", OPEN);
    fx.t(b, 9, "mix", Conv::Line(1.0, 0.0));
    fx.t(b, 10, "width", Conv::Gain);
}

/// The lush reverb's loop counted whole over Surge's, which counts its delays alone
/// (calmsynth_dsp::reverb2's LOOP_SECONDS): Surge's decay rings this many times as long.
const REVERB2_LOOP: f64 = (0.5508 + 0.3665) / 0.5508;

/// Reverb 2 (sst-effects' Reverb2.h): p0 pre-delay, p1 size, p2 decay, p3 diffusion,
/// p4 buildup, p5 modulation, p6 low damping, p7 high damping, p8 width, p9 mix.
fn reverb2(b: &mut Builder, fx: &Fx) {
    fx.say_tempo(b, &[0]);
    fx.tb(b, 0, "pre-delay", Conv::Exp2(1.0), fx.sync_base(0, false, false));
    fx.t(b, 1, "size", Conv::Exp2(1.0));
    fx.tb(b, 2, "decay", Conv::Exp2(1.0), REVERB2_LOOP.log2());
    fx.t(b, 3, "diffusion", Conv::Line(1.0, 0.0));
    fx.t(b, 4, "buildup", Conv::Line(1.0, 0.0));
    // Surge swings the delays by 5 ms at a modulation of 1.
    fx.t(b, 5, "modulation", Conv::Line(0.005, 0.0));
    // Its high damping is a low pass keeping 0.8 v of what it held; its low damping a high pass
    // taking away a low pass that takes 0.2 v of the sound.
    fx.bent(b, 6, "low damping", reverb2_low_damping);
    fx.bent(b, 7, "damping", reverb2_high_damping);
    fx.t(b, 8, "width", Conv::Gain);
    fx.t(b, 9, "mix", Conv::Line(1.0, 0.0));
}

fn reverb2_high_damping(v: f64) -> f64 {
    pole_hertz(0.8 * v)
}

fn reverb2_low_damping(v: f64) -> f64 {
    pole_hertz(1.0 - 0.2 * v).clamp(10.0, 2_000.0)
}

/// Spring Reverb (chowdsp's SpringReverbProc): p0 size, p1 decay, p2 reflections, p3 damping,
/// p4 spin, p5 chaos, p6 knock, p7 mix.
fn spring(b: &mut Builder, fx: &Fx) {
    let size = fx.f(0).clamp(0.0, 1.0);
    fx.t(b, 0, "size", Conv::Line(1.0, 0.0));
    // Surge's T60, 0.5 (4.5 / 0.5)^(0.95 d - 0.7 (1 - size^2)), counts the loop's delay alone;
    // the port's counts the whole trip.
    let (k, base) = spring_decay(size);
    fx.tb(b, 1, "decay", Conv::Exp2(k), base);
    // Surge holds the decay to 0 to 1 as modulated (SpringReverbEffect's clamp01) before its
    // time; the module, CalmSynth's own, reaches far further, so the hold is the routings'.
    b.hold(&fx.name(1), 0.0, 1.0);
    fx.t(b, 2, "reflections", Conv::Line(1.0, 0.0));
    // 4 kHz times 4.5 to the power of one less Surge's damping.
    let l = 4.5f64.log2();
    fx.tb(b, 3, "damping", Conv::Exp2(-l), -(1.0 + 4000f64.log2() / l));
    fx.t(b, 4, "spin", Conv::Line(1.0, 0.0));
    fx.t(b, 5, "chaos", Conv::Line(1.0, 0.0));
    fx.set(b, "knock", if fx.f(6) > 0.5 { 1.0 } else { 0.0 });
    b.mark(&fx.name(6), &fx.m, "knock", Conv::Line(1.0, 0.0), 0.0);
    fx.t(b, 7, "mix", Conv::Line(1.0, 0.0));
}

/// The spring reverb's decay as `Conv::Exp2(k)` of Surge's value plus the base, at a size: the
/// true time to fall 60 dB, Surge's figure times the trip round the loop over its delay
/// (calmsynth_dsp::spring).
fn spring_decay(size: f64) -> (f64, f64) {
    let k = 0.95 * 9f64.log2();
    let correction = 0.7 * (1.0 - size * size);
    let delay = 1000.0 / 48_000.0 + size * 0.099;
    let allpass = (0.35 + 3.0 * size) / 1000.0;
    let trip = delay + 64.0 * allpass;
    let a = 0.5 * 9f64.powf(-correction) * trip / delay;
    (k, exp_base(a, k))
}

/// Nimbus: p0 mode, p1 quality, p2 position, p3 size, p4 pitch, p5 density, p6 texture,
/// p7 spread, p8 freeze, p9 feedback, p10 reverb, p11 mix.
fn nimbus(b: &mut Builder, fx: &Fx) {
    fx.choice(b, "nimbus", "mode", fx.i(0).clamp(0, 3));
    fx.choice(b, "nimbus", "quality", fx.i(1).clamp(0, 3));
    for (k, input) in [
        (2, "position"),
        (3, "size"),
        (4, "pitch"),
        (5, "density"),
        (6, "texture"),
        (7, "spread"),
        (9, "feedback"),
        (10, "reverb"),
        (11, "mix"),
    ] {
        fx.t(b, k, input, Conv::Line(1.0, 0.0));
    }
    fx.set(b, "freeze", if fx.f(8) > 0.5 { 1.0 } else { 0.0 });
    b.mark(&fx.name(8), &fx.m, "freeze", Conv::Line(1.0, 0.0), 0.0);
}

/// Neuron: p0 drive, p1 squash, p2 stab, p3 asymmetry, p4 bias, p5 comb, p6 separation,
/// p7 wave, p8 rate, p9 depth, p10 width, p11 gain.
fn neuron(b: &mut Builder, fx: &Fx) {
    for (k, input) in [(0, "drive"), (1, "squash"), (2, "stab"), (3, "asymmetry"), (4, "bias")] {
        fx.t(b, k, input, Conv::Line(1.0, 0.0));
    }
    fx.t(b, 5, "comb", Conv::Hertz);
    fx.t(b, 6, "separation", Conv::Line(1.0, 0.0));
    fx.choice(b, "neuron", "LFO wave", fx.i(7));
    let runs = !fx.p(8).deactivated;
    fx.switch(b, "LFO runs", runs);
    if runs {
        fx.say_tempo(b, &[8]);
        fx.tb(b, 8, "LFO rate", Conv::Exp2(1.0), fx.sync_base(8, false, true));
    } else {
        // Surge reads the rate's place in its range, -7 to 9, as the LFO's phase.
        fx.t(b, 8, "LFO phase", Conv::Line(1.0 / 16.0, 7.0 / 16.0));
    }
    fx.t(b, 9, "LFO depth", Conv::Line(1.0, 0.0));
    fx.t(b, 10, "width", Conv::Line(1.0, 0.0));
    fx.t(b, 11, "gain", Conv::Line(1.0, 0.0));
}

/// Resonator: p0..p8 three bands of frequency, resonance, and gain, p9 mode, p10 gain, p11 mix.
fn resonator(b: &mut Builder, fx: &Fx) {
    for band in 0..3 {
        let at = band * 3;
        fx.t(b, at, &format!("frequency {}", band + 1), Conv::Hertz);
        fx.t(b, at + 1, &format!("resonance {}", band + 1), Conv::Line(1.0, 0.0));
        fx.t(b, at + 2, &format!("gain {}", band + 1), Conv::Cube);
        // Surge holds each band's frequency to its own range, and its resonance to 0 to 1, unless
        // that parameter's range is extended.
        fx.switch(b, &format!("frequency {} extended", band + 1), fx.p(at).extend_range);
        fx.switch(b, &format!("resonance {} extended", band + 1), fx.p(at + 1).extend_range);
    }
    fx.choice(b, "resonator xt", "mode", fx.i(9).clamp(0, 3));
    fx.t(b, 10, "gain", Conv::Line(1.0, 0.0));
    fx.t(b, 11, "mix", Conv::Line(1.0, 0.0));
}

/// CHOW: p0 threshold, p1 ratio, p2 flip, p3 mix.
fn chow(b: &mut Builder, fx: &Fx) {
    fx.t(b, 0, "threshold", Conv::Line(1.0, 0.0));
    fx.t(b, 1, "ratio", Conv::Line(1.0, 0.0));
    fx.switch(b, "flip", fx.p(2).value.b());
    fx.t(b, 3, "mix", Conv::Line(1.0, 0.0));
}

/// Exciter: p0 drive, p1 tone, p2 attack, p3 release, p4 mix.
fn exciter(b: &mut Builder, fx: &Fx) {
    fx.t(b, 0, "drive", Conv::Line(1.0, 0.0));
    fx.t(b, 1, "tone", Conv::Line(1.0, 0.0));
    let (attack, release) = exciter_bases();
    let k = 100f64.log2();
    fx.tb(b, 2, "attack", Conv::Exp2(k), attack);
    fx.tb(b, 3, "release", Conv::Exp2(k), release);
    fx.t(b, 4, "mix", Conv::Line(1.0, 0.0));
}

/// The exciter's attack, 2^(log2(100) v) ms, and release, ten times that, in seconds: the bases
/// of `Conv::Exp2(log2 100)`.
fn exciter_bases() -> (f64, f64) {
    let k = 100f64.log2();
    (exp_base(0.001, k), exp_base(0.01, k))
}

/// Ensemble: p0 anti-alias filter, p1 rate 1, p2 depth 1, p3 rate 2, p4 depth 2, p5 type,
/// p6 clock, p7 saturation, p8 feedback, p9 width, p10 mix, p11 reconstruction filter.
fn ensemble(b: &mut Builder, fx: &Fx) {
    let synced = fx.module_sync(b, &[1, 3]);
    fx.choice(b, "ensemble", "type", fx.i(5).clamp(0, 6));
    fx.t(b, 0, "anti-alias filter", Conv::Hertz);
    fx.tb(b, 1, "rate 1", Conv::Exp2(1.0), fx.sync_base(1, synced, true));
    fx.t(b, 2, "depth 1", Conv::Line(1.0, 0.0));
    fx.tb(b, 3, "rate 2", Conv::Exp2(1.0), fx.sync_base(3, synced, true));
    fx.t(b, 4, "depth 2", Conv::Line(1.0, 0.0));
    fx.t(b, 6, "clock", Conv::Line(1.0, 0.0));
    fx.t(b, 7, "saturation", Conv::Line(1.0, 0.0));
    fx.t(b, 8, "feedback", Conv::Line(1.0, 0.0));
    fx.t(b, 9, "width", Conv::Line(1.0, 0.0));
    fx.t(b, 10, "mix", Conv::Line(1.0, 0.0));
    cut(b, fx, 11, "reconstruction filter", OPEN);
}

/// Combulator: p0 extra noise, p1 frequency 1, p2 and p3 offsets 2 and 3, p4 feedback, p5 tone,
/// p6..p8 gains, p9 and p10 pans 2 and 3, p11 mix.
fn combulator(b: &mut Builder, fx: &Fx) {
    fx.t(b, 0, "extra noise", Conv::Line(1.0, 0.0));
    fx.t(b, 1, "frequency 1", Conv::Hertz);
    for (k, comb) in [(2usize, 2), (3, 3)] {
        let absolute = fx.p(k).extend_range;
        fx.switch(b, &format!("comb {comb} absolute"), absolute);
        if absolute {
            fx.t(b, k, &format!("frequency {comb}"), Conv::Hertz);
        } else {
            fx.t(b, k, &format!("offset {comb}"), Conv::Line(1.0, 0.0));
        }
    }
    fx.t(b, 4, "feedback", Conv::Line(1.0, 0.0));
    switched(b, fx, 5, "tone", "tone filter", Conv::Line(1.0, 0.0));
    for (k, gain) in [(6, "gain 1"), (7, "gain 2"), (8, "gain 3")] {
        fx.t(b, k, gain, Conv::Cube);
    }
    fx.t(b, 9, "pan 2", Conv::Line(1.0, 0.0));
    fx.t(b, 10, "pan 3", Conv::Line(1.0, 0.0));
    fx.t(b, 11, "mix", Conv::Line(1.0, 0.0));
}

/// Tape: p0 drive, p1 saturation, p2 bias, p3 tone, p4 speed, p5 gap, p6 spacing, p7 thickness,
/// p8 depth, p9 amount, p10 variance, p11 mix.
fn tape(b: &mut Builder, fx: &Fx) {
    fx.switch(b, "hysteresis", !fx.p(0).deactivated);
    fx.choice(b, "tape xt", "solver", fx.p(0).deform_type.clamp(0, 3));
    fx.switch(b, "loss", !fx.p(4).deactivated);
    fx.switch(b, "degrade", !fx.p(8).deactivated);
    for (k, input) in [
        (0, "drive"),
        (1, "saturation"),
        (2, "bias"),
        (3, "tone"),
        (5, "gap"),
        (6, "spacing"),
        (7, "thickness"),
        (8, "depth"),
        (9, "amount"),
        (10, "variance"),
        (11, "mix"),
    ] {
        fx.t(b, k, input, Conv::Line(1.0, 0.0));
    }
    // Surge stores 1 to 50 inches a second but holds it to 30.
    fx.set(b, "speed", fx.f(4).clamp(1.0, 30.0));
    b.mark(&fx.name(4), &fx.m, "speed", Conv::Line(1.0, 0.0), 0.0);
}

/// Treemonster: p0 threshold, p1 speed, p2 the detection's high pass (shown as High Cut), p3 its
/// low pass (shown as Low Cut), p4 pitch, p5 ring modulation, p6 width, p7 mix.
fn treemonster(b: &mut Builder, fx: &Fx) {
    fx.t(b, 0, "threshold", Conv::Line(1.0, 0.0));
    fx.t(b, 1, "speed", Conv::Line(1.0, 0.0));
    switched(b, fx, 2, "low cut", "low cut", Conv::Hertz);
    switched(b, fx, 3, "high cut", "high cut", Conv::Hertz);
    fx.t(b, 4, "pitch", Conv::Line(1.0, 0.0));
    fx.t(b, 5, "ring modulation", Conv::Line(1.0, 0.0));
    fx.t(b, 6, "width", Conv::Line(1.0, 0.0));
    fx.t(b, 7, "mix", Conv::Line(1.0, 0.0));
}

/// WaveShaper: p0 pre low cut, p1 pre high cut, p2 shape, p3 bias, p4 drive, p5 post low cut,
/// p6 post high cut, p7 gain, p8 mix.
fn waveshaper(b: &mut Builder, fx: &Fx) {
    fx.choice(b, "waveshaper effect", "shape", fx.i(2));
    for (k, cut) in [(0, "pre low cut"), (1, "pre high cut"), (5, "post low cut"), (6, "post high cut")] {
        switched(b, fx, k, cut, cut, Conv::Hertz);
    }
    fx.t(b, 3, "bias", Conv::Line(1.0, 0.0));
    // Surge reads its drive and gain unmodulated (`val.f`, not `pd_float`), so routings to them
    // are left out, as Surge does not hear them: Hook FM's Saturation macro drove ours 12 dB
    // harder than Surge's (the sweep, 5 November 2026).
    fx.set(b, "drive", fx.f(4) * fx.ext(4, 2.0));
    fx.set(b, "gain", fx.f(7) * fx.ext(7, 2.0));
    fx.t(b, 8, "mix", Conv::Line(1.0, 0.0));
}

/// Mid-Side Tool: p0 matrix, p1..p4 the mid's low cut, band gain, band frequency, and high cut,
/// p5..p8 the side's, p9 mid gain, p10 side gain, p11 balance.
fn ms_tool(b: &mut Builder, fx: &Fx) {
    fx.choice(b, "mid-side tool", "matrix", fx.i(0).clamp(0, 2));
    for (at, side) in [(1usize, "mid"), (5, "side")] {
        let low = format!("{side} low cut");
        switched(b, fx, at, &low, &low, Conv::Hertz);
        // The band's frequency follows its gain's deactivation.
        let band = format!("{side} band");
        let on = !fx.p(at + 1).deactivated;
        fx.switch(b, &band, on);
        let gain = format!("{side} band gain");
        let frequency = format!("{side} band frequency");
        if on {
            fx.t(b, at + 1, &gain, Conv::Line(1.0, 0.0));
            fx.t(b, at + 2, &frequency, Conv::Hertz);
        }
        let high = format!("{side} high cut");
        switched(b, fx, at + 3, &high, &high, Conv::Hertz);
    }
    fx.t(b, 9, "mid gain", Conv::Line(1.0, 0.0));
    fx.t(b, 10, "side gain", Conv::Line(1.0, 0.0));
    fx.t(b, 11, "balance", Conv::Line(1.0, 0.0));
}

/// Bonsai: p0 input gain, p1 bass boost, p2 bass distort, p3 bias filter, p4 saturation type,
/// p5 saturation, p6 noise sensitivity, p7 noise gain, p8 dull, p9 output gain, p10 mix.
fn bonsai(b: &mut Builder, fx: &Fx) {
    let kind = "bonsai";
    fx.t(b, 0, "input gain", Conv::Line(1.0, 0.0));
    fx.t(b, 1, "bass boost", Conv::Line(fx.ext(1, 3.0), 0.0));
    fx.choice(b, kind, "bass routing", fx.p(1).deform_type.clamp(0, 1));
    fx.t(b, 2, "bass distort", Conv::Line(1.0, 0.0));
    fx.choice(b, kind, "bias filter", fx.i(3).clamp(0, 1));
    fx.choice(b, kind, "saturation type", fx.i(4).clamp(0, 3));
    for (k, input) in [
        (5, "saturation"),
        (6, "noise sensitivity"),
        (7, "noise gain"),
        (8, "dull"),
        (9, "output gain"),
        (10, "mix"),
    ] {
        fx.t(b, k, input, Conv::Line(1.0, 0.0));
    }
}

/// Floaty Delay: p0 time, p1 playrate, p2 feedback, p3 cutoff, p4 resonance, p5 warp rate,
/// p6 warp width, p7 pitch depth, p8 filter depth, p9 low cut, p10 mix.
fn floaty_delay(b: &mut Builder, fx: &Fx) {
    // Its warp rate is not a tempo's (Surge does not sync it), so the time is all that syncs.
    let synced = fx.module_sync(b, &[0]);
    fx.tb(b, 0, "time", Conv::Exp2(1.0), fx.sync_base(0, synced, false));
    fx.t(b, 1, "playrate", Conv::Line(1.0, 0.0));
    fx.t(b, 2, "feedback", Conv::Line(1.0, 0.0));
    fx.t(b, 3, "cutoff", Conv::Hertz);
    fx.t(b, 4, "resonance", Conv::Line(1.0, 0.0));
    fx.t(b, 5, "warp rate", Conv::Exp2(1.0));
    fx.t(b, 6, "warp width", Conv::Line(1.0, 0.0));
    fx.t(b, 7, "pitch depth", Conv::Line(1.0, 0.0));
    fx.t(b, 8, "filter depth", Conv::Line(1.0, 0.0));
    fx.t(b, 9, "low cut", Conv::Hertz);
    fx.t(b, 10, "mix", Conv::Line(1.0, 0.0));
}

/// Convolution: p0 pre-delay, p1 size, p2 start, p3 reverse from, p4 tilt center, p5 tilt slope,
/// p6 low cut, p7 high cut, p8 mix.
fn convolution(b: &mut Builder, fx: &Fx) {
    fx.t(b, 0, "pre-delay", Conv::Line(1.0, 0.0));
    b.setting(&fx.m, "size", &number(fx.f(1).clamp(0.5, 2.0)));
    b.setting(&fx.m, "start", &number(fx.f(2).clamp(0.0, 0.9)));
    fx.switch(b, "reverse", !fx.p(3).deactivated);
    b.setting(&fx.m, "reverse from", &number(fx.f(3).clamp(0.0, 0.5)));
    switched(b, fx, 4, "tilt center", "tilt", Conv::Hertz);
    fx.t(b, 5, "tilt slope", Conv::Line(1.0, 0.0));
    switched(b, fx, 6, "low cut", "low cut on", Conv::Hertz);
    switched(b, fx, 7, "high cut", "high cut on", Conv::Hertz);
    fx.t(b, 8, "mix", Conv::Line(1.0, 0.0));
    b.say(format!(
        "{}: the impulse response Surge keeps in the patch is not carried over, so the convolution passes the sound until one is loaded.",
        fx.slot_name
    ));
}

/// Each Airwindows effect's display order in Surge's registry, by its streaming index (the
/// slot's p0): AirWinBaseClass_pluginRegistry.cpp, its NoOps -1. The display orders are each one
/// effect's, and calmsynth_dsp::airwindows keeps them as `Info::order`.
const AIRWINDOWS_ORDERS: [i32; 77] = [
    10, 20, 30, 40, 50, 355, 70, 80, 90, 100, 110, 120, 130, // AD Clip .. Vari-Mu
    140, 150, 160, 170, 180, 190, // Bit Glitter .. Groove Wear
    200, 210, // Noise, Voice Of The Starship
    220, 420, 240, 250, 260, // Bright Ambience, Hombre, Melt, Pocket Verbs, Star Child
    270, 280, 290, 300, 310, 320, 330, 340, 350, 360, 390, 395, // Apicolypse .. Unbox
    415, -1, // De-Bess, NoOp (was DeEss)
    380, // Single-Ended Triode
    461, 462, // Iron Oxide, To Tape
    400, // Air
    285, 46, // Buss Colors, Drum Slam
    410, 113, 114, // Capacitor, Slew 1, Slew 2
    227, 230, 235, 265, // Galactic, Infinity, MatrixVerb, Verbity
    440, // Triple Spread
    223, 353, 425, // Chamber, Mackity, MackEQ
    -1,  // NoOp (was Tube)
    405, // Cabs
    460, 422, 421, 312, 500, 245, 428, 362, 205, 195, // Chrome Oxide .. To Vinyl
    430, 431, 432, 433, 434, 435, 436, 437, // YLowpass .. ZNotch
];

/// The Airwindows effect of a slot's streaming index, None for a NoOp or one past the registry
/// (Surge holds the index to the registry first, as its mapper's safeIdx does).
fn airwindows_effect(streamed: i32) -> Option<&'static calmsynth_dsp::airwindows::Info> {
    let at = streamed.clamp(0, AIRWINDOWS_ORDERS.len() as i32 - 1) as usize;
    let order = AIRWINDOWS_ORDERS[at];
    if order < 0 {
        return None;
    }
    calmsynth_dsp::airwindows::EFFECTS.iter().find(|info| info.order == order as u32)
}

/// Airwindows: p0 the effect, p1.. its parameters, each 0 to 1 as the plugin takes it, an
/// integral one (a choice) an integer.
fn airwindows(b: &mut Builder, fx: &Fx, key: &str) {
    use calmsynth_dsp::airwindows::Unit;
    let Some(info) = calmsynth_dsp::airwindows::EFFECTS.iter().find(|i| i.key == key) else { return };
    for (i, parameter) in info.parameters.iter().enumerate().take(11) {
        let k = i + 1;
        match parameter.unit {
            Unit::Plain => fx.t(b, k, parameter.name, Conv::Line(1.0, 0.0)),
            Unit::Natural { from_plain, .. } => {
                fx.bent(b, k, parameter.name, |v| from_plain(v.clamp(0.0, 1.0) as f32) as f64);
            }
            Unit::Choice(options) => {
                let most = options.len().saturating_sub(1);
                let value = fx.p(k).value;
                let raw = value.i();
                let chosen = if (0..=most as i32).contains(&raw) {
                    raw as usize
                } else {
                    // A float's bits, as Surge leaves an integral parameter it streamed as its
                    // float: taken as the fraction it was saved as.
                    let f = value.f();
                    let chosen = if f.is_finite() { (f.clamp(0.0, 1.0) * (most as f32 + 0.999)) as usize } else { 0 };
                    b.say(format!(
                        "{}: {}'s {} is stored as a fraction, taken as option {}.",
                        fx.slot_name,
                        info.title,
                        parameter.name,
                        options.get(chosen.min(most)).copied().unwrap_or("?")
                    ));
                    chosen.min(most)
                };
                b.setting(&fx.m, parameter.name, options.get(chosen).copied().unwrap_or("0"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_airwindows_effect_surge_streams_is_found() {
        for streamed in 0..AIRWINDOWS_ORDERS.len() as i32 {
            let found = airwindows_effect(streamed);
            assert_eq!(found.is_none(), AIRWINDOWS_ORDERS[streamed as usize] < 0, "{streamed}");
        }
        assert_eq!(airwindows_effect(49).unwrap().key, "galactic");
        assert_eq!(airwindows_effect(24).unwrap().key, "pocket verbs");
        assert_eq!(airwindows_effect(46).unwrap().key, "capacitor");
        assert_eq!(airwindows_effect(0).unwrap().key, "ad clip");
        // Each of the ported effects is reached from exactly one index.
        let reached = (0..AIRWINDOWS_ORDERS.len() as i32).filter_map(airwindows_effect).count();
        assert_eq!(reached, calmsynth_dsp::airwindows::EFFECTS.len());
    }

    #[test]
    fn tempo_bases_put_a_synced_value_at_the_tempo() {
        // A quarter note at 90 BPM is 2/3 s; Surge's synced 2^-1 at 120 is half a second.
        let base = sync_base(false, true, false, 90.0);
        assert!(((-1.0f64 + base).exp2() - 0.5 * 120.0 / 90.0).abs() < 1e-12);
        let base = sync_base(false, true, true, 90.0);
        assert!(((1.0f64 + base).exp2() - 2.0 * 90.0 / 120.0).abs() < 1e-12);
        // An unsynced rate on a synced module, scaled by 90 / 120 again, comes back to itself.
        let base = sync_base(true, false, true, 90.0);
        assert!(((1.0f64 + base).exp2() * 90.0 / 120.0 - 2.0).abs() < 1e-12);
        assert_eq!(sync_base(true, true, true, 90.0), 0.0);
    }

    #[test]
    fn the_reverbs_units_are_surge_s() {
        // Reverb 1's default damping of 0.2 is the port's 12 kHz.
        assert!((pole_hertz(0.2) - 12_296.0).abs() < 5.0);
        // Reverb 2's decay of 1 (2 s, its delays alone) rings 3.33 s whole.
        let decay = Conv::Exp2(1.0).natural(1.0 + REVERB2_LOOP.log2());
        assert!((decay - 2.0 * 0.9173 / 0.5508).abs() < 1e-9);
        assert!((reverb2_high_damping(0.5) - 7_000.0).abs() < 10.0);
        assert!((reverb2_low_damping(0.5) - 805.0).abs() < 5.0);
        // The spring's default, half size and half decay, rings 1.2 s, as the port's rest.
        let (k, base) = spring_decay(0.5);
        assert!((Conv::Exp2(k).natural(0.5 + base) - 1.2).abs() < 0.01);
        // Its damping: 4 kHz at 1, 18 kHz at 0.
        let l = 4.5f64.log2();
        let damping = |v: f64| Conv::Exp2(-l).natural(v - (1.0 + 4000f64.log2() / l));
        assert!((damping(1.0) - 4000.0).abs() < 1e-6);
        assert!((damping(0.0) - 18_000.0).abs() < 1e-6);
    }

    #[test]
    fn the_exciter_s_times_are_seconds() {
        let (attack, release) = exciter_bases();
        let k = 100f64.log2();
        // v = log2(5) / log2(100) is 5 ms of attack and 50 ms of release.
        let v = 5f64.log2() / k;
        assert!((Conv::Exp2(k).natural(v + attack) - 0.005).abs() < 1e-12);
        assert!((Conv::Exp2(k).natural(v + release) - 0.05).abs() < 1e-12);
    }

    #[test]
    fn a_tangent_meets_its_curve() {
        let Conv::Line(s, o) = tangent(&pole_hertz, 0.3) else { panic!() };
        assert!((s * 0.3 + o - pole_hertz(0.3)).abs() < 1e-6);
        assert!(s < 0.0);
    }
}
