//! Serum's filter types as CalmSynth's filters, the nearest where there is no match yet.

use super::{Builder, Curve, Target, Targets, index, put};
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
    /// The Chamberlin filter, as Serum's state-variable types are: a response, and a second stage
    /// after it, at Q 0.5 for the 24 dB types or of a response of its own at Var for the
    /// two-letter types from LH 12 to NN 12.
    Chamberlin(&'static str, Second),
    /// Serum's own ladder, its MG filters, of a response: the digital ladder.
    Digital(&'static str),
    /// Serum's German LP: the saturating ladder.
    Saturating,
    /// Serum's French LP: the looped low pass.
    Looped,
    /// Serum's Dist.Comb types: the distorted comb, filtered lines or nested, band or low.
    Distorted {
        filtered: bool,
        band: bool,
    },
    /// Serum's Scream types: the scream, band or low.
    Scream(bool),
    /// Serum's Ring Mod, or with two rings Ring Modx2: the ring modulator.
    Ring(bool),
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
    /// A sample and hold of the sound at 2.5 times the cutoff: SampHold within 0.75 to 3.2 dB
    /// heard on a saw, best at 1.7 to 2.6 times the cutoff, and on KEYS - Cinnamon Toast
    /// Bitcrush faster still.
    Hold,
    None,
}

/// Serum's 96 types (serum-notes/serum-preset.md, section 3), each as made, and whether exactly.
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
        // read their words (serum-notes/serum-filter.md, section 4).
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
        // The blends: one stage's three words crossfaded by Var (serum-notes/serum-filter.md,
        // section 4), the 24s with a second stage as the other 24s.
        31..=38 => {
            let blend =
                ["low band high", "low peak high", "low notch high", "band peak notch"][((t - 31) / 2) as usize];
            (Chamberlin(blend, if t % 2 == 0 { Second::Flat } else { Second::None }), true)
        }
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
        // FPhs: the flanging comb with both one-poles in its loop and two allpasses after them.
        69 | 70 => (Feedback("both", t % 2 == 0, true), true),
        // The EQ types: the input plus Var's amount times the stage's word.
        71 => (Chamberlin("low shelf 6 dB", Second::None), true),
        72 => (Chamberlin("low shelf", Second::None), true),
        73 => (Chamberlin("bell", Second::None), true),
        74 => (Chamberlin("high shelf 6 dB", Second::None), true),
        75 => (Chamberlin("high shelf", Second::None), true),
        76 => (Ring(false), true),
        77 => (Ring(true), true),
        78 => (Hold, true),
        79 => (Hold, false),
        80 => (Reverb("combs"), true),
        81 => (Reverb("allpasses"), true),
        82 => (Reverb("combs and allpasses"), true),
        83 => (Looped, true),
        84 => (Saturating, true),
        85 => (Chamberlin("add bass", Second::None), true),
        86 => (Vowel("sung"), true),
        87 => (Vowel("spoken"), true),
        88 => (Vowel("shifted"), true),
        89 => (Bandreject, true),
        90..=93 => (Distorted { filtered: t >= 92, band: t % 2 == 1 }, true),
        94 => (Scream(false), true),
        95 => (Scream(true), true),
        _ => (None, false),
    }
}

