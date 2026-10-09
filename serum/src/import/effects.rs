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

/// A dry/wet crossfade after an effect that has no mix of its own.
fn wet(b: &mut Builder, name: &str, dry: &str, out: &str, mix: &str, patch: &Patch, targets: &mut Targets) -> String {
    if p(patch, mix) > 0.999 && !patch.mods.iter().any(|m| m.destination as usize == index(mix)) {
        return out.to_string();
    }
    let x = format!("{name} mix");
    b.add("crossfade", &x, None);
    b.connect(dry, "audio", &x, "a");
    b.connect(out, "audio", &x, "b");
    put(targets, index(mix), t(&x, "mix", Curve::Line(0.0, 1.0)));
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
                b.add("bit crusher", name, None);
                b.connect(last, "audio", name, "audio");
                put(targets, index("Dist_Wet"), t(name, "mix", Curve::Line(0.0, 1.0)));
                b.say(format!("{name}: Serum's Downsample is a bit crusher here; its rate is not made."));
                return Some(name.into());
            }
            let (shape, exact) = match mode {
                1 => ("soft", true),
                2 => ("hard", true),
                5 | 6 | 13 => ("fold", mode == 5),
                3 | 4 | 9 | 10 | 12 => ("lopsided", false),
                _ => ("soft", false),
            };
            b.add("soft clipper", name, None);
            b.setting(name, "shape", shape);
            b.connect(last, "audio", name, "audio");
            // Fitted against Serum on a saw at C3 at drives 0.25, 0.5, and 1, within 0.1 to 1.3
            // dB heard: its SoftClip barely drives below half way, its Tube far harder; a gain
            // after brings each to Serum's level. The other modes take the nearer of the two.
            let tube_like = matches!(mode, 0 | 3 | 4 | 9 | 10 | 12 | 14 | 15);
            let (drive, after): (&'static [(f64, f64)], &'static [(f64, f64)]) = if tube_like {
                (&[(0.0, 0.0), (0.25, 8.9), (0.5, 14.2), (1.0, 44.0)], &[(0.0, 0.0), (0.25, -12.8), (0.5, -15.3), (1.0, -14.3)])
            } else {
                (&[(0.0, 0.0), (0.5, 0.0), (1.0, 19.8)], &[(0.0, -5.6), (0.25, -5.6), (0.5, -3.3), (1.0, -13.0)])
            };
            put(targets, index("Dist_Drv"), t(name, "drive", Curve::Points(drive)));
            put(targets, index("Dist_Wet"), t(name, "mix", Curve::Line(0.0, 1.0)));
            let level = format!("{name} level");
            b.add("gain", &level, None);
            b.connect(name, "audio", &level, "audio");
            put(targets, index("Dist_Drv"), t(&level, "dB", Curve::Points(after)));
            if !exact {
                b.say(format!("{name}: Serum's {} is CalmSynth's {shape} shape.", modes[mode.min(15)]));
            }
            if p(patch, "Dist_PrePost") > 0.2 {
                b.say(format!("{name}: its filter before or after is not made."));
            }
            Some(level)
        }
        1 => {
            b.add("flanger", name, None);
            b.connect(last, "audio", name, "audio");
            put(targets, index("Flg_Rate"), t(name, "rate", Curve::Shown(index("Flg_Rate"), 1.0)));
            put(targets, index("Flg_Feed"), t(name, "feedback", Curve::Line(-0.95, 0.95)));
            put(targets, index("Flg_Wet"), t(name, "mix", Curve::Line(0.0, 1.0)));
            b.say(format!("{name}: CalmSynth's flanger, its depth and stereo phase as they come."));
            Some(name.into())
        }
        2 => {
            b.add("phaser", name, None);
            b.connect(last, "audio", name, "audio");
            put(targets, index("Phs_Rate"), t(name, "rate", Curve::Shown(index("Phs_Rate"), 1.0)));
            put(targets, index("Phs_Feed"), t(name, "feedback", Curve::Line(0.0, 0.95)));
            put(targets, index("Phs_Wet"), t(name, "mix", Curve::Line(0.0, 1.0)));
            b.say(format!("{name}: CalmSynth's phaser, its centre and depth as they come."));
            Some(name.into())
        }
        3 => {
            b.add("chorus", name, None);
            b.connect(last, "audio", name, "audio");
            put(targets, index("Cho_Rate"), t(name, "rate", Curve::Shown(index("Cho_Rate"), 1.0)));
            put(targets, index("Cho_Dly"), t(name, "delay", Curve::Shown(index("Cho_Dly"), 1000.0)));
            put(targets, index("Cho_Dep"), t(name, "depth", Curve::Shown(index("Cho_Dep"), 1000.0)));
            put(targets, index("Cho_Wet"), t(name, "mix", Curve::Line(0.0, 1.0)));
            if p(patch, "Cho_Feed") > 0.01 {
                b.say(format!("{name}: its feedback and filter are not made."));
            }
            Some(name.into())
        }
        4 => {
            b.add("echo", name, None);
            b.connect(last, "audio", name, "audio");
            let time = |k: f64| DELAY.iter().rev().find(|(at, _)| k >= *at - 1e-9).map_or(0.25, |s| s.1) * 2.0;
            if p(patch, "Dly_BPM_Sync") > 0.5 {
                b.setting(name, "tempo sync", "on");
                let (l, r) = (time(p(patch, "Dly_TimL")), time(p(patch, "Dly_TimR")));
                b.line(format!("set {} time -- {}", q(name), super::n((l + r) / 2.0)));
                if (l - r).abs() > 1e-9 {
                    b.say(format!("{name}: its two sides' times differ in Serum; both take their mean here."));
                }
            } else {
                b.say(format!("{name}: its free time is not made; it takes CalmSynth's own."));
            }
            let fb = p(patch, "Dly_Feed");
            b.set(name, "feedback", if fb > 1e-4 { 20.0 * fb.log10() } else { -120.0 });
            if (p(patch, "Dly_Mode") * 2.0).round() as usize == 1 {
                b.set(name, "cross", 1.0);
            }
            let (f, bw) = (Curve::Shown(index("Dly_Freq"), 1.0).at(p(patch, "Dly_Freq")), Curve::Shown(index("Dly_BW"), 1.0).at(p(patch, "Dly_BW")));
            b.set(name, "low cut", (f / 2f64.powf(bw / 2.0)).max(20.0));
            b.set(name, "high cut", (f * 2f64.powf(bw / 2.0)).min(20_000.0));
            put(targets, index("Dly_Wet"), t(name, "mix", Curve::Line(0.0, 1.0)));
            Some(name.into())
        }
        5 => {
            if p(patch, "CmpMBnd") > 0.5 {
                // Fitted against Serum's on a pluck at full mix: CalmSynth's multiband at depth
                // 0.655 of the mix, its times 1.25 as long, 4.9 dB less into it and 2.5 dB less
                // out, within 0.2 dB heard. Its band gains (CompMB L, M, H) are not made.
                b.add("multiband", name, None);
                b.connect(last, "audio", name, "audio");
                b.set(name, "time", 1.25);
                b.set(name, "input gain", -4.9);
                put(targets, index("Comp_Wet"), t(name, "depth", Curve::Line(0.0, 0.655)));
                let after = format!("{name} level");
                b.add("gain", &after, None);
                b.connect(name, "audio", &after, "audio");
                b.set(&after, "dB", -2.5);
                b.say(format!("{name}: Serum's multiband is CalmSynth's multiband compressor, fitted at full mix on a pluck; its band gains are not made."));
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
            b.add("reverb", name, None);
            b.connect(last, "audio", name, "audio");
            // Fitted against Serum's on a pluck at 25, 50, and 100 percent wet, decay 0.35: its
            // decay about 2^(5 k) s, not what its knob shows (3.4 s where it shows 4.6); its wet
            // far drier than CalmSynth's mix, and even at 100 percent half dry. Still 5 to 6 dB
            // heard apart once fitted: the two reverbs are not alike.
            put(targets, index("Decay"), t(name, "decay", Curve::Points(&[(0.0, 1.0), (0.2, 2.0), (0.4, 4.0), (0.6, 8.0), (0.8, 16.0), (1.0, 32.0)])));
            put(targets, index("Verb Wet"), t(name, "mix", Curve::Points(&[(0.0, 0.0), (0.25, 0.062), (0.5, 0.21), (1.0, 0.48)])));
            b.set(name, "top decay", 0.55);
            b.set(name, "pre-delay", 0.05);
            b.say(format!("{name}: CalmSynth's own reverb, fitted to Serum's decay and mix; its size, cuts, and spin are not made."));
            Some(name.into())
        }
        7 => {
            let mut out = last.to_string();
            for (side, freq, qn, vol, typ) in [("low", "EQ FrqL", "EQ Q L", "EQ VolL", "EQ TypL"), ("high", "EQ FrqH", "EQ Q H", "EQ VolH", "EQ TypH")] {
                let band = format!("EQ {side}");
                let kind = (p(patch, typ) * 2.0).round() as usize;
                b.add("bell", &band, None);
                b.setting(&band, "band", match (kind, side) { (0, "low") => "low shelf", (0, _) => "high shelf", _ => "bell" });
                if kind == 2 {
                    b.say(format!("{band}: Serum's filter type there is a bell here."));
                }
                b.connect(&out, "audio", &band, "audio");
                put(targets, index(freq), t(&band, "frequency", Curve::Shown(index(freq), 1.0)));
                put(targets, index(vol), t(&band, "gain", Curve::Shown(index(vol), 1.0)));
                put(targets, index(qn), t(&band, "Q", Curve::Resonance));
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
        9 => {
            b.add("chorus", name, None);
            b.connect(last, "audio", name, "audio");
            let copies = (p(patch, "Hyp_Unison") * 7.0).round() as usize + 1;
            b.setting(name, "copies", &copies.max(1).to_string());
            // Fitted against Serum's Hyper on a saw at 50 and 100 percent wet, within 2 to 3 dB
            // heard: a chorus a little wetter than Serum's mix, its copies some 8 ms back and 18
            // times the detune knob in ms deep, slow; and Serum's Hyper adds its copies to the
            // sound, so a gain after it brings the level up as the wet goes up.
            put(targets, index("Hyp_Wet"), t(name, "mix", Curve::Points(&[(0.0, 0.0), (0.5, 0.5), (1.0, 0.85)])));
            put(targets, index("Hyp_Detune"), t(name, "depth", Curve::Line(0.0, 18.0)));
            put(targets, index("Hyp_Rate"), t(name, "rate", Curve::Line(0.0, 0.25)));
            b.set(name, "delay", 8.0);
            let level = format!("{name} level");
            b.add("gain", &level, None);
            b.connect(name, "audio", &level, "audio");
            put(targets, index("Hyp_Wet"), t(&level, "dB", Curve::Points(&[(0.0, 0.0), (0.5, 4.7), (1.0, 12.2)])));
            b.say(format!("{name}: Serum's Hyper is CalmSynth's chorus of {copies} copies, fitted at two mixes; not the same."));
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
        _ => None,
    }
}
