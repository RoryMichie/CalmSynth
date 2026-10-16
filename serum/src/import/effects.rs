//! Serum's effects rack as a chain after the voice sum, in the rack's order, each enabled effect
//! as CalmSynth's nearest.

use super::{Builder, Curve, Step, Target, Targets, index, kept_off, p, put};
use crate::patch::Patch;

/// The flanger's and the phaser's mix: Serum's of half the wet knob (copied: dry 0.75 and wet 0.5
/// at full, 0.9986 and 0.038 at a quarter), so at full it is the two alike, never the sweep alone.
const HALF_DRY: &[(f64, f64)] = &[
    (0.0, 1.0000),
    (0.05, 1.0000),
    (0.1, 1.0000),
    (0.15, 0.9998),
    (0.2, 0.9994),
    (0.25, 0.9986),
    (0.3, 0.9970),
    (0.35, 0.9946),
    (0.4, 0.9909),
    (0.45, 0.9856),
    (0.5, 0.9786),
    (0.55, 0.9693),
    (0.6, 0.9575),
    (0.65, 0.9430),
    (0.7, 0.9255),
    (0.75, 0.9047),
    (0.8, 0.8806),
    (0.85, 0.8531),
    (0.9, 0.8221),
    (0.95, 0.7877),
    (1.0, 0.7500),
];
const HALF_WET: &[(f64, f64)] = &[
    (0.0, 0.0000),
    (0.05, 0.0015),
    (0.1, 0.0062),
    (0.15, 0.0138),
    (0.2, 0.0245),
    (0.25, 0.0381),
    (0.3, 0.0545),
    (0.35, 0.0737),
    (0.4, 0.0955),
    (0.45, 0.1198),
    (0.5, 0.1464),
    (0.55, 0.1753),
    (0.6, 0.2061),
    (0.65, 0.2388),
    (0.7, 0.2730),
    (0.75, 0.3087),
    (0.8, 0.3455),
    (0.85, 0.3833),
    (0.9, 0.4218),
    (0.95, 0.4608),
    (1.0, 0.5000),
];

/// The effects by their numbers in the order words (reference/serum-preset.md, section 2.7).
const NAMES: [&str; 10] =
    ["Distortion", "Flanger", "Phaser", "Chorus", "Delay", "Compressor", "Reverb", "EQ", "FX Filter", "Hyper"];
const ENABLE: [&str; 10] = [
    "Dist Enable",
    "Flg Enable",
    "Phs Enable",
    "Cho Enable",
    "Dly Enable",
    "Comp Enable",
    "Rev Enable",
    "EQ Enable",
    "FX Fil Enable",
    "Hyp Enable",
];
/// Each effect's parameters, by what their names begin with, for whether one that is off is kept.
const PARTS: [&[&str]; 10] = [
    &["Dist_", "FX Dist Level"],
    &["Flg_", "FX Flg Level"],
    &["Phs_", "FX Phaser Level"],
    &["Cho_", "FX Chorus Level"],
    &["Dly_", "FX Delay Level"],
    &["Cmp", "CompMB", "Comp_Wet", "FX Comp Level"],
    &["Verb", "Decay", "Spin ", "FX Reverb Level"],
    &["EQ "],
    &["FX Fil ", "FX Filter Level"],
    &["Hyp", "FX Hyper Level", "FX DimExp Level"],
];

/// Serum's delay lengths when synced, in bars, where the knob is at or past each.
const DELAY: [(f64, f64); 12] = [
    (0.0, 1.0 / 512.0),
    (0.046, 1.0 / 256.0),
    (0.137, 1.0 / 128.0),
    (0.228, 1.0 / 64.0),
    (0.319, 1.0 / 32.0),
    (0.410, 1.0 / 16.0),
    (0.501, 1.0 / 8.0),
    (0.591, 0.25),
    (0.682, 0.5),
    (0.773, 1.0),
    (0.864, 2.0),
    (0.955, 4.0),
];

/// What Serum gives after its voices, in dB: 4, the voice's soft clip at 1 brought out at exactly
/// 4 with the master at full (measured). Taken with VOICE (import.rs), the init patch is as loud
/// as Serum's, which a loudness match first put at 13.7.
const LEVEL: f64 = 12.0412;

