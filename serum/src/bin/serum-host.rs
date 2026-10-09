//! Hosts Serum to measure it. Commands:
//!
//! * `params <out.tsv>`: every parameter's name, and what it shows at 0 to 1 in steps of 0.01.
//! * `map <out.tsv>`: where in the state block each parameter is written, and as what.
//! * `render <preset.fxp> <out.wav> [key velocity held tail times]`: plays a note through it, held and
//!   tail in seconds, as many times over as asked.
//! * `render-state <state.bin> <out.wav> [...]`: the same from an unpacked state block.
//! * `chunk <out.bin>`: the init patch's chunk as Serum gives it.
//! * `resave <preset.fxp> <out.bin>`: the state Serum gives after loading a preset.
//! * `check <folder> [most]`: reads every preset under the folder as the serum crate does, and as
//!   Serum does (loaded and its state taken back), and says where the two disagree.
//! * `state <out.bin>`: the unpacked state block of Serum's init patch.

use calmsynth_serum::{Chunk, fxp_chunk, pack, params, patch::Patch, unpack, vst::Plugin};
use std::collections::BTreeMap;
use std::fmt::Write as _;

const SERUM: &str = r"C:\admin\plugins\serum64\Serum_x64.dll";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dll = std::env::var("SERUM_DLL").unwrap_or_else(|_| SERUM.to_string());
    let rate = 44100.0;
    let plugin = Plugin::load(&dll, rate, 32).unwrap_or_else(|e| panic!("loading {dll}: {e}"));
    match args.first().map(String::as_str) {
        Some("params") => {
            let mut out = String::new();
            for i in 0..plugin.param_count() {
                let rest = plugin.get(i);
                let _ = write!(out, "{i}\t{}\t{rest}", plugin.param_name(i));
                for s in 0..=100 {
                    plugin.set(i, s as f32 / 100.0);
                    let _ = write!(out, "\t{}", plugin.param_display(i));
                }
                plugin.set(i, rest);
                out.push('\n');
            }
            std::fs::write(&args[1], out).unwrap();
        }
        Some("chunk") => {
            std::fs::write(&args[1], plugin.chunk()).unwrap();
        }
        Some("resave") => {
            let file = std::fs::read(&args[1]).unwrap();
            plugin.set_chunk(fxp_chunk(&file).unwrap());
            std::fs::write(&args[2], unpack(&plugin.chunk()).unwrap().state).unwrap();
        }
        Some("check") => check(&plugin, &args[1], args.get(2).map(|s| s.parse().unwrap()).unwrap_or(usize::MAX)),
        Some("state") => {
            std::fs::write(&args[1], unpack(&plugin.chunk()).unwrap().state).unwrap();
        }
        Some("map") => {
            let base = plugin.chunk();
            let init = unpack(&base).unwrap().state;
            let mut out = String::new();
            for i in 0..plugin.param_count() {
                let rest = plugin.get(i);
                for v in [0.25f32, 0.75] {
                    plugin.set_chunk(&base);
                    plugin.set(i, v);
                    let s = unpack(&plugin.chunk()).unwrap().state;
                    let _ = write!(out, "{i}\t{}\t{rest}\t{v}", plugin.param_name(i));
                    if s.len() != init.len() {
                        let _ = write!(out, "\tsize {}", s.len());
                    } else {
                        let mut o = 0;
                        while o < s.len() {
                            if s[o] != init[o] {
                                let w = o & !3;
                                let f = f32::from_le_bytes(s[w..w + 4].try_into().unwrap());
                                let g = f32::from_le_bytes(init[w..w + 4].try_into().unwrap());
                                let _ = write!(out, "\t{w}:{g}->{f}");
                                o = w + 4;
                            } else {
                                o += 1;
                            }
                        }
                    }
                    out.push('\n');
                }
            }
            plugin.set_chunk(&base);
            std::fs::write(&args[1], out).unwrap();
        }
        Some(cmd @ ("render" | "render-state")) => {
            let file = std::fs::read(&args[1]).unwrap();
            if cmd == "render" {
                plugin.set_chunk(fxp_chunk(&file).unwrap());
            } else {
                // The init patch's tuning, with the state given.
                let tuning = unpack(&plugin.chunk()).unwrap().tuning;
                plugin.set_chunk(&pack(&Chunk { state: file, tuning }));
            }
            let num = |i: usize, d: f64| args.get(i).map(|s| s.parse().unwrap()).unwrap_or(d);
            let key = num(3, 60.0) as u8;
            let vel = num(4, 100.0) as u8;
            let held = (num(5, 2.0) * rate) as usize;
            let tail = (num(6, 2.0) * rate) as usize;
            // A second of silence first, so that whatever runs at load settles, then cut away.
            let lead = rate as usize;
            // Played this many times over, one note after another, each a held and a tail long.
            let times = num(7, 1.0) as usize;
            let notes: Vec<_> = (0..times).map(|n| (lead + n * (held + tail), key, vel, held)).collect();
            let [l, r] = plugin.render(&notes, lead + times * (held + tail), 32);
            let spec = hound::WavSpec { channels: 2, sample_rate: rate as u32, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
            let mut w = hound::WavWriter::create(&args[2], spec).unwrap();
            for t in lead..l.len() {
                w.write_sample(l[t]).unwrap();
                w.write_sample(r[t]).unwrap();
            }
            w.finalize().unwrap();
        }
        _ => eprintln!("serum-host params|map|state|render ..."),
    }
}

