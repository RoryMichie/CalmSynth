//! Hosts Surge XT over CLAP to measure it. Commands:
//!
//! * `render <preset.fxp> <out.wav> [key velocity held tail]`: loads the preset and plays one
//!   note through it, key 60 at velocity 100 (of 127), held 2 seconds with a 2-second tail, to a
//!   32-bit float stereo WAV at 48 kHz. It takes `--set` and `--state` as `render-init` does, after the preset is
//!   loaded, so that a preset can be taken apart.
//! * `render-init <out.wav> [key velocity held tail] [--set "<name>=<value>" ...]`: the same from
//!   the patch Surge starts with, Init Saw, with any parameters set first, each by its exact CLAP
//!   name: to a value as Surge shows it ("A Osc 1 Type=Wavetable", "A Filter 1 Cutoff=440 Hz"),
//!   which Surge reads, or with a leading colon to a value from 0 to 1 as CLAP has every Surge
//!   parameter ("A Osc 1 Shape=:0.75"). What each was set to is said as Surge shows it. With
//!   `--state <out.bin>`, Surge's state after the sets is written too, for a preset to be made of.
//! * `params <out.tsv>`: every CLAP parameter's id, name, module, min, max, and default as the
//!   plugin gives them (0, 1, and 0 for all of Surge's), and its value in the patch Surge starts
//!   with, as a number and as Surge shows it.
//! * `state <out.bin> [preset.fxp]`: Surge's state, as the state extension saves it, of the patch
//!   it starts with or of a preset loaded.
//! * `resave <preset.fxp> <out.xml>`: the patch XML of the state Surge saves after loading a
//!   preset, a bare chunk, or bare XML: the patch as Surge holds it, at the current revision.
//! * `read <preset.fxp>`: what the patch module reads in a preset opened as a preset, without
//!   Surge.
//! * `check <folder> [--jobs n] [--log file]`: reads every preset under the folder with the patch
//!   module and loads it into Surge, and says where the two disagree, by count with the first
//!   preset of each (compare says what is compared). It runs as n copies of itself (4 unless
//!   said, 8 at most), each with its own Surge and its share (`--shard i/n`, `--from k`), as a
//!   plugin is not to be called from several threads; a copy Surge crashes is started again at
//!   the preset, and after it if it crashes there twice. The log has every disagreement.
//! * `defaults <out.tsv>`: what Surge holds of each parameter a patch does not name, for
//!   surge/src/patch/defaults.tsv.
//! * `ranges <out.tsv>`: each effect parameter's value type and range as Surge's loadFx holds it,
//!   and each oscillator parameter's value type, for surge/src/patch/ranges.tsv.
//!
//! A preset is loaded as its chunk, read as a preset opened from a file is (`as_preset`: no
//! modwheel, no FX bypass, and below revision 17 the global volume at 0 dB, as the import takes
//! it), and checked by the state
//! Surge saves after: the preset's name
//! and scene A oscillator 1's type must come back. The patch Surge starts with is Init Saw from
//! its own data folder; 1.3.0 left its volume at 0 dB, where the preset has -2.03 dB, and the
//! 1.4.0 nightly starts with the preset exactly. The note begins 2,048 samples after loading or
//! the last parameter set, on a 32-sample block of Surge's, and at the first sample of the file.
//!
//! `--plugin <Surge XT.clap>`, anywhere among the arguments, or SURGE_CLAP, names another
//! Surge XT than the installed one, such as a portable nightly (which finds its SurgeXTData
//! beside it); the version its descriptor gives is said first. No command writes over a preset:
//! an output named .fxp, or a file already there that is one, is refused.

use calmsynth_surge::clap::{ParamInfo, Plugin, SURGE_XT};
use calmsynth_surge::patch::{self, Patch, Value};
use calmsynth_surge::{chunk_xml, fxp_chunk};
use std::collections::BTreeMap;
use std::fmt::Write as _;

const RATE: f64 = 48000.0;
const BLOCK: usize = 256;

/// The path to write an output to, refused where it is or would be a preset.
fn output(path: &str) -> &str {
    let named = std::path::Path::new(path).extension().is_some_and(|e| e.eq_ignore_ascii_case("fxp"));
    let held = std::fs::read(path).is_ok_and(|b| b.starts_with(b"CcnK"));
    if named || held {
        eprintln!("{path} is a preset; surge-host writes over no preset.");
        std::process::exit(2);
    }
    path
}

fn fail(message: String) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}

/// An attribute of the first element of a name in a patch's XML: `value` of `a_osc1_type`.
fn xml_attribute<'a>(xml: &'a str, element: &str, attribute: &str) -> Option<&'a str> {
    let start = xml.find(&format!("<{element} "))?;
    let tag = &xml[start..start + xml[start..].find('>')?];
    let at = tag.find(&format!(" {attribute}=\""))? + attribute.len() + 3;
    Some(&tag[at..at + tag[at..].find('"')?])
}

/// The note arguments, key velocity held tail, from those given, the rest defaulted.
fn note(args: &[String]) -> (u8, u8, f64, f64) {
    let arg = |i: usize, default: f64| {
        args.get(i).map_or(default, |s| s.parse().unwrap_or_else(|_| fail(format!("not a number: {s}"))))
    };
    (arg(0, 60.0) as u8, arg(1, 100.0) as u8, arg(2, 2.0), arg(3, 2.0))
}

/// Plays the note and writes it.
fn play(plugin: &mut Plugin, path: &str, (key, velocity, held, tail): (u8, u8, f64, f64)) {
    // What was loaded or set is taken in the blocks before the note: a patch from the state is
    // only read part way through a block, and its oscillators started after one.
    plugin.idle(BLOCK * 8);
    let held = (held * RATE) as usize;
    let length = held + (tail * RATE) as usize;
    let [l, r] = plugin.render(&[(0, key, velocity, held)], length);
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: RATE as u32,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut w = hound::WavWriter::create(output(path), spec).unwrap_or_else(|e| fail(format!("{path}: {e}")));
    for (a, b) in l.iter().zip(&r) {
        w.write_sample(*a).unwrap();
        w.write_sample(*b).unwrap();
    }
    w.finalize().unwrap();
    let peak = l.iter().chain(&r).fold(0.0f32, |m, s| m.max(s.abs()));
    eprintln!("wrote {path}: {length} samples, peak {peak:.4}");
}

