//! A scene's sources: its three oscillators as the SXT oscillator of each slot's type, FM between
//! them at the scene's FM depth, the ring modulators as the combinator, the noise as the SXT
//! noise, and the mixer, each source's level, mute, solo, and route as a gain into the filter
//! block's two inputs with the pre-filter gain. All within the scene's voice flow, at twice the
//! host's rate, per voice.

use super::{Builder, Conv, SceneMade, number, option};
use crate::patch::{OSC_TYPES, Param, WTF_INT16, WTF_IS_SAMPLE, Wavetable};
use calmsynth_steps::Step;
use std::path::{Path, PathBuf};

/// Surge's mixer sources, by their streaming suffix.
const SOURCES: [&str; 6] = ["o1", "o2", "o3", "ring12", "ring23", "noise"];

pub(super) fn scene(b: &mut Builder, s: usize, made: &SceneMade, block: &str) {
    let patch = b.patch;
    let sv = patch.scene(s);
    let l = made.letter.to_ascii_lowercase();
    let letter = made.letter;
    let solo = SOURCES.iter().any(|src| sv.param(&format!("solo_{src}")).value.b());
    let heard = |src: &str| {
        if solo { sv.param(&format!("solo_{src}")).value.b() } else { !sv.param(&format!("mute_{src}")).value.b() }
    };
    // Each carrier hears its FM wherever it is made: a carrier not heard is not made, and in
    // 3 to 2 to 1 oscillator 2 takes oscillator 3's FM whenever Surge processes it, for itself or
    // a ring, oscillator 1 heard or not (SurgeVoice::process_block). Sick Impact Hex Hit, its
    // oscillator 1 muted, lost the 3 to 2 FM when the whole was taken out with oscillator 1.
    let fm = sv.param("fm_switch").value.i();
    let ring12 = heard("ring12");
    let ring23 = heard("ring23");
    let mut needed = [heard("o1"), heard("o2"), heard("o3")];
    if ring12 {
        needed[0] = true;
        needed[1] = true;
    }
    if ring23 {
        needed[1] = true;
        needed[2] = true;
    }
    match fm {
        1 => needed[1] |= needed[0],
        2 => {
            needed[1] |= needed[0];
            needed[2] |= needed[1];
        }
        3 => {
            needed[1] |= needed[0];
            needed[2] |= needed[0];
        }
        _ => {}
    }
    // Which oscillator hears FM from which: (carrier, modulators).
    let fm_into: Vec<(usize, Vec<usize>)> = match fm {
        1 => vec![(0, vec![1])],
        2 => vec![(0, vec![1]), (1, vec![2])],
        3 => vec![(0, vec![1, 2])],
        _ => vec![],
    };
    let wide = sv.param("fb_config").value.i() == 7;
    let serial = sv.param("fb_config").value.i() <= 2;
    let mut oscs: [Option<String>; 3] = [None, None, None];
    for o in 0..3 {
        if !needed[o] {
            continue;
        }
        let fm_routed = fm_into.iter().any(|(c, _)| *c == o);
        oscs[o] = osc(b, s, made, o, wide, fm_routed);
    }
    for (carrier, modulators) in &fm_into {
        let Some(car) = oscs[*carrier].clone() else { continue };
        if !b.fm_input(&car) {
            b.say(format!("{letter} Osc {}: its type takes no FM, so the scene's FM is left out.", carrier + 1));
            continue;
        }
        for m in modulators {
            if let Some(md) = oscs[*m].clone() {
                b.connect(&md, "audio", &car, "FM");
            }
        }
        // Surge's FM depth is decibels, the oscillator's a gain.
        b.target(&format!("{l}_fm_depth"), &car, "FM depth", Conv::Gain);
    }
    let pfg = format!("{l}_level_pfg");
    let routes = |b: &mut Builder, src: &str, from: &str, gain_param: Option<String>| {
        let g = made.name(&format!("{} level", label(src)));
        b.add("gain", &g, Some(&made.voice));
        if let Some(param) = gain_param {
            b.target(&param, &g, "amplitude", Conv::Cube);
        }
        b.target(&pfg, &g, "dB", Conv::Line(1.0, 0.0));
        b.connect(from, "audio", &g, "audio");
        let route = sv.param(&format!("route_{src}")).value.i();
        let route = if serial && route == 1 { 0 } else { route };
        if route < 2 {
            b.connect(&g, "audio", block, "to filter 1");
        }
        if route > 0 {
            b.connect(&g, "audio", block, "to filter 2");
        }
    };
    for o in 0..3 {
        let src = SOURCES[o];
        let Some(name) = oscs[o].clone() else {
            if !needed[o] {
                b.say(format!("{letter} Osc {}: not heard, left out.", o + 1));
            }
            continue;
        };
        if heard(src) {
            routes(b, src, &name, Some(format!("{l}_level_{src}")));
        }
    }
    for (k, src) in [(3usize, "ring12"), (4, "ring23")] {
        if !heard(src) {
            continue;
        }
        let (a, c) = if k == 3 { (0, 1) } else { (1, 2) };
        let (Some(one), Some(two)) = (oscs[a].clone(), oscs[c].clone()) else { continue };
        let name = made.name(if k == 3 { "Ring 1x2" } else { "Ring 2x3" });
        b.add("combinator", &name, Some(&made.voice));
        let mode = sv.param(&format!("level_{src}")).deform_type.clamp(0, 12) as usize;
        b.setting(&name, "mode", &option("combinator", &[], "mode", mode));
        b.connect(&one, "audio", &name, "audio 1");
        b.connect(&two, "audio", &name, "audio 2");
        b.target(&format!("{l}_level_{src}"), &name, "level", Conv::Cube);
        routes(b, src, &name, None);
    }
    if heard("noise") {
        let name = made.name("Noise");
        b.add("noise xt", &name, Some(&made.voice));
        let deform = sv.param("noisecol").deform_type;
        b.setting(&name, "generator", &option("noise xt", &[], "generator", usize::from(deform & 2 != 0)));
        b.setting(&name, "stereo", if wide && deform & 1 == 0 { "on" } else { "off" });
        b.target(&format!("{l}_noisecol"), &name, "colour", Conv::Line(1.0, 0.0));
        b.target(&format!("{l}_level_noise"), &name, "level", Conv::Cube);
        routes(b, "noise", &name, None);
    }
}