fn t(module: &str, input: &str, curve: Curve) -> Target {
    Target { module: module.into(), input: input.into(), curve, offset: 0.0 }
}

pub(super) fn chain(b: &mut Builder, patch: &Patch, targets: &mut Targets) {
    // An effect plays where it is enabled and its record's off flag is not set. One that is off
    // is made too where it is set up or a slot moves it, and gone past by one bypass: of the
    // effect itself where it is one module, otherwise of the dry wet it ends in, whose dry is the
    // sound as it came.
    let on = |e: usize| p(patch, ENABLE[e]) > 0.5 && !patch.effect_off[e];
    let mut order: Vec<(u32, usize)> =
        (0..10).filter(|&e| on(e) || kept_off(patch, PARTS[e])).map(|e| (patch.effect_order[e], e)).collect();
    order.sort();
    b.step(Step::Disconnect { from: "voice sum".into(), to: "master".into() });
    let start = b.names.len();
    let mut last = "voice sum".to_string();
    for (_, e) in order {
        let before = b.names.len();
        let Some(mut out) = effect(b, e, patch, targets, &last) else { continue };
        if !on(e) {
            let name = NAMES[e];
            if b.names.len() == before + 1 && b.names[before] == out {
                b.step(Step::Bypass(out.clone()));
                b.say(format!("{name}: off in Serum, made bypassed."));
            } else {
                let mix = format!("{name} mix");
                if out != mix {
                    let made = format!("{name} out");
                    b.add("dry wet", &made, None);
                    b.connect(&last, "audio", &made, "dry");
                    b.connect(&out, "audio", &made, "wet");
                    b.set(&made, "dry level", 0.0);
                    b.set(&made, "wet level", 1.0);
                    out = made;
                }
                b.step(Step::Bypass(out.clone()));
                b.say(format!("{name}: off in Serum, made with {out} bypassed."));
            }
        }
        last = out;
    }
    // Serum's rack is one chain after the voices, whatever moves it: a module of it that a
    // per-voice slot moves would otherwise follow into a voice of its own and end with it,
    // cutting the tails of everything before it.
    for name in b.names[start..].to_vec() {
        b.step(super::Step::Voicing { module: name.clone(), per_voice: false });
        b.rack.insert(name);
    }
    // Global, so that a sub sent out directly, which is per voice, is summed into it rather than
    // making it a voice's and cutting the rack's tails with the voice.
    b.add("gain", "Master volume", Some(false));
    b.connect(&last, "audio", "Master volume", "audio");
    b.connect("Master volume", "audio", "master", "audio");
    // Serum's level, the import's voice sum resting at a quarter: measured on the init patch.
    put(targets, index("MasterVol"), Target { offset: LEVEL, ..t("Master volume", "dB", Curve::Master) });
}

/// Serum's mix of an effect, measured on its delay and reverb from a click: the wet comes in as
/// s = sin^2(pi w / 2) and the dry goes as 1 - s^2, no crossfade (at half, the dry 0.75 and the
/// wet 0.5). At exactly 1 Serum's delay passed the dry whole again beside the wet, which its
/// chorus and distortion do not, and which is not made.
const SERUM_WET: &[(f64, f64)] = &[
    (0.0, 0.0000),
    (0.05, 0.0062),
    (0.1, 0.0245),
    (0.15, 0.0545),
    (0.2, 0.0955),
    (0.25, 0.1464),
    (0.3, 0.2061),
    (0.35, 0.2730),
    (0.4, 0.3455),
    (0.45, 0.4218),
    (0.5, 0.5000),
    (0.55, 0.5782),
    (0.6, 0.6545),
    (0.65, 0.7270),
    (0.7, 0.7939),
    (0.75, 0.8536),
    (0.8, 0.9045),
    (0.85, 0.9455),
    (0.9, 0.9755),
    (0.95, 0.9938),
    (0.99, 0.9998),
    (1.0, 1.0000),
];
const SERUM_DRY: &[(f64, f64)] = &[
    (0.0, 1.0000),
    (0.05, 1.0000),
    (0.1, 0.9994),
    (0.15, 0.9970),
    (0.2, 0.9909),
    (0.25, 0.9786),
    (0.3, 0.9575),
    (0.35, 0.9255),
    (0.4, 0.8806),
    (0.45, 0.8221),
    (0.5, 0.7500),
    (0.55, 0.6657),
    (0.6, 0.5716),
    (0.65, 0.4715),
    (0.7, 0.3697),
    (0.75, 0.2714),
    (0.8, 0.1819),
    (0.85, 0.1060),
    (0.9, 0.0483),
    (0.95, 0.0123),
    (0.99, 0.0005),
    (1.0, 0.0000),
];