/// Loads a preset, and checks that Surge took it: the state it saves after holds the preset's
/// name and scene A oscillator 1's type, and that type's parameter reads back the same.
/// A preset's chunk as Surge reads a preset opened from a file, not a state: its load_xml with
/// is_preset passes over the modwheel, and takes out fx_bypass and, below revision 17, the
/// global volume, each keeping what Surge held. The CLAP state load reads a state, so the first
/// two are blanked to spaces of their length and the volume made 0 dB (see below), the chunk's
/// sizes unchanged; the import reads every preset
/// as a preset, and a render of the state had Voice Soprano 2's modwheel at 0.33 where ours was
/// at 0 (the sweep, 5 November 2026).
fn as_preset(chunk: &[u8]) -> Vec<u8> {
    let mut out = chunk.to_vec();
    let Some(xml) = chunk_xml(chunk) else { return out };
    let revision: u32 = xml_attribute(xml, "patch", "revision").and_then(|r| r.parse().ok()).unwrap_or(0);
    // Below revision 17 the volume goes and Surge keeps what it held, which for a fresh Surge is
    // its Init Saw's -2.03 dB; the import takes 0 dB, a player's last patch not being known, so
    // the volume is made 0 dB here rather than taken out, its value's digits rewritten in place.
    if revision < 17
        && let Some(start) = xml.find("<volume ")
        && let Some(v) = xml[start..].find(" value=\"").map(|i| start + i + 8)
        && let Some(len) = xml[v..].find('"')
    {
        let zero = format!("{:0<width$}", "0.", width = len.max(2));
        out[32 + v..32 + v + len].copy_from_slice(&zero.as_bytes()[..len]);
    }
    for tag in ["modwheel", "fx_bypass"] {
        let Some(start) = xml.find(&format!("<{tag} ")).or_else(|| xml.find(&format!("<{tag}>"))) else { continue };
        let Some(close) = xml[start..].find('>').map(|i| start + i) else { continue };
        let end = if xml[..close].ends_with('/') {
            close + 1
        } else {
            match xml[close..].find(&format!("</{tag}>")) {
                Some(i) => close + i + tag.len() + 3,
                None => continue,
            }
        };
        out[32 + start..32 + end].fill(b' ');
    }
    out
}

fn load_preset(plugin: &mut Plugin, params: &[ParamInfo], path: &str) {
    let file = std::fs::read(path).unwrap_or_else(|e| fail(format!("{path}: {e}")));
    let chunk = fxp_chunk(&file).unwrap_or_else(|| fail(format!("{path} is no Surge preset")));
    let chunk = &as_preset(chunk)[..];
    if !plugin.load_state(chunk) {
        fail(format!("Surge refused the state of {path}"));
    }
    plugin.idle(BLOCK * 2);
    let want = chunk_xml(chunk).unwrap_or_else(|| fail(format!("{path} holds no patch XML")));
    let saved = plugin.save_state().unwrap_or_else(|| fail("Surge saved no state".into()));
    let got = chunk_xml(&saved).unwrap_or_else(|| fail("Surge's state holds no patch XML".into()));
    for (element, attribute) in [("meta", "name"), ("a_osc1_type", "value")] {
        let (w, g) = (xml_attribute(want, element, attribute), xml_attribute(got, element, attribute));
        if w != g {
            fail(format!("{path} did not load: its {element} {attribute} is {w:?}, Surge's {g:?}"));
        }
    }
    let ty = params.iter().find(|p| p.name == "A Osc 1 Type");
    let shown = ty.and_then(|p| plugin.get(p.id).and_then(|v| plugin.display(p.id, v)));
    eprintln!(
        "loaded {:?}; scene A osc 1 type {} ({})",
        xml_attribute(got, "meta", "name").unwrap_or(""),
        xml_attribute(got, "a_osc1_type", "value").unwrap_or("?"),
        shown.unwrap_or_default()
    );
}

/// The value to set a parameter to for a text: Surge's own reading of it, as it would read it
/// typed into its value box ("Wavetable", "440 Hz", "440", "50 %", "3 voices"; a time in
/// seconds), or with a leading ":" a value from 0 to 1 as the parameter stands in CLAP.
/// Surge reads a number past the parameter's range as 0 rather than refusing it (an osc pitch of
/// 12 against its 7 semitones), so a text that begins with a number and comes out at an end of the
/// range, shown as another number, is refused.
fn set_value(plugin: &Plugin, p: &ParamInfo, text: &str) -> f64 {
    let value = match text.strip_prefix(':') {
        Some(n) => n.trim().parse().unwrap_or_else(|_| fail(format!("{}: {n:?} is no number", p.name))),
        None => {
            plugin.parse(p.id, text).unwrap_or_else(|| fail(format!("Surge reads no value of {} in {text:?}", p.name)))
        }
    };
    if !(p.min..=p.max).contains(&value) {
        fail(format!("{} runs {} to {}, not {value}", p.name, p.min, p.max));
    }
    let shown = plugin.display(p.id, value).unwrap_or_default();
    let number = |s: &str| {
        let end = s.find(|c: char| !(c.is_ascii_digit() || "+-.".contains(c))).unwrap_or(s.len());
        s[..end].parse::<f64>().ok()
    };
    if !text.starts_with(':')
        && (value == p.min || value == p.max)
        && let (Some(a), Some(b)) = (number(text), number(&shown))
        && (a - b).abs() > 1e-6 * a.abs().max(1.0)
    {
        fail(format!("Surge reads {} {text:?} as {shown:?}: out of its range?", p.name));
    }
    eprintln!("{}: {text:?} is {value}, shown {shown:?}", p.name);
    value
}

/// A value as the patch module reads it, briefly.
fn shown(v: Value) -> String {
    match v {
        Value::Int(i) => i.to_string(),
        Value::Float(f) => format!("{f}"),
    }
}