fn label(src: &str) -> &'static str {
    match src {
        "o1" => "Osc 1",
        "o2" => "Osc 2",
        "o3" => "Osc 3",
        "ring12" => "Ring 1x2",
        "ring23" => "Ring 2x3",
        _ => "Noise",
    }
}

impl Builder<'_> {
    /// Whether a module made for an oscillator has an FM input.
    fn fm_input(&self, module: &str) -> bool {
        self.fm_capable.contains(module)
    }
}

/// The pitch an oscillator's pitch input rests at before its own pitch parameter, in semitones:
/// from the note, or from 440 Hz where it does not follow the keys, Surge's root then being key 60
/// (SurgeVoice's "mysterious override"); with the scene's pitch and octave and the oscillator's
/// octave.
fn pitch_base(b: &Builder, s: usize, o: usize) -> (f64, bool) {
    let sv = b.patch.scene(s);
    let ov = sv.osc(o);
    let keytrack = ov.param("keytrack").value.b();
    let scene_pitch = sv.param("pitch");
    let ext = if scene_pitch.extend_range { 12.0 } else { 1.0 };
    let mut base = scene_pitch.value.f() as f64 * ext
        + 12.0 * sv.param("octave").value.i() as f64
        + 12.0 * ov.param("octave").value.i() as f64;
    if !keytrack {
        base += 60.0 - 69.0;
    }
    (base, keytrack)
}

/// The scale an extended parameter takes: `ext` where it is extended.
fn ext(p: &Param, ext: f64) -> f64 {
    if p.extend_range { ext } else { 1.0 }
}

/// The SXT module for a Surge oscillator type, and whether it has a character filter and a wide
/// setting: None for a type with no port.
fn kind_of(kind: i32) -> Option<(&'static str, bool, bool)> {
    Some(match kind {
        0 => ("classic oscillator", true, true),
        1 => ("sine oscillator", true, true),
        2 => ("wavetable oscillator xt", false, true),
        3 => ("s&h noise oscillator", false, true),
        5 => ("fm3 oscillator", false, false),
        6 => ("fm2 oscillator", false, false),
        7 => ("window oscillator", false, true),
        8 => ("modern oscillator", true, true),
        9 => ("string oscillator", true, false),
        10 => ("twist oscillator", true, false),
        11 => ("alias oscillator", true, true),
        _ => return None,
    })
}

