//! Surge's modulation routings made as CalmSynth modulations.
//!
//! Surge adds `depth * source` to the parameter's value in its own units, once a block
//! (SurgeVoice::applyModulationToLocalcopy for a voice's, SurgeSynthesizer's for the scene's and
//! the global ones), the depth stored in those units already (Parameter::set_modulation_f01 only
//! scales a fraction of the range into them for the editor), and the module then reads the sum
//! through the parameter's own mapping: an extension, log2 seconds, semitones from 440 Hz, a
//! cube, decibels. So a routing onto an input whose conversion is a straight line is a
//! modulation from the source, its minimum and maximum the conversion's slope times the depth
//! times Surge's value of the source at the ends the CalmSynth source declares; one whose
//! conversion bends multiplies the input by a function of the source, the conversion's ratio
//! `natural(v + u) / natural(v)`, which for 2^, hertz, and decibels is exact however many
//! routings there are. A cube (a level) is not a product of its routings' ratios, so every
//! routing onto one level goes into one function that sums them as Surge does and then cubes
//! (`cubed`). Every source's declared ends are its
//! CalmSynth module's, and Surge's value at them is worked out per source (`Source`).

use super::{Builder, Conv, SceneMade, figures, index, line};
use crate::patch::{MOD_SOURCES, Routing, RoutingList, specs};
use calmsynth_steps::Step;

/// A source as made: its module and output, the ends it declares, and Surge's source's value at
/// each.
#[derive(Clone, Debug)]
pub(super) struct Source {
    pub module: String,
    pub output: String,
    /// The ends the module declares, which Surge's values at them stand for.
    #[allow(dead_code)]
    pub lo: f64,
    #[allow(dead_code)]
    pub hi: f64,
    pub surge_lo: f64,
    pub surge_hi: f64,
    pub label: String,
}

impl Source {
    fn plain(module: &str, output: &str, lo: f64, hi: f64, label: &str) -> Source {
        Source { module: module.into(), output: output.into(), lo, hi, surge_lo: lo, surge_hi: hi, label: label.into() }
    }
}