/// What the patch module reads in a preset, as Surge would hold it opened as a preset.
fn read(path: &str) {
    let file = std::fs::read(path).unwrap_or_else(|e| fail(format!("{path}: {e}")));
    let p = Patch::read(&file, true).unwrap_or_else(|e| fail(format!("{path}: {e}")));
    println!("{:?} in {:?} by {:?}, revision {}", p.name, p.category, p.author, p.revision);
    if !p.comment.is_empty() {
        println!("comment: {}", p.comment);
    }
    let specs = patch::specs();
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for (spec, q) in specs.iter().zip(&p.params) {
        if !q.streamed {
            continue;
        }
        // Effects' parameters only for a slot in use.
        if let Some(rest) = spec.name.strip_prefix("fx")
            && let Some((slot, _)) = rest.split_once('_')
            && let Ok(slot) = slot.parse::<usize>()
            && p.fx(slot - 1).kind() == 0
        {
            continue;
        }
        let mut s = format!("{} {}", spec.name, shown(q.value));
        for (flag, name) in
            [(q.temposync, "temposync"), (q.extend_range && spec.can_extend, "extended"), (q.absolute, "absolute")]
        {
            if flag {
                let _ = write!(s, " {name}");
            }
        }
        if spec.can_deactivate && q.deactivated {
            s.push_str(" deactivated");
        }
        if q.deform_type != 0 {
            let _ = write!(s, " deform {}", q.deform_type);
        }
        // Grouped by oscillator, filter, envelope, LFO, effect, or the rest of a scene's or the
        // whole's.
        let parts: Vec<&str> = spec.name.split('_').collect();
        let grouped = |s: &str| ["osc", "filter", "env", "lfo"].iter().any(|g| s.starts_with(g) && s.len() > g.len());
        let group = if spec.scene > 0 && grouped(parts[1]) {
            format!("{}_{}", parts[0], parts[1])
        } else if spec.scene > 0 || (parts[0].starts_with("fx") && parts[0].len() > 2) {
            parts[0].to_string()
        } else {
            "global".to_string()
        };
        match groups.last_mut() {
            Some((g, list)) if *g == group => list.push(s),
            _ => groups.push((group, vec![s])),
        }
    }
    for (_, list) in &groups {
        println!("{}", list.join(", "));
    }
    for r in &p.routings {
        println!(
            "route {} -> {}: depth {}{}{}{}",
            r.source_name(),
            specs[r.target].name,
            r.depth,
            if r.source_index != 0 { format!(", output {}", r.source_index) } else { String::new() },
            if specs[r.target].scene == 0 { format!(", from scene {}", r.source_scene) } else { String::new() },
            if r.muted { ", muted" } else { "" }
        );
    }
    for (i, m) in p.macros.iter().enumerate() {
        println!("macro {} {:?}: {}{}", i + 1, m.label, m.value, if m.bipolar { " bipolar" } else { "" });
    }
    for sc in 0..2 {
        let view = p.scene(sc);
        let data = view.data();
        for (o, osc) in data.oscs.iter().enumerate() {
            if let Some(wt) = &osc.wavetable {
                println!(
                    "scene {} osc {}: wavetable {:?}, {} frames of {} samples, flags {}",
                    sc + 1,
                    o + 1,
                    osc.wavetable_name,
                    wt.n_tables,
                    wt.n_samples,
                    wt.flags
                );
            }
            if !osc.extra.is_empty() {
                println!("scene {} osc {} extra: {:?}", sc + 1, o + 1, osc.extra);
            }
        }
        for (l, lfo) in data.lfos.iter().enumerate() {
            match view.lfo(l).param("shape").value.i() {
                patch::LT_STEPSEQ => println!(
                    "scene {} lfo {} steps {:?}, loop {} to {}, trigmask {:#x}",
                    sc + 1,
                    l + 1,
                    lfo.steps.steps,
                    lfo.steps.loop_start,
                    lfo.steps.loop_end,
                    lfo.steps.trigmask
                ),
                patch::LT_MSEG => println!(
                    "scene {} lfo {} MSEG of {} segments, edit mode {}, loop mode {}, loop {} to {}",
                    sc + 1,
                    l + 1,
                    lfo.mseg.segments.len(),
                    lfo.mseg.edit_mode,
                    lfo.mseg.loop_mode,
                    lfo.mseg.loop_start,
                    lfo.mseg.loop_end
                ),
                patch::LT_FORMULA => println!("scene {} lfo {} formula:\n{}", sc + 1, l + 1, lfo.formula.text),
                _ => {}
            }
        }
    }
    if let Some(t) = &p.tuning {
        println!("tuning:\n{}\n{}", t.scale, t.mapping);
    }
    if !p.arbitrary_block.is_empty() {
        println!("{} bytes of effect data", p.arbitrary_block.len());
    }
}

/// Every .fxp under a folder, in a fixed order.
fn presets(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            presets(&p, out);
        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("fxp")) {
            out.push(p);
        }
    }
}