/// One oscillator, of its slot's type: gives the module's name, None where its type is not made.
fn osc(b: &mut Builder, s: usize, made: &SceneMade, o: usize, wide: bool, fm_routed: bool) -> Option<String> {
    let patch = b.patch;
    let sv = patch.scene(s);
    let ov = sv.osc(o);
    let kind = ov.param("type").value.i();
    let l = made.letter.to_ascii_lowercase();
    let pre = format!("{l}_osc{}_", o + 1);
    let name = made.name(&format!("Osc {}", o + 1));
    let type_name = OSC_TYPES.get(kind as usize).copied().unwrap_or("?");
    let Some((key, has_character, has_wide)) = kind_of(kind) else {
        let why = if kind == 4 {
            "has no port (the host's audio input is another design in CalmSynth)"
        } else {
            "is not known"
        };
        b.say(format!("{name}: Surge's {type_name} oscillator {why}; left out."));
        return None;
    };
    b.add(key, &name, Some(&made.voice));
    let (base, keytrack) = pitch_base(b, s, o);
    b.setting(&name, "key tracking", if keytrack { "1" } else { "0" });
    // The oscillator's own pitch, 7 semitones either way, 84 extended; the scene's pitch and
    // the octaves are its base. A routing onto the scene's pitch moves every oscillator's.
    let pitch = ov.param("pitch");
    let pe = ext(pitch, 12.0);
    b.set(&name, "pitch", base + pitch.value.f() as f64 * pe);
    b.mark(&format!("{pre}pitch"), &name, "pitch", Conv::Line(pe, base), 0.0);
    let scene_pitch = sv.param("pitch");
    b.mark(&format!("{l}_pitch"), &name, "pitch", Conv::Line(ext(scene_pitch, 12.0), 0.0), 0.0);
    if pitch.absolute {
        b.say(format!("{name}: its pitch in absolute (hertz) mode taken as semitones."));
    }
    b.setting(&name, "retrigger", if ov.param("retrigger").value.b() { "on" } else { "off" });
    if has_character {
        let character = b.p("character").value.i().clamp(0, 2) as usize;
        b.setting(&name, "character", &option(key, &[], "character", character));
    }
    if has_wide {
        b.setting(&name, "wide", if wide { "on" } else { "off" });
    }
    // Every port has an FM input, "FM", at "FM depth".
    b.fm_capable.insert(name.clone());
    b.target(&format!("{l}_drift"), &name, "drift", Conv::Line(1.0, 0.0));
    let p = |k: usize| format!("{pre}param{k}");
    match kind {
        0 => classic(b, &p, &name),
        1 => sine(b, &p, &name),
        2 => wavetable(b, s, o, &p, &name),
        3 => sample_hold(b, &p, &name),
        5 => fm3(b, &p, &name),
        6 => fm2(b, &p, &name),
        7 => window(b, s, o, &p, &name),
        8 => modern(b, &p, &name),
        9 => string(b, &p, &name),
        10 => twist(b, &p, &name, fm_routed),
        11 => alias(b, s, o, &p, &name),
        _ => {}
    }
    Some(name)
}

/// The unison detune: cents, 100 times Surge's semitones, or hertz, 16 times its value, where
/// absolute; 12 times either where extended.
fn detune_scale(p: &Param) -> f64 {
    (if p.absolute { 16.0 } else { 100.0 }) * ext(p, 12.0)
}

/// The unison detune and voices, parameters 5 and 6 of every oscillator that has them.
fn unison(b: &mut Builder, p: &dyn Fn(usize) -> String, name: &str, most: i32) {
    let voices = b.p(&p(6)).value.i().clamp(1, most);
    b.setting(name, "unison voices", &voices.to_string());
    let detune = b.p(&p(5));
    b.setting(name, "detune in hertz", if detune.absolute { "on" } else { "off" });
    b.target(&p(5), name, "unison detune", Conv::Line(detune_scale(detune), 0.0));
}

/// A low or high cut: hertz from semitones from 440 Hz, on where not deactivated.
fn cut(b: &mut Builder, param: &str, name: &str, input: &str, switch: &str) {
    let on = !b.p(param).deactivated;
    b.setting(name, switch, if on { "on" } else { "off" });
    b.target(param, name, input, Conv::Hertz);
}

/// A plain number, Surge's value as it is.
const SAME: Conv = Conv::Line(1.0, 0.0);