/// Serum's state-variable filters as the Chamberlin filter, read from Serum's code and memory
/// (serum-notes/serum-filter.md): the damping Serum's tables give at each resonance, copied out of
/// the running plugin, as a Q, its last a damping below nothing (-0.00002), so that at full the
/// filter rings up of itself and its saturation holds it; the level into the filter after the
/// clip, 1 / (1 + 4 r); and the drive into the clip, (1 + d)^4.
pub(super) const CHAMBERLIN_Q: &[(f64, f64)] = &[
    (0.0, 0.5),
    (0.01, 0.731),
    (0.05, 0.949),
    (0.1, 1.142),
    (0.15, 1.324),
    (0.2, 1.509),
    (0.25, 1.707),
    (0.3, 1.924),
    (0.35, 2.166),
    (0.4, 2.442),
    (0.45, 2.763),
    (0.5, 3.143),
    (0.55, 3.602),
    (0.6, 4.171),
    (0.65, 4.898),
    (0.7, 5.862),
    (0.75, 7.206),
    (0.8, 9.217),
    (0.85, 12.561),
    (0.9, 19.24),
    (0.95, 39.27),
    (0.97, 66.04),
    (0.98, 99.35),
    (0.99, 199.86),
    (0.995, 404.1),
    (0.999, 2136.0),
    (0.9995, 4466.0),
    (0.9999, 34800.0),
    (1.0, -49200.0),
];
const CHAMBERLIN_LEVEL: &[(f64, f64)] = &[
    (0.0, -0.0000),
    (0.05, -1.5836),
    (0.1, -2.9226),
    (0.15, -4.0824),
    (0.2, -5.1055),
    (0.25, -6.0206),
    (0.3, -6.8485),
    (0.35, -7.6042),
    (0.4, -8.2995),
    (0.45, -8.9432),
    (0.5, -9.5424),
    (0.55, -10.1030),
    (0.6, -10.6296),
    (0.65, -11.1261),
    (0.7, -11.5957),
    (0.75, -12.0412),
    (0.8, -12.4650),
    (0.85, -12.8691),
    (0.9, -13.2552),
    (0.95, -13.6248),
    (1.0, -13.9794),
];
pub(super) const CHAMBERLIN_DRIVE: &[(f64, f64)] = &[
    (0.0, 0.0000),
    (0.05, 1.6951),
    (0.1, 3.3114),
    (0.15, 4.8558),
    (0.2, 6.3345),
    (0.25, 7.7528),
    (0.3, 9.1155),
    (0.35, 10.4267),
    (0.4, 11.6902),
    (0.45, 12.9094),
    (0.5, 14.0873),
    (0.55, 15.2265),
    (0.6, 16.3296),
    (0.65, 17.3987),
    (0.7, 18.4359),
    (0.75, 19.4430),
    (0.8, 20.4218),
    (0.85, 21.3737),
    (0.9, 22.3003),
    (0.95, 23.2028),
    (1.0, 24.0824),
];