/// Starts the copies, each checking its share, and gathers what they say. A copy that falls over
/// (Surge crashing on a preset) is noted against the preset it was on and started again after it.
fn check_in_parallel(args: &[String], plugin: &str) {
    use std::io::{BufRead, Write as _};
    let value = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].clone());
    let jobs: usize = value("--jobs").map(|j| j.parse().unwrap()).unwrap_or(4).clamp(1, 8);
    let me = std::env::current_exe().unwrap();
    let (send, receive) = std::sync::mpsc::channel::<(usize, Option<String>)>();
    let spawn = |i: usize, from: usize| {
        let mut child = std::process::Command::new(&me)
            .args([
                "--plugin",
                plugin,
                "check",
                &args[1],
                "--shard",
                &format!("{i}/{jobs}"),
                "--from",
                &from.to_string(),
            ])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let out = child.stdout.take().unwrap();
        let send = send.clone();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                send.send((i, Some(line))).unwrap();
            }
            let status = child.wait().unwrap();
            send.send((i, Some(if status.success() { "exited".into() } else { format!("failed\t{status}") }))).unwrap();
        });
    };
    for i in 0..jobs {
        spawn(i, 0);
    }
    let mut running = jobs;
    let mut log = value("--log").map(|f| std::io::BufWriter::new(std::fs::File::create(output(&f)).unwrap()));
    let mut wrong: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let mut last = vec![(String::new(), 0usize); jobs];
    let (mut read, mut clean) = (0, 0);
    let mut dirty = vec![false; jobs];
    let mut crashes = Vec::new();
    let mut retried = std::collections::HashSet::new();
    let tally = |key: &str, detail: &str, preset: &str, wrong: &mut BTreeMap<String, (usize, String)>| {
        let e = wrong.entry(key.to_string()).or_insert((0, format!("{preset}: {detail}")));
        e.0 += 1;
    };
    while running > 0 {
        let Ok((i, Some(line))) = receive.recv() else { break };
        let parts: Vec<&str> = line.split('\t').collect();
        if let Some(log) = log.as_mut()
            && parts[0] == "wrong"
        {
            writeln!(log, "{line}\t{}", last[i].0).unwrap();
        }
        match parts[0] {
            "preset" | "done" => {
                if !last[i].0.is_empty() && !dirty[i] {
                    clean += 1;
                }
                last[i].0.clear();
                if parts[0] == "preset" {
                    read += 1;
                    last[i] = (parts[1].to_string(), parts[2].parse().unwrap());
                    dirty[i] = false;
                }
            }
            "wrong" => {
                dirty[i] = true;
                tally(parts[1], parts.get(2).unwrap_or(&""), &last[i].0, &mut wrong);
            }
            "failed" => {
                if last[i].0.is_empty() {
                    crashes.push(format!("copy {i} {} before any preset", parts[1]));
                    running -= 1;
                } else {
                    // Tried once more in a new Surge, as Surge has crashed on a preset it then
                    // loads; a second crash is noted and the preset passed over.
                    read -= 1;
                    let again = !retried.contains(&last[i].0);
                    crashes.push(format!(
                        "Surge crashed ({}) on {}{}",
                        parts[1],
                        last[i].0,
                        if again { ", tried again" } else { "" }
                    ));
                    let from = if again {
                        retried.insert(last[i].0.clone());
                        last[i].1
                    } else {
                        read += 1;
                        tally("Surge crashed", parts[1], &last[i].0, &mut wrong);
                        if let Some(log) = log.as_mut() {
                            writeln!(log, "wrong\tSurge crashed\t{}\t{}", parts[1], last[i].0).unwrap();
                        }
                        last[i].1 + 1
                    };
                    last[i].0.clear();
                    spawn(i, from);
                }
            }
            "exited" => running -= 1,
            _ => {}
        }
    }
    println!("{read} presets read both ways, by {jobs} copies; {clean} agree in everything compared.");
    for c in &crashes {
        println!("{c}");
    }
    for (what, (n, first)) in &wrong {
        println!("{what}: {n}, first in {first}");
    }
}

/// A float as Surge writes it with so many decimals (14 for a parameter, as its stream does;
/// 6 for an MSEG's or an oscillator's extra data, as TinyXML's SetDoubleAttribute does), read
/// back.
fn fixed(x: f32, decimals: usize) -> f32 {
    if !x.is_finite() {
        return x;
    }
    format!("{:.*}", decimals, x as f64).parse::<f64>().unwrap() as f32
}

/// An MSEG with its numbers as Surge writes them.
fn written(m: &patch::Mseg) -> patch::Mseg {
    let mut m = m.clone();
    for x in [
        &mut m.h_snap_default,
        &mut m.v_snap_default,
        &mut m.h_snap,
        &mut m.v_snap,
        &mut m.axis_start,
        &mut m.axis_width,
    ] {
        *x = fixed(*x, 6);
    }
    for s in &mut m.segments {
        for x in [&mut s.duration, &mut s.v0, &mut s.nv1, &mut s.cpduration, &mut s.cpv] {
            *x = fixed(*x, 6);
        }
    }
    m
}

/// A parameter's name made general, so that one disagreement of many oscillators or effects
/// counts as one: an effect's by its type, an oscillator's by its type, a scene's without its
/// scene, an LFO's without its number.
fn general(p: &Patch, name: &str) -> String {
    if let Some(rest) = name.strip_prefix("fx")
        && let Some((slot, param)) = rest.split_once('_')
        && let Ok(slot) = slot.parse::<usize>()
    {
        let kind = p.fx(slot - 1).kind();
        return format!("fx {}.{param}", patch::FX_TYPES.get(kind as usize).unwrap_or(&"?"));
    }
    let Some(rest) = name.strip_prefix("a_").or_else(|| name.strip_prefix("b_")) else { return name.to_string() };
    if let Some(r) = rest.strip_prefix("osc")
        && let Some((n, param)) = r.split_once('_')
    {
        let kind = p.param(&format!("{}_osc{n}_type", &name[..1])).map_or(-1, |q| q.value.i());
        return format!("osc {}.{param}", patch::OSC_TYPES.get(kind as usize).unwrap_or(&"?"));
    }
    if let Some(r) = rest.strip_prefix("lfo")
        && let Some((_, param)) = r.split_once('_')
    {
        return format!("lfo.{param}");
    }
    format!("*_{rest}")
}

