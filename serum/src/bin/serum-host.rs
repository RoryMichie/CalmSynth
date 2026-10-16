//! Hosts Serum to measure it. Commands:
//!
//! * `params <out.tsv> [steps] [parameter...]`: every parameter's name, or those listed, and what it
//!   shows at 0 to 1 in so many steps, 100 to begin with.
//! * `map <out.tsv>`: where in the state block each parameter is written, and as what.
//! * `render <preset.fxp> <out.wav> [key velocity held tail times]`: plays a note through it, held and
//!   tail in seconds, as many times over as asked.
//! * `render-state <state.bin> <out.wav> [...]`: the same from an unpacked state block.
//! * `chunk <out.bin>`: the init patch's chunk as Serum gives it.
//! * `resave <preset.fxp> <out.bin>`: the state Serum gives after loading a preset.
//! * `check <folder> [--jobs n] [--log file]`: reads every preset under the folder as the serum
//!   crate does, and as Serum does (loaded and its state taken back), and says where the two
//!   disagree: how often, and the first preset each time. It runs as n copies of itself, 12 to
//!   begin with, each with its own Serum and its share of the presets (`--shard i/n`), as a
//!   plugin is not to be called from several threads; the log has every disagreement. With
//!   `--save <folder>`, Serum's reading of each preset is kept there too, its full state packed
//!   as a chunk, under the preset's path within the folder checked, with .bin for .fxp.
//! * `read <preset.fxp>`: what the serum crate reads in a preset, without Serum.
//! * `state <out.bin>`: the unpacked state block of Serum's init patch.
//!
//! No command writes over a preset: an output named .fxp, or a file already there that is one,
//! is refused, as the first argument of several commands is the output, and a preset given
//! there by mistake would be lost.

use calmsynth_serum::{Chunk, fxp_chunk, pack, params, patch::Patch, unpack, vst::Plugin};
use std::collections::BTreeMap;
use std::fmt::Write as _;

const SERUM: &str = r"C:\admin\plugins\serum64\Serum_x64.dll";

