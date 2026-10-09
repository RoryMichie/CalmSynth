//! Serum's effects rack as a chain after the voice sum, in the rack's order, each enabled effect
//! as CalmSynth's nearest.

use super::{Builder, Curve, Target, Targets, index, p, put, q};
use crate::patch::Patch;

/// The effects by their numbers in the order words (reference/serum-preset.md, section 2.7).
const NAMES: [&str; 10] = ["Distortion", "Flanger", "Phaser", "Chorus", "Delay", "Compressor", "Reverb", "EQ", "FX Filter", "Hyper"];
const ENABLE: [&str; 10] = ["Dist Enable", "Flg Enable", "Phs Enable", "Cho Enable", "Dly Enable", "Comp Enable", "Rev Enable", "EQ Enable", "FX Fil Enable", "Hyp Enable"];

/// Serum's delay lengths when synced, in bars, where the knob is at or past each.
const DELAY: [(f64, f64); 12] = [
    (0.0, 1.0 / 512.0), (0.046, 1.0 / 256.0), (0.137, 1.0 / 128.0), (0.228, 1.0 / 64.0), (0.319, 1.0 / 32.0), (0.410, 1.0 / 16.0),
    (0.501, 1.0 / 8.0), (0.591, 0.25), (0.682, 0.5), (0.773, 1.0), (0.864, 2.0), (0.955, 4.0),
];

/// Serum's reverb's decay in seconds at 500 Hz as CalmSynth's reverb's decay, and its top decay,
/// fitted to Serum's decay at 500 Hz, 4 kHz, and 8 kHz in its impulse response, at sizes 0, 0.1,
/// 0.2, 0.3, 0.35, and 0.45 (rows) and decays 0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.7, and 1 (columns),
/// its high cut at 0.35: within about 12 percent in every band to a decay of 0.4. Past 0.5 Serum
/// damps its top harder than CalmSynth's top decay reaches, and the decay is Serum's at 500 Hz.
const REVERB_SIZES: [f64; 6] = [0.0, 0.1, 0.2, 0.3, 0.35, 0.45];
const REVERB_DECAYS: [f64; 8] = [0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.7, 1.0];
const REVERB_DECAY: [[f64; 8]; 6] = [
    [0.50, 0.58, 1.12, 2.06, 3.00, 5.39, 10.97, 10.97],
    [0.55, 0.71, 1.12, 2.06, 3.46, 5.89, 13.69, 13.69],
    [0.67, 0.82, 1.30, 2.06, 3.67, 6.46, 16.33, 16.33],
    [1.03, 1.06, 1.22, 1.89, 3.46, 6.67, 16.72, 16.72],
    [1.22, 1.26, 1.41, 2.00, 3.46, 6.77, 16.47, 16.47],
    [1.22, 1.26, 1.83, 2.31, 3.67, 7.02, 17.27, 17.27],
];
const REVERB_TOP: [[f64; 8]; 6] = [
    [0.16, 0.20, 0.22, 0.27, 0.30, 0.37, 0.49, 0.49],
    [0.23, 0.25, 0.33, 0.37, 0.42, 0.48, 0.69, 0.69],
    [0.63, 0.53, 0.44, 0.54, 0.59, 0.58, 0.92, 0.92],
    [1.03, 1.06, 1.22, 1.11, 0.93, 0.93, 1.13, 1.13],
    [1.22, 1.26, 1.41, 1.42, 1.14, 1.05, 1.23, 1.23],
    [1.22, 1.26, 1.83, 2.26, 1.76, 1.50, 1.43, 1.43],
];
/// The high cut's share of the decay at 500 Hz and at 4 kHz against its default of 0.35:
/// Serum's high cut at full is its darkest and shortest tail, at 0 its brightest.
const HIGH_CUT_LOW: &[(f64, f64)] = &[(0.0, 1.095), (0.2, 1.078), (0.35, 1.0), (0.5, 1.007), (0.75, 0.855), (1.0, 0.65)];
const HIGH_CUT_SHELF: &[(f64, f64)] = &[(0.0, 3.0), (0.2, 2.0), (0.35, 0.0), (0.5, -3.0), (0.75, -10.0), (1.0, -20.0)];
const HIGH_CUT_TOP: &[(f64, f64)] = &[(0.0, 1.23), (0.2, 1.11), (0.35, 1.0), (0.5, 0.84), (0.75, 0.645), (1.0, 0.58)];
/// The tail's gain in dB, sin^2(pi w / 2) less 1.3 dB, as CalmSynth's tail is that much louder;
/// and what comes straight through, the dry and the reverb's own tap together, measured.
const REVERB_WET: &[(f64, f64)] = &[(0.0, -150.0), (0.02, -61.4), (0.05, -45.5), (0.1, -33.5), (0.15, -26.6), (0.2, -21.7), (0.25, -18.0), (0.3, -15.0), (0.4, -10.5), (0.5, -7.3), (0.6, -5.0), (0.7, -3.3), (0.8, -2.2), (0.9, -1.5), (1.0, -1.3)];
const REVERB_DIRECT: &[(f64, f64)] = &[(0.0, 1.0), (0.1, 0.994), (0.25, 0.95), (0.4, 0.814), (0.5, 0.654), (0.6, 0.446), (0.7, 0.218), (0.75, 0.108), (0.8, 0.009), (0.9, -0.139), (1.0, -0.192)];