/// Says where our reading of a preset and Surge's own (the state it saves after loading it,
/// read back at the current revision) disagree, one line each.
fn compare(ours: &Patch, theirs: &Patch, saved_xml: &str) {
    let note = |what: String, detail: String| println!("wrong\t{what}\t{detail}");
    let specs = patch::specs();
    let saved_xml = patch::xml_text(saved_xml.as_bytes());
    let doc = match roxmltree::Document::parse(&saved_xml) {
        Ok(d) => d,
        Err(e) => return note("Surge's XML unreadable".into(), e.to_string()),
    };
    let Some(parameters) = doc.descendants().find(|n| n.has_tag_name("parameters")) else {
        return note("Surge's XML has no parameters".into(), String::new());
    };
    let mut seen = vec![false; specs.len()];
    for e in parameters.children().filter(|n| n.is_element()) {
        let name = e.tag_name().name();
        let Some(i) = specs.iter().position(|s| s.name == name) else {
            note(format!("unknown parameter {name}"), String::new());
            continue;
        };
        seen[i] = true;
        let q = &ours.params[i];
        let g = general(ours, name);
        let ty = e.attribute("type").unwrap_or("0");
        let value = e.attribute("value").unwrap_or("");
        if ty == "2" {
            let t = value.parse::<f64>().unwrap_or(f64::NAN) as f32;
            // Surge writes a float with 14 decimals, so a tiny one (an integer's bits read as
            // a float) comes back as 0.
            let o = fixed(q.value.f(), 14);
            if o.to_bits() != t.to_bits() && !(o.is_nan() && t.is_nan()) {
                note(format!("value {g}"), format!("{name} ours {} Surge's {t}", shown(q.value)));
            }
        } else {
            let t: i32 = value.parse().unwrap_or(i32::MIN);
            // Surge writes a boolean as its union's low byte.
            if q.value.i() != t && !((t == 0 || t == 1) && q.value.b() as i32 == t) {
                note(format!("value {g}"), format!("{name} ours {} Surge's {t}", shown(q.value)));
            }
        }
        let flag = |attr: &str| e.attribute(attr).map(|v| v == "1");
        let check_flag = |attr: &str, ours: bool, absent_means: Option<bool>| {
            if let Some(t) = flag(attr).or(absent_means)
                && t != ours
            {
                note(format!("{attr} {g}"), format!("{name} ours {ours}"));
            }
        };
        check_flag("temposync", q.temposync, Some(false));
        check_flag("extend_range", q.extend_range, Some(false));
        check_flag("absolute", q.absolute, Some(false));
        check_flag("deactivated", q.deactivated, None);
        check_flag("porta_const_rate", q.porta_constrate, None);
        check_flag("porta_gliss", q.porta_gliss, None);
        check_flag("porta_retrigger", q.porta_retrigger, None);
        for (attr, ours) in [("porta_curve", q.porta_curve), ("deform_type", q.deform_type)] {
            if let Some(t) = e.attribute(attr).and_then(|v| v.parse::<i32>().ok())
                && t != ours
            {
                note(format!("{attr} {g}"), format!("{name} ours {ours} Surge's {t}"));
            }
        }
    }
    for (i, s) in specs.iter().enumerate() {
        if seen[i] {
            continue;
        }
        let off_fx = s
            .name
            .strip_prefix("fx")
            .and_then(|r| r.split_once('_'))
            .is_some_and(|(slot, _)| slot.parse::<usize>().is_ok_and(|slot| ours.fx(slot - 1).kind() == 0));
        if !off_fx {
            note(format!("not saved by Surge {}", general(ours, &s.name)), s.name.clone());
        }
    }
    // Routings, in Surge's order of saving.
    if ours.routings.len() != theirs.routings.len() {
        note("routing count".into(), format!("ours {} Surge's {}", ours.routings.len(), theirs.routings.len()));
    } else {
        for (o, t) in ours.routings.iter().zip(&theirs.routings) {
            let target = &specs[o.target].name;
            let differ = |what: &str, a: String, b: String| {
                if a != b {
                    note(format!("routing {what}"), format!("onto {target} ours {a} Surge's {b}"));
                }
            };
            differ("target", target.clone(), specs[t.target].name.clone());
            differ("source", o.source_name().into(), t.source_name().into());
            differ("depth", format!("{:?}", o.depth), format!("{:?}", t.depth));
            differ("source index", o.source_index.to_string(), t.source_index.to_string());
            differ("source scene", o.source_scene.to_string(), t.source_scene.to_string());
            differ("muted", o.muted.to_string(), t.muted.to_string());
            differ("list", format!("{:?}", o.list), format!("{:?}", t.list));
        }
    }
    let differ = |what: &str, a: String, b: String| {
        if a != b {
            let (a, b) = if a.len() + b.len() > 200 {
                (format!("{:.90}â€¦", a), format!("{:.90}â€¦", b))
            } else {
                (a, b)
            };
            note(what.to_string(), format!("ours {a} Surge's {b}"));
        }
    };
    for (what, a, b) in [
        ("name", &ours.name, &theirs.name),
        ("category", &ours.category, &theirs.category),
        ("comment", &ours.comment, &theirs.comment),
        ("author", &ours.author, &theirs.author),
        ("license", &ours.license, &theirs.license),
    ] {
        differ(what, format!("{a:?}"), format!("{b:?}"));
    }
    differ("tags", format!("{:?}", ours.tags), format!("{:?}", theirs.tags));
    for (i, (a, b)) in ours.macros.iter().zip(&theirs.macros).enumerate() {
        differ("macro value", format!("{} {}", i + 1, fixed(a.value, 14)), format!("{} {}", i + 1, b.value));
        differ("macro bipolar", a.bipolar.to_string(), b.bipolar.to_string());
        differ("macro label", format!("{:?}", a.label), format!("{:?}", b.label));
    }
    differ("hardclip", ours.hardclip.to_string(), theirs.hardclip.to_string());
    differ("tuning application", ours.tuning_application_mode.to_string(), theirs.tuning_application_mode.to_string());
    differ(
        "sustain as modulator",
        ours.sustain_as_modulator_only.to_string(),
        theirs.sustain_as_modulator_only.to_string(),
    );
    differ("tuning", format!("{:?}", ours.tuning), format!("{:?}", theirs.tuning));
    differ("comb tuning", ours.correctly_tuned_comb.to_string(), theirs.correctly_tuned_comb.to_string());
    for sc in 0..2 {
        let (a, b) = (&ours.scenes[sc], &theirs.scenes[sc]);
        differ("mono priority", a.mono_priority.to_string(), b.mono_priority.to_string());
        differ("mono envelope", a.mono_envelope.to_string(), b.mono_envelope.to_string());
        differ("poly repeated key", a.poly_repeated_key.to_string(), b.poly_repeated_key.to_string());
        differ("scene hardclip", a.hardclip.to_string(), b.hardclip.to_string());
        differ("modwheel", a.modwheel.to_string(), b.modwheel.to_string());
        for o in 0..3 {
            let kind = ours.scene(sc).osc(o).param("type").value.i();
            let (x, y) = (&a.oscs[o], &b.oscs[o]);
            if kind == patch::OT_WAVETABLE || kind == patch::OT_WINDOW {
                // Without a table of its own, the oscillator's is the one before, and so its name.
                if x.wavetable.is_some() {
                    differ("wavetable name", format!("{:?}", x.wavetable_name), format!("{:?}", y.wavetable_name));
                }
                differ("wavetable script", format!("{:?}", x.wavetable_script), format!("{:?}", y.wavetable_script));
                differ(
                    "wavetable script settings",
                    format!("{} {}", x.wavetable_script_frames, x.wavetable_script_res_base),
                    format!("{} {}", y.wavetable_script_frames, y.wavetable_script_res_base),
                );
                // Surge saves its tables as 16-bit, so those flags are not compared.
                let meta = |w: &patch::Wavetable| (w.n_samples, w.n_tables, w.flags & !12);
                match (&x.wavetable, &y.wavetable) {
                    (Some(w), Some(v)) if w.built => {
                        differ("wavetable", format!("{:?}", meta(w)), format!("{:?}", meta(v)))
                    }
                    (Some(_), _) => {
                        note("unknowable: a wavetable Surge refuses, so it keeps the one before".into(), String::new())
                    }
                    (None, Some(_)) => {
                        note("unknowable: no wavetable carried, so Surge keeps the one before".into(), String::new())
                    }
                    (None, None) => {}
                }
            }
            differ(
                &format!("osc extra {}", patch::OSC_TYPES.get(kind as usize).unwrap_or(&"?")),
                format!("{:?}", x.extra.iter().map(|&v| fixed(v, 6)).collect::<Vec<_>>()),
                format!("{:?}", y.extra),
            );
        }
        for l in 0..12 {
            let (x, y) = (&a.lfos[l], &b.lfos[l]);
            differ("lfo extra amplitude", x.extra_amplitude.to_string(), y.extra_amplitude.to_string());
            differ("lfo labels", format!("{:?}", x.labels), format!("{:?}", y.labels));
            match theirs.scene(sc).lfo(l).param("shape").value.i() {
                patch::LT_STEPSEQ => {
                    let mut xs = x.steps.clone();
                    if l >= 6 {
                        // A scene LFO's trigger mask is not saved.
                        xs.trigmask = y.steps.trigmask;
                    }
                    differ("step sequence", format!("{xs:?}"), format!("{:?}", y.steps));
                }
                patch::LT_MSEG => {
                    let xm = written(&x.mseg);
                    let (mut a, mut b) = (xm.clone(), y.mseg.clone());
                    a.segments.clear();
                    b.segments.clear();
                    differ("mseg", format!("{a:?}"), format!("{b:?}"));
                    differ("mseg segments", xm.segments.len().to_string(), y.mseg.segments.len().to_string());
                    if let Some(k) = (0..xm.segments.len().min(y.mseg.segments.len()))
                        .find(|&k| xm.segments[k] != y.mseg.segments[k])
                    {
                        differ(
                            "mseg segment",
                            format!("{k} {:?}", xm.segments[k]),
                            format!("{k} {:?}", y.mseg.segments[k]),
                        );
                    }
                }
                patch::LT_FORMULA => differ("formula", format!("{:?}", x.formula), format!("{:?}", y.formula)),
                _ => {}
            }
        }
    }
}