/// The dry and the effect's sound mixed after it as Serum mixes them, by the mix knob.
fn wet(b: &mut Builder, name: &str, dry: &str, out: &str, mix: &str, patch: &Patch, targets: &mut Targets) -> String {
    if p(patch, mix) > 0.999 && !patch.mods.iter().any(|m| m.destination as usize == index(mix)) {
        return out.to_string();
    }
    // One dry wet, whose dry, the sound as it came, a bypass passes.
    let x = format!("{name} mix");
    b.add("dry wet", &x, None);
    b.connect(dry, "audio", &x, "dry");
    b.connect(out, "audio", &x, "wet");
    put(targets, index(mix), t(&x, "dry level", Curve::Points(SERUM_DRY)));
    put(targets, index(mix), t(&x, "wet level", Curve::Points(SERUM_WET)));
    x
}

/// Makes effect e after `last`, and gives what comes out of it.
fn effect(b: &mut Builder, e: usize, patch: &Patch, targets: &mut Targets, last: &str) -> Option<String> {
    let name = NAMES[e];
    match e {
        0 => {
            let mode = (p(patch, "Dist_Mode") * 15.0).round() as usize;
            let modes = [
                "Tube",
                "SoftClip",
                "HardClip",
                "Diode 1",
                "Diode 2",
                "Lin.Fold",
                "Sin Fold",
                "Zero-Square",
                "Downsample",
                "Asym",
                "Rectify",
                "X-Shaper",
                "X-Shaper (Asym)",
                "Sine Shaper",
                "Stomp Box",
                "Tape Sat.",
            ];
            if mode == 8 {
                // Serum's Downsample is a sample and hold of the sound, its rate falling with the
                // drive: fitted on a saw at C3, 25 kHz at none, 7.9 at a quarter, 3.1 at half, 1.5
                // at three quarters, 607 Hz at 0.9, and 515 at full, within 0.1 to 1.9 dB heard;
                // in octaves between.
                b.add("sample and hold", name, None);
                b.setting(name, "source", "input");
                b.setting(name, "key tracking", "0");
                b.connect(last, "audio", name, "audio");
                const RATE: &[(f64, f64)] = &[
                    (0.0, 25000.0),
                    (0.05, 19855.0),
                    (0.1, 15769.0),
                    (0.15, 12524.0),
                    (0.2, 9947.0),
                    (0.25, 7900.0),
                    (0.3, 6565.0),
                    (0.35, 5455.0),
                    (0.4, 4533.0),
                    (0.45, 3767.0),
                    (0.5, 3130.0),
                    (0.55, 2704.0),
                    (0.6, 2337.0),
                    (0.65, 2019.0),
                    (0.7, 1744.0),
                    (0.75, 1507.0),
                    (0.8, 1072.0),
                    (0.85, 763.0),
                    (0.9, 607.0),
                    (0.95, 575.0),
                    (1.0, 515.0),
                ];
                put(targets, index("Dist_Drv"), t(name, "frequency", Curve::Points(RATE)));
                return Some(wet(b, name, last, name, "Dist_Wet", patch, targets));
            }
            // Serum's own shapes, read from its code (reference/serum-distortion.md), the drive
            // knob their amount; HardClip the hard shape at a gain of 1 + 4 d^3. The modes not
            // yet read take the nearest, fitted.
            let serum = match mode {
                10 => Some("rectify"),
                13 => Some("sine shaper"),
                14 => Some("stomp box"),
                15 => Some("tape"),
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
            // Its filter, off, before the shape, or after it: Serum's own L/B/H 12 (read from its
            // code), the Chamberlin filter's low band high, its morph the knob, at the effects
            // filter's frequencies, its resonance min(BW^2, 0.98) + 0.01, no level after its clip.
            let place = (p(patch, "Dist_PrePost") * 2.0).round() as usize;
            let tone = format!("{name} filter");
            if place > 0 {
                b.add("chamberlin", &tone, None);
                b.setting(&tone, "response", "low band high");
                b.setting(&tone, "key tracking", "0");
                put(targets, index("Dist_Freq"), t(&tone, "cutoff", Curve::FxCutoff));
                put(
                    targets,
                    index("Dist_BW"),
                    t(&tone, "Q", Curve::SquaredHeld(&Curve::Points(super::filter::CHAMBERLIN_Q), 0.98, 0.01)),
                );
                put(targets, index("Dist_L/B/H"), t(&tone, "morph", Curve::Line(0.0, 1.0)));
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
                (
                    &[(0.0, 0.0), (0.25, 12.0), (0.5, 18.0), (0.76, 24.0), (1.0, 44.0)],
                    &[(0.0, -5.9), (0.25, -15.7), (0.5, -18.2), (0.76, -17.9), (1.0, -14.4)],
                )
            } else {
                (
                    &[(0.0, 0.0), (0.5, 0.0), (0.76, 10.0), (1.0, 18.0)],
                    &[(0.0, -5.9), (0.25, -5.5), (0.5, -3.2), (0.76, -8.8), (1.0, -12.0)],
                )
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
                    (0.0, 0.0),
                    (0.1, 0.0347),
                    (0.2, 0.2736),
                    (0.3, 0.8908),
                    (0.4, 1.9798),
                    (0.5, 3.5218),
                    (0.6, 5.4089),
                    (0.7, 7.5023),
                    (0.8, 9.6803),
                    (0.9, 11.8569),
                    (1.0, 13.9794),
                ];
                put(
                    targets,
                    index("Dist_Drv"),
                    Target { module: name.into(), input: "drive".into(), curve: Curve::Points(HARD), offset: into },
                );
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
            const DELAY: &[(f64, f64)] = &[
                (0.0, 0.1000),
                (0.05, 0.1500),
                (0.1, 0.3000),
                (0.15, 0.5500),
                (0.2, 0.9000),
                (0.25, 1.3500),
                (0.3, 1.9000),
                (0.35, 2.5500),
                (0.4, 3.3000),
                (0.45, 4.1500),
                (0.5, 5.1000),
                (0.55, 6.1500),
                (0.6, 7.3000),
                (0.65, 8.5500),
                (0.7, 9.9000),
                (0.75, 11.3500),
                (0.8, 12.9000),
                (0.85, 14.5500),
                (0.9, 16.3000),
                (0.95, 18.1500),
                (1.0, 20.1000),
            ];
            const DEPTH: &[(f64, f64)] = &[
                (0.0, 0.0000),
                (0.05, 0.3125),
                (0.1, 1.2500),
                (0.15, 2.8125),
                (0.2, 5.0000),
                (0.25, 7.8125),
                (0.3, 11.2500),
                (0.35, 15.3125),
                (0.4, 20.0000),
                (0.45, 25.3125),
                (0.5, 31.2500),
                (0.55, 37.8125),
                (0.6, 45.0000),
                (0.65, 52.8125),
                (0.7, 61.2500),
                (0.75, 70.3125),
                (0.8, 80.0000),
                (0.85, 90.3125),
                (0.9, 101.2500),
                (0.95, 112.8125),
                (1.0, 125.0000),
            ];
            const FILTER: &[(f64, f64)] = &[
                (0.0, 50.0000),
                (0.05, 66.5007),
                (0.1, 88.4468),
                (0.15, 117.6354),
                (0.2, 156.4567),
                (0.25, 208.0896),
                (0.3, 276.7619),
                (0.35, 368.0971),
                (0.4, 489.5742),
                (0.45, 651.1403),
                (0.5, 866.0254),
                (0.55, 1151.8255),
                (0.6, 1531.9435),
                (0.65, 2037.5056),
                (0.7, 2709.9101),
                (0.75, 3604.2171),
                (0.8, 4793.6576),
                (0.85, 6375.6295),
                (0.9, 8479.6736),
                (0.95, 11278.0807),
                (1.0, 15000.0000),
            ];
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
            b.add("supertap", name, None);
            b.set(name, "dry", -120.0);
            // Each side's time times its offset, 0.5 + k (0.75 at a quarter, 1.5 at full),
            // measured from a click's echoes.
            let offset = |side: &str| 0.5 + p(patch, &format!("Dly_Off {side}"));
            let synced = p(patch, "Dly_BPM_Sync") > 0.5;
            let (l, r) = if synced {
                b.setting(name, "tempo sync", "on");
                let time = |k: f64| DELAY.iter().rev().find(|(at, _)| k >= *at - 1e-6).map_or(0.25, |s| s.1) * 2.0;
                (time(p(patch, "Dly_TimL")), time(p(patch, "Dly_TimR")))
            } else {
                // Free, 500 k^4 ms, measured (Serum shows a millisecond more).
                let time = |k: f64| 0.5 * k.powi(4);
                (time(p(patch, "Dly_TimL")), time(p(patch, "Dly_TimR")))
            };
            let (l, r) = (l * offset("L"), r * offset("R"));
            let linked = p(patch, "Dly_Link") > 0.5;
            let mode = (p(patch, "Dly_Mode") * 2.0).round() as usize;
            // The feedback is a gain on each repeat, 20 log10 k dB (0.4 makes each 8 dB under
            // the last), on the shorter side; the longer side's repeats lose as much a second,
            // its dB times its time over the shorter's (measured from a click's echoes, sides
            // 13 to 120 ms apart, in both modes). Ping-pong's round takes the left's.
            let shorter = l.min(r).max(1e-6);
            let feedback = |seconds: f64| {
                let ratio = (seconds / shorter).max(1.0);
                Target { offset: 3.64 * ratio, ..t(name, "", Curve::Times(&Curve::SubLevel, ratio)) }
            };
            let f = Curve::Shown(index("Dly_Freq"), 1.0).at(p(patch, "Dly_Freq"));
            // Serum's band filter is a two-pole band pass, its peak 1 at the frequency it shows
            // and 6 dB an octave either side, its Q falling with the BW knob (DELAY_Q): a tap's
            // band, its edges, which the tap takes as the cuts, f e(BW), each edge's factor e
            // (Curve::DelayEdge). A slot may move either knob: the Freq's target is f(k) e(BW)
            // and the BW's f (e(k) - e(BW)), so that they add to the edge, exactly where one
            // moves.
            let bk = p(patch, "Dly_BW");
            let filter = |b: &mut Builder, targets: &mut Targets, tap: &str| {
                // It shapes every echo, the first too, as the supertap's filters do.
                b.setting(name, &format!("{tap} filter"), "band");
                for (edge, upper) in [("low cut", false), ("high cut", true)] {
                    let e = Curve::DelayEdge(upper, 1.0).at(bk);
                    let input = format!("{tap} {edge}");
                    put(targets, index("Dly_Freq"), t(name, &input, Curve::Shown(index("Dly_Freq"), e)));
                    put(
                        targets,
                        index("Dly_BW"),
                        Target { offset: -f * e, ..t(name, &input, Curve::DelayEdge(upper, f)) },
                    );
                }
            };
            // A knob for a free time, Serum's 0.5 k^4 s times the side's offset; linked, the
            // left's knob moves both sides.
            let knob = |side: &str| match side {
                "R" if !linked => ("Dly_TimR", 0.5 * offset("R")),
                _ => ("Dly_TimL", 0.5 * offset(side)),
            };
            if mode != 0 {
                // Ping-pong and Tap->Delay hear the sides' mean, (L + R) / 2: one tape of it,
                // read by heads (engine/src/modules/effects/supertap.rs, `SupertapVoice::one_tape`).
                //
                // Ping-pong: L = z^-TL (in + g R), R = z^-TR L, so the left is heard at TL + k P
                // and the right at P + k P, P = TL + TR, g^k each: a head at TL, and one at P
                // whose feedback g is the tape's loop.
                //
                // Tap->Delay: both sides 2 in z^-TL (1 + z^-TR / (1 - g z^-TR)), a tap and a
                // delay after it: heads at TL and TL + TR over a loop at TR, the second's level
                // 1 - g, so that (1 + (1 - g) z^-TR) / (1 - g z^-TR) is the sum.
                let mono = format!("{name} mono");
                b.add("width", &mono, None);
                b.connect(last, "audio", &mono, "audio");
                b.set(&mono, "width", 0.0);
                b.connect(&mono, "audio", name, "audio");
                b.setting(name, "lines", "one tape");
                let g = p(patch, "Dly_Feed");
                // (head, its knobs' sides, pan, level dB, whether it is heard, feeds back)
                let heads: Vec<(&str, &[&str], f64, f64, bool, bool)> = if mode == 1 {
                    vec![("tap 1", &["L"], -1.0, 0.0, true, false), ("tap 2", &["L", "R"], 1.0, 0.0, true, true)]
                } else {
                    vec![
                        ("tap 1", &["L"], 0.0, 6.02, true, false),
                        ("tap 2", &["R"], 0.0, 0.0, false, true),
                        ("tap 3", &["L", "R"], 0.0, 6.02 + 20.0 * (1.0 - g).max(1e-6).log10(), true, false),
                    ]
                };
                b.setting(name, "taps", &heads.len().to_string());
                for (tap, sides, pan, level, heard, feeds) in heads {
                    b.set(name, &format!("{tap} pan"), pan);
                    b.set(name, &format!("{tap} level"), level.max(-120.0));
                    if !heard {
                        b.setting(name, &format!("{tap} summed"), "off");
                    }
                    filter(b, targets, tap);
                    if feeds {
                        // Tap->Delay's loop takes the knob's plain gain (measured, its right side
                        // the longer).
                        let seconds = if mode == 1 { l } else { shorter };
                        put(
                            targets,
                            index("Dly_Feed"),
                            Target { input: format!("{tap} feedback"), ..feedback(seconds) },
                        );
                    } else {
                        b.set(name, &format!("{tap} feedback"), -120.0);
                    }
                    let seconds: f64 = sides.iter().map(|s| if *s == "L" { l } else { r }).sum();
                    if synced {
                        b.set(name, &format!("{tap} time"), seconds.max(0.001));
                    } else {
                        // Linked, both sides are the left's knob: one target, the scales added.
                        let mut knobs: Vec<(&str, f64)> = Vec::new();
                        for side in sides.iter() {
                            let (k, scale) = knob(side);
                            match knobs.iter_mut().find(|(was, _)| *was == k) {
                                Some((_, sum)) => *sum += scale,
                                None => knobs.push((k, scale)),
                            }
                        }
                        for (k, scale) in knobs {
                            put(targets, index(k), t(name, &format!("{tap} time"), Curve::Quartic(scale)));
                        }
                    }
                }
                return Some(wet(b, name, last, name, "Dly_Wet", patch, targets));
            }
            // Serum's normal delay is two lines, one a side: a tap a side, panned hard, each with
            // its own time and knob. Where the sides are alike, and a knob moves them alike, one
            // tap in the middle is the same.
            let sides = (l - r).abs() > 1e-9 || (!synced && !linked);
            let taps: &[(&str, &str, f64)] = if sides {
                b.setting(name, "taps", "2");
                &[("tap 1", "L", -1.0), ("tap 2", "R", 1.0)]
            } else {
                b.setting(name, "taps", "1");
                &[("tap 1", "", 0.0)]
            };
            b.connect(last, "audio", name, "audio");
            for &(tap, side, pan) in taps {
                let input = |part: &str| format!("{tap} {part}");
                b.set(name, &input("pan"), pan);
                b.set(name, &input("level"), 0.0);
                filter(b, targets, tap);
                let seconds = match side {
                    "L" => l,
                    "R" => r,
                    _ => (l + r) / 2.0,
                };
                put(targets, index("Dly_Feed"), Target { input: input("feedback"), ..feedback(seconds) });
                if synced {
                    b.set(name, &input("time"), seconds.max(0.001));
                } else {
                    // Knobs a slot may move (a Note# slot tunes them as a comb): Serum's 0.5 k^4
                    // s times the offset; linked, the left's knob moves both sides.
                    // One tap in the middle is free only where the sides are linked.
                    let (k, scale) =
                        if side.is_empty() { ("Dly_TimL", 0.25 * (offset("L") + offset("R"))) } else { knob(side) };
                    put(targets, index(k), t(name, &input("time"), Curve::Quartic(scale)));
                }
            }
            Some(wet(b, name, last, name, "Dly_Wet", patch, targets))
        }
        5 => {
            if p(patch, "CmpMBnd") > 0.5 {
                // Serum's multiband as its code builds it (dsp/src/three_band.rs): each band's
                // threshold (48 v - 24 - c) 4 T^2 dB of its own knob v and the threshold T, c 33.8,
                // 30.2, and 35.5; its times 0.1 + 999.9 A^2 and 0.1 + 999 R^2 ms; its gain
                // 1 + 31 G^2. Over a ratio of 53 Serum's limiter's attack and gain laws hold.
                b.add("three band", name, None);
                b.connect(last, "audio", name, "audio");
                let limiter = p(patch, "Cmp_Rat") >= 0.981_176_495_552_063;
                for (band, param, c) in
                    [("low", "CompMB L", 33.8), ("mid", "CompMB M", 30.2), ("high", "CompMB H", 35.5)]
                {
                    let scale = 4.0 * (48.0 * p(patch, param) - 24.0 - c);
                    put(targets, index("Cmp_Thr"), t(name, &format!("{band} threshold"), Curve::Quadratic(0.0, scale)));
                }
                if [("CompMB L"), ("CompMB M"), ("CompMB H")]
                    .iter()
                    .any(|param| patch.mods.iter().any(|m| m.destination as usize == index(param)))
                {
                    b.say(format!("{name}: a band's knob is modulated in Serum; here each band's threshold follows the threshold alone."));
                }
                put(targets, index("Cmp_Rat"), t(name, "ratio", Curve::SerumRatio));
                let attack =
                    if limiter { Curve::Quadratic(0.000_101, 0.009_999) } else { Curve::Quadratic(0.0001, 0.9999) };
                put(targets, index("Cmp_Att"), t(name, "attack", attack));
                put(targets, index("Cmp_Rel"), t(name, "release", Curve::Quadratic(0.0001, 0.999)));
                put(targets, index("CmpGain"), t(name, "gain", Curve::Power(1.0, if limiter { 63.0 } else { 31.0 })));
                // The mix is a straight line, not the other effects' law.
                put(targets, index("Comp_Wet"), t(name, "dry", Curve::Line(1.0, 0.0)));
                put(targets, index("Comp_Wet"), t(name, "wet", Curve::Line(0.0, 1.0)));
                let level = p(patch, "FX Comp Level");
                if (level - 0.5).abs() > 1e-4
                    || patch.mods.iter().any(|m| m.destination as usize == index("FX Comp Level"))
                {
                    // Its level after, 4 L^2.
                    let after = format!("{name} level");
                    b.add("gain", &after, None);
                    b.connect(name, "audio", &after, "audio");
                    put(targets, index("FX Comp Level"), t(&after, "dB", Curve::Power(0.0, 4.0)));
                    return Some(after);
                }
                return Some(name.into());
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
            if patch.reverb_plate {
                // Serum's Plate as its code builds it (reference/serum-reverb.md, section 3):
                // VerbSize sets its lengths and Decay its decay, each a note's period; Spin Rate
                // and Spin Depth its LFO; the cuts two shelves.
                b.add("plate reverb", name, None);
                b.connect(last, "audio", name, "audio");
                put(targets, index("VerbSize"), t(name, "size", Curve::PlatePeriod(-39.0, -60.0)));
                put(targets, index("Decay"), t(name, "decay", Curve::PlatePeriod(-69.0, -120.0)));
                put(targets, index("VerbLoCt"), t(name, "low cut", Curve::Line(90.0, 360.0)));
                put(targets, index("VerbLoCt"), t(name, "low cut gain", Curve::Quadratic(0.0, -24.0)));
                put(targets, index("VerbHiCt"), t(name, "high cut", Curve::Quadratic(3330.0, -1000.0)));
                put(targets, index("VerbHiCt"), t(name, "high cut gain", Curve::Quadratic(0.0, -24.0)));
                put(targets, index("Spin Rate"), t(name, "rate", Curve::Line(0.0, 2.0)));
                put(targets, index("Spin Depth"), t(name, "depth", Curve::Line(0.0, 0.002)));
            } else {
                // Serum's Hall as its code builds it (reference/serum-reverb.md, section 2): Decay
                // is its pre-delay, Spin Rate its damping, and Spin Depth its width.
                b.add("hall reverb", name, None);
                b.connect(last, "audio", name, "audio");
                put(targets, index("VerbSize"), t(name, "size", Curve::HallSize));
                put(targets, index("Decay"), t(name, "pre-delay", Curve::Quadratic(0.0, 0.25)));
                put(targets, index("Spin Rate"), t(name, "damping", Curve::Quadratic(0.0, 0.95)));
                put(targets, index("VerbLoCt"), t(name, "low cut", Curve::HallCut(true)));
                put(targets, index("VerbHiCt"), t(name, "high cut", Curve::HallCut(false)));
                put(targets, index("Spin Depth"), t(name, "width", Curve::Line(0.0, 1.0)));
            }
            put(targets, index("Verb Wet"), t(name, "dry", Curve::MixDry));
            put(targets, index("Verb Wet"), t(name, "wet", Curve::MixWet));
            Some(name.to_string())
        }
        7 => {
            // Serum's EQ bands are the state-variable forms: a shelf, a bell, and at the third
            // type a 12 dB pass filter, a high pass on the low band and a low pass on the high,
            // its gain unused. The bell's and the pass filters' Q, read from the level at the
            // pass filters' cutoff and fitted to the bell's shape (within 0.01 to 0.08 dB at every
            // harmonic), follow one curve; the shelves' Q a gentler one, fitted to the shelf's
            // shape within 0.04 to 0.06 dB.
            const EQ_Q: &[(f64, f64)] = &[
                (0.0, 0.1),
                (0.2, 0.131),
                (0.3, 0.254),
                (0.4, 0.588),
                (0.5, 1.291),
                (0.6, 2.57),
                (0.7, 4.678),
                (0.8, 7.92),
                (0.9, 12.645),
                (1.0, 19.24),
            ];
            const SHELF_Q: &[(f64, f64)] = &[
                (0.0, 0.408),
                (0.2, 0.42),
                (0.4, 0.517),
                (0.5, 0.617),
                (0.6, 0.781),
                (0.7, 0.99),
                (0.8, 1.291),
                (0.9, 1.685),
                (1.0, 2.135),
            ];
            let mut out = last.to_string();
            for (side, freq, qn, vol, typ) in [
                ("low", "EQ FrqL", "EQ Q L", "EQ VolL", "EQ TypL"),
                ("high", "EQ FrqH", "EQ Q H", "EQ VolH", "EQ TypH"),
            ] {
                let band = format!("EQ {side}");
                let kind = (p(patch, typ) * 2.0).round() as usize;
                if kind == 2 {
                    b.add(if side == "low" { "high pass" } else { "low pass" }, &band, None);
                    put(targets, index(freq), t(&band, "cutoff", Curve::Shown(index(freq), 1.0)));
                } else {
                    b.add("bell", &band, None);
                    b.setting(
                        &band,
                        "band",
                        match (kind, side) {
                            (0, "low") => "low shelf",
                            (0, _) => "high shelf",
                            _ => "bell",
                        },
                    );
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
const HYPER_DRY: &[(f64, f64)] = &[
    (0.0, 1.0000),
    (0.05, 0.9966),
    (0.1, 0.9864),
    (0.15, 0.9697),
    (0.2, 0.9469),
    (0.25, 0.9187),
    (0.3, 0.8855),
    (0.35, 0.8483),
    (0.4, 0.8081),
    (0.45, 0.7657),
    (0.5, 0.7222),
    (0.55, 0.6788),
    (0.6, 0.6364),
    (0.65, 0.5961),
    (0.7, 0.5589),
    (0.75, 0.5258),
    (0.8, 0.4975),
    (0.85, 0.4747),
    (0.9, 0.4581),
    (0.95, 0.4479),
    (0.99, 0.4446),
    (1.0, 0.4444),
];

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