/// Serum's reverb's (decay, top decay) at a size and decay, between the grid's points.
fn reverb_time(size: f64, decay: f64) -> (f64, f64) {
    let place = |xs: &[f64], x: f64| {
        let x = x.clamp(xs[0], xs[xs.len() - 1]);
        let i = xs.iter().rposition(|&v| v <= x).unwrap_or(0).min(xs.len() - 2);
        (i, (x - xs[i]) / (xs[i + 1] - xs[i]))
    };
    let ((i, u), (j, v)) = (place(&REVERB_SIZES, size), place(&REVERB_DECAYS, decay));
    let at = |g: &[[f64; 8]; 6]| {
        // In logs, as decays go.
        let l = |a: usize, c: usize| g[a][c].ln();
        ((1.0 - u) * (1.0 - v) * l(i, j) + u * (1.0 - v) * l(i + 1, j) + (1.0 - u) * v * l(i, j + 1) + u * v * l(i + 1, j + 1)).exp()
    };
    (at(&REVERB_DECAY), at(&REVERB_TOP))
}

/// What brings an import to Serum's loudness, in dB: the init patch was 13.7 LU quieter.
const LEVEL: f64 = 13.7;

fn t(module: &str, input: &str, curve: Curve) -> Target {
    Target { module: module.into(), input: input.into(), curve, offset: 0.0 }
}

pub(super) fn chain(b: &mut Builder, patch: &Patch, targets: &mut Targets) {
    let mut order: Vec<(u32, usize)> = (0..10).filter(|&e| p(patch, ENABLE[e]) > 0.5).map(|e| (patch.effect_order[e], e)).collect();
    order.sort();
    b.line("disconnect \"voice sum to master\"");
    let mut last = "voice sum".to_string();
    for (_, e) in order {
        if let Some(out) = effect(b, e, patch, targets, &last) {
            last = out;
        }
    }
    b.add("gain", "Master volume", None);
    b.connect(&last, "audio", "Master volume", "audio");
    b.connect("Master volume", "audio", "master", "audio");
    // Serum's level, the import's voice sum resting at a quarter: measured on the init patch.
    put(targets, index("MasterVol"), Target { offset: LEVEL, ..t("Master volume", "dB", Curve::Master) });
}

/// Serum's mix of an effect, measured on its delay and reverb from a click: the wet comes in as
/// s = sin^2(pi w / 2) and the dry goes as 1 - s^2, no crossfade (at half, the dry 0.75 and the
/// wet 0.5). At exactly 1 Serum's delay passed the dry whole again beside the wet, which its
/// chorus and distortion do not, and which is not made.
const SERUM_WET: &[(f64, f64)] = &[(0.0, 0.0000), (0.05, 0.0062), (0.1, 0.0245), (0.15, 0.0545), (0.2, 0.0955), (0.25, 0.1464), (0.3, 0.2061), (0.35, 0.2730), (0.4, 0.3455), (0.45, 0.4218), (0.5, 0.5000), (0.55, 0.5782), (0.6, 0.6545), (0.65, 0.7270), (0.7, 0.7939), (0.75, 0.8536), (0.8, 0.9045), (0.85, 0.9455), (0.9, 0.9755), (0.95, 0.9938), (0.99, 0.9998), (1.0, 1.0000)];
const SERUM_DRY: &[(f64, f64)] = &[(0.0, 1.0000), (0.05, 1.0000), (0.1, 0.9994), (0.15, 0.9970), (0.2, 0.9909), (0.25, 0.9786), (0.3, 0.9575), (0.35, 0.9255), (0.4, 0.8806), (0.45, 0.8221), (0.5, 0.7500), (0.55, 0.6657), (0.6, 0.5716), (0.65, 0.4715), (0.7, 0.3697), (0.75, 0.2714), (0.8, 0.1819), (0.85, 0.1060), (0.9, 0.0483), (0.95, 0.0123), (0.99, 0.0005), (1.0, 0.0000)];

