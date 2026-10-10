//! Serum's filter types as CalmSynth's filters, the nearest where there is no match yet.

use super::{Builder, Curve, Target, Targets, index, p, put};
use crate::patch::Patch;

/// What a Serum filter type is made as.
#[derive(Clone, Copy)]
enum Second {
    None,
    Flat,
    /// A second stage of this response at Var, as the two-letter types' second.
    AtVar(&'static str),
    /// A second stage of this response at the cutoff and the resonance, after a one-pole: the 18
    /// dB types.
    Resonant(&'static str),
}

enum Made {
    /// The state-variable filter, of a response, so many in a row.
    Svf(&'static str, usize),
    /// The Chamberlin filter, as Serum's state-variable types are: a response, and a second stage
    /// after it, at Q 0.5 for the 24 dB types or of a response of its own at Var for the
    /// two-letter types from LH 12 to NN 12.
    Chamberlin(&'static str, Second),
    /// The ladder, of a response.
    Ladder(&'static str),
    /// Serum's own ladder, its MG filters, of a response: the digital ladder.
    Digital(&'static str),
    /// Serum's comb, Cmb + to Flg HL6-: the feedback comb, of a loop filter, negative or not,
    /// flanging or not.
    Feedback(&'static str, bool, bool),
    /// Serum's Reverb, Combs, and Allpasses: the comb reverb, of a form.
    Reverb(&'static str),
    /// Serum's Bandreject: a Chamberlin low pass and high pass side by side, summed.
    Bandreject,
    /// Serum's Formant-I, -II, and -III: the vowel filter, of a table.
    Vowel(&'static str),
    /// Serum's Phs 12 to Phs 48HL6-: the stage phaser, of so many stages, an input filter, negative
    /// or not.
    Stages(usize, &'static str, bool),
    Comb { negative: bool, flange: bool },
    Phaser,
    Eq(&'static str),
    /// A sample and hold of the sound at 2.5 times the cutoff: SampHold within 0.75 to 3.2 dB
    /// heard on a saw, best at 1.7 to 2.6 times the cutoff, and on KEYS - Cinnamon Toast
    /// Bitcrush faster still.
    Hold,
    None,
}

/// Serum's 96 types (reference/serum-preset.md, section 3), each as made, and whether exactly.
fn kind(t: usize) -> (Made, bool) {
    use Made::*;
    match t {
        0 => (Digital("low pass 6 dB"), true),
        1 => (Digital("low pass 12 dB"), true),
        2 => (Digital("low pass 18 dB"), true),
        3 => (Digital("low pass 24 dB"), true),
        4 => (Chamberlin("low pass 6 dB", Second::None), true),
        5 => (Chamberlin("low pass", Second::None), true),
        6 => (Chamberlin("low pass 6 dB", Second::Resonant("low pass")), true),
        7 => (Chamberlin("low pass", Second::Flat), true),
        8 => (Chamberlin("high pass 6 dB", Second::None), true),
        9 => (Chamberlin("high pass", Second::None), true),
        10 => (Chamberlin("high pass 6 dB", Second::Resonant("high pass")), true),
        11 => (Chamberlin("high pass", Second::Flat), true),
        12 => (Chamberlin("band pass", Second::None), true),
        13 => (Chamberlin("band pass", Second::Flat), true),
        14 => (Chamberlin("peak", Second::None), true),
        15 => (Chamberlin("peak", Second::None), true),
        16 => (Chamberlin("notch", Second::None), true),
        17 => (Chamberlin("notch", Second::Flat), true),
        // Two stages in a row, the first's response into the second's at Var, as Serum's loops
        // read their words (reference/serum-filter.md, section 4).
        18 => (Chamberlin("low pass 6 dB", Second::AtVar("high pass 6 dB")), true),
        19 => (Chamberlin("low pass", Second::AtVar("high pass")), true),
        20 => (Chamberlin("low pass", Second::AtVar("band pass")), true),
        21 => (Chamberlin("low pass", Second::AtVar("peak")), true),
        22 => (Chamberlin("low pass", Second::AtVar("notch")), true),
        23 => (Chamberlin("high pass", Second::AtVar("band pass")), true),
        24 => (Chamberlin("high pass", Second::AtVar("peak")), true),
        25 => (Chamberlin("high pass", Second::AtVar("notch")), true),
        26 => (Chamberlin("band pass", Second::AtVar("peak")), true),
        27 => (Chamberlin("band pass", Second::AtVar("notch")), true),
        28 => (Chamberlin("peak", Second::AtVar("peak")), true),
        29 => (Chamberlin("peak", Second::AtVar("notch")), true),
        30 => (Chamberlin("notch", Second::AtVar("notch")), true),
        31..=38 => (Svf("low pass", 1), false),
        39..=54 => {
            let filter = ["none", "low pass", "high pass", "both"][((t - 39) % 8) / 2];
            (Feedback(filter, t % 2 == 0, t >= 47), true)
        }
        55..=68 => {
            let (stages, filter) = match t {
                55 | 56 => (2, "none"),
                57 | 58 => (4, "none"),
                59 | 60 => (6, "none"),
                61 | 62 => (8, "none"),
                63 | 64 => (8, "low pass"),
                65 | 66 => (8, "high pass"),
                _ => (8, "both"),
            };
            (Stages(stages, filter, t % 2 == 0), true)
        }
        69 | 70 => (Phaser, false),
        71 | 72 => (Eq("low shelf"), false),
        73 => (Eq("bell"), false),
        74 | 75 => (Eq("high shelf"), false),
        78 => (Hold, true),
        79 => (Hold, false),
        80 => (Reverb("combs"), true),
        81 => (Reverb("allpasses"), true),
        82 => (Reverb("combs and allpasses"), true),
        83 | 84 => (Ladder("low pass 24 dB"), false),
        85 => (Eq("low shelf"), false),
        86 => (Vowel("sung"), true),
        87 => (Vowel("spoken"), true),
        88 => (Vowel("shifted"), true),
        89 => (Bandreject, true),
        90..=93 => (Comb { negative: false, flange: false }, false),
        94 => (Ladder("low pass 24 dB"), false),
        95 => (Ladder("band pass"), false),
        _ => (None, false),
    }
}

/// Serum's state-variable filters as the Chamberlin filter, read from Serum's code and memory
/// (reference/serum-filter.md): the damping Serum's tables give at each resonance, copied out of
/// the running plugin, as a Q, its last a damping below nothing (-0.00002), so that at full the
/// filter rings up of itself and its saturation holds it; the level into the filter after the
/// clip, 1 / (1 + 4 r); and the drive into the clip, (1 + d)^4.
const CHAMBERLIN_Q: &[(f64, f64)] = &[
    (0.0, 0.5), (0.01, 0.731), (0.05, 0.949), (0.1, 1.142), (0.15, 1.324), (0.2, 1.509),
    (0.25, 1.707), (0.3, 1.924), (0.35, 2.166), (0.4, 2.442), (0.45, 2.763), (0.5, 3.143),
    (0.55, 3.602), (0.6, 4.171), (0.65, 4.898), (0.7, 5.862), (0.75, 7.206), (0.8, 9.217),
    (0.85, 12.561), (0.9, 19.24), (0.95, 39.27), (0.97, 66.04), (0.98, 99.35), (0.99, 199.86),
    (0.995, 404.1), (0.999, 2136.0), (0.9995, 4466.0), (0.9999, 34800.0), (1.0, -49200.0),
];
const CHAMBERLIN_LEVEL: &[(f64, f64)] = &[
    (0.0, -0.0000), (0.05, -1.5836), (0.1, -2.9226), (0.15, -4.0824), (0.2, -5.1055),
    (0.25, -6.0206), (0.3, -6.8485), (0.35, -7.6042), (0.4, -8.2995), (0.45, -8.9432),
    (0.5, -9.5424), (0.55, -10.1030), (0.6, -10.6296), (0.65, -11.1261), (0.7, -11.5957),
    (0.75, -12.0412), (0.8, -12.4650), (0.85, -12.8691), (0.9, -13.2552), (0.95, -13.6248),
    (1.0, -13.9794),
];
const CHAMBERLIN_DRIVE: &[(f64, f64)] = &[
    (0.0, 0.0000), (0.05, 1.6951), (0.1, 3.3114), (0.15, 4.8558), (0.2, 6.3345), (0.25, 7.7528),
    (0.3, 9.1155), (0.35, 10.4267), (0.4, 11.6902), (0.45, 12.9094), (0.5, 14.0873),
    (0.55, 15.2265), (0.6, 16.3296), (0.65, 17.3987), (0.7, 18.4359), (0.75, 19.4430),
    (0.8, 20.4218), (0.85, 21.3737), (0.9, 22.3003), (0.95, 23.2028), (1.0, 24.0824),
];

/// Serum's resonance on its state-variable low and high passes as CalmSynth's Q, and the level
/// into the filter in dB, each fitted against Serum on a saw at C3 with the cutoff at 425 Hz:
/// within 0.2 to 0.5 dB heard to 70 percent; past it Serum's filter saturates as it nears
/// ringing, and the fits are looser (docs/cli/import.md, section 5). From 0.9 the Q is read from how
/// long Low 12 rings after a click with the amplitude held: 2 / (1 - r), the same at 512, 1024,
/// and 2048 Hz (60 dB in 0.21 s at 0.98 and 1024 Hz, 0.43 at 0.99, 4.4 at 0.999), and at full
/// it does not fall at all, so the filter is made lossless.
const SVF_Q: &[(f64, f64)] = &[
    (0.0, 0.62), (0.1, 1.1), (0.2, 1.58), (0.3, 2.0), (0.4, 2.55), (0.5, 3.3), (0.6, 4.4), (0.7, 7.0), (0.8, 14.0), (0.9, 22.0),
    (0.95, 40.0), (0.98, 100.0), (0.99, 200.0), (0.995, 400.0), (0.999, 2000.0), (1.0, 1.0e6),
];
const SVF_DB: &[(f64, f64)] = &[(0.0, -0.2), (0.1, -3.0), (0.2, -5.4), (0.3, -7.1), (0.4, -8.6), (0.5, -9.8), (0.6, -10.9), (0.7, -12.3), (0.8, -13.5), (0.9, -13.4), (1.0, -13.8)];
/// The band pass's, which gains as it rings where CalmSynth's keeps its centre at 0 dB.
/// From 0.9 its Q is the low pass's, 2 / (1 - r), as it rings as long, and the level before it
/// rises with 20 log10 Q from the fit at 0.8, CalmSynth's band pass keeping its centre at 0 dB
/// where Serum's rises with its Q.
const BAND_Q: &[(f64, f64)] = &[
    (0.0, 0.38), (0.1, 1.08), (0.2, 1.45), (0.3, 1.87), (0.5, 3.3), (0.7, 5.67), (0.8, 9.1),
    (0.9, 20.0), (0.95, 40.0), (0.98, 100.0), (0.99, 200.0), (0.995, 400.0), (0.999, 2000.0), (1.0, 1.0e6),
];
const BAND_DB: &[(f64, f64)] = &[
    (0.0, -7.5), (0.1, -2.05), (0.2, -1.75), (0.3, -1.34), (0.5, 1.0), (0.7, 3.5), (0.8, 6.8),
    (0.9, 13.6), (0.95, 19.7), (0.98, 27.6), (0.99, 33.6), (0.995, 39.7), (0.999, 53.6), (1.0, 107.6),
];


/// Serum's MG filters' drive as CalmSynth's ladder's, and the gain after it.
const LADDER_DRIVE: &[(f64, f64)] = &[(0.0, 0.0), (0.5, 0.0), (0.75, 10.0), (1.0, 14.0)];
const LADDER_GAIN: &[(f64, f64)] = &[(0.0, 0.0), (0.25, 7.85), (0.5, 13.77), (0.75, 19.07), (1.0, 22.0)];

/// The state-variable filters' drive, as a gain after them: Serum's raises the level 18 dB over
/// the knob, measured on a saw at C2 through Low 12, and saturates only near its top, which is
/// not made (2.6 dB heard at full).
const SVF_GAIN: &[(f64, f64)] = &[(0.0, 0.0), (0.1, 3.4), (0.25, 7.7), (0.5, 13.4), (0.75, 16.9), (1.0, 18.1)];

fn svf_drive(b: &mut Builder, name: &str, out: &str, patch: &Patch, targets: &mut Targets, drive: &str) -> String {
    let after = format!("{name} drive");
    b.add("gain", &after, None);
    b.connect(out, "audio", &after, "audio");
    put(targets, index(drive), Target { module: after.clone(), input: "dB".into(), curve: Curve::Points(SVF_GAIN), offset: 0.0 });
    if p(patch, drive) > 0.6 {
        b.say(format!("{name}: Serum's drive saturates past about 60 percent; here it is a gain only."));
    }
    after
}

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
    // Var, on the types whose level after the clip falls with the resonance, crossfades that
    // level back up: it is L + v (1 - L), L = 1 / (1 + 4 r), copied from the running plugin at
    // resonances of 0, a quarter, half, and full and Vars by quarters, exactly. On a one-pole,
    // with no resonance, L is 1 and Var does nothing. Its dB are worked out at the preset's own
    // resonance, which they add to; a resonance modulated away from it moves them slightly.
    let falls = match made {
        Made::Chamberlin(response, second) => !response.ends_with("6 dB") || matches!(second, Second::Resonant(_)),
        Made::Ladder(_) | Made::Digital(_) => true,
        Made::Svf(response, _) => matches!(response, "low pass" | "high pass" | "band pass"),
        _ => false,
    };
    if falls && !(18..=38).contains(&t) {
        let r = super::p(patch, if fx { "FX Fil Reso" } else { "Fil Reso" }).clamp(0.0, 1.0);
        let least = 1.0 / (1.0 + 4.0 * r);
        let points: Vec<(f64, f64)> = (0..=32).map(|i| {
            let v = i as f64 / 32.0;
            (v, 20.0 * ((least + v * (1.0 - least)) / least).log10())
        }).collect();
        // After the clip, as Serum's level is, where the filter has its own; before it otherwise.
        let after = matches!(made, Made::Chamberlin(..) | Made::Digital(_));
        let (module, input) = if after { (name.to_string(), "level") } else { (level.clone(), "dB") };
        put(targets, index(if fx { "FX Fil Var" } else { "Fil Var" }), Target { module, input: input.into(), curve: Curve::Points(Box::leak(points.into_boxed_slice())), offset: 0.0 });
    }
    let curve = if fx { Curve::FxCutoff } else { Curve::Cutoff };
    let tgt = |module: &str, input: &str, curve: Curve| Target { module: module.into(), input: input.into(), curve, offset: 0.0 };
    let serum = types.get(t).copied().unwrap_or("?");
    match made {
        Made::Chamberlin(response, second) => {
            // The one-poles of the 6 and 18 dB types have no resonance, and the level after the
            // clip falls with it only where a stage resonates, as Serum's tables set it (copied
            // from the running plugin: 1 at every resonance for Low 6, High 6, and LH 6).
            let one_pole = response.ends_with("6 dB");
            let resonant_second = match second {
                Second::Resonant(_) => true,
                Second::AtVar(then) => !then.ends_with("6 dB"),
                _ => false,
            };
            b.add("chamberlin", name, None);
            b.setting(name, "response", response);
            put(targets, index(cut), tgt(name, "cutoff", curve));
            if !one_pole {
                put(targets, index(reso), tgt(name, "Q", Curve::Points(CHAMBERLIN_Q)));
            }
            if !one_pole || resonant_second {
                put(targets, index(reso), tgt(name, "level", Curve::Points(CHAMBERLIN_LEVEL)));
            }
            put(targets, index(drive), tgt(name, "drive", Curve::Points(CHAMBERLIN_DRIVE)));
            // A second stage hears the first through its own soft clip, as Serum's does, with
            // no drive or level of its own: the 24 dB types' a flat one at Q 0.5 at the same
            // cutoff; the 18 dB types' a resonant one at the cutoff after the one-pole; the
            // two-letter types' their second response at Var on the effects filter's cutoff
            // scale, at the same resonance (measured on PP 12: 327, 1438, and 3074 Hz at Var 0.5,
            // 0.7, and 0.8, wherever the cutoff is, and copied for LH 6: no key tracking).
            if !matches!(second, Second::None) {
                let after = format!("{name} 2");
                b.add("chamberlin", &after, None);
                let then = match second {
                    Second::AtVar(then) | Second::Resonant(then) => then,
                    _ => response,
                };
                b.setting(&after, "response", then);
                b.connect(name, "audio", &after, "audio");
                match second {
                    Second::AtVar(_) => put(targets, index(if fx { "FX Fil Var" } else { "Fil Var" }), tgt(&after, "cutoff", Curve::FxCutoff)),
                    _ => put(targets, index(cut), tgt(&after, "cutoff", curve)),
                }
                if resonant_second {
                    put(targets, index(reso), tgt(&after, "Q", Curve::Points(CHAMBERLIN_Q)));
                } else if !then.ends_with("6 dB") {
                    b.set(&after, "Q", 0.5);
                }
                out = after;
            }
        }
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
            // Serum's 24 dB filters resonate in one stage: the second is the same response at Q
            // 0.5, two equal real poles, at the same cutoff. Measured on Percussive's Osc B at C4
            // from a resonance of 0.5 to full, Low, High, Band, and Notch 24 so come within 0.1
            // to 1.4 dB heard of Serum, where two resonant stages were up to 15 apart and rang
            // twice as long.
            if stages == 2 {
                let second = format!("{name} 2");
                b.add(response, &second, None);
                b.connect(name, "audio", &second, "audio");
                put(targets, index(cut), tgt(&second, "cutoff", curve));
                b.set(&second, "Q", 0.5);
                out = second;
            }
            out = svf_drive(b, name, &out, patch, targets, drive);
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
            // Serum's drive is mostly a gain, its level rising about 29 dB over the knob, and
            // saturates past half way: CalmSynth's drive, which keeps a quiet sound's level,
            // for the saturation, and a gain after it for the level, fitted on a saw at C2.
            put(targets, index(drive), tgt(name, "drive", Curve::Points(LADDER_DRIVE)));
            let after = format!("{name} drive");
            b.add("gain", &after, None);
            b.connect(name, "audio", &after, "audio");
            put(targets, index(drive), tgt(&after, "dB", Curve::Points(LADDER_GAIN)));
            out = after;
        }
        Made::Digital(response) => {
            // Serum's MG filters as its code builds them (reference/serum-filter.md, section 4):
            // the digital ladder, its feedback 4 r (copied: 4.0002 r), its drive into the clip
            // (1 + d)^4 as the state-variable types', and no level after the clip but Var's.
            b.add("digital ladder", name, None);
            b.setting(name, "response", response);
            put(targets, index(cut), tgt(name, "cutoff", curve));
            put(targets, index(reso), tgt(name, "feedback", Curve::Line(0.0, 4.0002)));
            put(targets, index(drive), tgt(name, "drive", Curve::Points(CHAMBERLIN_DRIVE)));
        }
        Made::Reverb(form) => {
            // Serum's Reverb, Combs, and Allpasses as its code builds them (reference/serum-
            // filter.md, section 4): the cutoff the room's frequency, the resonance 0.99 r its
            // feedback, Var its damping, the drive (1 + d)^4 into the clip, the wet 0.25 (1 with the
            // allpasses alone) and no dry (copied).
            b.add("comb reverb", name, None);
            b.setting(name, "form", form);
            put(targets, index(cut), tgt(name, "frequency", curve));
            put(targets, index(reso), tgt(name, "feedback", Curve::Line(0.0, 0.99)));
            put(targets, index(if fx { "FX Fil Var" } else { "Fil Var" }), tgt(name, "damping", Curve::Line(0.0, 1.0)));
            put(targets, index(drive), tgt(name, "drive", Curve::Points(CHAMBERLIN_DRIVE)));
            b.set(name, "dry", 0.0);
            b.set(name, "wet", if form == "allpasses" { 1.0 } else { 0.25 });
        }
        Made::Feedback(filter, negative, flange) => {
            // Serum's combs and flanging combs as its code builds them (reference/serum-filter.md,
            // section 4): the
            // cutoff the comb's frequency, the resonance its feedback (copied: as it is, turned
            // over for the - types), Var the loop filter's place (21.33 (v - 0.5) octaves for a low
            // or high pass alone, 10.67 v either way for both, copied), the drive (1 + d)^4 into
            // the clip, the wet 0.5 and the dry 0.5 / (1 + r) (copied at six resonances).
            const DRY: &[(f64, f64)] = &[(0.0, 0.5), (0.1, 0.454_55), (0.2, 0.416_67), (0.3, 0.384_62), (0.4, 0.357_14), (0.5, 0.333_33), (0.6, 0.312_5), (0.7, 0.294_12), (0.8, 0.277_78), (0.9, 0.263_16), (1.0, 0.25)];
            b.add("feedback comb", name, None);
            b.setting(name, "form", if flange { "flange" } else { "rings" });
            b.setting(name, "loop filter", filter);
            put(targets, index(cut), tgt(name, "frequency", curve));
            put(targets, index(reso), tgt(name, "feedback", if negative { Curve::Line(0.0, -1.0) } else { Curve::Line(0.0, 1.0) }));
            put(targets, index(drive), tgt(name, "drive", Curve::Points(CHAMBERLIN_DRIVE)));
            put(targets, index(reso), tgt(name, "dry", Curve::Points(DRY)));
            // A negative flange turns its wet over too (copied: -0.5).
            b.set(name, "wet", if flange && negative { -0.5 } else { 0.5 });
            let var = if fx { "FX Fil Var" } else { "Fil Var" };
            match filter {
                "low pass" | "high pass" => put(targets, index(var), tgt(name, "filter", Curve::Line(-10.666_7, 10.666_7))),
                "both" => put(targets, index(var), tgt(name, "filter", Curve::Line(0.0, 10.666_7))),
                _ => {}
            }
        }
        Made::Comb { negative, flange } => {
            b.add("comb", name, None);
            b.setting(name, "form", if flange { "flange" } else { "rings" });
            b.setting(name, "negative", if negative { "on" } else { "off" });
            b.setting(name, "key tracking", "off");
            b.set(name, "mix", 1.0);
            put(targets, index(cut), tgt(name, "frequency", curve));
            // The resonance as the comb's decay, fitted against Serum's Cmb + and Flg + on a saw at
            // C3 with the comb at 425 Hz (within 0.1 to 1.2 dB heard to 0.6, 2.7 and 0.6 at 0.9),
            // the decay scaled to the comb's frequency at rest, as a ring's time goes with its
            // period. The rings come 6 to 9 dB louder than Serum's, which the level takes off.
            let scale = 425.0 / curve.at(p(patch, cut)).max(20.0);
            let decays: &[(f64, f64)] = if flange { &[(0.0, 0.001), (0.17, 0.0092), (0.3, 0.0126), (0.6, 0.0326), (0.9, 0.1587), (1.0, 0.3)] } else { &[(0.0, 0.001), (0.17, 0.0092), (0.3, 0.0173), (0.6, 0.0447), (0.9, 0.1587), (1.0, 0.3)] };
            let scaled: Vec<(f64, f64)> = decays.iter().map(|&(r, d)| (r, d * scale)).collect();
            put(targets, index(reso), tgt(name, "decay", Curve::Points(Box::leak(scaled.into_boxed_slice()))));
            if !flange {
                put(targets, index(reso), tgt(&level, "dB", Curve::Points(&[(0.0, -6.0), (0.17, -7.4), (0.3, -8.2), (0.6, -9.3), (0.9, -7.0), (1.0, -7.0)])));
            }
        }
        Made::Phaser => {
            b.add("static phaser", name, None);
            put(targets, index(cut), tgt(name, "frequency", curve));
        }
        Made::Vowel(table) => {
            // Serum's formant filters as its code builds them (reference/serum-filter.md, section
            // 4): the cutoff the vowel filter's frequency, Var its voice, the resonance as it is,
            // each band's gain the drive's (1 + d)^4 plus 0.02, the wet 1 and no dry (copied).
            const GAIN: &[(f64, f64)] = &[(0.0, 0.172), (0.1, 3.43), (0.2, 6.42), (0.3, 9.18), (0.4, 11.74), (0.5, 14.12), (0.6, 16.36), (0.7, 18.46), (0.8, 20.44), (0.9, 22.31), (1.0, 24.09)];
            b.add("vowel filter", name, None);
            b.setting(name, "table", table);
            put(targets, index(cut), tgt(name, "frequency", curve));
            put(targets, index(if fx { "FX Fil Var" } else { "Fil Var" }), tgt(name, "voice", Curve::Line(0.0, 1.0)));
            put(targets, index(reso), tgt(name, "resonance", Curve::Line(0.0, 1.0)));
            put(targets, index(drive), tgt(name, "gain", Curve::Points(GAIN)));
            b.set(name, "dry", 0.0);
            b.set(name, "wet", 1.0);
        }
        Made::Eq(band) => {
            b.add("bell", name, None);
            b.setting(name, "band", band);
            put(targets, index(cut), tgt(name, "frequency", curve));
        }
        Made::Stages(stages, filter, negative) => {
            // Serum's filter phasers as its code builds them (reference/serum-filter.md, section
            // 4): the cutoff the stages' frequency, the resonance their feedback, turned over with
            // the wet for the - types, Var the input filter's place by the combs' laws, the drive
            // (1 + d)^4, the wet 0.5 and the dry 0.5 / (1 + r) (copied).
            const DRY: &[(f64, f64)] = &[(0.0, 0.5), (0.1, 0.454_55), (0.2, 0.416_67), (0.3, 0.384_62), (0.4, 0.357_14), (0.5, 0.333_33), (0.6, 0.312_5), (0.7, 0.294_12), (0.8, 0.277_78), (0.9, 0.263_16), (1.0, 0.25)];
            b.add("stage phaser", name, None);
            b.setting(name, "stages", &stages.to_string());
            b.setting(name, "input filter", filter);
            put(targets, index(cut), tgt(name, "frequency", curve));
            put(targets, index(reso), tgt(name, "feedback", if negative { Curve::Line(0.0, -1.0) } else { Curve::Line(0.0, 1.0) }));
            put(targets, index(drive), tgt(name, "drive", Curve::Points(CHAMBERLIN_DRIVE)));
            put(targets, index(reso), tgt(name, "dry", Curve::Points(DRY)));
            b.set(name, "wet", if negative { -0.5 } else { 0.5 });
            let var = if fx { "FX Fil Var" } else { "Fil Var" };
            match filter {
                "low pass" | "high pass" => put(targets, index(var), tgt(name, "filter", Curve::Line(-10.666_7, 10.666_7))),
                "both" => put(targets, index(var), tgt(name, "filter", Curve::Line(0.0, 10.666_7))),
                _ => {}
            }
        }
        Made::Bandreject => {
            // Serum's Bandreject as its code builds it (reference/serum-filter.md, section 4): the
            // sound through the clip into a low pass and a high pass side by side, summed, at the
            // cutoff over and times 2^w, w = 5.333 (0.01 + 0.99 v) octaves (copied at five Vars),
            // the Q the state-variable types', no level after the clip. w is worked out at the
            // preset's own Var, which a slot moving Var does not move.
            let v = super::p(patch, if fx { "FX Fil Var" } else { "Fil Var" }).clamp(0.0, 1.0);
            let w = 5.3333 * (0.01 + 0.99 * v);
            let high = format!("{name} 2");
            let sum = format!("{name} sum");
            for (module, response, octaves) in [(name.to_string(), "low pass", -w), (high.clone(), "high pass", w)] {
                b.add("chamberlin", &module, None);
                b.setting(&module, "response", response);
                let points: Vec<(f64, f64)> = (0..=64).map(|i| (i as f64 / 64.0, curve.at(i as f64 / 64.0) * 2f64.powf(octaves))).collect();
                put(targets, index(cut), tgt(&module, "cutoff", Curve::Points(Box::leak(points.into_boxed_slice()))));
                put(targets, index(reso), tgt(&module, "Q", Curve::Points(CHAMBERLIN_Q)));
                put(targets, index(drive), tgt(&module, "drive", Curve::Points(CHAMBERLIN_DRIVE)));
            }
            b.add("gain", &sum, None);
            b.connect(&level, "audio", &high, "audio");
            b.connect(name, "audio", &sum, "audio");
            b.connect(&high, "audio", &sum, "audio");
            out = sum;
        }
        Made::Hold => {
            b.add("sample and hold", name, None);
            b.setting(name, "source", "input");
            b.setting(name, "key tracking", "0");
            // 2.5 times the cutoff, through points of the cutoff's curve.
            let points: Vec<(f64, f64)> = (0..=64).map(|i| (i as f64 / 64.0, 2.5 * curve.at(i as f64 / 64.0))).collect();
            put(targets, index(cut), tgt(name, "frequency", Curve::Points(Box::leak(points.into_boxed_slice()))));
        }
        Made::None => unreachable!(),
    }
    if !exact {
        b.say(format!("{name}: Serum's {serum} stands as the nearest CalmSynth has, not the same."));
    }
    b.connect(&level, "audio", name, "audio");
    Some((level, out))
}