pub(super) fn routings(b: &mut Builder) {
    let patch = b.patch;
    let mut unmade: Vec<String> = Vec::new();
    let mut cubes: Vec<Cubed> = Vec::new();
    let all = with_pitch_echoes(patch);
    // Surge runs a voice LFO whose step sequencer retriggers the envelopes though nothing is
    // routed from it (prepareModsourceDoProcess), so it is made, before the routings onto it.
    for s in 0..2 {
        let Some(made) = b.scenes[s].clone() else { continue };
        for lfo in 0..6 {
            let stepped = patch.scene(s).lfo(lfo).param("shape").value.i() == crate::patch::LT_STEPSEQ;
            if stepped && patch.scenes[s].lfos[lfo].steps.trigmask != 0 {
                let _ = super::lfo_source(b, s, &made, lfo);
            }
        }
    }
    // The sources first, over and over until no more targets come of them: an LFO made for one
    // routing may be the target of another.
    loop {
        let before = b.targets.len();
        for r in &all {
            if !r.muted && b.targets.contains_key(&r.target) {
                let _ = source(b, r);
            }
        }
        if b.targets.len() == before {
            break;
        }
    }
    retriggers(b);
    for r in &all {
        let spec = &specs()[r.target];
        let label = format!(
            "{} to {}",
            MOD_SOURCES.get(r.source as usize).copied().unwrap_or("?").trim_start_matches("ms_"),
            spec.name
        );
        let Some(targets) = b.targets.get(&r.target).cloned() else {
            // A parameter of a part not made: an effect off, a filter off, an oscillator unheard.
            if !unmade.contains(&spec.name) {
                unmade.push(spec.name.clone());
            }
            continue;
        };
        if r.muted {
            b.say(format!("Routing {label}: muted in Surge, left out."));
            continue;
        }
        if matches!(r.list, RoutingList::Voice(_)) && scene_only(&spec.name) {
            b.say(format!(
                "Routing {label}: a voice's source on what Surge works out once for the scene, unheard there, left out."
            ));
            continue;
        }
        let Some(source) = source(b, r) else {
            b.say(format!("Routing {label}: its source is not made, left out."));
            continue;
        };
        if !r.depth.is_finite() {
            b.say(format!("Routing {label}: its depth is not a number, left out."));
            continue;
        }
        let rest_of = |t: &super::Target| patch.params[r.target].value.f() as f64 + t.base;
        for t in targets {
            let d = r.depth as f64;
            // A target's own rest not a number (an effect's integer read as a float) bends
            // nowhere: what such a routing adds is left out.
            if !matches!(t.conv, Conv::Line(..)) && !rest_of(&t).is_finite() {
                b.say(format!("Routing {label}: its target rests at no number, left out."));
                continue;
            }
            if t.conv == Conv::Cube {
                // Kept until every routing onto it is known (see `cubes`).
                let key = (t.module.clone(), t.input.clone());
                let at = match cubes.iter().position(|c: &Cubed| c.key == key) {
                    Some(at) => at,
                    None => {
                        cubes.push(Cubed { key, rest: rest_of(&t), ins: Vec::new() });
                        cubes.len() - 1
                    }
                };
                cubes[at].ins.push((source.clone(), d));
                continue;
            }
            let name = b.fresh(&format!("{} to {} {}", source.label, t.module, t.input));
            match t.conv {
                Conv::Line(scale, _) => {
                    b.modulate(
                        &source.module,
                        &source.output,
                        &t.module,
                        &t.input,
                        scale * d * source.surge_lo,
                        scale * d * source.surge_hi,
                        &name,
                    );
                    // A multiplying input (a cutoff in hertz, a level) takes what it is given as
                    // a factor: an added routing is added.
                    b.step(Step::Combines { modulation: name, multiplies: false });
                }
                conv => {
                    let rest = conv_rest(conv, rest_of(&t));
                    let (formula, multiplies) = match conv.ratio_formula(rest) {
                        Some(f) => (f, true),
                        // A cube resting at 0: what the routing adds, cubed, added.
                        None => ("max((u), 0) ^ 3".to_string(), false),
                    };
                    let (a, c) = (d * source.surge_lo, d * (source.surge_hi - source.surge_lo));
                    let v0 = patch.params[r.target].value.f() as f64;
                    // What the routing adds to Surge's value, a line of x: held, where Surge holds
                    // the value as modulated, so that the value stays there (one routing exactly;
                    // several each alone).
                    let added = match t.hold {
                        Some((lo, hi)) => {
                            format!("min(max({}, {}), {}) - {}", line(v0 + a, c), figures(lo), figures(hi), figures(v0))
                        }
                        None => line(a, c),
                    };
                    // "(u)" where the formula has u within more; a line alone needs no brackets.
                    let bare = !added.contains(' ') && !added.starts_with('-');
                    let formula = formula.replace("(u)", &if bare { added.clone() } else { format!("({added})") });
                    // Held within a factor of 10^9 either way where it would pass it, as a depth far
                    // past its range (a delay time routed 130 octaves) would otherwise give no number.
                    let raw = |x: f64| {
                        let u = match t.hold {
                            Some((lo, hi)) => (v0 + a + c * x).clamp(lo, hi) - v0,
                            None => a + c * x,
                        };
                        if multiplies { conv.ratio(rest, u) } else { u.max(0.0).powi(3) }
                    };
                    let within = |v: f64| v.is_finite() && (LEAST..=MOST).contains(&v);
                    let formula = if within(raw(0.0)) && within(raw(1.0)) {
                        formula
                    } else {
                        format!("min(max({formula}, {}), {})", figures(LEAST), figures(MOST))
                    };
                    let f = b.fresh(&format!("{} curve", name));
                    let flow = flow_of(b, &t.module, &source.module);
                    b.function(&f, &formula, flow.as_deref());
                    let into = b.fresh(&format!("{name} in"));
                    b.modulate(&source.module, &source.output, &f, "x", 0.0, 1.0, &into);
                    let at = |x: f64| {
                        let u = match t.hold {
                            Some((lo, hi)) => (v0 + a + c * x).clamp(lo, hi) - v0,
                            None => a + c * x,
                        };
                        let v = if multiplies { conv.ratio(rest, u) } else { u.max(0.0).powi(3) };
                        v.clamp(LEAST, MOST)
                    };
                    let (lo, hi) = (at(0.0).min(at(1.0)), at(0.0).max(at(1.0)));
                    b.modulate(&f, "out", &t.module, &t.input, lo, hi, &name);
                    b.step(Step::Combines { modulation: name, multiplies });
                }
            }
        }
    }
    for c in cubes {
        cubed(b, c);
    }
    if !unmade.is_empty() {
        b.say(format!("Routings onto parts not made left out: {}.", unmade.join(", ")));
    }
}

