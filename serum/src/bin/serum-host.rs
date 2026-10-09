//! Hosts Serum to measure it. Commands:
//!
//! * `params <out.tsv>`: every parameter's name, and what it shows at 0 to 1 in steps of 0.01.
//! * `map <out.tsv>`: where in the state block each parameter is written, and as what.
//! * `render <preset.fxp> <out.wav> [key velocity held tail times]`: plays a note through it, held and
//!   tail in seconds, as many times over as asked.
//! * `render-state <state.bin> <out.wav> [...]`: the same from an unpacked state block.
//! * `chunk <out.bin>`: the init patch's chunk as Serum gives it.
//! * `resave <preset.fxp> <out.bin>`: the state Serum gives after loading a preset.
//! * `state <out.bin>`: the unpacked state block of Serum's init patch.

use calmsynth_serum::{Chunk, fxp_chunk, pack, unpack, vst::Plugin};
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