/// The dry and the effect's sound mixed after it as Serum mixes them, by the mix knob.
fn wet(b: &mut Builder, name: &str, dry: &str, out: &str, mix: &str, patch: &Patch, targets: &mut Targets) -> String {
    if p(patch, mix) > 0.999 && !patch.mods.iter().any(|m| m.destination as usize == index(mix)) {
        return out.to_string();
    }
    let (d, w, x) = (format!("{name} dry"), format!("{name} wet"), format!("{name} mix"));
    b.add("gain", &d, None);
    b.connect(dry, "audio", &d, "audio");
    put(targets, index(mix), t(&d, "amplitude", Curve::Points(SERUM_DRY)));
    b.add("gain", &w, None);
    b.connect(out, "audio", &w, "audio");
    put(targets, index(mix), t(&w, "amplitude", Curve::Points(SERUM_WET)));
    b.add("gain", &x, None);
    b.connect(&d, "audio", &x, "audio");
    b.connect(&w, "audio", &x, "audio");
    x
}

/// Makes effect e after `last`, and gives what comes out of it.
fn effect(b: &mut Builder, e: usize, patch: &Patch, targets: &mut Targets, last: &str) -> Option<String> {
    let name = NAMES[e];
    match e {
        0 => {
            let mode = (p(patch, "Dist_Mode") * 15.0).round() as usize;
            let modes = ["Tube", "SoftClip", "HardClip", "Diode 1", "Diode 2", "Lin.Fold", "Sin Fold", "Zero-Square", "Downsample", "Asym", "Rectify", "X-Shaper", "X-Shaper (Asym)", "Sine Shaper", "Stomp Box", "Tape Sat."];
            if mode == 8 {
                // Serum's Downsample is a sample and hold of the sound, its rate falling with the
                // drive: fitted on a saw at C3, 25 kHz at none, 7.9 at a quarter, 3.1 at half, 1.5
                // at three quarters, 607 Hz at 0.9, and 515 at full, within 0.1 to 1.9 dB heard;
                // in octaves between.
                b.add("sample and hold", name, None);
                b.setting(name, "source", "input");
                b.setting(name, "key tracking", "0");
                b.connect(last, "audio", name, "audio");
                const RATE: &[(f64, f64)] = &[(0.0, 25000.0), (0.05, 19855.0), (0.1, 15769.0), (0.15, 12524.0), (0.2, 9947.0), (0.25, 7900.0), (0.3, 6565.0), (0.35, 5455.0), (0.4, 4533.0), (0.45, 3767.0), (0.5, 3130.0), (0.55, 2704.0), (0.6, 2337.0), (0.65, 2019.0), (0.7, 1744.0), (0.75, 1507.0), (0.8, 1072.0), (0.85, 763.0), (0.9, 607.0), (0.95, 575.0), (1.0, 515.0)];
                put(targets, index("Dist_Drv"), t(name, "frequency", Curve::Points(RATE)));
                return Some(wet(b, name, last, name, "Dist_Wet", patch, targets));
            }
            let (shape, exact) = match mode {
                1 => ("soft", true),
                2 => ("hard", true),
                5 | 6 | 13 => ("fold", mode == 5),
                3 | 4 | 9 | 10 | 12 => ("lopsided", false),
                _ => ("soft", false),
            };
            // Its filter, off, before the clipper, or after it: a state-variable filter from low
            // pass through band pass to high pass as its knob goes, at the effects filter's
            // frequencies, its bandwidth in octaves as a Q.
            let place = (p(patch, "Dist_PrePost") * 2.0).round() as usize;
            let tone = format!("{name} filter");
            if place > 0 {
                let kind = p(patch, "Dist_L/B/H");
                b.add(if kind < 0.25 { "low pass" } else if kind < 0.75 { "band pass" } else { "high pass" }, &tone, None);
                put(targets, index("Dist_Freq"), t(&tone, "cutoff", Curve::FxCutoff));
                let octaves = Curve::Shown(index("Dist_BW"), 1.0).at(p(patch, "Dist_BW")).max(0.05);
                let q = 2f64.powf(octaves / 2.0) / (2f64.powf(octaves) - 1.0);
                b.set(&tone, "Q", q.clamp(0.3, 20.0));
            }
            b.add("soft clipper", name, None);
            b.set(name, "mix", 1.0);
            b.setting(name, "shape", shape);
            if place == 1 {
                b.connect(last, "audio", &tone, "audio");
                b.connect(&tone, "audio", name, "audio");
            } else {
                b.connect(last, "audio", name, "audio");
            }
            // Fitted against Serum on a saw at C3 played loud and 35 dB quieter, so that both how
            // much it presses the loud against the quiet and its level match: its Tube presses
            // 0.7 dB at a quarter, 1.9 at half, 4.8 at three quarters, and 23 at full, its
            // SoftClip barely at all below full, and either is 6 dB under the dry at no drive.
            // A gain after brings each to Serum's level. The other modes take the nearer.
            let tube_like = matches!(mode, 0 | 3 | 4 | 9 | 10 | 12 | 14 | 15);
            let (drive, after): (&'static [(f64, f64)], &'static [(f64, f64)]) = if tube_like {
                (&[(0.0, 0.0), (0.25, 12.0), (0.5, 18.0), (0.76, 24.0), (1.0, 44.0)], &[(0.0, -5.9), (0.25, -15.7), (0.5, -18.2), (0.76, -17.9), (1.0, -14.4)])
            } else {
                (&[(0.0, 0.0), (0.5, 0.0), (0.76, 10.0), (1.0, 18.0)], &[(0.0, -5.9), (0.25, -5.5), (0.5, -3.2), (0.76, -8.8), (1.0, -12.0)])
            };
            put(targets, index("Dist_Drv"), t(name, "drive", Curve::Points(drive)));
            let level = format!("{name} level");
            b.add("gain", &level, None);
            if place == 2 {
                b.connect(name, "audio", &tone, "audio");
                b.connect(&tone, "audio", &level, "audio");
            } else {
                b.connect(name, "audio", &level, "audio");
            }
            put(targets, index("Dist_Drv"), t(&level, "dB", Curve::Points(after)));
            if !exact {
                b.say(format!("{name}: Serum's {} is CalmSynth's {shape} shape.", modes[mode.min(15)]));
            }
            Some(wet(b, name, last, &level, "Dist_Wet", patch, targets))
        }
        1 => {
            b.add("flanger", name, None);
            b.connect(last, "audio", name, "audio");
            put(targets, index("Flg_Rate"), t(name, "rate", Curve::Shown(index("Flg_Rate"), 1.0)));
            put(targets, index("Flg_Feed"), t(name, "feedback", Curve::Line(-0.95, 0.95)));
            // Fitted on a saw at C3 over 3 s: CalmSynth's flanger at its mix of 0.15 times Serum's
            // wet comes nearest (3.5 dB heard at full wet, 1.6 to 1.9 below), where the mix of
            // Serum's knob was 4.4 and 7.1.
            put(targets, index("Flg_Wet"), t(name, "mix", Curve::Line(0.0, 0.15)));
            b.say(format!("{name}: CalmSynth's flanger, its depth and stereo phase as they come."));
            Some(name.into())
        }
        2 => {
            b.add("phaser", name, None);
            b.connect(last, "audio", name, "audio");
            put(targets, index("Phs_Rate"), t(name, "rate", Curve::Shown(index("Phs_Rate"), 1.0)));
            put(targets, index("Phs_Feed"), t(name, "feedback", Curve::Line(0.0, 0.95)));
            // Fitted likewise, the phaser at 0.1 times Serum's wet (4.4 dB heard at full, 1.4 to 1.9
            // below); CalmSynth's phaser is not like Serum's, nearest at a little of it.
            put(targets, index("Phs_Wet"), t(name, "mix", Curve::Line(0.0, 0.1)));
            b.say(format!("{name}: CalmSynth's phaser, its centre and depth as they come."));
            Some(name.into())
        }
        3 => {
            b.add("chorus", name, None);
            b.connect(last, "audio", name, "audio");
            b.set(name, "mix", 1.0);
            put(targets, index("Cho_Rate"), t(name, "rate", Curve::Shown(index("Cho_Rate"), 1.0)));
            put(targets, index("Cho_Dly"), t(name, "delay", Curve::Shown(index("Cho_Dly"), 1000.0)));
            put(targets, index("Cho_Dep"), t(name, "depth", Curve::Shown(index("Cho_Dep"), 1000.0)));
            // Serum's chorus sends its copies through a low pass at its filter knob, 1 kHz at
            // its default (measured from a click: at 20 kHz each copy is 6 dB under the dry, at
            // 1 kHz 25), and mixes them in as its other effects do.
            let tone = format!("{name} tone");
            b.add("low pass", &tone, None);
            b.set(&tone, "Q", 0.7071);
            b.connect(name, "audio", &tone, "audio");
            put(targets, index("Cho_Filt"), t(&tone, "cutoff", Curve::Shown(index("Cho_Filt"), 1.0)));
            // Each side has one copy at 6.4 dB under the dry, where the chorus's copies are its whole.
            let copies = format!("{name} copies");
            b.add("gain", &copies, None);
            b.set(&copies, "dB", -6.4);
            b.connect(&tone, "audio", &copies, "audio");
            if p(patch, "Cho_Feed") > 0.01 {
                b.say(format!("{name}: its feedback is not made."));
            }
            Some(wet(b, name, last, &copies, "Cho_Wet", patch, targets))
        }
        4 => {
            b.add("echo", name, None);
            b.connect(last, "audio", name, "audio");
            b.set(name, "mix", 1.0);
            // Each side's time times its offset, 0.5 + k (0.75 at a quarter, 1.5 at full),
            // measured from a click's echoes; one time for both here.
            let offset = |side: &str| 0.5 + p(patch, &format!("Dly_Off {side}"));
            let (l, r) = if p(patch, "Dly_BPM_Sync") > 0.5 {
                b.setting(name, "tempo sync", "on");
                let time = |k: f64| DELAY.iter().rev().find(|(at, _)| k >= *at - 1e-6).map_or(0.25, |s| s.1) * 2.0;
                (time(p(patch, "Dly_TimL")), time(p(patch, "Dly_TimR")))
            } else {
                // Free, 500 k^4 ms, measured (Serum shows a millisecond more).
                let time = |k: f64| 0.5 * k.powi(4);
                (time(p(patch, "Dly_TimL")), time(p(patch, "Dly_TimR")))
            };
            let (l, r) = (l * offset("L"), r * offset("R"));
            b.line(format!("set {} time -- {}", q(name), super::n(((l + r) / 2.0).max(0.001))));
            if (l - r).abs() > 1e-9 {
                b.say(format!("{name}: its two sides' times differ in Serum; both take their mean here."));
            }
            // The feedback is a plain gain on each repeat: 0.4 makes each 8 dB under the last.
            let fb = p(patch, "Dly_Feed");
            b.set(name, "feedback", if fb > 1e-4 { 20.0 * fb.log10() } else { -120.0 });
            if (p(patch, "Dly_Mode") * 2.0).round() as usize == 1 {
                b.set(name, "cross", 1.0);
            }
            let (f, bw) = (Curve::Shown(index("Dly_Freq"), 1.0).at(p(patch, "Dly_Freq")), Curve::Shown(index("Dly_BW"), 1.0).at(p(patch, "Dly_BW")));
            b.set(name, "low cut", (f / 2f64.powf(bw / 2.0)).max(20.0));
            b.set(name, "high cut", (f * 2f64.powf(bw / 2.0)).min(20_000.0));
            Some(wet(b, name, last, name, "Dly_Wet", patch, targets))
        }
        5 => {
            if p(patch, "CmpMBnd") > 0.5 {
                // Fitted against Serum's on a pluck at full mix: CalmSynth's multiband at depth
                // 0.655 of the mix, its times 1.25 as long, 4.9 dB less into it and 2.5 dB less
                // out, within 0.2 dB heard. Its band gains, 0 to 200 percent, as dB on each of
                // CalmSynth's bands' own, fitted on the high band within 1.8 to 2.8 dB heard.
                b.add("multiband", name, None);
                b.connect(last, "audio", name, "audio");
                b.set(name, "time", 1.25);
                b.set(name, "input gain", -4.9);
                put(targets, index("Comp_Wet"), t(name, "depth", Curve::Line(0.0, 0.655)));
                let after = format!("{name} level");
                b.add("gain", &after, None);
                b.connect(name, "audio", &after, "audio");
                // Its threshold and gain still act: the gain as dB on what comes out, as shown,
                // and the threshold mostly as the level out against its rest of 0.5, measured on
                // a pluck (+23.2 dB at 0, +18.8 at a quarter, -25.1 at three quarters); the 2.5 dB
                // less out is the threshold's offset, as a gain's rest is what its targets sum to.
                const THRESHOLD: &[(f64, f64)] = &[(0.0, 23.2), (0.25, 18.75), (0.4, 8.9), (0.5, 0.0), (0.6, -8.4), (0.75, -25.1), (1.0, -35.5)];
                put(targets, index("Cmp_Thr"), Target { offset: -2.5, ..t(&after, "dB", Curve::Points(THRESHOLD)) });
                put(targets, index("CmpGain"), t(&after, "dB", Curve::Shown(index("CmpGain"), 1.0)));
                for (band, param, rest) in [(1, "CompMB L", 14.7), (2, "CompMB M", 9.0), (3, "CompMB H", 13.8)] {
                    const BAND: &[(f64, f64)] = &[(0.0, -17.8), (0.25, -9.8), (0.5, 0.0), (0.75, 6.2), (1.0, 10.2)];
                    put(targets, index(param), Target { offset: rest, ..t(name, &format!("band {band} gain"), Curve::Points(BAND)) });
                }
                b.say(format!("{name}: Serum's multiband is CalmSynth's multiband compressor, fitted at full mix on a pluck."));
                return Some(after);
            }
            b.add("compressor", name, None);
            b.connect(last, "audio", name, "audio");
            put(targets, index("Cmp_Thr"), t(name, "threshold", Curve::Shown(index("Cmp_Thr"), 1.0)));
            put(targets, index("Cmp_Rat"), t(name, "ratio", Curve::Shown(index("Cmp_Rat"), 1.0)));
            put(targets, index("Cmp_Att"), t(name, "attack", Curve::Shown(index("Cmp_Att"), 1.0)));
            put(targets, index("Cmp_Rel"), t(name, "release", Curve::Shown(index("Cmp_Rel"), 1.0)));
            put(targets, index("CmpGain"), t(name, "makeup", Curve::Shown(index("CmpGain"), 1.0)));
            Some(wet(b, name, last, name, "Comp_Wet", patch, targets))
        }
        6 => {
            // Nothing is heard of a reverb whose wet rests at 0 and that no slot moves.
            let moved = |param: &str| patch.mods.iter().any(|m| m.destination as usize == index(param));
            if p(patch, "Verb Wet") < 1e-4 && !moved("Verb Wet") {
                return None;
            }
            b.add("reverb", name, None);
            b.connect(last, "audio", name, "audio");
            b.set(name, "mix", 1.0);
            b.set(name, "pre-delay", 0.0);
            // Serum's decay in octave bands, read from its impulse response over a grid of its
            // size and decay (reverb_time below), set as the decay and top decay that give the
            // nearest; a slot on either knob moves along it at the other's rest. Its high cut
            // damps the tail too, measured beside its default of 0.35.
            let (size, decay, high) = (p(patch, "VerbSize"), p(patch, "Decay"), p(patch, "VerbHiCt"));
            let damp = (Curve::Points(HIGH_CUT_LOW).at(high), Curve::Points(HIGH_CUT_TOP).at(high));
            let along = |f: &dyn Fn(f64) -> (f64, f64), which: usize, scale: f64, minus: f64| -> Curve {
                let points: Vec<(f64, f64)> = (0..=32).map(|i| {
                    let k = i as f64 / 32.0;
                    let at = f(k);
                    (k, scale * if which == 0 { at.0 } else { at.1 } - minus)
                }).collect();
                Curve::Points(Box::leak(points.into_boxed_slice()))
            };
            let rest = reverb_time(size, decay);
            for (which, input, scale) in [(0, "decay", damp.0), (1, "top decay", damp.1)] {
                put(targets, index("Decay"), t(name, input, along(&|k| reverb_time(size, k), which, scale, 0.0)));
                if moved("VerbSize") {
                    let at_rest = if which == 0 { rest.0 } else { rest.1 } * scale;
                    put(targets, index("VerbSize"), t(name, input, along(&|k| reverb_time(k, decay), which, scale, at_rest)));
                }
            }
            put(targets, index("Spin Depth"), t(name, "motion", Curve::Line(0.0, 1.0)));
            // Serum's small rooms answer sooner: its tail begins by 5 ms at a size of 0.1 and at
            // 20 at 0.35, as CalmSynth's does at its size of 1.
            b.setting(name, "size", &super::n((0.25 + 2.14 * size).clamp(0.25, 2.0)));
            // The wet is no crossfade: the tail comes in as sin^2(pi w / 2), and the dry stays
            // whole to a quarter and is gone at full, measured from the click's own sample, with
            // Serum's reverb's own direct tap, the sound turned over at 0.19 of the wet, in it.
            let (tail, dry, out) = (format!("{name} wet"), format!("{name} dry"), format!("{name} out"));
            // The high cut is a tone on the tail as well as a damping in it: a shelf from about
            // 1.5 kHz, measured against its default of 0.35.
            let tone = format!("{name} tone");
            b.add("high shelf", &tone, None);
            b.set(&tone, "frequency", 1500.0);
            b.connect(name, "audio", &tone, "audio");
            put(targets, index("VerbHiCt"), t(&tone, "gain", Curve::Points(HIGH_CUT_SHELF)));
            b.add("gain", &tail, None);
            b.connect(&tone, "audio", &tail, "audio");
            put(targets, index("Verb Wet"), t(&tail, "dB", Curve::Points(REVERB_WET)));
            b.add("gain", &dry, None);
            b.connect(last, "audio", &dry, "audio");
            put(targets, index("Verb Wet"), t(&dry, "amplitude", Curve::Points(REVERB_DIRECT)));
            b.add("gain", &out, None);
            b.connect(&tail, "audio", &out, "audio");
            b.connect(&dry, "audio", &out, "audio");
            if p(patch, "VerbSize") > 0.45 {
                b.say(format!("{name}: its size past 0.45 is measured no further; it is taken as 0.45."));
            }
            b.say(format!("{name}: CalmSynth's own reverb, its decay in each band fitted to Serum's; its low cut and spin rate are not made."));
            Some(out)
        }
        7 => {
            // Serum's EQ bands are the state-variable forms: a shelf, a bell, and at the third
            // type a 12 dB pass filter, a high pass on the low band and a low pass on the high,
            // its gain unused. The bell's and the pass filters' Q, read from the level at the
            // pass filters' cutoff and fitted to the bell's shape (within 0.01 to 0.08 dB at every
            // harmonic), follow one curve; the shelves' Q a gentler one, fitted to the shelf's
            // shape within 0.04 to 0.06 dB.
            const EQ_Q: &[(f64, f64)] = &[(0.0, 0.1), (0.2, 0.131), (0.3, 0.254), (0.4, 0.588), (0.5, 1.291), (0.6, 2.57), (0.7, 4.678), (0.8, 7.92), (0.9, 12.645), (1.0, 19.24)];
            const SHELF_Q: &[(f64, f64)] = &[(0.0, 0.408), (0.2, 0.42), (0.4, 0.517), (0.5, 0.617), (0.6, 0.781), (0.7, 0.99), (0.8, 1.291), (0.9, 1.685), (1.0, 2.135)];
            let mut out = last.to_string();
            for (side, freq, qn, vol, typ) in [("low", "EQ FrqL", "EQ Q L", "EQ VolL", "EQ TypL"), ("high", "EQ FrqH", "EQ Q H", "EQ VolH", "EQ TypH")] {
                let band = format!("EQ {side}");
                let kind = (p(patch, typ) * 2.0).round() as usize;
                if kind == 2 {
                    b.add(if side == "low" { "high pass" } else { "low pass" }, &band, None);
                    put(targets, index(freq), t(&band, "cutoff", Curve::Shown(index(freq), 1.0)));
                } else {
                    b.add("bell", &band, None);
                    b.setting(&band, "band", match (kind, side) { (0, "low") => "low shelf", (0, _) => "high shelf", _ => "bell" });
                    put(targets, index(freq), t(&band, "frequency", Curve::Shown(index(freq), 1.0)));
                    put(targets, index(vol), t(&band, "gain", Curve::Shown(index(vol), 1.0)));
                }
                b.connect(&out, "audio", &band, "audio");
                put(targets, index(qn), t(&band, "Q", Curve::Points(if kind == 0 { SHELF_Q } else { EQ_Q })));
                out = band;
            }
            Some(out)
        }
        8 => {
            let kind = (p(patch, "FX Fil Type") * 95.0).round() as usize;
            let (input, out) = super::filter::make(b, name, kind, patch, targets, true)?;
            b.connect(last, "audio", &input, "audio");
            Some(wet(b, name, last, &out, "FX Fil Wet", patch, targets))
        }
        9 => hyper(b, name, patch, targets, last),
        _ => None,
    }
}

