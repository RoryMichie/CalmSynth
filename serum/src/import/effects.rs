//! Serum's effects rack as a chain after the voice sum, in the rack's order, each enabled effect
//! as CalmSynth's nearest.

use super::{Builder, Curve, Target, Targets, index, p, put, q};
use crate::patch::Patch;

/// The flanger's and the phaser's mix: Serum's of half the wet knob (copied: dry 0.75 and wet 0.5
/// at full, 0.9986 and 0.038 at a quarter), so at full it is the two alike, never the sweep alone.
const HALF_DRY: &[(f64, f64)] = &[(0.0, 1.0000), (0.05, 1.0000), (0.1, 1.0000), (0.15, 0.9998), (0.2, 0.9994), (0.25, 0.9986), (0.3, 0.9970), (0.35, 0.9946), (0.4, 0.9909), (0.45, 0.9856), (0.5, 0.9786), (0.55, 0.9693), (0.6, 0.9575), (0.65, 0.9430), (0.7, 0.9255), (0.75, 0.9047), (0.8, 0.8806), (0.85, 0.8531), (0.9, 0.8221), (0.95, 0.7877), (1.0, 0.7500)];
const HALF_WET: &[(f64, f64)] = &[(0.0, 0.0000), (0.05, 0.0015), (0.1, 0.0062), (0.15, 0.0138), (0.2, 0.0245), (0.25, 0.0381), (0.3, 0.0545), (0.35, 0.0737), (0.4, 0.0955), (0.45, 0.1198), (0.5, 0.1464), (0.55, 0.1753), (0.6, 0.2061), (0.65, 0.2388), (0.7, 0.2730), (0.75, 0.3087), (0.8, 0.3455), (0.85, 0.3833), (0.9, 0.4218), (0.95, 0.4608), (1.0, 0.5000)];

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
    let start = b.names.len();
    let mut last = "voice sum".to_string();
    for (_, e) in order {
        if let Some(out) = effect(b, e, patch, targets, &last) {
            last = out;
        }
    }
    // Serum's rack is one chain after the voices, whatever moves it: a module of it that a
    // per-voice slot moves would otherwise follow into a voice of its own and end with it,
    // cutting the tails of everything before it.
    for name in b.names[start..].to_vec() {
        b.line(format!("voicing {} global", super::q(&name)));
        b.rack.insert(name);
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
            // Serum's own shapes, read from its code (reference/serum-distortion.md), the drive
            // knob their amount; HardClip the hard shape at a gain of 1 + 4 d^3. The modes not
            // yet read take the nearest, fitted.
            let serum = match mode {
                0 => Some("tube"),
                1 => Some("soft knee"),
                3 => Some("diode"),
                4 => Some("diode sine"),
                5 => Some("linear fold"),
                6 => Some("sine fold"),
                7 => Some("zero square"),
                9 => Some("asymmetric"),
                _ => None,
            };
            let (shape, exact) = match (mode, serum) {
                (_, Some(shape)) => (shape, true),
                (2, None) => ("hard", true),
                (13, None) => ("fold", false),
                (10 | 12, None) => ("lopsided", false),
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
            let tube_like = matches!(mode, 10 | 12 | 14 | 15);
            let (drive, after): (&'static [(f64, f64)], &'static [(f64, f64)]) = if serum.is_some() || mode == 2 {
                (&[], &[])
            } else if tube_like {
                (&[(0.0, 0.0), (0.25, 12.0), (0.5, 18.0), (0.76, 24.0), (1.0, 44.0)], &[(0.0, -5.9), (0.25, -15.7), (0.5, -18.2), (0.76, -17.9), (1.0, -14.4)])
            } else {
                (&[(0.0, 0.0), (0.5, 0.0), (0.76, 10.0), (1.0, 18.0)], &[(0.0, -5.9), (0.25, -5.5), (0.5, -3.2), (0.76, -8.8), (1.0, -12.0)])
            };
            // Serum doubles the sound into its shapes and takes a quarter of what comes out (its
            // rack, 0x18013cbc0 and 0x18013d049), oversampled four times: half, for a quiet sound.
            // Fed the sound as it is with half after instead, Tube to Asym were 0.1 to 1.3 dB
            // further from Serum heard at most drives.
            let into = 6.0206;
            if serum.is_some() {
                b.set(name, "drive", into);
                put(targets, index("Dist_Drv"), t(name, "amount", Curve::Line(0.0, 1.0)));
            } else if mode == 2 {
                const HARD: &[(f64, f64)] = &[
                    (0.0, 0.0), (0.1, 0.0347), (0.2, 0.2736), (0.3, 0.8908), (0.4, 1.9798), (0.5, 3.5218), (0.6, 5.4089), (0.7, 7.5023),
                    (0.8, 9.6803), (0.9, 11.8569), (1.0, 13.9794),
                ];
                put(targets, index("Dist_Drv"), Target { module: name.into(), input: "drive".into(), curve: Curve::Points(HARD), offset: into });
            } else {
                put(targets, index("Dist_Drv"), t(name, "drive", Curve::Points(drive)));
            }
            let level = format!("{name} level");
            b.add("gain", &level, None);
            if place == 2 {
                b.connect(name, "audio", &tone, "audio");
                b.connect(&tone, "audio", &level, "audio");
            } else {
                b.connect(name, "audio", &level, "audio");
            }
            if !after.is_empty() {
                put(targets, index("Dist_Drv"), t(&level, "dB", Curve::Points(after)));
            } else {
                b.set(&level, "dB", -6.0206 - into);
            }
            if !exact {
                b.say(format!("{name}: Serum's {} is CalmSynth's {shape} shape.", modes[mode.min(15)]));
            }
            Some(wet(b, name, last, &level, "Dist_Wet", patch, targets))
        }
        1 => {
            // Serum's flanger, as its code builds it (reference/serum-chorus.md, section 3): the
            // sweep flanger, its depth 7 k ms, its feedback and stereo the knobs as they are.
            b.add("sweep flanger", name, None);
            b.connect(last, "audio", name, "audio");
            put(targets, index("Flg_Rate"), t(name, "rate", Curve::Shown(index("Flg_Rate"), 1.0)));
            put(targets, index("Flg_Dep"), t(name, "depth", Curve::Line(0.0, 7.0)));
            put(targets, index("Flg_Feed"), t(name, "feedback", Curve::Line(0.0, 1.0)));
            put(targets, index("Flg_Stereo"), t(name, "stereo", Curve::Line(0.0, 1.0)));
            put(targets, index("Flg_Wet"), t(name, "dry", Curve::Points(HALF_DRY)));
            put(targets, index("Flg_Wet"), t(name, "wet", Curve::Points(HALF_WET)));
            Some(name.into())
        }
        2 => {
            // Serum's phaser, as its code builds it (reference/serum-chorus.md, section 4).
            b.add("spread phaser", name, None);
            b.connect(last, "audio", name, "audio");
            put(targets, index("Phs_Rate"), t(name, "rate", Curve::Shown(index("Phs_Rate"), 1.0)));
            put(targets, index("Phs_Frq"), t(name, "frequency", Curve::PhaserFrequency));
            put(targets, index("Phs_Dpth"), t(name, "depth", Curve::PhaserDepth));
            put(targets, index("Phs_Feed"), t(name, "feedback", Curve::Line(0.0, 0.99)));
            put(targets, index("Phs_Stereo"), t(name, "stereo", Curve::Line(0.0, 1.0)));
            put(targets, index("Phs_Wet"), t(name, "dry", Curve::Points(HALF_DRY)));
            put(targets, index("Phs_Wet"), t(name, "wet", Curve::Points(HALF_WET)));
            Some(name.into())
        }
        3 => {
            // Serum's chorus, as its code builds it (reference/serum-chorus.md): the quad chorus,
            // its knobs' laws copied from the running plugin.
            const DELAY: &[(f64, f64)] = &[(0.0, 0.1000), (0.05, 0.1500), (0.1, 0.3000), (0.15, 0.5500), (0.2, 0.9000), (0.25, 1.3500), (0.3, 1.9000), (0.35, 2.5500), (0.4, 3.3000), (0.45, 4.1500), (0.5, 5.1000), (0.55, 6.1500), (0.6, 7.3000), (0.65, 8.5500), (0.7, 9.9000), (0.75, 11.3500), (0.8, 12.9000), (0.85, 14.5500), (0.9, 16.3000), (0.95, 18.1500), (1.0, 20.1000)];
            const DEPTH: &[(f64, f64)] = &[(0.0, 0.0000), (0.05, 0.3125), (0.1, 1.2500), (0.15, 2.8125), (0.2, 5.0000), (0.25, 7.8125), (0.3, 11.2500), (0.35, 15.3125), (0.4, 20.0000), (0.45, 25.3125), (0.5, 31.2500), (0.55, 37.8125), (0.6, 45.0000), (0.65, 52.8125), (0.7, 61.2500), (0.75, 70.3125), (0.8, 80.0000), (0.85, 90.3125), (0.9, 101.2500), (0.95, 112.8125), (1.0, 125.0000)];
            const FILTER: &[(f64, f64)] = &[(0.0, 50.0000), (0.05, 66.5007), (0.1, 88.4468), (0.15, 117.6354), (0.2, 156.4567), (0.25, 208.0896), (0.3, 276.7619), (0.35, 368.0971), (0.4, 489.5742), (0.45, 651.1403), (0.5, 866.0254), (0.55, 1151.8255), (0.6, 1531.9435), (0.65, 2037.5056), (0.7, 2709.9101), (0.75, 3604.2171), (0.8, 4793.6576), (0.85, 6375.6295), (0.9, 8479.6736), (0.95, 11278.0807), (1.0, 15000.0000)];
            b.add("quad chorus", name, None);
            b.connect(last, "audio", name, "audio");
            put(targets, index("Cho_Rate"), t(name, "rate", Curve::Shown(index("Cho_Rate"), 1.0)));
            put(targets, index("Cho_Dly"), t(name, "first delay", Curve::Points(DELAY)));
            put(targets, index("Cho_Dly2"), t(name, "second delay", Curve::Points(DELAY)));
            put(targets, index("Cho_Dep"), t(name, "depth", Curve::Points(DEPTH)));
            put(targets, index("Cho_Feed"), t(name, "feedback", Curve::Line(0.0, 0.95)));
            put(targets, index("Cho_Filt"), t(name, "filter", Curve::Points(FILTER)));
            put(targets, index("Cho_Wet"), t(name, "dry", Curve::Points(SERUM_DRY)));
            put(targets, index("Cho_Wet"), t(name, "wet", Curve::Points(SERUM_WET)));
            Some(name.into())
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
            if !patch.reverb_plate {
                // Serum's Hall as its code builds it (reference/serum-reverb.md, section 2): Decay
                // is its pre-delay, Spin Rate its damping, and Spin Depth its width.
                b.add("hall reverb", name, None);
                b.connect(last, "audio", name, "audio");
                put(targets, index("VerbSize"), t(name, "size", Curve::HallSize));
                put(targets, index("Decay"), t(name, "pre-delay", Curve::ScaledSquare(0.25)));
                put(targets, index("Spin Rate"), t(name, "damping", Curve::ScaledSquare(0.95)));
                put(targets, index("VerbLoCt"), t(name, "low cut", Curve::HallCut(true)));
                put(targets, index("VerbHiCt"), t(name, "high cut", Curve::HallCut(false)));
                put(targets, index("Spin Depth"), t(name, "width", Curve::Line(0.0, 1.0)));
                put(targets, index("Verb Wet"), t(name, "dry", Curve::MixDry));
                put(targets, index("Verb Wet"), t(name, "wet", Curve::MixWet));
                return Some(name.to_string());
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
            b.say(format!("{name}: CalmSynth's own reverb, its decay in each band fitted to Serum's; its low cut and spin rate are not made; Serum's Plate is not yet made as its code builds it."));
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

/// Serum's Hyper's dry gain at each wet: 1 - (5/9) times its wet (reference/serum-hyper.md), so
/// that at full wet the sound stays at 4/9.
const HYPER_DRY: &[(f64, f64)] = &[(0.0, 1.0000), (0.05, 0.9966), (0.1, 0.9864), (0.15, 0.9697), (0.2, 0.9469), (0.25, 0.9187), (0.3, 0.8855), (0.35, 0.8483), (0.4, 0.8081), (0.45, 0.7657), (0.5, 0.7222), (0.55, 0.6788), (0.6, 0.6364), (0.65, 0.5961), (0.7, 0.5589), (0.75, 0.5258), (0.8, 0.4975), (0.85, 0.4747), (0.9, 0.4581), (0.95, 0.4479), (0.99, 0.4446), (1.0, 0.4444)];

/// Serum's Hyper and Dimension, as its code builds them: the unison effect (reference/serum-hyper.md).
fn hyper(b: &mut Builder, name: &str, patch: &Patch, targets: &mut Targets, last: &str) -> Option<String> {
    let moved = |param: &str| patch.mods.iter().any(|m| m.destination as usize == index(param));
    b.add("unison effect", name, None);
    b.connect(last, "audio", name, "audio");
    // round(7 k) copies, 0 to 7: with none, the dry gain and the Dimension still act.
    let copies = (p(patch, "Hyp_Unison") * 7.0).round() as usize;
    b.setting(name, "copies", &copies.to_string());
    if moved("Hyp_Unison") {
        b.say(format!("{name}: a slot moves Serum's Hyper's unison; its copies are a setting here, held at {copies}."));
    }
    b.setting(name, "retrigger", if p(patch, "Hyp_Retrig") >= 0.5 { "on" } else { "off" });
    put(targets, index("Hyp_Wet"), t(name, "wet", Curve::Points(SERUM_WET)));
    put(targets, index("Hyp_Wet"), t(name, "dry", Curve::Points(HYPER_DRY)));
    put(targets, index("Hyp_Detune"), t(name, "depth", Curve::Line(0.4, 40.4)));
    put(targets, index("Hyp_Rate"), t(name, "rate", Curve::Square));
    put(targets, index("HypDim_Size"), t(name, "dimension", Curve::Line(15.0, 115.0)));
    put(targets, index("HypDim_Mix"), t(name, "dimension mix", Curve::Line(0.0, 1.0)));
    Some(name.into())
}
