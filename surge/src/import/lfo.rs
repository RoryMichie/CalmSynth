//! Surge's LFOs, each as the SXT LFO, made the first time a routing asks for one: a voice LFO
//! (LFO 1 to 6) per voice within its scene's flow, a scene LFO (S-LFO 1 to 6) global within it.
//! Its shape, deform, trigger mode, envelope, step sequence, and MSEG are Surge's, mapped as
//! engine/src/modules/surge/lfo.rs's header says.

use super::{Builder, Conv, SceneMade, option};

/// The SXT LFO's MSEG segment types by Surge's number (MSEGStorage's segment::Type), as the
/// module names them.
fn segment_type(kind: i32) -> &'static str {
    match kind {
        1 => "linear",
        2 => "bezier",
        3 => "S-curve",
        4 => "sine",
        5 => "stairs",
        6 => "brownian",
        7 => "square",
        8 => "triangle",
        9 => "hold",
        10 => "sawtooth",
        12 => "bump",
        13 => "smooth stairs",
        14 => "ratchet 1",
        15 => "ratchet 2",
        16 => "ratchet 3",
        17 => "ratchet 4",
        18 => "ratchet 5",
        19 => "ratchet 6",
        20 => "ratchet 7",
        21 => "ratchet 8",
        _ => "hold",
    }
}

/// Seconds from Surge's log2 seconds, its least (-8) being none.
fn seconds(v: f64) -> f64 {
    if v <= -8.0 { 0.0 } else { v.exp2() }
}

pub(super) fn make(b: &mut Builder, s: usize, made: &SceneMade, lfo: usize) -> Option<String> {
    let key = format!("lfo {s} {lfo}");
    if let Some((name, _)) = b.sources.get(&key) {
        return Some(name.clone());
    }
    let patch = b.patch;
    let lv = patch.scene(s).lfo(lfo);
    let scene_lfo = lfo >= 6;
    let name = made.name(&if scene_lfo { format!("S-LFO {}", lfo - 5) } else { format!("LFO {}", lfo + 1) });
    let l = made.letter.to_ascii_lowercase();
    let n = |p: &str| format!("{l}_lfo{lfo}_{p}");
    b.add("sxt lfo", &name, Some(&made.flow));
    b.sources.insert(key, (name.clone(), "LFO".into()));
    if scene_lfo {
        b.setting(&name, "scene LFO", "on");
        let every = lv.param("trigmode").deform_type == 1;
        b.setting(&name, "scene retrigger", if every { "every note" } else { "first note" });
    }
    let shape = lv.param("shape").value.i().clamp(0, 9) as usize;
    b.setting(&name, "shape", &option("sxt lfo", &[], "shape", shape));
    let deform = lv.param("deform").deform_type.clamp(0, 2) as usize;
    b.setting(&name, "deform type", &option("sxt lfo", &[], "deform type", deform));
    let trig = lv.param("trigmode").value.i().clamp(0, 2) as usize;
    b.setting(&name, "trigger mode", &option("sxt lfo", &[], "trigger mode", trig));
    b.setting(&name, "unipolar", if lv.param("unipolar").value.b() { "on" } else { "off" });
    let rate = lv.param("rate");
    b.setting(&name, "rate off", if rate.deactivated { "on" } else { "off" });
    b.target(&n("rate"), &name, "rate", Conv::Exp2(1.0));
    let synced: Vec<&str> =
        ["rate", "delay", "attack", "hold", "decay", "release"].into_iter().filter(|p| lv.param(p).temposync).collect();
    if !synced.is_empty() {
        b.setting(&name, "tempo sync", "on");
        if synced.len() < 6 && synced.contains(&"rate") != synced.iter().any(|p| *p != "rate") {
            b.say(format!("{name}: tempo sync on {} in Surge, made for the whole LFO.", synced.join(", ")));
        }
    }
    let stepped = shape == crate::patch::LT_STEPSEQ as usize;
    let phase = lv.param("phase");
    if stepped {
        let (scale, offset) = if phase.extend_range { (2.0, -1.0) } else { (1.0, 0.0) };
        b.target(&n("phase"), &name, "shuffle", Conv::Line(scale, offset));
    } else {
        b.target(&n("phase"), &name, "phase", Conv::Line(1.0, 0.0));
    }
    b.target(&n("magnitude"), &name, "amplitude", Conv::Line(1.0, 0.0));
    b.target(&n("deform"), &name, "deform", Conv::Line(1.0, 0.0));
    let delay = lv.param("delay");
    b.setting(&name, "envelope", if delay.deactivated { "off" } else { "on" });
    for stage in ["delay", "attack", "hold", "decay"] {
        let v = lv.param(stage).value.f() as f64;
        b.set(&name, stage, seconds(v));
        b.mark(&n(stage), &name, stage, Conv::Exp2(1.0), 0.0);
    }
    b.target(&n("sustain"), &name, "sustain", Conv::Line(1.0, 0.0));
    let release = lv.param("release").value.f() as f64;
    if release >= 5.0 {
        b.setting(&name, "envelope releases", "off");
    } else {
        b.set(&name, "release", seconds(release));
        b.mark(&n("release"), &name, "release", Conv::Exp2(1.0), 0.0);
    }
    let data = &patch.scenes[s].lfos[lfo];
    if stepped {
        let steps = &data.steps;
        for (k, v) in steps.steps.iter().enumerate() {
            b.set(&name, &format!("step {}", k + 1), *v as f64);
        }
        b.setting(&name, "step loop start", &(steps.loop_start.clamp(0, 15) + 1).to_string());
        b.setting(&name, "step loop end", &(steps.loop_end.clamp(0, 15) + 1).to_string());
        let mut triggers = false;
        for k in 0..16 {
            let both = steps.trigmask >> k & 1 != 0;
            let feg = steps.trigmask >> (16 + k) & 1 != 0;
            let aeg = steps.trigmask >> (32 + k) & 1 != 0;
            let chosen = if both || (feg && aeg) { 3 } else if aeg { 2 } else if feg { 1 } else { 0 };
            if chosen != 0 {
                triggers = true;
                b.setting(&name, &format!("step {} trigger", k + 1), &option("sxt lfo", &[], "step 1 trigger", chosen));
            }
        }
        if triggers {
            b.say(format!("{name}: its steps' envelope triggers are made, but nothing retriggers the envelopes by them yet."));
        }
    }
    if shape == crate::patch::LT_MSEG as usize {
        mseg(b, &name, &data.mseg);
    }
    if shape == crate::patch::LT_FORMULA as usize {
        b.say(format!("{name}: a Formula (Lua) LFO, which the SXT LFO plays silent; its routings do nothing."));
    }
    Some(name)
}