/// Surge's Classic: shape, widths, sub mix, sync, unison detune and voices.
fn classic(b: &mut Builder, p: &dyn Fn(usize) -> String, name: &str) {
    b.target(&p(0), name, "shape", SAME);
    b.target(&p(1), name, "width 1", SAME);
    b.target(&p(2), name, "width 2", SAME);
    b.target(&p(3), name, "sub mix", SAME);
    b.target(&p(4), name, "sync", SAME);
    unison(b, p, name, 16);
}

/// Surge's Sine: shape, feedback (4 times extended) and its type, behaviour, the cuts, unison.
fn sine(b: &mut Builder, p: &dyn Fn(usize) -> String, name: &str) {
    let shape = b.p(&p(0)).value.i().clamp(0, 31) as usize;
    b.setting(name, "shape", &option("sine oscillator", &[], "shape", shape));
    let feedback = b.p(&p(1));
    b.setting(
        name,
        "feedback type",
        &option("sine oscillator", &[], "feedback type", usize::from(feedback.deform_type != 0)),
    );
    b.target(&p(1), name, "feedback", Conv::Line(ext(feedback, 4.0), 0.0));
    let behaviour = b.p(&p(2)).value.i().clamp(0, 1) as usize;
    b.setting(name, "behaviour", &option("sine oscillator", &[], "behaviour", behaviour));
    cut(b, &p(3), name, "low cut", "low cut on");
    cut(b, &p(4), name, "high cut", "high cut on");
    unison(b, p, name, 16);
}

/// Surge's Wavetable: its table, morph (continuous where extended, legacy before revision 26),
/// the skews, saturation, formant, unison.
fn wavetable(b: &mut Builder, s: usize, o: usize, p: &dyn Fn(usize) -> String, name: &str) {
    table(b, s, o, name);
    let morph = b.p(&p(0));
    b.setting(name, "continuous morph", if morph.extend_range { "on" } else { "off" });
    // FeatureDeform: XT_134_EARLIER 0, XT_14 1; the reading sets 0 before revision 26.
    b.setting(name, "legacy morph", if morph.deform_type & 1 == 0 { "on" } else { "off" });
    b.target(&p(0), name, "morph", SAME);
    b.target(&p(1), name, "skew vertical", SAME);
    b.target(&p(2), name, "saturate", SAME);
    b.target(&p(3), name, "formant", SAME);
    b.target(&p(4), name, "skew horizontal", SAME);
    if b.p(&p(6)).deform_type == 1 {
        b.say(format!("{name}: its sample's play count is taken as unison voices."));
    }
    unison(b, p, name, 16);
}

/// Surge's S&H Noise: correlation, width, the cuts, sync and its economy, unison.
fn sample_hold(b: &mut Builder, p: &dyn Fn(usize) -> String, name: &str) {
    b.target(&p(0), name, "correlation", SAME);
    b.target(&p(1), name, "width", SAME);
    cut(b, &p(2), name, "low cut", "low cut on");
    cut(b, &p(3), name, "high cut", "high cut on");
    b.target(&p(4), name, "sync", SAME);
    // Economy is the sync's deform, 0 for patches before revision 31 by the reading.
    b.setting(name, "economy", if b.p(&p(4)).deform_type != 0 { "on" } else { "off" });
    unison(b, p, name, 16);
}

/// The conversion of FM3's M1 or M2 ratio, stored `v`, to the module's ratio: v itself, or where
/// extended Surge's get_extended, (v - 16) 31 / 16 + 1 above 16 and -((16 - v) 31 / 16 + 1) at or
/// below, which the module takes as one over its size. Straight within either half.
fn fm3_ratio(v: f64, extended: bool) -> Conv {
    if !extended {
        SAME
    } else if v > 16.0 {
        Conv::Line(31.0 / 16.0, 1.0 - 31.0)
    } else {
        Conv::Line(31.0 / 16.0, -1.0 - 31.0)
    }
}

/// FM3's absolute M1 or M2 frequency: 8.1758 2^(n / 12) for n = 69 + 69 (v - 16) / 16, which is
/// 440 2^(69 (v - 16) / 192), so 2^(69 / 192 (v + base)): the scale and base.
fn fm3_frequency() -> (Conv, f64) {
    let scale = 69.0 / 192.0;
    (Conv::Exp2(scale), 440f64.log2() / scale - 16.0)
}

