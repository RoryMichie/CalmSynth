//! Serum's filter types as CalmSynth's filters, the nearest where there is no match yet.

use super::{Builder, Curve, Target, index, p};
use crate::patch::Patch;
use std::collections::BTreeMap;

/// What a Serum filter type is made as.
enum Made {
    /// The state-variable filter, of a response, so many in a row.
    Svf(&'static str, usize),
    /// The ladder, of a response.
    Ladder(&'static str),
    /// The diode ladder, of a response.
    Diode(&'static str),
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
        0 => (Diode("6 dB"), false),
        1 => (Ladder("low pass 12 dB"), true),
        2 => (Diode("18 dB"), false),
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

/// Makes Serum's filter of type `t` as `name`, its audio in and out by that name, and its knobs'
/// targets; false where nothing is made.
pub(super) fn make(b: &mut Builder, name: &str, t: usize, patch: &Patch, targets: &mut BTreeMap<usize, Target>, fx: bool) -> Option<String> {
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
            targets.insert(index(cut), tgt(name, "cutoff", curve));
            targets.insert(index(reso), tgt(name, "Q", Curve::Resonance));
            if stages == 2 {
                let second = format!("{name} 2");
                b.add(response, &second, None);
                b.connect(name, "audio", &second, "audio");
                b.set(&second, "cutoff", curve.at(p(patch, cut)));
                b.set(&second, "Q", Curve::Resonance.at(p(patch, reso)));
                b.say(format!("{name}: two filters in a row stand for Serum's {serum}; the second's cutoff and Q are not modulated."));
                out = second;
            }
        }
        Made::Ladder(response) => {
            b.add("ladder low pass 24 dB", name, None);
            b.setting(name, "response", response);
            targets.insert(index(cut), tgt(name, "cutoff", curve));
            targets.insert(index(reso), tgt(name, "Q", Curve::Resonance));
            targets.insert(index(drive), tgt(name, "drive", Curve::Line(0.0, 24.0)));
        }
        Made::Diode(response) => {
            b.add("diode ladder 24 dB", name, None);
            b.setting(name, "response", response);
            targets.insert(index(cut), tgt(name, "cutoff", curve));
            targets.insert(index(reso), tgt(name, "resonance", Curve::Line(0.0, 1.0)));
        }
        Made::Comb { negative, flange } => {
            b.add("comb", name, None);
            b.setting(name, "form", if flange { "flange" } else { "rings" });
            b.setting(name, "negative", if negative { "on" } else { "off" });
            b.setting(name, "key tracking", "off");
            b.set(name, "mix", 1.0);
            targets.insert(index(cut), tgt(name, "frequency", curve));
        }
        Made::Phaser => {
            b.add("static phaser", name, None);
            targets.insert(index(cut), tgt(name, "frequency", curve));
        }
        Made::Formant => {
            b.add("formant", name, None);
        }
        Made::Eq(band) => {
            b.add("bell", name, None);
            b.setting(name, "band", band);
            targets.insert(index(cut), tgt(name, "frequency", curve));
        }
        Made::Crush => {
            b.add("bit crusher", name, None);
        }
        Made::None => {
            b.say(format!("{name}: Serum's {serum} is not made yet; the sound goes round it."));
            return None;
        }
    }
    if !exact {
        b.say(format!("{name}: Serum's {serum} stands as the nearest CalmSynth has, not the same."));
    }
    Some(out)
}