fn mseg(b: &mut Builder, name: &str, m: &crate::patch::Mseg) {
    let count = m.segments.len().max(1);
    b.setting(name, "segments", &count.to_string());
    b.setting(name, "MSEG edit mode", if m.edit_mode == 1 { "LFO" } else { "envelope" });
    let loop_mode = (m.loop_mode.clamp(1, 3) - 1) as usize;
    b.setting(name, "MSEG loop mode", &option("sxt lfo", &[], "MSEG loop mode", loop_mode));
    b.setting(name, "MSEG endpoint", if m.endpoint_mode == 1 { "locked" } else { "free" });
    for (k, seg) in m.segments.iter().enumerate() {
        let part = |p: &str| format!("segment {} {p}", k + 1);
        if seg.kind == 11 {
            b.say(format!("{name}: segment {} is Surge's retired Spike, made a hold.", k + 1));
        }
        b.setting(name, &part("type"), segment_type(seg.kind));
        let deform = if !seg.use_deform { "off" } else if seg.invert_deform { "inverted" } else { "on" };
        b.setting(name, &part("deform"), deform);
        let retrigger = match (seg.retrigger_feg, seg.retrigger_aeg) {
            (false, false) => 0,
            (true, false) => 1,
            (false, true) => 2,
            (true, true) => 3,
        };
        if retrigger != 0 {
            b.setting(name, &part("retrigger"), &option("sxt lfo", &[], "segment 1 retrigger", retrigger));
        }
        b.set(name, &part("level"), seg.v0 as f64);
        b.set(name, &part("duration"), seg.duration as f64);
        b.set(name, &part("control"), seg.cpv as f64);
        b.set(name, &part("control time"), seg.cpduration as f64);
    }
    if let Some(last) = m.segments.last() {
        b.set(name, "end level", last.nv1 as f64);
    }
    let unset = crate::patch::LOOP_UNSET;
    let start = if m.loop_start == unset { 1 } else { m.loop_start + 1 };
    let end = if m.loop_end == unset { count as i32 + 1 } else { m.loop_end + 2 };
    b.setting(name, "MSEG loop start point", &start.clamp(1, count as i32 + 1).to_string());
    b.setting(name, "MSEG loop end point", &end.clamp(1, count as i32 + 1).to_string());
}