/// Surge's FM3: the three amounts, M1 and M2 at a ratio or a frequency, M3's frequency, feedback.
fn fm3(b: &mut Builder, p: &dyn Fn(usize) -> String, name: &str) {
    for (m, amount, ratio) in [(1, 0, 1), (2, 2, 3)] {
        b.target(&p(amount), name, &format!("M{m} amount"), SAME);
        let r = b.p(&p(ratio));
        b.setting(name, &format!("M{m} fixed frequency"), if r.absolute { "on" } else { "off" });
        if r.absolute {
            let (conv, base) = fm3_frequency();
            b.target_from(&p(ratio), name, &format!("M{m} frequency"), conv, base);
        } else {
            let conv = fm3_ratio(r.value.f() as f64, r.extend_range);
            b.target(&p(ratio), name, &format!("M{m} ratio"), conv);
        }
    }
    b.target(&p(4), name, "M3 amount", SAME);
    // 261.63 2^(v / 12): semitones from 440 Hz, less 9.
    b.target_from(&p(5), name, "M3 frequency", Conv::Hertz, -9.0);
    feedback(b, &p(6), name, "fm3 oscillator");
}

/// Sine, FM2, and FM3's feedback: -1 to 1, 4 times extended, its deform the type.
fn feedback(b: &mut Builder, param: &str, name: &str, key: &str) {
    let f = b.p(param);
    b.setting(name, "feedback type", &option(key, &[], "feedback type", usize::from(f.deform_type != 0)));
    b.target(param, name, "feedback", Conv::Line(ext(f, 4.0), 0.0));
}

/// Surge's FM2: the amounts, the whole ratios as settings, the offset (100 times extended), the
/// phase, feedback.
fn fm2(b: &mut Builder, p: &dyn Fn(usize) -> String, name: &str) {
    b.target(&p(0), name, "M1 amount", SAME);
    b.setting(name, "M1 ratio", &b.p(&p(1)).value.i().clamp(1, 32).to_string());
    b.target(&p(2), name, "M2 amount", SAME);
    b.setting(name, "M2 ratio", &b.p(&p(3)).value.i().clamp(1, 32).to_string());
    let offset = ext(b.p(&p(4)), 100.0);
    b.target(&p(4), name, "M1/2 offset", Conv::Line(offset, 0.0));
    b.target(&p(5), name, "M1/2 phase", SAME);
    feedback(b, &p(6), name, "fm2 oscillator");
}

/// Surge's Window: its table, morph (continuous where extended), formant, window, cuts, unison.
fn window(b: &mut Builder, s: usize, o: usize, p: &dyn Fn(usize) -> String, name: &str) {
    table(b, s, o, name);
    let morph = b.p(&p(0));
    b.setting(name, "continuous morph", if morph.extend_range { "on" } else { "off" });
    b.target(&p(0), name, "morph", SAME);
    b.target(&p(1), name, "formant", SAME);
    let w = b.p(&p(2)).value.i().clamp(0, 8) as usize;
    b.setting(name, "window", &option("window oscillator", &[], "window", w));
    cut(b, &p(3), name, "low cut", "low cut on");
    cut(b, &p(4), name, "high cut", "high cut on");
    unison(b, p, name, 15);
}

/// Surge's Modern: the three waves and their switches, the third's deform (its wave and the sub),
/// width, sync, unison.
fn modern(b: &mut Builder, p: &dyn Fn(usize) -> String, name: &str) {
    for (k, input) in [(0, "sawtooth"), (1, "pulse"), (2, "third")] {
        b.target(&p(k), name, input, SAME);
        let on = !b.p(&p(k)).deactivated;
        b.setting(name, &format!("{input} on"), if on { "on" } else { "off" });
    }
    let deform = b.p(&p(2)).deform_type;
    let wave = (deform & 0xF).clamp(0, 2) as usize;
    b.setting(name, "third wave", &option("modern oscillator", &[], "third wave", wave));
    let bit = |k: u32| if deform & (1 << k) != 0 { "on" } else { "off" };
    b.setting(name, "sub", bit(10));
    b.setting(name, "sub skips sync", bit(11));
    b.setting(name, "sub two octaves down", bit(12));
    b.target(&p(3), name, "width", SAME);
    b.target(&p(4), name, "sync", SAME);
    unison(b, p, name, 16);
}