/// Serum's Hyper: CalmSynth's chorus and a gain for its level; then its Dimension.
fn hyper(b: &mut Builder, name: &str, patch: &Patch, targets: &mut Targets, last: &str) -> Option<String> {
    let moved = |param: &str| patch.mods.iter().any(|m| m.destination as usize == index(param));
    // With no copies it leaves the sound as it is.
    let extra = (p(patch, "Hyp_Unison") * 7.0).round() as usize;
    if extra == 0 && !moved("Hyp_Unison") {
        b.say(format!("{name}: Serum's Hyper has no copies here, and does nothing."));
        return None;
    }
    // Its level grows with the copies and the wet, measured against the sound without it on a
    // saw at 1, 2, 4, and 7 copies past the first (from -1.7 LU at one copy to +5.7 at seven at
    // full wet, much the same at every rate): a gain after CalmSynth's chorus brings it there.
    // At a rate of 0 its copies detune nothing (measured on a sine) but still colour it, as
    // copies held apart do: the chorus at rate 0 stays nearer than a gain alone.
    let between = |table: &[(f64, &[f64])]| -> Vec<f64> {
        let u = (extra.max(1) as f64).min(7.0);
        let i = table.iter().rposition(|r| r.0 <= u).unwrap_or(0).min(table.len() - 2);
        let (a, c) = (table[i], table[i + 1]);
        let f = ((u - a.0) / (c.0 - a.0)).clamp(0.0, 1.0);
        (0..a.1.len()).map(|k| a.1[k] + (c.1[k] - a.1[k]) * f).collect()
    };
    let level = format!("{name} level");
    b.add("chorus", name, None);
    b.connect(last, "audio", name, "audio");
    let copies = extra + 1;
    b.setting(name, "copies", &copies.to_string());
    // Fitted against Serum's Hyper on a saw at 50 and 100 percent wet, within 2 to 3 dB heard: a
    // chorus a little wetter than Serum's mix, its copies some 8 ms back and 18 times the detune
    // knob in ms deep, slow.
    put(targets, index("Hyp_Wet"), t(name, "mix", Curve::Points(&[(0.0, 0.0), (0.5, 0.5), (1.0, 0.85)])));
    put(targets, index("Hyp_Detune"), t(name, "depth", Curve::Line(0.0, 18.0)));
    put(targets, index("Hyp_Rate"), t(name, "rate", Curve::Line(0.0, 0.25)));
    b.set(name, "delay", 8.0);
    b.add("gain", &level, None);
    b.connect(name, "audio", &level, "audio");
    // The gain at wets of a quarter, half, and full.
    let g = between(&[(1.0, &[2.05, 3.4, 2.6]), (2.0, &[2.55, 5.5, 6.4]), (4.0, &[2.85, 7.6, 12.5]), (7.0, &[3.35, 9.7, 17.5])]);
    let points = vec![(0.0, 0.0), (0.25, g[0]), (0.5, g[1]), (1.0, g[2])];
    put(targets, index("Hyp_Wet"), t(&level, "dB", Curve::Points(Box::leak(points.into_boxed_slice()))));
    b.say(format!("{name}: Serum's Hyper is CalmSynth's chorus of {copies} copies; not the same."));
    dimension(b, level, patch, targets)
}