/// What Surge holds of slot 1's effect, or scene A oscillator 1, after loading a patch of it
/// alone with the parameters given (`p0` to `p11` or `param0` to `param6`, each a type and a
/// value) and each one's extend_range: each parameter's saved type and value.
fn probe(plugin: &mut Plugin, fx: bool, kind: i32, values: &[(i32, String)], extend: bool) -> Vec<(i32, String)> {
    let mut xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\" ?><patch revision=\"{}\">\
         <meta name=\"Probe\" category=\"\" comment=\"\" author=\"\" /><parameters>",
        patch::REVISION
    );
    let (prefix, label) = if fx { ("fx1_", "p") } else { ("a_osc1_", "param") };
    let _ = write!(xml, "<{prefix}type type=\"0\" value=\"{kind}\" />");
    for (i, (ty, v)) in values.iter().enumerate() {
        let _ = write!(xml, "<{prefix}{label}{i} type=\"{ty}\" value=\"{v}\" extend_range=\"{}\" />", extend as i32);
    }
    xml.push_str("</parameters></patch>");
    if !plugin.load_state(xml.as_bytes()) {
        fail("Surge refused a probe".into());
    }
    plugin.idle(BLOCK * 2);
    let saved = plugin.save_state().unwrap_or_else(|| fail("Surge saved no state".into()));
    let text = chunk_xml(&saved).unwrap_or_else(|| fail("Surge's state holds no patch XML".into()));
    let doc = roxmltree::Document::parse(text).unwrap();
    (0..values.len())
        .map(|i| {
            let e = doc.descendants().find(|n| n.has_tag_name(format!("{prefix}{label}{i}").as_str()));
            e.map_or((-1, String::new()), |e| {
                (e.attribute("type").unwrap_or("0").parse().unwrap(), e.attribute("value").unwrap_or("").to_string())
            })
        })
        .collect()
}

/// Each effect parameter's value type and range as Surge clamps it on loading a patch (loadFx),
/// unextended and extended, by effect type (and Airwindows effect), and each oscillator
/// parameter's value type by oscillator type: found by loading patches of values past every
/// range, as floats (an integer parameter reads a float's bits, so a huge one, or a negative one,
/// is past an integer's range too). A value that comes back as the float's bits read as an
/// integer was not clamped: no range, written as -.
fn ranges(plugin: &mut Plugin, path: &str) {
    let high = 3.0e38f32;
    let mut out = String::from(
        "# Written by `surge-host ranges`: each effect parameter's value type (0 integer, 1 boolean, 2 float) and its\n\
         # range as Surge clamps it on loading, unextended then extended, by effect type and Airwindows\n\
         # effect (-1 for any other); each oscillator parameter's value type by oscillator type. A range\n\
         # of - is none.\n",
    );
    let row = |plugin: &mut Plugin, out: &mut String, kind: i32, sub: i32| {
        let mut bounds = Vec::new();
        let mut types = [-1; 12];
        for extend in [false, true] {
            let mut pair = Vec::new();
            for sign in [-1.0f32, 1.0] {
                let mut values: Vec<(i32, String)> = (0..12).map(|_| (2, format!("{:.1}", sign * high))).collect();
                if sub >= 0 {
                    values[0] = (0, sub.to_string());
                }
                let got = probe(plugin, true, kind, &values, extend);
                for (i, (t, _)) in got.iter().enumerate() {
                    types[i] = *t;
                }
                pair.push(got);
            }
            bounds.push(pair);
        }
        // A boolean is written as its low byte's being other than 0, so both extremes come back
        // as 1; 256 tells it from an integer held to 1.
        let mut values: Vec<(i32, String)> = (0..12).map(|_| (0, "256".to_string())).collect();
        if sub >= 0 {
            values[0] = (0, sub.to_string());
        }
        let low_byte = probe(plugin, true, kind, &values, false);
        for i in 0..12 {
            if types[i] == 0 && bounds[0][0][i].1 == "1" && bounds[0][1][i].1 == "1" && low_byte[i].1 == "0" {
                types[i] = 1;
            }
        }
        for i in 0..12 {
            if types[i] == 1 {
                let _ = writeln!(out, "fx\t{kind}\t{sub}\t{i}\t1\t-\t-\t-\t-");
                continue;
            }
            let bits = |sign: f32| ((sign * high).to_bits() as i32).to_string();
            let show = |v: &str, sign: f32| {
                let unheld =
                    if types[i] == 2 { v.parse::<f32>().is_ok_and(|x| x.abs() >= high) } else { v == bits(sign) };
                if unheld { "-".to_string() } else { v.to_string() }
            };
            let _ = writeln!(
                out,
                "fx\t{kind}\t{sub}\t{i}\t{}\t{}\t{}\t{}\t{}",
                types[i],
                show(&bounds[0][0][i].1, -1.0),
                show(&bounds[0][1][i].1, 1.0),
                show(&bounds[1][0][i].1, -1.0),
                show(&bounds[1][1][i].1, 1.0)
            );
        }
    };
    for kind in 1..patch::FX_TYPES.len() as i32 {
        if kind == 14 {
            // Airwindows: its first parameter chooses the effect, and the rest are the chosen one's.
            let count = probe(plugin, true, kind, &[(0, i32::MAX.to_string())], false)[0].1.parse::<i32>().unwrap();
            for sub in 0..=count {
                row(plugin, &mut out, kind, sub);
            }
        } else {
            row(plugin, &mut out, kind, -1);
        }
    }
    for kind in 0..patch::OSC_TYPES.len() as i32 {
        let values: Vec<(i32, String)> = (0..7).map(|_| (0, "0".to_string())).collect();
        for (i, (t, _)) in probe(plugin, false, kind, &values, false).iter().enumerate() {
            let _ = writeln!(out, "osc\t{kind}\t{i}\t{t}");
        }
    }
    std::fs::write(output(path), out).unwrap();
}

