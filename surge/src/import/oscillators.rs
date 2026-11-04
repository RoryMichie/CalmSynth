//! A scene's sources: its three oscillators as the SXT oscillator of each slot's type, FM between
//! them at the scene's FM depth, the ring modulators as the SXT combinator, the noise as the SXT
//! noise, and the mixer, each source's level, mute, solo, and route as a gain into the filter
//! block's two inputs with the pre-filter gain. All within the scene's voice flow, at twice the
//! host's rate, per voice.

use super::{Builder, Conv, SceneMade, option};
use crate::patch::{OSC_TYPES, Param};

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
    let fm = sv.param("fm_switch").value.i();
    // FM sounds where the carrier, oscillator 1, is heard (or soloed).
    let fm = if heard("o1") || heard("ring12") { fm } else { 0 };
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
            b.say(format!("{letter} Osc {}: not heard, left out.", o + 1));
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
        b.add("sxt combinator", &name, Some(&made.voice));
        let mode = sv.param(&format!("level_{src}")).deform_type.clamp(0, 12) as usize;
        b.setting(&name, "mode", &option("sxt combinator", &[], "mode", mode));
        b.connect(&one, "audio", &name, "audio 1");
        b.connect(&two, "audio", &name, "audio 2");
        b.target(&format!("{l}_level_{src}"), &name, "level", Conv::Cube);
        routes(b, src, &name, None);
    }
    if heard("noise") {
        let name = made.name("Noise");
        b.add("sxt noise", &name, Some(&made.voice));
        let deform = sv.param("noisecol").deform_type;
        b.setting(&name, "generator", &option("sxt noise", &[], "generator", usize::from(deform & 2 != 0)));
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
    let key = match kind {
        0 => "sxt classic",
        _ => {
            b.say(format!("{name}: Surge's {type_name} oscillator is not made yet; left out."));
            return None;
        }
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
    let character = b.p("character").value.i().clamp(0, 2) as usize;
    b.setting(&name, "character", &option(key, &[], "character", character));
    if fm_routed {
        b.fm_capable.insert(name.clone());
    }
    match kind {
        0 => classic(b, &pre, &name, wide, s),
        _ => {}
    }
    let _ = fm_routed;
    Some(name)
}

/// Surge's Classic: shape, widths, sub mix, sync, unison detune and voices, the scene's drift.
fn classic(b: &mut Builder, pre: &str, name: &str, wide: bool, s: usize) {
    let p = |k: usize| format!("{pre}param{k}");
    b.fm_capable.insert(name.to_string());
    b.target(&p(0), name, "shape", Conv::Line(1.0, 0.0));
    b.target(&p(1), name, "width 1", Conv::Line(1.0, 0.0));
    b.target(&p(2), name, "width 2", Conv::Line(1.0, 0.0));
    b.target(&p(3), name, "sub mix", Conv::Line(1.0, 0.0));
    b.target(&p(4), name, "sync", Conv::Line(1.0, 0.0));
    let voices = b.p(&p(6)).value.i().clamp(1, 16);
    b.setting(name, "unison voices", &voices.to_string());
    let detune = b.p(&p(5));
    let absolute = detune.absolute;
    b.setting(name, "detune in hertz", if absolute { "on" } else { "off" });
    // Semitones to cents, or sixteenths of a hertz to hertz; 12 times extended.
    let scale = if absolute { 16.0 } else { 100.0 } * ext(detune, 12.0);
    b.target(&p(5), name, "unison detune", Conv::Line(scale, 0.0));
    b.setting(name, "wide", if wide { "on" } else { "off" });
    let l = if s == 0 { 'a' } else { 'b' };
    b.target(&format!("{l}_drift"), name, "drift", Conv::Line(1.0, 0.0));
}