/// The patch's routings, with those a routing onto a scene's pitch makes besides. Surge's voice
/// pitch is the note with the scene's pitch as modulated (SurgeVoice's state.pitch), and the key
/// track source and the filters' key tracking read it; here the note's pitch is the bare note
/// and the scene's pitch reaches only the oscillators. So for each routing onto a scene's pitch
/// (in semitones, 12 to a unit extended), each key track routing of that scene takes the same
/// source at its depth times the pitch routing's over 12, and each filter with key tracking its
/// cutoff at the key tracking times the pitch routing's depth. Lost Lead's envelope LFO raises the
/// scene an octave, and so its window oscillator's key-tracked formant 32 semitones; without it
/// ours sang an octave of formant too high (the sweep, 5 November 2026).
fn with_pitch_echoes(patch: &crate::patch::Patch) -> Vec<Routing> {
    let mut out = patch.routings.clone();
    for (s, l) in ["a", "b"].into_iter().enumerate() {
        let pitch = index(&format!("{l}_pitch"));
        let ext = if patch.params[pitch].extend_range { 12.0 } else { 1.0 };
        let moves: Vec<Routing> = patch.routings.iter().filter(|r| r.target == pitch && !r.muted).cloned().collect();
        if moves.is_empty() {
            continue;
        }
        let ours = |r: &Routing| match r.list {
            RoutingList::Scene(x) | RoutingList::Voice(x) => x == s,
            RoutingList::Global => r.source_scene == s as i32,
        };
        for k in patch.routings.iter().filter(|r| r.source == 2 && !r.muted && ours(r)) {
            for m in &moves {
                let list = if matches!(k.list, RoutingList::Global) { RoutingList::Global } else { m.list };
                out.push(Routing { target: k.target, depth: k.depth * m.depth * ext / 12.0, list, ..m.clone() });
            }
        }
        for f in 1..=2 {
            let keytrack = patch.params[index(&format!("{l}_filter{f}_keytrack"))].value.f();
            if keytrack == 0.0 {
                continue;
            }
            let cutoff = index(&format!("{l}_filter{f}_cutoff"));
            for m in &moves {
                out.push(Routing { target: cutoff, depth: keytrack * m.depth * ext, ..m.clone() });
            }
        }
    }
    out
}

/// A scene's parameter Surge works out once for the scene (per_voice_processing false): the low
/// cut, the send levels, and the scene LFOs'. A voice's source routed to one goes into the
/// voice's list (SurgePatch's load sorts by isScenelevel) and moves only the voice's own copy,
/// which nothing reads; Trance Pad 2's 40 Hz voice LFO on the low cut chopped ours and not
/// Surge's (the sweep, 5 November 2026).
fn scene_only(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("a_").or_else(|| name.strip_prefix("b_")) else { return false };
    if rest == "lowcut" || rest.starts_with("send_fx_") {
        return true;
    }
    rest.strip_prefix("lfo")
        .and_then(|r| r.split('_').next())
        .and_then(|n| n.parse::<usize>().ok())
        .is_some_and(|n| n >= 6)
}