/// A patch to load before the init patch that leaves every parameter's deform type 0, as in a
/// fresh Surge: Surge keeps a deform type the XML does not give from the patch before, and the
/// init patch gives none for an effect's parameters (it has no effects) or for any parameter
/// without deform options. The init patch's own XML, every parameter given deform_type="0",
/// and every effect parameter named.
fn reset_xml(init_xml: &str) -> String {
    let (Some(start), Some(end)) = (init_xml.find("<parameters>"), init_xml.find("</parameters>")) else {
        return init_xml.to_string();
    };
    let mut body = String::from("<parameters>");
    for fx in 1..=16 {
        let _ = write!(body, "<fx{fx}_type type=\"0\" value=\"0\" deform_type=\"0\" />");
        for p in 0..12 {
            let _ = write!(body, "<fx{fx}_p{p} type=\"0\" value=\"0\" deform_type=\"0\" />");
        }
    }
    let doc = roxmltree::Document::parse(init_xml).unwrap();
    let params = doc.descendants().find(|n| n.has_tag_name("parameters")).unwrap();
    for e in params.children().filter(|n| n.is_element()) {
        let _ = write!(body, "<{}", e.tag_name().name());
        for a in e.attributes() {
            let _ = write!(body, " {}=\"{}\"", a.name(), a.value());
        }
        if e.attribute("deform_type").is_none() {
            body.push_str(" deform_type=\"0\"");
        }
        body.push_str(" />");
    }
    format!("{}{body}{}", &init_xml[..start], &init_xml[end..])
}