/// String's decays: v, or 2 v - 1 extended.
fn string_decay(extended: bool) -> Conv {
    if extended { Conv::Line(2.0, -1.0) } else { SAME }
}

/// Surge's String: exciter and its level (whose deform is the oversampling and interpolation),
/// the decays, string 2's detune, the balance, and the stiffness (whose deform is its filter).
fn string(b: &mut Builder, p: &dyn Fn(usize) -> String, name: &str) {
    let mut exciter = b.p(&p(0)).value.i().clamp(0, 15) as usize;
    if exciter == 15 {
        b.say(format!("{name}: its Scene A exciter (scene A's sound into scene B's strings) has no place in one module; it takes the Audio In exciter, which hears nothing."));
        exciter = 14;
    } else if exciter == 14 {
        b.say(format!("{name}: its Audio In exciter hears nothing, the host's input not being brought in."));
    }
    b.setting(name, "exciter", &option("string oscillator", &[], "exciter", exciter));
    let level = b.p(&p(1));
    // os_onex 2, os_twox 4; interp_zoh 8, lin 16, sinc 32.
    b.setting(name, "oversampling", if level.deform_type & 4 != 0 { "2x" } else { "1x" });
    let interpolation = match level.deform_type & (8 | 16 | 32) {
        16 => 1,
        8 => 2,
        _ => 0,
    };
    b.setting(name, "interpolation", &option("string oscillator", &[], "interpolation", interpolation));
    b.target(&p(1), name, "exciter level", SAME);
    b.target(&p(2), name, "string 1 decay", string_decay(b.p(&p(2)).extend_range));
    b.target(&p(3), name, "string 2 decay", string_decay(b.p(&p(3)).extend_range));
    // Surge holds the decay to 0 to 1 before the extended range remaps it, so where not extended
    // a routing below 0 stops at 0.
    b.setting(name, "string 1 decay below 0", if b.p(&p(2)).extend_range { "on" } else { "off" });
    b.setting(name, "string 2 decay below 0", if b.p(&p(3)).extend_range { "on" } else { "off" });
    let detune = b.p(&p(4));
    b.setting(name, "detune in hertz", if detune.absolute { "on" } else { "off" });
    b.target(&p(4), name, "string 2 detune", Conv::Line(detune_scale(detune), 0.0));
    b.target(&p(5), name, "string balance", SAME);
    let stiffness = b.p(&p(6));
    // filter_fixed 64, filter_keytrack 128, filter_compensate 256. Surge tests only the fixed
    // bit (configureLpAndHpFromTone): without it the filter follows the note, keytrack bit or not,
    // so Upright Bass's 256 alone tracks, which made fixed rang its highs too long.
    let keytracked = stiffness.deform_type & 64 == 0;
    b.setting(name, "stiffness filter", &option("string oscillator", &[], "stiffness filter", usize::from(keytracked)));
    b.setting(name, "tuning compensation", if stiffness.deform_type & 256 != 0 { "on" } else { "off" });
    b.target(&p(6), name, "stiffness", SAME);
}

/// Twist's harmonics, timbre, morph, and aux mix: Plaits' 0 to 1 of Surge's -1 to 1.
const UNIPOLAR: Conv = Conv::Line(0.5, 0.5);

/// Surge's Twist: engine, the four Plaits controls, the LPG, and whether FM reaches it.
fn twist(b: &mut Builder, p: &dyn Fn(usize) -> String, name: &str, fm_routed: bool) {
    let engine = b.p(&p(0)).value.i().clamp(0, 15) as usize;
    b.setting(name, "engine", &option("twist oscillator", &[], "engine", engine));
    b.target(&p(1), name, "harmonics", UNIPOLAR);
    b.target(&p(2), name, "timbre", UNIPOLAR);
    b.target(&p(3), name, "morph", UNIPOLAR);
    b.setting(name, "aux mode", if b.p(&p(4)).extend_range { "pan" } else { "mix" });
    b.target(&p(4), name, "aux mix", UNIPOLAR);
    b.setting(name, "LPG", if b.p(&p(5)).deactivated { "off" } else { "on" });
    b.target(&p(5), name, "LPG response", SAME);
    b.target(&p(6), name, "LPG decay", SAME);
    b.setting(name, "FM routed", if fm_routed { "on" } else { "off" });
}