/// The path to write an output to, refused where it is or would be a preset.
fn output(path: &str) -> &str {
    let named = std::path::Path::new(path).extension().is_some_and(|e| e.eq_ignore_ascii_case("fxp"));
    let held = std::fs::read(path).is_ok_and(|b| b.starts_with(b"CcnK"));
    if named || held {
        eprintln!("{path} is a preset; serum-host writes over no preset.");
        std::process::exit(2);
    }
    path
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("check") && !args.iter().any(|a| a == "--shard") {
        return check_in_parallel(&args);
    }
    if args.first().map(String::as_str) == Some("read") {
        return read(&args[1]);
    }
    let dll = std::env::var("SERUM_DLL").unwrap_or_else(|_| SERUM.to_string());
    let rate = 44100.0;
    let plugin = Plugin::load(&dll, rate, 32).unwrap_or_else(|e| panic!("loading {dll}: {e}"));
    match args.first().map(String::as_str) {
        Some("params") => {
            // Optionally the steps, then which parameters.
            let steps: usize = args.get(2).map(|s| s.parse().unwrap()).unwrap_or(100);
            let only: Vec<usize> = args.iter().skip(3).map(|s| s.parse().unwrap()).collect();
            // A state to read the displays in, as SERUM_STATE names it (an LFO set free shows hertz).
            if let Ok(state) = std::env::var("SERUM_STATE") {
                let data = unpack(&plugin.chunk()).unwrap().data;
                plugin.set_chunk(&pack(&Chunk { state: std::fs::read(state).unwrap(), data }));
            }
            let mut out = String::new();
            for i in 0..plugin.param_count() {
                if !only.is_empty() && !only.contains(&i) {
                    continue;
                }
                let rest = plugin.get(i);
                let _ = write!(out, "{i}\t{}\t{rest}", plugin.param_name(i));
                for s in 0..=steps {
                    plugin.set(i, s as f32 / steps as f32);
                    let _ = write!(out, "\t{}", plugin.param_display(i));
                }
                plugin.set(i, rest);
                out.push('\n');
            }
            std::fs::write(output(&args[1]), out).unwrap();
        }
        Some("chunk") => {
            std::fs::write(output(&args[1]), plugin.chunk()).unwrap();
        }
        Some("resave") => {
            let file = std::fs::read(&args[1]).unwrap();
            plugin.set_chunk(fxp_chunk(&file).unwrap());
            std::fs::write(output(&args[2]), unpack(&plugin.chunk()).unwrap().state).unwrap();
        }
        Some("check") => {
            let shard = &args[args.iter().position(|a| a == "--shard").unwrap() + 1];
            let (i, n) = shard.split_once('/').unwrap();
            let save = args.iter().position(|a| a == "--save").map(|i| std::path::PathBuf::from(&args[i + 1]));
            check(&plugin, &args[1], i.parse().unwrap(), n.parse().unwrap(), save.as_deref());
        }
        Some("state") => {
            std::fs::write(output(&args[1]), unpack(&plugin.chunk()).unwrap().state).unwrap();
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
            std::fs::write(output(&args[1]), out).unwrap();
        }
        Some(cmd @ ("render" | "render-state")) => {
            let file = std::fs::read(&args[1]).unwrap();
            if cmd == "render" {
                plugin.set_chunk(fxp_chunk(&file).unwrap());
            } else {
                // The init patch's tables, with the state given.
                let data = unpack(&plugin.chunk()).unwrap().data;
                plugin.set_chunk(&pack(&Chunk { state: file, data }));
            }
            let num = |i: usize, d: f64| args.get(i).map(|s| s.parse().unwrap()).unwrap_or(d);
            // A key, or a chord's keys joined by +.
            let keys: Vec<u8> = args.get(3).map_or(vec![60], |k| k.split('+').map(|k| k.parse().unwrap()).collect());
            let vel = num(4, 100.0) as u8;
            let held = (num(5, 2.0) * rate) as usize;
            let tail = (num(6, 2.0) * rate) as usize;
            // Serum's effects sleep after a silence, as after a preset loads, and the first sound
            // that wakes them is lost: a delay at full wet passes none of the first note, and a
            // reverb past a size of about 0.5 none of the first few (at 0.6 the first, at 0.8 two,
            // at full four a second apart). So the notes are played once and then again, and
            // only the second time is kept, as a player hears a sound after the first; a tail
            // longer than the held and the tail given still sounds into it. SERUM_WAKE=0 keeps
            // the first time. A second of silence first, so that whatever runs at load settles.
            let wake = std::env::var("SERUM_WAKE").map_or(true, |v| v != "0");
            // The note kept begins on a bar, at 120 BPM, as an offline render's does, so that an
            // LFO synced and running free is at the same place in its cycle in both.
            let bar = 2 * rate as usize;
            let before = rate as usize + usize::from(wake) * (held + tail);
            let lead = rate as usize + (bar - before % bar) % bar;
            // Played this many times over, one note after another, each a held and a tail long.
            let times = num(7, 1.0) as usize;
            let played = times + usize::from(wake);
            let notes: Vec<_> = (0..played)
                .flat_map(|n| keys.iter().map(move |&key| (lead + n * (held + tail), key, vel, held)))
                .collect();
            let lead = lead + usize::from(wake) * (held + tail);
            let [l, r] = plugin.render(&notes, lead + times * (held + tail), 32);
            let spec = hound::WavSpec {
                channels: 2,
                sample_rate: rate as u32,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            };
            let mut w = hound::WavWriter::create(output(&args[2]), spec).unwrap();
            for t in lead..l.len() {
                w.write_sample(l[t]).unwrap();
                w.write_sample(r[t]).unwrap();
            }
            w.finalize().unwrap();
        }
        Some("phrase") => {
            // A phrase of notes that overlap or not, each key@start:held in seconds, joined by
            // commas, at velocity 100, played twice and the second kept, as render plays them,
            // its start on a bar: `serum-host phrase <preset.fxp> <out.wav> 48@0:1.5,60@0.5:1 <tail>`.
            plugin.set_chunk(fxp_chunk(&std::fs::read(&args[1]).unwrap()).unwrap());
            let notes: Vec<(f64, u8, f64)> = args[3]
                .split(',')
                .map(|note| {
                    let (key, rest) = note.split_once('@').unwrap();
                    let (start, held) = rest.split_once(':').unwrap();
                    (start.parse().unwrap(), key.parse().unwrap(), held.parse().unwrap())
                })
                .collect();
            let tail: f64 = args.get(4).map_or(2.0, |t| t.parse().unwrap());
            let length = notes.iter().map(|&(start, _, held)| start + held).fold(0.0, f64::max) + tail;
            let span = (length * rate) as usize;
            let bar = 2 * rate as usize;
            let first = rate as usize + (bar - (rate as usize) % bar) % bar;
            let kept = first + span + (bar - (first + span) % bar) % bar;
            let played: Vec<_> = [first, kept]
                .into_iter()
                .flat_map(|at| {
                    notes.iter().map(move |&(start, key, held)| {
                        (at + (start * rate) as usize, key, 100u8, (held * rate) as usize)
                    })
                })
                .collect();
            let [l, r] = plugin.render(&played, kept + span, 32);
            let spec = hound::WavSpec {
                channels: 2,
                sample_rate: rate as u32,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            };
            let mut w = hound::WavWriter::create(output(&args[2]), spec).unwrap();
            for t in kept..l.len() {
                w.write_sample(l[t]).unwrap();
                w.write_sample(r[t]).unwrap();
            }
            w.finalize().unwrap();
        }
        _ => eprintln!("serum-host params|map|state|render|phrase ..."),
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

/// Starts the copies, each checking its share, and gathers what they say.
fn check_in_parallel(args: &[String]) {
    use std::io::{BufRead, Write};
    let value = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].clone());
    let jobs: usize = value("--jobs").map(|j| j.parse().unwrap()).unwrap_or(12);
    let me = std::env::current_exe().unwrap();
    let children: Vec<_> = (0..jobs)
        .map(|i| {
            std::process::Command::new(&me)
                .args(["check", &args[1], "--shard", &format!("{i}/{jobs}")])
                .args(value("--save").map(|s| ["--save".to_string(), s]).into_iter().flatten())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let (send, receive) = std::sync::mpsc::channel::<(usize, Option<String>)>();
    let mut waits = Vec::new();
    for (i, mut child) in children.into_iter().enumerate() {
        let out = child.stdout.take().unwrap();
        let send = send.clone();
        waits.push(std::thread::spawn(move || {
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                send.send((i, Some(line))).unwrap();
            }
            let status = child.wait().unwrap();
            send.send((i, if status.success() { None } else { Some(format!("failed\t{status}")) })).unwrap();
        }));
    }
    drop(send);
    let mut log = value("--log").map(|f| std::io::BufWriter::new(std::fs::File::create(output(&f)).unwrap()));
    let mut wrong: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let mut last = vec![String::new(); jobs];
    let mut read = 0;
    let mut failed = Vec::new();
    for (i, line) in receive {
        let Some(line) = line else { continue };
        let parts: Vec<&str> = line.split('\t').collect();
        if let Some(log) = log.as_mut() {
            // The copies' lines are interleaved, so each disagreement is logged with its preset.
            match parts[0] {
                "wrong" => writeln!(log, "{line}\t{}", last[i]).unwrap(),
                "preset" => {}
                _ => writeln!(log, "{line}").unwrap(),
            }
        }
        match parts[0] {
            "preset" => {
                read += 1;
                last[i] = parts[1].to_string();
            }
            "wrong" => {
                let e = wrong.entry(parts[1].to_string()).or_insert((0, format!("{}: {}", last[i], parts[2])));
                e.0 += 1;
            }
            "failed" => failed.push(format!("copy {i} {}, last on {}", parts[1], last[i])),
            _ => {}
        }
    }
    for w in waits {
        w.join().unwrap();
    }
    println!("{read} presets read both ways, by {jobs} copies.");
    for f in &failed {
        println!("{f}");
    }
    for (what, (n, first)) in &wrong {
        println!("{what}: {n}, first in {first}");
    }
}

/// Compares the serum crate's reading of each preset with Serum's own: the parameters, the mod
/// slots, and the LFOs' points, as Serum holds them after loading the preset.
fn check(plugin: &Plugin, dir: &str, shard: usize, shards: usize, save: Option<&std::path::Path>) {
    let mut files = Vec::new();
    presets(std::path::Path::new(dir), &mut files);
    use std::io::Write as _;
    let f32_at = |b: &[u8], at: usize| f32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    let f64_at = |b: &[u8], at: usize| f64::from_le_bytes(b[at..at + 8].try_into().unwrap());
    let u32_at = |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    let note = |what: String, _file: &std::path::Path, detail: String| println!("wrong\t{what}\t{detail}");
    // Serum keeps what a preset does not hold from the one before it, the LFOs 5 to 8 of an older
    // preset among them, so each preset is loaded over the init patch, as into a fresh Serum.
    let init = plugin.chunk();
    for file in files.iter().skip(shard).step_by(shards) {
        let bytes = std::fs::read(file).unwrap();
        let Ok(chunk) = fxp_chunk(&bytes) else { continue };
        // Named before Serum is handed it, so that a preset Serum falls over on is known.
        println!("preset\t{}", file.display());
        std::io::stdout().flush().unwrap();
        let Ok(ours) = unpack(chunk).map_err(|e| e).and_then(|c| Patch::read(&c.state)) else {
            note("unreadable".into(), file, String::new());
            continue;
        };
        plugin.set_chunk(&init);
        plugin.set_chunk(chunk);
        let given = plugin.chunk();
        if let Some(save) = save {
            let to = save.join(file.strip_prefix(dir).unwrap()).with_extension("bin");
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, &given).unwrap();
        }
        let theirs = unpack(&given).unwrap().state;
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
                        note(
                            "mod source".into(),
                            file,
                            format!("slot {} ours {} Serum's {source}", slot + 1, m.source),
                        );
                    }
                    if m.aux != (u32_at(&theirs, at + 20) >> 16) as u16 {
                        note("mod aux".into(), file, format!("slot {}", slot + 1));
                    }
                    if m.destination != destination {
                        note("mod destination".into(), file, format!("slot {}", slot + 1));
                    }
                    if (m.amount - f32_at(&theirs, at + 4)).abs() > 1e-6
                        || (m.output - f32_at(&theirs, at + 8)).abs() > 1e-6
                    {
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
                note(
                    format!("LFO points, Serum's {count} segments"),
                    file,
                    format!("LFO {} ours {}", n + 1, lfo.points.len() - 1),
                );
                continue;
            }
            let off = lfo.points.iter().enumerate().any(|(p, pt)| {
                (pt.curve - f64_at(&theirs, fb + 8 * p)).abs() > 1e-9
                    || (pt.x - f64_at(&theirs, fb + 3_840 + 8 * p)).abs() > 1e-9
                    || (pt.value - (1.0 - f64_at(&theirs, fb + 7_680 + 8 * p))).abs() > 1e-9
            });
            if off {
                note(
                    format!("LFO point, LFO {} at version {:.4}", if n < 4 { "1-4" } else { "5-8" }, ours.version),
                    file,
                    format!("LFO {}", n + 1),
                );
            }
            let f = lfo.flags;
            for (name, ours, byte) in [
                ("free", f.free, 1),
                ("dotted", f.dotted, 2),
                ("triplet", f.triplet, 3),
                ("retrigger", f.retrigger, 4),
                ("envelope", f.envelope, 5),
            ] {
                if ours != (theirs[fb + 11_520 + byte] != 0) {
                    note(format!("LFO {name}"), file, format!("LFO {}", n + 1));
                }
            }
        }
    }
}