/// Compares the patch module's reading of each preset in this copy's share, from the from-th on,
/// with Surge's own.
fn check(plugin: &mut Plugin, dir: &str, shard: usize, shards: usize, from: usize) {
    use std::io::Write as _;
    let mut files = Vec::new();
    presets(std::path::Path::new(dir), &mut files);
    // Surge keeps a few things a patch does not say from the patch before, so each preset is
    // loaded over the patch Surge starts with, as into a fresh Surge.
    let init = plugin.save_state().unwrap_or_else(|| fail("Surge saved no state".into()));
    let reset = reset_xml(chunk_xml(&init).unwrap_or_else(|| fail("Surge's state holds no patch XML".into())));
    for (k, file) in files.iter().skip(shard).step_by(shards).enumerate().skip(from) {
        println!("preset\t{}\t{k}", file.display());
        std::io::stdout().flush().unwrap();
        let bytes = std::fs::read(file).unwrap();
        let Some(chunk) = fxp_chunk(&bytes) else {
            println!("wrong\tnot a Surge preset\t");
            continue;
        };
        let ours = match Patch::read(chunk, false) {
            Ok(p) => p,
            Err(e) => {
                println!("wrong\tunreadable\t{e}");
                continue;
            }
        };
        for state in [reset.as_bytes(), &init, chunk] {
            plugin.load_state(state);
            plugin.idle(BLOCK * 2);
        }
        let saved = plugin.save_state().unwrap_or_default();
        let Some(xml) = chunk_xml(&saved) else {
            println!("wrong\tSurge saved no patch\t");
            continue;
        };
        match Patch::read(&saved, false) {
            Ok(theirs) => compare(&ours, &theirs, xml),
            Err(e) => println!("wrong\tSurge's state unreadable\t{e}"),
        }
    }
    println!("done");
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut path = std::env::var("SURGE_CLAP").unwrap_or_else(|_| SURGE_XT.to_string());
    if let Some(i) = args.iter().position(|a| a == "--plugin") {
        path = args.get(i + 1).cloned().unwrap_or_else(|| fail("--plugin wants a path".into()));
        args.drain(i..i + 2);
    }
    match args.first().map(String::as_str) {
        Some("read") if args.len() == 2 => return read(&args[1]),
        Some("check") if args.len() >= 2 && !args.iter().any(|a| a == "--shard") => {
            return check_in_parallel(&args, &path);
        }
        _ => {}
    }
    let mut plugin =
        Plugin::load(&path, "Surge XT", RATE, BLOCK).unwrap_or_else(|e| fail(format!("loading {path}: {e}")));
    eprintln!("Surge XT {} from {path}", plugin.version);
    let params = plugin.params();
    match args.first().map(String::as_str) {
        Some("params") if args.len() == 2 => {
            let mut out = String::from("id\tname\tmodule\tmin\tmax\tdefault\tvalue\tshown\n");
            for p in &params {
                let value = plugin.get(p.id).unwrap_or(f64::NAN);
                let shown = plugin.display(p.id, value).unwrap_or_default();
                let _ = writeln!(out, "{}\t{}\t{}\t{}\t{}\t{}\t{value}\t{shown}", p.id, p.name, p.module, p.min, p.max, p.default);
            }
            std::fs::write(output(&args[1]), out).unwrap();
            eprintln!("{} parameters", params.len());
        }
        Some("state") if args.len() >= 2 => {
            if let Some(preset) = args.get(2) {
                load_preset(&mut plugin, &params, preset);
            }
            std::fs::write(output(&args[1]), plugin.save_state().unwrap_or_default()).unwrap();
        }
        Some("defaults") if args.len() == 2 => {
            // A patch of no parameters at the current revision: each keeps what Surge's
            // init_default_values gives it, after the patch Surge starts with.
            let empty = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\" ?><patch revision=\"{}\">\
                 <meta name=\"Defaults\" category=\"\" comment=\"\" author=\"\" /><parameters></parameters></patch>",
                calmsynth_surge::patch::REVISION
            );
            if !plugin.load_state(empty.as_bytes()) {
                fail("Surge refused the empty patch".into());
            }
            plugin.idle(BLOCK * 2);
            let saved = plugin.save_state().unwrap_or_else(|| fail("Surge saved no state".into()));
            let xml = chunk_xml(&saved).unwrap_or_else(|| fail("Surge's state holds no patch XML".into()));
            let doc = roxmltree::Document::parse(xml).unwrap_or_else(|e| fail(format!("Surge's XML: {e}")));
            let parameters = doc.descendants().find(|n| n.has_tag_name("parameters")).unwrap();
            let mut out = String::from(
                "# Each parameter of a Surge patch read from no element, as Surge XT holds it after its init\n\
                 # patch: name, value type (0 int, 2 float), value, and the attributes Surge saves it with.\n\
                 # Written by `surge-host defaults`; the effects' parameters, saved only for an effect in\n\
                 # use, are left out.\n",
            );
            for p in parameters.children().filter(|n| n.is_element()) {
                let attrs: Vec<String> = p
                    .attributes()
                    .filter(|a| a.name() != "type" && a.name() != "value")
                    .map(|a| format!("{}={}", a.name(), a.value()))
                    .collect();
                let _ = writeln!(
                    out,
                    "{}\t{}\t{}\t{}",
                    p.tag_name().name(),
                    p.attribute("type").unwrap_or(""),
                    p.attribute("value").unwrap_or(""),
                    attrs.join(" ")
                );
            }
            std::fs::write(output(&args[1]), out).unwrap();
        }
        Some("ranges") if args.len() == 2 => ranges(&mut plugin, &args[1]),
        Some("resave") if args.len() == 3 => {
            let file = std::fs::read(&args[1]).unwrap_or_else(|e| fail(format!("{}: {e}", args[1])));
            let chunk = fxp_chunk(&file).unwrap_or(&file);
            if !plugin.load_state(chunk) {
                fail(format!("Surge refused the state of {}", args[1]));
            }
            plugin.idle(BLOCK * 2);
            let saved = plugin.save_state().unwrap_or_else(|| fail("Surge saved no state".into()));
            let xml = chunk_xml(&saved).unwrap_or_else(|| fail("Surge's state holds no patch XML".into()));
            std::fs::write(output(&args[2]), xml).unwrap();
        }
        Some("render") if args.len() >= 3 => {
            load_preset(&mut plugin, &params, &args[1]);
            let (rest, state) = sets(&mut plugin, &params, &args[3..]);
            if let Some(state) = state {
                std::fs::write(output(&state), plugin.save_state().unwrap_or_default()).unwrap();
            }
            play(&mut plugin, &args[2], note(&rest));
        }
        Some("render-init") if args.len() >= 2 => {
            let (rest, state) = sets(&mut plugin, &params, &args[2..]);
            if let Some(state) = state {
                std::fs::write(output(&state), plugin.save_state().unwrap_or_default()).unwrap();
            }
            play(&mut plugin, &args[1], note(&rest));
        }
        Some("check") if args.len() >= 2 => {
            let at = args.iter().position(|a| a == "--shard").unwrap();
            let (i, n) = args[at + 1].split_once('/').unwrap_or_else(|| fail("--shard wants i/n".into()));
            let from = args.iter().position(|a| a == "--from").map_or(0, |f| args[f + 1].parse().unwrap());
            check(&mut plugin, &args[1], i.parse().unwrap(), n.parse().unwrap(), from);
        }
        _ => fail("surge-host read <preset.fxp> | check <folder> [--jobs n] [--log file] | resave <preset.fxp> <out.xml> | defaults <out.tsv> | render <preset.fxp> <out.wav> [key velocity held tail] | render-init <out.wav> [key velocity held tail] [--set \"name=value\" ...] [--state out.bin] | params <out.tsv> | state <out.bin> [preset.fxp]".into()),
    }
}

/// The `--set "<name>=<value>"` and `--state <out.bin>` among a command's arguments, each set and
/// taken in turn, read in the patch as the ones before left it: a new oscillator type puts its
/// oscillator's other parameters to that type's defaults as the block runs, and changes what they
/// mean and show. The other arguments are given back, with the state's file if asked for.
fn sets(plugin: &mut Plugin, params: &[ParamInfo], args: &[String]) -> (Vec<String>, Option<String>) {
    let mut rest = Vec::new();
    let mut state = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--state" {
            state = Some(args.get(i + 1).unwrap_or_else(|| fail("--state wants a file".into())).clone());
            i += 2;
            continue;
        }
        if args[i] != "--set" {
            rest.push(args[i].clone());
            i += 1;
            continue;
        }
        let s = args.get(i + 1).unwrap_or_else(|| fail("--set wants name=value".into()));
        i += 2;
        let (name, text) = s.split_once('=').unwrap_or_else(|| fail(format!("--set {s}: no =")));
        let (name, text) = (name.trim(), text.trim());
        let p = params.iter().find(|p| p.name == name).unwrap_or_else(|| fail(format!("no parameter named {name}")));
        let value = set_value(plugin, p, text);
        plugin.set(p, value);
        plugin.idle(BLOCK * 2);
        // Surge keeps a stepped parameter at its own point within the step (0.005 +
        // 0.99 * step / (steps - 1)), not the value set, so it is checked by what it shows.
        let want = plugin.display(p.id, value);
        let got = plugin.get(p.id);
        let shown = got.and_then(|v| plugin.display(p.id, v));
        if got.is_none() || shown != want {
            fail(format!("{name} set to {value} ({want:?}) reads back {got:?} ({shown:?})"));
        }
    }
    (rest, state)
}
