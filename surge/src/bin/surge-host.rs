//! Hosts Surge XT over CLAP to measure it. Commands:
//!
//! * `render <preset.fxp> <out.wav> [key velocity held tail]`: loads the preset and plays one
//!   note through it, key 60 at velocity 100 (of 127), held 2 seconds with a 2-second tail, to a
//!   32-bit float stereo WAV at 48 kHz.
//! * `render-init <out.wav> [key velocity held tail] [--set "<name>=<value>" ...]`: the same from
//!   the patch Surge starts with, Init Saw, with any parameters set first, each by its exact CLAP
//!   name: to a value as Surge shows it ("A Osc 1 Type=Wavetable", "A Filter 1 Cutoff=440 Hz"),
//!   which Surge reads, or with a leading colon to a value from 0 to 1 as CLAP has every Surge
//!   parameter ("A Osc 1 Shape=:0.75"). What each was set to is said as Surge shows it.
//! * `params <out.tsv>`: every CLAP parameter's id, name, module, min, max, and default as the
//!   plugin gives them (0, 1, and 0 for all of Surge's), and its value in the patch Surge starts
//!   with, as a number and as Surge shows it.
//! * `state <out.bin> [preset.fxp]`: Surge's state, as the state extension saves it, of the patch
//!   it starts with or of a preset loaded.
//!
//! A preset is loaded as its chunk, and checked by the state Surge saves after: the preset's name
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
use calmsynth_surge::{chunk_xml, fxp_chunk};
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
fn load_preset(plugin: &mut Plugin, params: &[ParamInfo], path: &str) {
    let file = std::fs::read(path).unwrap_or_else(|e| fail(format!("{path}: {e}")));
    let chunk = fxp_chunk(&file).unwrap_or_else(|| fail(format!("{path} is no Surge preset")));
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

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut path = std::env::var("SURGE_CLAP").unwrap_or_else(|_| SURGE_XT.to_string());
    if let Some(i) = args.iter().position(|a| a == "--plugin") {
        path = args.get(i + 1).cloned().unwrap_or_else(|| fail("--plugin wants a path".into()));
        args.drain(i..i + 2);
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
        Some("render") if args.len() >= 3 => {
            load_preset(&mut plugin, &params, &args[1]);
            play(&mut plugin, &args[2], note(&args[3..]));
        }
        Some("render-init") if args.len() >= 2 => {
            // Each is set and taken in turn, read in the patch as the ones before left it: a
            // new oscillator type puts its oscillator's other parameters to that type's
            // defaults as the block runs, and changes what they mean and show.
            let mut rest = Vec::new();
            let mut i = 2;
            while i < args.len() {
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
                let value = set_value(&plugin, p, text);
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
            play(&mut plugin, &args[1], note(&rest));
        }
        _ => fail("surge-host render <preset.fxp> <out.wav> [key velocity held tail] | render-init <out.wav> [key velocity held tail] [--set \"name=value\" ...] | params <out.tsv> | state <out.bin> [preset.fxp]".into()),
    }
}