/// Surge's Alias: shape, wrap, mask (its deform ramp unmasked), threshold, bit crush, unison,
/// and the additive wave's 16 harmonics.
fn alias(b: &mut Builder, s: usize, o: usize, p: &dyn Fn(usize) -> String, name: &str) {
    let shape = b.p(&p(0)).value.i().clamp(0, 17) as usize;
    b.setting(name, "shape", &option("alias oscillator", &[], "shape", shape));
    match shape {
        5..=7 => b.say(format!(
            "{name}: its {} wave reads Surge's memory, and plays as Alias Mem.",
            option("alias oscillator", &[], "shape", shape)
        )),
        9 => b.say(format!("{name}: its Audio In wave hears nothing, the host's input not being brought in.")),
        _ => {}
    }
    b.target(&p(1), name, "wrap", SAME);
    b.target(&p(2), name, "mask", SAME);
    b.setting(name, "ramp unmasked", if b.p(&p(2)).deform_type != 0 { "on" } else { "off" });
    b.target(&p(3), name, "threshold", SAME);
    b.target(&p(4), name, "bitcrush", SAME);
    unison(b, p, name, 16);
    let extra = &b.patch.scene(s).data().oscs[o].extra;
    for (k, v) in extra.iter().take(16).enumerate() {
        b.setting(name, &format!("harmonic {}", k + 1), &number(*v as f64));
    }
}

/// A Wavetable or Window oscillator's table: the one the preset carries, written to a .wt file;
/// or else Surge's own by its name; or else Surge's first factory table, as a fresh Surge plays.
fn table(b: &mut Builder, s: usize, o: usize, name: &str) {
    let od = &b.patch.scene(s).data().oscs[o];
    let named = od.wavetable_name.trim();
    let mut why = String::new();
    if let Some(t) = &od.wavetable {
        if t.built {
            if t.flags & WTF_IS_SAMPLE != 0 {
                b.say(format!(
                    "{name}: its table is a sample, played here as a wavetable of its {} frames.",
                    t.n_tables
                ));
            }
            let bytes = wt_bytes(t);
            match calmsynth_dsp::wavetable::Wavetable::from_file_bytes(&bytes, None) {
                Ok(_) => {
                    let _ = std::fs::create_dir_all(&b.places.scratch);
                    b.written += 1;
                    let file = b.places.scratch.join(format!("{} {}.wt", name, b.written));
                    match std::fs::write(&file, &bytes) {
                        Ok(()) => {
                            b.step(Step::Wavetable { module: name.into(), file: file.to_string_lossy().into_owned() });
                            return;
                        }
                        Err(e) => why = format!("its table could not be written ({e})"),
                    }
                }
                Err(e) => why = format!("its table cannot be read here ({e})"),
            }
        } else {
            why = "its table is one Surge refuses (too long or too many frames)".into();
        }
    }
    let plain = !named.is_empty() && !named.starts_with("(Patch");
    if plain {
        if let Some(file) = find_table(&b.places.tables, named) {
            if !why.is_empty() {
                b.say(format!("{name}: {why}; Surge's {named} is loaded by its name."));
            }
            b.step(Step::Wavetable { module: name.into(), file: file.to_string_lossy().into_owned() });
            return;
        }
    }
    let first = first_factory_table(&b.places.tables);
    let lack = if !why.is_empty() {
        why
    } else if plain {
        format!("its table, {named}, is not carried and not found here")
    } else {
        "it carries no table".into()
    };
    match first {
        Some(file) => {
            let shown = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            b.say(format!("{name}: {lack}, so it plays Surge's first factory table, {shown}, as a fresh Surge does."));
            b.step(Step::Wavetable { module: name.into(), file: file.to_string_lossy().into_owned() });
        }
        None => b.say(format!("{name}: {lack}, and Surge's tables are not found here, so it plays its own sine.")),
    }
}

/// A Surge .wt file of a table as the preset carries it: `vawt`, samples per frame, frames,
/// and flags, little-endian, then the frames. A sample's flags are dropped (CalmSynth reads no
/// sample as one), and so is the metadata flag, as no metadata follows.
fn wt_bytes(t: &Wavetable) -> Vec<u8> {
    let flags = t.flags & (WTF_INT16 | 8);
    let mut bytes = b"vawt".to_vec();
    bytes.extend(t.n_samples.to_le_bytes());
    bytes.extend(t.n_tables.to_le_bytes());
    bytes.extend(flags.to_le_bytes());
    bytes.extend(&t.data);
    bytes
}