/// Each voice LFO made whose steps or MSEG segments retrigger the envelopes, its triggers into the
/// scene's amp and filter envelopes, as SurgeVoice retriggers them a block at a time
/// (`retriggerFrom`): from where each is for a voice per key, or a mono voice that restarts from
/// its latest, and from nothing otherwise. Disco!'s steps retrigger its amp envelope each beat,
/// which ours held as one long note (the sweep, 5 November 2026). Surge's scene LFOs retrigger
/// nothing.
fn retriggers(b: &mut Builder) {
    let patch = b.patch;
    for s in 0..2 {
        let Some(made) = b.scenes[s].clone() else { continue };
        let data = &patch.scenes[s];
        let poly = patch.scene(s).param("polymode").value.i() == 0;
        let from_level = if poly { data.poly_repeated_key == 1 } else { data.mono_envelope == 1 };
        for lfo in 0..6 {
            let Some((name, _)) = b.sources.get(&format!("lfo {s} {lfo}")).cloned() else { continue };
            let shape = patch.scene(s).lfo(lfo).param("shape").value.i();
            let lfo_data = &patch.scenes[s].lfos[lfo];
            let (feg, aeg) = if shape == crate::patch::LT_STEPSEQ {
                let m = lfo_data.steps.trigmask;
                (m & 0xffff != 0 || m >> 16 & 0xffff != 0, m & 0xffff != 0 || m >> 32 & 0xffff != 0)
            } else if shape == crate::patch::LT_MSEG {
                let segs = &lfo_data.mseg.segments;
                (segs.iter().any(|g| g.retrigger_feg), segs.iter().any(|g| g.retrigger_aeg))
            } else {
                (false, false)
            };
            for (wanted, which, output) in [(aeg, 0, "amp EG trigger"), (feg, 1, "filter EG trigger")] {
                if !wanted {
                    continue;
                }
                let env = made.name(if which == 0 { "Amp EG" } else { "Filter EG" });
                if !b.taken(&env) {
                    // An envelope nothing hears needs no retriggering.
                    continue;
                }
                b.connect(&name, output, &env, "retrigger");
                b.setting(&env, "retrigger from", if from_level { "where it is" } else { "nothing" });
            }
        }
    }
}

/// The routings onto one cubed input (a level), and Surge's value it rests at.
struct Cubed {
    key: (String, String),
    rest: f64,
    ins: Vec<(Source, f64)>,
}

/// Surge sums every routing onto a level before it cubes it, so one function per cubed input
/// takes them all: its x, 0 to 1, spans Surge's level from the lowest the routings together reach
/// to the highest, rests where Surge's does, and each routing adds to it as it adds to Surge's;
/// what it gives out, the level cubed less the rest's cube, is added to the input, which rests at
/// the rest's cube. One routing's own curve, made as a ratio, was exact alone but multiplied
/// with another's where Surge adds them (Journey To The Center Of The Surge, a macro and an LFO
/// on one oscillator's level, the sweep of 5 November 2026).
fn cubed(b: &mut Builder, c: Cubed) {
    let (module, input) = c.key;
    let swing = |(s, d): &(Source, f64)| (d * s.surge_lo, d * s.surge_hi);
    let lo = c.rest + c.ins.iter().map(|i| swing(i).0.min(swing(i).1)).sum::<f64>();
    let hi = c.rest + c.ins.iter().map(|i| swing(i).0.max(swing(i).1)).sum::<f64>();
    let span = hi - lo;
    if !(span > 1e-12) || !span.is_finite() {
        return;
    }
    let labels: Vec<&str> = c.ins.iter().map(|(s, _)| s.label.as_str()).collect();
    let name = b.fresh(&format!("{} to {module} {input}", labels.join(" and ")));
    let f = b.fresh(&format!("{name} curve"));
    let rest3 = Conv::Cube.natural(c.rest);
    // Never below nothing, it needs no holding there; resting at nothing, nothing taken off.
    let inner = line(lo, span);
    let cube = match (lo >= 0.0 && hi >= 0.0, inner.contains(' ')) {
        (true, false) => format!("{inner} ^ 3"),
        (true, true) => format!("({inner}) ^ 3"),
        (false, _) => format!("max({inner}, 0) ^ 3"),
    };
    let formula = if rest3 == 0.0 { cube } else { format!("{cube} - {}", figures(rest3)) };
    let flow = flow_of(b, &module, &c.ins[0].0.module);
    b.function(&f, &formula, flow.as_deref());
    b.set(&f, "x", (c.rest - lo) / span);
    for (s, d) in &c.ins {
        let into = b.fresh(&format!("{} to {name} in", s.label));
        b.modulate(&s.module, &s.output, &f, "x", d * s.surge_lo / span, d * s.surge_hi / span, &into);
        b.step(Step::Combines { modulation: into, multiplies: false });
    }
    let (f0, f1) = (Conv::Cube.natural(lo) - rest3, Conv::Cube.natural(hi) - rest3);
    b.modulate(&f, "out", &module, &input, f0, f1, &name);
    b.step(Step::Combines { modulation: name, multiplies: false });
}