/// Makes Serum's filter of type `t` as `name`, after a gain "<name> level" that its resonance
/// may turn down, with its knobs' targets: the module the sound goes into and the one it comes
/// out of, or nothing where nothing is made.
pub(super) fn make(
    b: &mut Builder,
    name: &str,
    t: usize,
    patch: &Patch,
    targets: &mut Targets,
    fx: bool,
) -> Option<(String, String)> {
    let level = format!("{name} level");
    if matches!(kind(t).0, Made::None) {
        b.say(format!(
            "{name}: Serum's {} is not made yet; the sound goes round it.",
            crate::patch::FILTER_TYPES.get(t).copied().unwrap_or("?")
        ));
        return None;
    }
    b.add("gain", &level, None);
    let mut out = name.to_string();
    let types = crate::patch::FILTER_TYPES;
    let (made, exact) = kind(t);
    let (cut, reso, drive) =
        if fx { ("FX Fil Freq", "FX Fil Reso", "FX Fil Drive") } else { ("Fil Cutoff", "Fil Reso", "Fil Driv") };
    // Var, on the types whose level after the clip falls with the resonance, crossfades that
    // level back up: it is L + v (1 - L), L = 1 / (1 + 4 r), copied from the running plugin at
    // resonances of 0, a quarter, half, and full and Vars by quarters, exactly. On a one-pole,
    // with no resonance, L is 1 and Var does nothing. Its dB are worked out at the preset's own
    // resonance, which they add to; a resonance modulated away from it moves them slightly.
    let falls = match made {
        Made::Chamberlin(response, second) => {
            !response.ends_with("6 dB") && !matches!(response, "add bass" | "low shelf" | "bell" | "high shelf")
                || matches!(second, Second::Resonant(_))
        }
        Made::Digital(_) => true,
        _ => false,
    };
    if falls && !matches!(t, 16 | 17 | 18..=38) {
        let r = super::p(patch, if fx { "FX Fil Reso" } else { "Fil Reso" }).clamp(0.0, 1.0);
        let least = 1.0 / (1.0 + 4.0 * r);
        let points: Vec<(f64, f64)> = (0..=32)
            .map(|i| {
                let v = i as f64 / 32.0;
                (v, 20.0 * ((least + v * (1.0 - least)) / least).log10())
            })
            .collect();
        // After the clip, as Serum's level is, where the filter has its own; before it otherwise.
        let after = matches!(made, Made::Chamberlin(..) | Made::Digital(_));
        let (module, input) = if after { (name.to_string(), "level") } else { (level.clone(), "dB") };
        put(
            targets,
            index(if fx { "FX Fil Var" } else { "Fil Var" }),
            Target {
                module,
                input: input.into(),
                curve: Curve::Points(Box::leak(points.into_boxed_slice())),
                offset: 0.0,
            },
        );
    }
    let curve = if fx { Curve::FxCutoff } else { Curve::Cutoff };
    let tgt = |module: &str, input: &str, curve: Curve| Target {
        module: module.into(),
        input: input.into(),
        curve,
        offset: 0.0,
    };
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
            // Add Bass presses the cutoff knob into its top 80 percent (copied: 0.8 c + 0.2).
            let add_bass = response == "add bass";
            let eq = (71..=75).contains(&t);
            let cutoff = if add_bass {
                Curve::Within(if fx { &Curve::FxCutoff } else { &Curve::Cutoff }, 0.2, 0.8)
            } else {
                curve
            };
            put(targets, index(cut), tgt(name, "cutoff", cutoff));
            if !one_pole {
                put(targets, index(reso), tgt(name, "Q", Curve::Points(CHAMBERLIN_Q)));
            }
            // The notches, the two-letter types, and the blends have no level after the clip
            // (measured: 9.3 to 9.6 dB louder than 1 / (1 + 4 r) gives at a resonance of half,
            // every one of them).
            if (!one_pole || resonant_second) && !add_bass && !eq && !matches!(t, 16 | 17 | 19..=38) {
                put(targets, index(reso), tgt(name, "level", Curve::Points(CHAMBERLIN_LEVEL)));
            }
            put(targets, index(drive), tgt(name, "drive", Curve::Points(CHAMBERLIN_DRIVE)));
            let var = if fx { "FX Fil Var" } else { "Fil Var" };
            let blend = (31..=38).contains(&t);
            if blend || add_bass {
                put(targets, index(var), tgt(name, "morph", Curve::Line(0.0, 1.0)));
            }
            if eq {
                put(targets, index(var), tgt(name, "amount", Curve::SerumEq));
            }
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
                    Second::AtVar(_) => put(
                        targets,
                        index(if fx { "FX Fil Var" } else { "Fil Var" }),
                        tgt(&after, "cutoff", Curve::FxCutoff),
                    ),
                    _ => put(targets, index(cut), tgt(&after, "cutoff", curve)),
                }
                if blend {
                    put(targets, index(var), tgt(&after, "morph", Curve::Line(0.0, 1.0)));
                }
                if resonant_second {
                    put(targets, index(reso), tgt(&after, "Q", Curve::Points(CHAMBERLIN_Q)));
                } else if matches!(second, Second::Flat) {
                    // The 24s' second stage damps by 1 + q^2 / 4, q the first's damping (copied
                    // from the running plugin on Low 24 at resonances of 0 to 0.9: 2, 1.1915,
                    // 1.0253 at a half, 1.0007 at 0.9, each within 0.001 of the law): Q 0.5 with
                    // no resonance, rising to 1.
                    let points: Vec<(f64, f64)> =
                        CHAMBERLIN_Q.iter().map(|&(k, q)| (k, 1.0 / (1.0 + 1.0 / (4.0 * q * q)))).collect();
                    put(targets, index(reso), tgt(&after, "Q", Curve::Points(Box::leak(points.into_boxed_slice()))));
                } else if !then.ends_with("6 dB") {
                    b.set(&after, "Q", 0.5);
                }
                out = after;
            }
        }
        Made::Digital(response) => {
            // Serum's MG filters as its code builds them (serum-notes/serum-filter.md, section 4):
            // the digital ladder, its feedback 4 r (copied: 4.0002 r), its drive into the clip
            // (1 + d)^4 as the state-variable types', and no level after the clip but Var's.
            b.add("digital ladder", name, None);
            b.setting(name, "response", response);
            put(targets, index(cut), tgt(name, "cutoff", curve));
            put(targets, index(reso), tgt(name, "feedback", Curve::Line(0.0, 4.0002)));
            put(targets, index(drive), tgt(name, "drive", Curve::Points(CHAMBERLIN_DRIVE)));
        }
        Made::Saturating => {
            // Serum's German LP as its code builds it (serum-notes/serum-filter.md, section 4):
            // Voipio's ladder, its feedback 4.4444 r, its drive into the clip (1 + d)^4, its
            // cutoff on a law of its own, 1.87 percent above the other types' (copied: f =
            // tan(pi 8.3287 2^(11.3987 k) / 88,200), held to 1), and Var nothing.
            b.add("saturating ladder", name, None);
            put(
                targets,
                index(cut),
                tgt(name, "cutoff", Curve::Times(if fx { &Curve::FxCutoff } else { &Curve::Cutoff }, 8.3287 / 8.1758)),
            );
            put(targets, index(reso), tgt(name, "feedback", Curve::Line(0.0, 4.4444)));
            put(targets, index(drive), tgt(name, "drive", Curve::Points(CHAMBERLIN_DRIVE)));
        }
        Made::Distorted { filtered, band } => {
            // Serum's Dist.Comb types as its code builds them (serum-notes/serum-filter.md, section
            // 4): the cutoff the stage's, its Q the 12 dB types' at 0.15 of the resonance; Var the
            // comb's frequency on the cutoff's scale; the lines' gain 0.99 r (1 less it for the
            // 2s); the drive the feedback, 0.4 d^2 + 1/12 (d^2 + 1/3 for the 2s); and for the
            // 2s the cutoff knob as it is the lines' one-pole.
            b.add("distorted comb", name, None);
            if filtered {
                b.setting(name, "lines", "filtered");
            }
            if band {
                b.setting(name, "response", "band pass");
            }
            put(targets, index(cut), tgt(name, "cutoff", curve));
            put(targets, index(reso), tgt(name, "Q", Curve::Within(&Curve::Points(CHAMBERLIN_Q), 0.0, 0.15)));
            let var = if fx { "FX Fil Var" } else { "Fil Var" };
            put(targets, index(var), tgt(name, "frequency", curve));
            put(
                targets,
                index(reso),
                tgt(name, "gain", if filtered { Curve::Line(1.0, 0.01) } else { Curve::Line(0.0, 0.99) }),
            );
            put(
                targets,
                index(drive),
                tgt(
                    name,
                    "feedback",
                    if filtered { Curve::Quadratic(1.0 / 3.0, 1.0) } else { Curve::Quadratic(1.0 / 12.0, 0.4) },
                ),
            );
            if filtered {
                put(targets, index(cut), tgt(name, "damping", Curve::Line(0.0, 1.0)));
            }
        }
        Made::Scream(band) => {
            // Serum's Scream types as its code builds them (serum-notes/serum-filter.md, section 4):
            // the cutoff the stage's, its Q the 12 dB types' at half the resonance; Var the
            // allpass's frequency, the effects filter's law over 2 pi (its table read as radians
            // at the doubled rate); the drive the feedback, 0.7 (1 - (1 - d)^3) + 0.3.
            b.add("scream", name, None);
            if band {
                b.setting(name, "response", "band pass");
            }
            put(targets, index(cut), tgt(name, "cutoff", curve));
            put(targets, index(reso), tgt(name, "Q", Curve::Within(&Curve::Points(CHAMBERLIN_Q), 0.0, 0.5)));
            let var = if fx { "FX Fil Var" } else { "Fil Var" };
            put(
                targets,
                index(var),
                tgt(name, "frequency", Curve::Times(&Curve::FxCutoff, 1.0 / std::f64::consts::TAU)),
            );
            put(targets, index(drive), tgt(name, "feedback", Curve::Cubed(0.3, 0.7)));
        }
        Made::Looped => {
            // Serum's French LP as its code builds it (serum-notes/serum-filter.md, section 4):
            // the stages' Q the 12 dB types', the drive (1 + d)^4 into both clips, Var the loop's
            // feedback (held to 0.2 or more by the module), no level after the clip.
            b.add("looped low pass", name, None);
            put(targets, index(cut), tgt(name, "cutoff", curve));
            put(targets, index(reso), tgt(name, "Q", Curve::Points(CHAMBERLIN_Q)));
            put(targets, index(drive), tgt(name, "drive", Curve::Points(CHAMBERLIN_DRIVE)));
            put(
                targets,
                index(if fx { "FX Fil Var" } else { "Fil Var" }),
                tgt(name, "feedback", Curve::Line(0.0, 1.0)),
            );
        }
        Made::Ring(two) => {
            // Serum's Ring Mod as its code builds it (serum-notes/serum-filter.md, section 4): the
            // sound through the drive and soft clip times the filter's stage ringing at the
            // cutoff at a damping of -0.1, or times a second ringing at the cutoff knob plus
            // 2 Var - 1 on the stage's own table, 10.666 octaves a knob (copied: its coefficient
            // 10.67 octaves below the first's at Var 0, and 4.27 at 0.3), and the wet twice the
            // mix.
            b.add("ring modulator", name, None);
            if two {
                b.setting(name, "rings", "two");
                put(
                    targets,
                    index(if fx { "FX Fil Var" } else { "Fil Var" }),
                    tgt(name, "interval", Curve::Line(-10.666, 10.666)),
                );
            }
            put(targets, index(cut), tgt(name, "frequency", curve));
            put(targets, index(drive), tgt(name, "drive", Curve::Points(CHAMBERLIN_DRIVE)));
            b.set(name, "wet", 2.0);
        }
        Made::Reverb(form) => {
            // Serum's Reverb, Combs, and Allpasses as its code builds them (serum-notes/serum-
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
            // Serum's combs and flanging combs as its code builds them (serum-notes/serum-filter.md,
            // section 4): the
            // cutoff the comb's frequency, the resonance its feedback (copied: as it is, turned
            // over for the - types), Var the loop filter's place (21.33 (v - 0.5) octaves for a low
            // or high pass alone, 10.67 v either way for both, copied), the drive (1 + d)^4 into
            // the clip, the wet 0.5 and the dry 0.5 / (1 + r) (copied at six resonances).
            const DRY: &[(f64, f64)] = &[
                (0.0, 0.5),
                (0.1, 0.454_55),
                (0.2, 0.416_67),
                (0.3, 0.384_62),
                (0.4, 0.357_14),
                (0.5, 0.333_33),
                (0.6, 0.312_5),
                (0.7, 0.294_12),
                (0.8, 0.277_78),
                (0.9, 0.263_16),
                (1.0, 0.25),
            ];
            b.add("feedback comb", name, None);
            b.setting(name, "form", if flange { "flange" } else { "rings" });
            b.setting(name, "loop filter", filter);
            if (69..=70).contains(&t) {
                b.setting(name, "phased", "on");
            }
            put(targets, index(cut), tgt(name, "frequency", curve));
            put(
                targets,
                index(reso),
                tgt(name, "feedback", if negative { Curve::Line(0.0, -1.0) } else { Curve::Line(0.0, 1.0) }),
            );
            put(targets, index(drive), tgt(name, "drive", Curve::Points(CHAMBERLIN_DRIVE)));
            put(targets, index(reso), tgt(name, "dry", Curve::Points(DRY)));
            // A negative flange turns its wet over too (copied: -0.5).
            b.set(name, "wet", if flange && negative { -0.5 } else { 0.5 });
            let var = if fx { "FX Fil Var" } else { "Fil Var" };
            match filter {
                "low pass" | "high pass" => {
                    put(targets, index(var), tgt(name, "filter", Curve::Line(-10.666_7, 10.666_7)))
                }
                "both" => put(targets, index(var), tgt(name, "filter", Curve::Line(0.0, 10.666_7))),
                _ => {}
            }
        }
        Made::Vowel(table) => {
            // Serum's formant filters as its code builds them (serum-notes/serum-filter.md, section
            // 4): the cutoff the vowel filter's frequency, Var its voice, the resonance as it is,
            // each band's gain the drive's (1 + d)^4 plus 0.02, the wet 1 and no dry (copied).
            const GAIN: &[(f64, f64)] = &[
                (0.0, 0.172),
                (0.1, 3.43),
                (0.2, 6.42),
                (0.3, 9.18),
                (0.4, 11.74),
                (0.5, 14.12),
                (0.6, 16.36),
                (0.7, 18.46),
                (0.8, 20.44),
                (0.9, 22.31),
                (1.0, 24.09),
            ];
            b.add("vowel filter", name, None);
            b.setting(name, "table", table);
            put(targets, index(cut), tgt(name, "frequency", curve));
            put(targets, index(if fx { "FX Fil Var" } else { "Fil Var" }), tgt(name, "voice", Curve::Line(0.0, 1.0)));
            put(targets, index(reso), tgt(name, "resonance", Curve::Line(0.0, 1.0)));
            put(targets, index(drive), tgt(name, "gain", Curve::Points(GAIN)));
            b.set(name, "dry", 0.0);
            b.set(name, "wet", 1.0);
        }
        Made::Stages(stages, filter, negative) => {
            // Serum's filter phasers as its code builds them (serum-notes/serum-filter.md, section
            // 4): the cutoff the stages' frequency, the resonance their feedback, turned over with
            // the wet for the - types, Var the input filter's place by the combs' laws, the drive
            // (1 + d)^4, the wet 0.5 and the dry 0.5 / (1 + r) (copied).
            const DRY: &[(f64, f64)] = &[
                (0.0, 0.5),
                (0.1, 0.454_55),
                (0.2, 0.416_67),
                (0.3, 0.384_62),
                (0.4, 0.357_14),
                (0.5, 0.333_33),
                (0.6, 0.312_5),
                (0.7, 0.294_12),
                (0.8, 0.277_78),
                (0.9, 0.263_16),
                (1.0, 0.25),
            ];
            b.add("stage phaser", name, None);
            b.setting(name, "stages", &stages.to_string());
            b.setting(name, "input filter", filter);
            put(targets, index(cut), tgt(name, "frequency", curve));
            put(
                targets,
                index(reso),
                tgt(name, "feedback", if negative { Curve::Line(0.0, -1.0) } else { Curve::Line(0.0, 1.0) }),
            );
            put(targets, index(drive), tgt(name, "drive", Curve::Points(CHAMBERLIN_DRIVE)));
            put(targets, index(reso), tgt(name, "dry", Curve::Points(DRY)));
            b.set(name, "wet", if negative { -0.5 } else { 0.5 });
            let var = if fx { "FX Fil Var" } else { "Fil Var" };
            match filter {
                "low pass" | "high pass" => {
                    put(targets, index(var), tgt(name, "filter", Curve::Line(-10.666_7, 10.666_7)))
                }
                "both" => put(targets, index(var), tgt(name, "filter", Curve::Line(0.0, 10.666_7))),
                _ => {}
            }
        }
        Made::Bandreject => {
            // Serum's Bandreject as its code builds it (serum-notes/serum-filter.md, section 4): the
            // sound through the clip into a low pass and a high pass side by side, summed, at the
            // cutoff over and times 2^w, w = 5.333 (0.01 + 0.99 v) octaves (copied at five Vars),
            // the Q the state-variable types', no level after the clip. Where no slot moves Var,
            // w is worked out at the preset's own Var into the cutoffs' maps; where one does, a
            // map of Var multiplies each cutoff by 2^-w or 2^w, so the reject narrows and widens
            // with it, as an LFO moves it in growls.
            let var = if fx { "FX Fil Var" } else { "Fil Var" };
            let moved = patch
                .mods
                .iter()
                .any(|m| m.destination as usize == index(var) && m.aux_mode != crate::patch::AuxMode::Bypass);
            let v = if moved { 0.0 } else { super::p(patch, var).clamp(0.0, 1.0) };
            let w = if moved { 0.0 } else { 5.3333 * (0.01 + 0.99 * v) };
            let high = format!("{name} 2");
            let sum = format!("{name} sum");
            for (module, response, octaves) in [(name.to_string(), "low pass", -w), (high.clone(), "high pass", w)] {
                b.add("chamberlin", &module, None);
                b.setting(&module, "response", response);
                let points: Vec<(f64, f64)> =
                    (0..=64).map(|i| (i as f64 / 64.0, curve.at(i as f64 / 64.0) * 2f64.powf(octaves))).collect();
                put(targets, index(cut), tgt(&module, "cutoff", Curve::Points(Box::leak(points.into_boxed_slice()))));
                put(targets, index(reso), tgt(&module, "Q", Curve::Points(CHAMBERLIN_Q)));
                put(targets, index(drive), tgt(&module, "drive", Curve::Points(CHAMBERLIN_DRIVE)));
                if moved {
                    put(targets, index(var), tgt(&module, "cutoff", Curve::Reject(response == "high pass")));
                }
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
            let points: Vec<(f64, f64)> =
                (0..=64).map(|i| (i as f64 / 64.0, 2.5 * curve.at(i as f64 / 64.0))).collect();
            put(targets, index(cut), tgt(name, "frequency", Curve::Points(Box::leak(points.into_boxed_slice()))));
            // It holds the sound driven and through the soft clip, as the other types hear it
            // (measured: 14.0 dB louder at a drive of 0.53 where nothing was driven): the drive
            // less 1.5 on the level, into the clip as a function of -1 to 1.
            put(
                targets,
                index(drive),
                Target { offset: -20.0 * 1.5f64.log10(), ..tgt(&level, "dB", Curve::Points(CHAMBERLIN_DRIVE)) },
            );
            let clip = format!("{name} clip");
            b.add("function", &clip, None);
            b.setting(&clip, "range", "-1 to 1");
            b.setting(&clip, "formula", "1.5 * x - 0.5 * x ^ 3");
            b.connect(&level, "audio", &clip, "x");
            b.connect(&clip, "out", name, "audio");
            if !exact {
                b.say(format!("{name}: Serum's {serum} stands as the nearest CalmSynth has, not the same."));
            }
            return Some((level, out));
        }
        Made::None => unreachable!(),
    }
    if !exact {
        b.say(format!("{name}: Serum's {serum} stands as the nearest CalmSynth has, not the same."));
    }
    b.connect(&level, "audio", name, "audio");
    Some((level, out))
}