fn is_table(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("wt") || e.eq_ignore_ascii_case("wav"))
}

/// Every table under a folder, sorted, depth first.
fn tables_under(folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(folder) else { return };
    let mut entries: Vec<PathBuf> = read.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    for path in entries {
        if path.is_dir() {
            tables_under(&path, found);
        } else if is_table(&path) {
            found.push(path);
        }
    }
}

/// Surge's table of a name, "category/name" or a bare name, in the folders given.
fn find_table(folders: &[PathBuf], name: &str) -> Option<PathBuf> {
    let name = name.replace('\\', "/");
    for folder in folders {
        for extension in ["wt", "wav"] {
            let path = folder.join(format!("{name}.{extension}"));
            if path.is_file() {
                return Some(path);
            }
        }
    }
    let bare = name.rsplit('/').next().unwrap_or(&name).to_lowercase();
    for folder in folders {
        let mut found = Vec::new();
        tables_under(folder, &mut found);
        if let Some(path) =
            found.into_iter().find(|p| p.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase() == bare))
        {
            return Some(path);
        }
    }
    None
}

/// Surge's first factory table, the first in its factory wavetables folder.
fn first_factory_table(folders: &[PathBuf]) -> Option<PathBuf> {
    let factory = folders.iter().find(|f| f.file_name().is_some_and(|n| n == "wavetables")).or(folders.first())?;
    let mut found = Vec::new();
    tables_under(factory, &mut found);
    found.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fm3_ratios_extended_are_surge_s() {
        // Above 16: (v - 16) 31 / 16 + 1; 32 is 32.
        assert!((fm3_ratio(32.0, true).natural(32.0) - 32.0).abs() < 1e-9);
        assert!((fm3_ratio(20.0, true).natural(20.0) - (4.0 * 31.0 / 16.0 + 1.0)).abs() < 1e-9);
        // At or below: -((16 - v) 31 / 16 + 1), one over its size; 0 is -32, 16 is -1.
        assert!((fm3_ratio(0.0, true).natural(0.0) + 32.0).abs() < 1e-9);
        assert!((fm3_ratio(16.0, true).natural(16.0) + 1.0).abs() < 1e-9);
        assert!((fm3_ratio(8.0, true).natural(8.0) + (8.0 * 31.0 / 16.0 + 1.0)).abs() < 1e-9);
        assert_eq!(fm3_ratio(3.5, false).natural(3.5), 3.5);
    }

    #[test]
    fn fm3_frequencies_are_surge_s() {
        let (conv, base) = fm3_frequency();
        let surge = |v: f64| 8.1758 * ((69.0 + 69.0 * (v - 16.0) / 16.0) / 12.0f64).exp2();
        for v in [0.0, 5.0, 16.0, 27.0, 32.0] {
            let ours = conv.natural(v + base);
            assert!((ours / surge(v) - 1.0).abs() < 1e-4, "{v}: {ours} against {}", surge(v));
        }
        // M3: 261.63 Hz at 0.
        assert!((Conv::Hertz.natural(0.0 - 9.0) - 261.6256).abs() < 1e-3);
    }

    #[test]
    fn plaits_and_string_conversions() {
        assert_eq!(UNIPOLAR.natural(-1.0), 0.0);
        assert_eq!(UNIPOLAR.natural(1.0), 1.0);
        assert_eq!(string_decay(true).natural(0.25), -0.5);
        assert_eq!(string_decay(false).natural(0.25), 0.25);
    }

    #[test]
    fn a_carried_table_writes_as_surge_s_file() {
        let data: Vec<u8> = (0..2 * 256).flat_map(|i| ((i % 256) as i16 * 64 - 8192).to_le_bytes()).collect();
        let t = Wavetable { header: [0; 12], n_samples: 256, n_tables: 2, flags: WTF_INT16 | 16, data, built: true };
        let bytes = wt_bytes(&t);
        assert_eq!(&bytes[..4], b"vawt");
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()), 256);
        assert_eq!(u16::from_le_bytes(bytes[8..10].try_into().unwrap()), 2);
        assert_eq!(u16::from_le_bytes(bytes[10..12].try_into().unwrap()), WTF_INT16);
        let read = calmsynth_dsp::wavetable::Wavetable::from_file_bytes(&bytes, None).expect("read back");
        assert_eq!(read.frames(), 2);
        assert_eq!(read.source_frame(), Some(256));
    }
}