/// Surge's value at rest where the conversion bends.
fn conv_rest(_conv: Conv, v: f64) -> f64 {
    v
}

/// The flow a function between a source and a target goes in: the scene's of whichever is a
/// scene's.
fn flow_of(b: &Builder, target: &str, source: &str) -> Option<String> {
    for made in b.scenes.iter().flatten() {
        let prefix = format!("{} ", made.letter);
        if target.starts_with(&prefix) || source.starts_with(&prefix) || source == made.note {
            return made.flow.clone();
        }
    }
    None
}

/// The scene a routing's source belongs to.
fn scene_of(r: &Routing) -> usize {
    match r.list {
        RoutingList::Scene(s) | RoutingList::Voice(s) => s,
        RoutingList::Global => r.source_scene.clamp(0, 1) as usize,
    }
}

/// The source of a routing, made where it is not yet.
fn source(b: &mut Builder, r: &Routing) -> Option<Source> {
    let s = scene_of(r);
    // A source of a scene not played stands in from the scene that is, as its own would not sound.
    let s = if b.scenes[s].is_some() { s } else { 1 - s };
    let made: Option<SceneMade> = b.scenes[s].clone();
    let patch = b.patch;
    let core = |output: &str, lo: f64, hi: f64, label: &str| Some(Source::plain("note", output, lo, hi, label));
    match r.source {
        1 => made.map(|m| Source::plain(&m.note, "velocity", 0.0, 1.0, &format!("{} velocity", m.letter))),
        2 => {
            let m = made?;
            let sv = patch.scene(s);
            let sp = sv.param("pitch");
            let shift = sp.value.f() as f64 * if sp.extend_range { 12.0 } else { 1.0 }
                + 12.0 * sv.param("octave").value.i() as f64;
            let root = sv.param("ktrkroot").value.i() as f64;
            let at = |p: f64| (p + 69.0 + shift - root) / 12.0;
            Some(Source {
                module: m.note.clone(),
                output: "pitch".into(),
                lo: -69.0,
                hi: 58.0,
                surge_lo: at(-69.0),
                surge_hi: at(58.0),
                label: format!("{} keytrack", m.letter),
            })
        }
        3 => made.map(|m| Source::plain(&m.note, "pressure", 0.0, 1.0, &format!("{} poly aftertouch", m.letter))),
        4 => core("aftertouch", 0.0, 1.0, "Aftertouch"),
        5 => core("pitch bend", -1.0, 1.0, "Pitch bend"),
        // One scene alone has the patch's note per voice, so what is for all voices is a controller.
        6 if b.alone => Some(controller(b, 1, "Mod wheel")),
        6 => core("mod wheel", 0.0, 1.0, "Mod wheel"),
        7..=14 => {
            let m = (r.source - 7) as usize;
            let key = format!("macro {m}");
            let bipolar = patch.macros[m].bipolar;
            let name = match b.sources.get(&key) {
                Some((name, _)) => name.clone(),
                None => {
                    let label = patch.macros[m].label.trim();
                    let stem =
                        if label.is_empty() || label == "-" { format!("Macro {}", m + 1) } else { label.to_string() };
                    let name = b.fresh(&stem);
                    b.add("macro", &name, None);
                    b.setting(&name, "macro", &(m + 1).to_string());
                    b.setting(&name, "range", if bipolar { "-1 to 1" } else { "0 to 1" });
                    b.sources.insert(key, (name.clone(), "value".into()));
                    name
                }
            };
            let lo = if bipolar { -1.0 } else { 0.0 };
            Some(Source::plain(&name, "value", lo, 1.0, &name))
        }
        15 | 16 => {
            let m = made?;
            let which = (r.source - 15) as usize;
            let name = m.name(if which == 0 { "Amp EG" } else { "Filter EG" });
            b.envelope(s, &m, which, &name);
            Some(Source::plain(&name, "level", 0.0, 1.0, &name))
        }
        17..=28 => {
            let m = made?;
            let lfo = (r.source - 17) as usize;
            let name = super::lfo_source(b, s, &m, lfo)?;
            let unipolar = patch.scene(s).lfo(lfo).param("unipolar").value.b();
            let (output, lo) = match r.source_index {
                2 => ("envelope", 0.0),
                1 => ("raw wave", if unipolar { 0.0 } else { -1.0 }),
                _ => ("LFO", if unipolar { 0.0 } else { -1.0 }),
            };
            Some(Source::plain(&name, output, lo, 1.0, &name))
        }
        29 => Some(controller(b, 74, "Timbre")),
        31 | 32 => {
            let m = made?;
            let (surge_lo, label) = if r.source == 31 { (-1.0, "random") } else { (0.0, "random unipolar") };
            Some(Source {
                module: m.note.clone(),
                output: "random".into(),
                lo: -1.0,
                hi: 1.0,
                surge_lo,
                surge_hi: 1.0,
                label: format!("{} {label}", m.letter),
            })
        }
        33 | 34 => {
            let m = made?;
            let key = format!("alternate {s}");
            let name = match b.sources.get(&key) {
                Some((name, _)) => name.clone(),
                None => {
                    let name = m.name("Alternate");
                    b.add("alternator", &name, m.within());
                    b.sources.insert(key, (name.clone(), "step".into()));
                    name
                }
            };
            let surge_lo = if r.source == 33 { -1.0 } else { 0.0 };
            Some(Source {
                module: name.clone(),
                output: "step".into(),
                lo: 0.0,
                hi: 1.0,
                surge_lo,
                surge_hi: 1.0,
                label: name,
            })
        }
        35 => Some(controller(b, 2, "Breath")),
        36 => Some(controller(b, 11, "Expression")),
        37 if b.alone => Some(controller(b, 64, "Sustain")),
        37 => core("pedal", 0.0, 1.0, "Sustain"),
        _ => None,
    }
}

/// A MIDI controller module, once for each controller.
fn controller(b: &mut Builder, cc: u32, label: &str) -> Source {
    let key = format!("cc {cc}");
    let name = match b.sources.get(&key) {
        Some((name, _)) => name.clone(),
        None => {
            let name = b.fresh(label);
            b.add("midi controller", &name, None);
            b.setting(&name, "controller", &super::option("midi controller", &[], "controller", cc as usize));
            b.sources.insert(key, (name.clone(), "value".into()));
            name
        }
    };
    Source::plain(&name, "value", 0.0, 1.0, &name)
}

#[allow(dead_code)]
fn _index(name: &str) -> usize {
    index(name)
}

/// The least and most a bending routing's function gives.
const LEAST: f64 = 1e-9;
const MOST: f64 = 1e9;