/// Says what the serum crate reads in a preset.
fn read(path: &str) {
    let file = std::fs::read(path).unwrap();
    let chunk = unpack(fxp_chunk(&file).unwrap()).unwrap();
    let p = Patch::read(&chunk.state).unwrap();
    println!("{} by {}, version {}, {} bytes", p.name, p.author, p.version, chunk.state.len());
    println!("tables: {:?}", p.tables);
    let port =
        params::PARAMS.iter().position(|q| q.0 == "PortTime").and_then(|i| p.params.get(i)).copied().unwrap_or(0.0);
    println!("mono {}, portamento {:.4} s, always {}", p.mono, 8.0 * f64::from(port).powi(5), p.glide_always);
    for m in &p.mods {
        let source = calmsynth_serum::patch::SOURCES.get(m.source as usize).copied().unwrap_or("?");
        println!(
            "slot {}: {source} to {} by {} out {}, aux {}, bipolar {}, {:?}",
            m.slot + 1,
            params::PARAMS[m.destination as usize].0,
            m.amount,
            m.output,
            m.aux,
            m.bipolar,
            m.aux_mode
        );
    }
    for (n, l) in p.lfos.iter().enumerate() {
        let pts: Vec<String> = l.points.iter().map(|q| format!("({:.3} {:.3} {:.2})", q.x, q.value, q.curve)).collect();
        println!("LFO {}: {:?}, {}", n + 1, l.flags, pts.join(" "));
    }
    for (letter, r) in ["A", "B"].iter().zip(&p.remaps) {
        let pts: Vec<String> = r.points.iter().map(|q| format!("({:.3} {:.3} {:.2})", q.x, q.value, q.curve)).collect();
        println!("remap {letter}: {}", pts.join(" "));
    }
    for (name, curve) in [("Velo", &p.velocity_curve), ("Note#", &p.note_curve)] {
        if let Some(curve) = curve {
            let every: Vec<String> = curve.iter().step_by(8).map(|v| format!("{v:.3}")).collect();
            println!("{name} curve, every 8th from 0: {}", every.join(" "));
        }
    }
}
