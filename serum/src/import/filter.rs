//! Serum's filter types as CalmSynth's filters, the nearest where there is no match yet.

use super::{Builder, Curve, Target, Targets, index, p, put};
use crate::patch::Patch;

/// What a Serum filter type is made as.
enum Made {
    /// The state-variable filter, of a response, so many in a row.
    Svf(&'static str, usize),
    /// The ladder, of a response.
    Ladder(&'static str),
    Comb { negative: bool, flange: bool },
    Phaser,
    Formant,
    Eq(&'static str),
    Crush,
    None,
}

/// Serum's 96 types (reference/serum-preset.md, section 3), each as made, and whether exactly.
fn kind(t: usize) -> (Made, bool) {
    use Made::*;
    match t {
        0 => (Ladder("low pass 6 dB"), true),
        1 => (Ladder("low pass 12 dB"), true),
        2 => (Ladder("low pass 18 dB"), true),
        3 => (Ladder("low pass 24 dB"), true),
        4 => (Svf("low pass", 1), false),
        5 => (Svf("low pass", 1), true),
        6 => (Svf("low pass", 2), false),
        7 => (Svf("low pass", 2), true),
        8 => (Svf("high pass", 1), false),
        9 => (Svf("high pass", 1), true),
        10 => (Svf("high pass", 2), false),
        11 => (Svf("high pass", 2), true),
        12 => (Svf("band pass", 1), true),
        13 => (Svf("band pass", 2), true),
        14 => (Svf("peak", 1), true),
        15 => (Svf("peak", 2), true),
        16 => (Svf("notch", 1), true),
        17 => (Svf("notch", 2), true),
        // The two-filter blends, made as their first.
        18 | 19 | 20 | 21 | 22 => (Svf("low pass", 1), false),
        23 | 24 | 25 => (Svf("high pass", 1), false),
        26 | 27 => (Svf("band pass", 1), false),
        28 | 29 => (Svf("peak", 1), false),
        30 => (Svf("notch", 1), false),
        31..=38 => (Svf("low pass", 1), false),
        39 => (Comb { negative: false, flange: false }, true),
        40 => (Comb { negative: true, flange: false }, true),
        41..=46 => (Comb { negative: t % 2 == 0, flange: false }, false),
        47 => (Comb { negative: false, flange: true }, true),
        48 => (Comb { negative: true, flange: true }, true),
        49..=54 => (Comb { negative: t % 2 == 0, flange: true }, false),
        55..=70 => (Phaser, false),
        71 | 72 => (Eq("low shelf"), false),
        73 => (Eq("bell"), false),
        74 | 75 => (Eq("high shelf"), false),
        78 | 79 => (Crush, false),
        83 | 84 => (Ladder("low pass 24 dB"), false),
        85 => (Eq("low shelf"), false),
        86..=88 => (Formant, false),
        89 => (Svf("notch", 1), false),
        90..=93 => (Comb { negative: false, flange: false }, false),
        94 => (Ladder("low pass 24 dB"), false),
        95 => (Ladder("band pass"), false),
        _ => (None, false),
    }
}

/// Serum's resonance on its state-variable low and high passes as CalmSynth's Q, and the level
/// into the filter in dB, each fitted against Serum on a saw at C3 with the cutoff at 425 Hz:
/// within 0.2 to 0.5 dB heard to 70 percent; past it Serum's filter saturates as it nears
/// ringing, and the fits are looser (docs/cli/import.md, section 5).
const SVF_Q: &[(f64, f64)] = &[(0.0, 0.62), (0.1, 1.1), (0.2, 1.58), (0.3, 2.0), (0.4, 2.55), (0.5, 3.3), (0.6, 4.4), (0.7, 7.0), (0.8, 14.0), (0.9, 22.0), (1.0, 30.0)];
const SVF_DB: &[(f64, f64)] = &[(0.0, -0.2), (0.1, -3.0), (0.2, -5.4), (0.3, -7.1), (0.4, -8.6), (0.5, -9.8), (0.6, -10.9), (0.7, -12.3), (0.8, -13.5), (0.9, -13.4), (1.0, -13.8)];
/// The band pass's, which gains as it rings where CalmSynth's keeps its centre at 0 dB.
const BAND_Q: &[(f64, f64)] = &[(0.0, 0.38), (0.1, 1.08), (0.2, 1.45), (0.3, 1.87), (0.5, 3.3), (0.7, 5.67), (0.8, 9.1), (1.0, 12.0)];
const BAND_DB: &[(f64, f64)] = &[(0.0, -7.5), (0.1, -2.05), (0.2, -1.75), (0.3, -1.34), (0.5, 1.0), (0.7, 3.5), (0.8, 6.8), (1.0, 8.3)];

/// Makes Serum's filter of type `t` as `name`, after a gain "<name> level" that its resonance
/// may turn down, with its knobs' targets: the module the sound goes into and the one it comes
/// out of, or nothing where nothing is made.
pub(super) fn make(b: &mut Builder, name: &str, t: usize, patch: &Patch, targets: &mut Targets, fx: bool) -> Option<(String, String)> {
    let level = format!("{name} level");
    if matches!(kind(t).0, Made::None) {
        b.say(format!("{name}: Serum's {} is not made yet; the sound goes round it.", crate::patch::FILTER_TYPES.get(t).copied().unwrap_or("?")));
        return None;
    }
    b.add("gain", &level, None);
    let mut out = name.to_string();
    let types = crate::patch::FILTER_TYPES;
    let (made, exact) = kind(t);
    let (cut, reso, drive) = if fx { ("FX Fil Freq", "FX Fil Reso", "FX Fil Drive") } else { ("Fil Cutoff", "Fil Reso", "Fil Driv") };
    let curve = if fx { Curve::FxCutoff } else { Curve::Cutoff };
    let tgt = |module: &str, input: &str, curve: Curve| Target { module: module.into(), input: input.into(), curve, offset: 0.0 };
    let serum = types.get(t).copied().unwrap_or("?");
    match made {
        Made::Svf(response, stages) => {
            b.add(response, name, None);
            put(targets, index(cut), tgt(name, "cutoff", curve));
            // The level falls with the resonance only where it was measured to: on the low and
            // high passes, and the band pass by its own points; a peak or notch keeps its level.
            let (qs, dbs) = match response {
                "band pass" => (BAND_Q, Some(BAND_DB)),
                "low pass" | "high pass" => (SVF_Q, Some(SVF_DB)),
                _ => (SVF_Q, None),
            };
            put(targets, index(reso), tgt(name, "Q", Curve::Points(qs)));
            if let Some(dbs) = dbs {
                put(targets, index(reso), tgt(&level, "dB", Curve::Points(dbs)));
            }
            if stages == 2 {
                let second = format!("{name} 2");
                b.add(response, &second, None);
                b.connect(name, "audio", &second, "audio");
                b.set(&second, "cutoff", curve.at(p(patch, cut)));
                b.set(&second, "Q", Curve::Points(qs).at(p(patch, reso)));
                b.say(format!("{name}: two filters in a row stand for Serum's {serum}; the second's cutoff and Q are not modulated."));
                out = second;
            }
        }
        Made::Ladder(response) => {
            // Serum's MG filters are the linear Moog ladder, measured with every harmonic at C1:
            // four one-poles, the loop's feedback k = 4 r, the output from the first to fourth
            // stage for 6 to 24 dB, and the passband let fall as 1 / (1 + k). CalmSynth's ladder
            // is the same loop, its Q (1 + k) / (4 - k) and its passband put back by 1 + k, which
            // the level before it takes away again.
            b.add("ladder low pass 24 dB", name, None);
            b.setting(name, "response", response);
            put(targets, index(cut), tgt(name, "cutoff", curve));
            put(targets, index(reso), tgt(name, "Q", Curve::LadderQ));
            put(targets, index(reso), tgt(&level, "dB", Curve::LadderLevel));
            put(targets, index(drive), tgt(name, "drive", Curve::Line(0.0, 24.0)));
        }
        Made::Comb { negative, flange } => {
            b.add("comb", name, None);
            b.setting(name, "form", if flange { "flange" } else { "rings" });
            b.setting(name, "negative", if negative { "on" } else { "off" });
            b.setting(name, "key tracking", "off");
            b.set(name, "mix", 1.0);
            put(targets, index(cut), tgt(name, "frequency", curve));
        }
        Made::Phaser => {
            b.add("static phaser", name, None);
            put(targets, index(cut), tgt(name, "frequency", curve));
        }
        Made::Formant => {
            b.add("formant", name, None);
        }
        Made::Eq(band) => {
            b.add("bell", name, None);
            b.setting(name, "band", band);
            put(targets, index(cut), tgt(name, "frequency", curve));
        }
        Made::Crush => {
            b.add("bit crusher", name, None);
        }
        Made::None => unreachable!(),
    }
    if !exact {
        b.say(format!("{name}: Serum's {serum} stands as the nearest CalmSynth has, not the same."));
    }
    b.connect(&level, "audio", name, "audio");
    Some((level, out))
}