fn presets(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            presets(&p, out);
        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("fxp")) {
            out.push(p);
        }
    }
}

/// Compares the serum crate's reading of each preset with Serum's own: the parameters, the mod
/// slots, and the LFOs' points, as Serum holds them after loading the preset.
fn check(plugin: &Plugin, dir: &str, most: usize) {
    let mut files = Vec::new();
    presets(std::path::Path::new(dir), &mut files);
    let f32_at = |b: &[u8], at: usize| f32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    let f64_at = |b: &[u8], at: usize| f64::from_le_bytes(b[at..at + 8].try_into().unwrap());
    let u32_at = |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    let mut wrong: BTreeMap<String, usize> = BTreeMap::new();
    let mut example: BTreeMap<String, String> = BTreeMap::new();
    let mut read = 0;
    let mut note = |what: String, file: &std::path::Path, detail: String| {
        println!("  {what}: {detail}");
        *wrong.entry(what.clone()).or_default() += 1;
        example.entry(what).or_insert_with(|| format!("{}: {detail}", file.display()));
    };
    for file in files.iter().take(most) {
        let bytes = std::fs::read(file).unwrap();
        let Ok(chunk) = fxp_chunk(&bytes) else { continue };
        // Named before Serum is handed it, so that a preset Serum falls over on is known.
        println!("{}", file.display());
        use std::io::Write as _;
        std::io::stdout().flush().unwrap();
        let Ok(ours) = unpack(chunk).map_err(|e| e).and_then(|c| Patch::read(&c.state)) else {
            note("unreadable".into(), file, String::new());
            continue;
        };
        plugin.set_chunk(chunk);
        let theirs = unpack(&plugin.chunk()).unwrap().state;
        read += 1;
        for i in 0..299 {
            let at = if i < 228 { 13_408 + 4 * i } else { 19_168 + 4 * (i - 228) };
            let t = f32_at(&theirs, at);
            if (ours.params[i] - t).abs() > 1e-5 {
                note(format!("param {}", params::PARAMS[i].0), file, format!("ours {} Serum's {t}", ours.params[i]));
            }
        }
        for slot in 0..32 {
            let at = if slot < 16 { 40 * slot } else { 20_704 + 40 * (slot - 16) };
            let source = (u32_at(&theirs, at + 20) & 0xffff) as u16;
            let destination = (u32_at(&theirs, at + 24) >> 16) as u16;
            let mine = ours.mods.iter().find(|m| m.slot == slot);
            let used = source != 0 && source <= 33 && (destination as usize) < params::COUNT;
            match mine {
                None if used => note("mod slot missed".into(), file, format!("slot {}", slot + 1)),
                Some(_) if !used => note("mod slot extra".into(), file, format!("slot {}", slot + 1)),
                Some(m) => {
                    if m.source != source {
                        note("mod source".into(), file, format!("slot {} ours {} Serum's {source}", slot + 1, m.source));
                    }
                    if m.aux != (u32_at(&theirs, at + 20) >> 16) as u16 {
                        note("mod aux".into(), file, format!("slot {}", slot + 1));
                    }
                    if m.destination != destination {
                        note("mod destination".into(), file, format!("slot {}", slot + 1));
                    }
                    if (m.amount - f32_at(&theirs, at + 4)).abs() > 1e-6 || (m.output - f32_at(&theirs, at + 8)).abs() > 1e-6 {
                        note("mod amount or output".into(), file, format!("slot {}", slot + 1));
                    }
                }
                None => {}
            }
        }
        for (n, lfo) in ours.lfos.iter().enumerate() {
            let fb = 34_016 + 11_560 * n;
            if theirs.len() < fb + 11_560 {
                note("no full LFO".into(), file, String::new());
                break;
            }
            let count = u32_at(&theirs, fb + 11_528) as usize;
            if count + 1 != lfo.points.len() {
                note(format!("LFO points, Serum's {count} segments"), file, format!("LFO {} ours {}", n + 1, lfo.points.len() - 1));
                continue;
            }
            let off = lfo.points.iter().enumerate().any(|(p, pt)| {
                (pt.curve - f64_at(&theirs, fb + 8 * p)).abs() > 1e-9
                    || (pt.x - f64_at(&theirs, fb + 3_840 + 8 * p)).abs() > 1e-9
                    || (pt.value - (1.0 - f64_at(&theirs, fb + 7_680 + 8 * p))).abs() > 1e-9
            });
            if off {
                note(format!("LFO point, LFO {} at version {:.4}", if n < 4 { "1-4" } else { "5-8" }, ours.version), file, format!("LFO {}", n + 1));
            }
            if lfo.retrigger != (theirs[fb + 11_524] != 0) {
                note("LFO retrigger".into(), file, format!("LFO {}", n + 1));
            }
        }
    }
    println!("{read} presets read both ways.");
    for (what, n) in &wrong {
        println!("{what}: {n}, as {}", example[what]);
    }
}