/// The Hyper's Dimension after `level`, where its mix is up or a slot moves it.
fn dimension(b: &mut Builder, level: String, patch: &Patch, targets: &mut Targets) -> Option<String> {
    let moved = |param: &str| patch.mods.iter().any(|m| m.destination as usize == index(param));
    if p(patch, "HypDim_Mix") <= 0.01 && !moved("HypDim_Mix") {
        return Some(level);
    }
    // The Dimension, measured from Serum's renders of a mono noise: the side given the mid
    // delayed and turned over, at a gain linear in the mix (side 5.5 dB under the mid at
    // full), the delay 20.9 ms at size 0 to 7.3 ms at full. One delay stands for what may
    // be several. Summed to mono it is the sound as it was.
    let (split, delay, flip, amount, join) = ("Dimension split", "Dimension delay", "Dimension invert", "Dimension amount", "Dimension");
    b.add("mid side split", split, None);
    b.connect(&level, "audio", split, "audio");
    b.add("delay", delay, None);
    b.line(format!("setting {} longest -- 0.05", q(delay)));
    b.connect(split, "mid", delay, "audio");
    b.add("phase inverter", flip, None);
    b.connect(delay, "audio", flip, "audio");
    b.add("gain", amount, None);
    b.connect(flip, "audio", amount, "audio");
    b.add("mid side join", join, None);
    b.connect(split, "mid", join, "mid");
    b.connect(split, "side", join, "side");
    b.connect(amount, "audio", join, "side");
    put(targets, index("HypDim_Size"), t(delay, "time", Curve::Line(0.0209, 0.0073)));
    put(targets, index("HypDim_Mix"), t(amount, "dB", Curve::DimMix));
    Some(join.into())
}
