//! electra-host: plays Tone2 Electra X itself, its 64-bit VST2, so that the ports of its
//! modules can be heard against it (docs/electra.md, section 3). The plugin is the file
//! `--plugin` names, or the ELECTRA_X environment variable's.
//!
//! electra-host params <out.tsv>
//! electra-host sweep <out.tsv>
//! electra-host show <preset.fxp | -> Name ... [--set Name=value ...]
//! electra-host render <preset.fxp | -> <out.wav> [key velocity held tail] [--set Name=value ...]
//! electra-host check <folder>

use calmsynth_electra::{NAMES, PARAMS, Preset};
use calmsynth_serum::vst::Plugin;
use std::path::{Path, PathBuf};

const RATE: f64 = 48_000.0;
const BLOCK: usize = 64;

struct Electra {
    plugin: Plugin,
    _window: *mut std::ffi::c_void,
}

impl Electra {
    /// Electra loaded with its editor open in a window never shown: closed, it plays nothing.
    fn load(path: &str) -> Result<Electra, String> {
        // Electra shows a window of its own when its editor opens: on a desktop of its own it is
        // never on the player's screen.
        calmsynth_serum::vst::unseen_desktop()?;
        let plugin = Plugin::load(path, RATE, BLOCK)?;
        if plugin.param_count() != PARAMS {
            return Err(format!("{path} has {} parameters, not Electra X's {PARAMS}", plugin.param_count()));
        }
        let window = plugin.open_editor_hidden();
        Ok(Electra { plugin, _window: window })
    }

    /// A preset's chunk handed over as a host loads a preset, then time for Electra to take it.
    fn preset(&self, file: &[u8]) -> Result<(), String> {
        if !calmsynth_electra::is_electra_preset(file) {
            return Err("not an Electra X preset".into());
        }
        let size = u32::from_be_bytes(file[56..60].try_into().unwrap()) as usize;
        self.plugin.set_chunk(file.get(60..60 + size).ok_or("the fxp's chunk runs past its end")?);
        self.plugin.idle(0.4);
        Ok(())
    }

    fn display(&self, i: usize) -> String {
        self.plugin.param_display(i).trim().to_string()
    }

    /// Sets "Name=value": the value as Electra shows it (the first place in its range it shows
    /// that text), or after a colon its 0 to 1 ("Cutoff1=:0.25"). Of a name in every layer,
    /// the first layer's; "L2.Cutoff1" names another's.
    fn set(&self, spec: &str) -> Result<(), String> {
        let (name, value) = spec.split_once('=').ok_or_else(|| format!("\"{spec}\" is not Name=value"))?;
        let (layer, name) = match name.split_once('.') {
            Some((l, n)) if l.starts_with('L') => (l[1..].parse::<usize>().map_err(|_| format!("no layer {l}"))?.max(1) - 1, n),
            _ => (0, name),
        };
        let first = NAMES.iter().position(|&n| n == name).ok_or_else(|| format!("Electra has no parameter {name}"))?;
        let index = if first >= calmsynth_electra::GLOBALS { first + calmsynth_electra::LAYER * layer } else { first };
        if let Some(raw) = value.strip_prefix(':') {
            let v: f32 = raw.parse().map_err(|_| format!("\"{raw}\" is not a number"))?;
            self.plugin.set(index, v.clamp(0.0, 1.0));
            return Ok(());
        }
        for k in 0..=1024 {
            let v = k as f32 / 1024.0;
            self.plugin.set(index, v);
            if self.display(index).eq_ignore_ascii_case(value) || self.display(index).split_whitespace().next() == Some(value) {
                return Ok(());
            }
        }
        Err(format!("{name} never shows \"{value}\""))
    }
}

fn plugin_path(args: &mut Vec<String>) -> Result<String, String> {
    if let Some(at) = args.iter().position(|a| a == "--plugin") {
        let path = args.get(at + 1).cloned().ok_or("--plugin names no file")?;
        args.drain(at..at + 2);
        return Ok(path);
    }
    std::env::var("ELECTRA_X").map_err(|_| "say where ElectraX64.dll is, by --plugin or ELECTRA_X".into())
}

fn write_wav(path: &Path, out: &[Vec<f32>; 2]) -> Result<(), String> {
    let spec = hound::WavSpec { channels: 2, sample_rate: RATE as u32, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let mut w = hound::WavWriter::create(path, spec).map_err(|e| e.to_string())?;
    for i in 0..out[0].len() {
        w.write_sample(out[0][i]).map_err(|e| e.to_string())?;
        w.write_sample(out[1][i]).map_err(|e| e.to_string())?;
    }
    w.finalize().map_err(|e| e.to_string())
}

fn run() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let plugin = plugin_path(&mut args)?;
    let mut sets = Vec::new();
    while let Some(at) = args.iter().position(|a| a == "--set") {
        sets.push(args.get(at + 1).cloned().ok_or("--set names nothing")?);
        args.drain(at..at + 2);
    }
    let command = args.first().cloned().unwrap_or_default();
    match command.as_str() {
        "params" => {
            let electra = Electra::load(&plugin)?;
            let mut text = String::from("index\tname\tvalue\tshown\n");
            for i in 0..PARAMS {
                text += &format!("{i}\t{}\t{}\t{}\n", NAMES[i], electra.plugin.get(i), electra.display(i));
            }
            // Never over a file already there: a preset named here by mistake would be lost.
            let out = args.get(1).ok_or("params writes to a new file")?;
            if std::path::Path::new(out).exists() {
                return Err(format!("{out} is there already; params writes only a new file"));
            }
            std::fs::write(out, text).map_err(|e| e.to_string())
        }
        "show" => {
            // A preset (or - for Electra's own) after the sets: each parameter named on the line
            // swept through its range as Electra shows it there.
            let electra = Electra::load(&plugin)?;
            let preset = args.get(1).ok_or("show takes a preset, or -")?;
            if preset != "-" {
                electra.preset(&std::fs::read(preset).map_err(|e| format!("{preset}: {e}"))?)?;
            }
            for set in &sets {
                electra.set(set)?;
            }
            for name in &args[2..] {
                let index = NAMES.iter().position(|n| n == name).ok_or_else(|| format!("no parameter {name}"))?;
                let was = electra.plugin.get(index);
                let mut line = format!("{name} (now {was:.4}, {}):", electra.display(index));
                let mut last = String::new();
                for k in 0..=64 {
                    electra.plugin.set(index, k as f32 / 64.0);
                    let shown = electra.display(index);
                    if shown != last {
                        line += &format!(" {:.4}={shown}", k as f32 / 64.0);
                        last = shown;
                    }
                }
                electra.plugin.set(index, was);
                println!("{line}");
            }
            Ok(())
        }
        "sweep" => {
            // Each parameter's range in 256 steps, and where what it shows changes.
            let electra = Electra::load(&plugin)?;
            let mut text = String::from("index\tname\tvalue\tshown\n");
            for i in 0..PARAMS {
                let was = electra.plugin.get(i);
                let mut last = None;
                for k in 0..=256 {
                    let v = k as f32 / 256.0;
                    electra.plugin.set(i, v);
                    let shown = electra.display(i);
                    if last.as_ref() != Some(&shown) {
                        text += &format!("{i}\t{}\t{v}\t{shown}\n", NAMES[i]);
                        last = Some(shown);
                    }
                }
                electra.plugin.set(i, was);
            }
            std::fs::write(args.get(1).ok_or("sweep writes to a file")?, text).map_err(|e| e.to_string())
        }
        "render" => {
            let preset = args.get(1).ok_or("render takes a preset, or - for Electra's own")?;
            let out = PathBuf::from(args.get(2).ok_or("render writes to a file")?);
            let number = |i: usize, default: f64| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(default);
            let (key, velocity, held, tail) = (number(3, 60.0) as u8, number(4, 100.0) as u8, number(5, 2.0), number(6, 2.0));
            let electra = Electra::load(&plugin)?;
            if preset != "-" {
                electra.preset(&std::fs::read(preset).map_err(|e| format!("{preset}: {e}"))?)?;
            }
            for set in &sets {
                electra.set(set)?;
            }
            electra.plugin.idle(0.2);
            // Half a second before the note, as a host has, then cut off.
            let pre = (0.5 * RATE) as usize;
            // The note on a bar line where any arpeggiator following the song begins
            // its pattern, as a host playing from the song's start has it.
            electra.plugin.start_at(256.0 - 0.5 * 2.0);
            let length = pre + ((held + tail) * RATE) as usize;
            let mut sound = electra.plugin.render(&[(pre, key, velocity, (held * RATE) as usize)], length, BLOCK);
            for c in &mut sound {
                c.drain(..pre);
            }
            write_wav(&out, &sound)
        }
        "batch" => {
            // Renders one to a line of a file, Electra loaded once: preset, out, key, velocity,
            // held, tail, then the sets, separated by tabs. Each loads its preset afresh first.
            let jobs = std::fs::read_to_string(args.get(1).ok_or("batch takes a file of renders")?)
                .map_err(|e| e.to_string())?;
            let electra = Electra::load(&plugin)?;
            for line in jobs.lines().filter(|l| !l.trim().is_empty()) {
                let f: Vec<&str> = line.split('\t').collect();
                if f.len() < 6 {
                    return Err(format!("\"{line}\" is not preset, out, key, velocity, held, tail, sets"));
                }
                let number = |i: usize| f[i].parse::<f64>().map_err(|_| format!("\"{}\" is not a number", f[i]));
                // The key: a key; "a>b", key a held and key b over its second half, legato; or
                // "a^bend", key a with the pitch bend (0 to 16383) sent before it; "a+b+c", the
                // keys held together.
                let chord: Vec<u8> = if f[2].contains('+') {
                    f[2].split('+').map(|k| k.parse::<u8>().map_err(|e| e.to_string())).collect::<Result<_, _>>()?
                } else {
                    Vec::new()
                };
                let (key, second, bend) = if let Some(&first) = chord.first() {
                    (first, None, None)
                } else if let Some((a, b)) = f[2].split_once('>') {
                    (a.parse::<u8>().map_err(|e| e.to_string())?, Some(b.parse::<u8>().map_err(|e| e.to_string())?), None)
                } else if let Some((a, b)) = f[2].split_once('^') {
                    (a.parse::<u8>().map_err(|e| e.to_string())?, None, Some(b.parse::<u16>().map_err(|e| e.to_string())?))
                } else {
                    (number(2)? as u8, None, None)
                };
                let (velocity, held, tail) = (number(3)? as u8, number(4)?, number(5)?);
                electra.preset(&std::fs::read(f[0]).map_err(|e| format!("{}: {e}", f[0]))?)?;
                for set in &f[6..] {
                    electra.set(set)?;
                }
                electra.plugin.idle(0.2);
                let pre = (0.5 * RATE) as usize;
                electra.plugin.start_at(256.0 - 0.5 * 2.0);
                let length = pre + ((held + tail) * RATE) as usize;
                let mut notes = vec![(pre, key, velocity, (held * RATE) as usize)];
                for &k in chord.iter().skip(1) {
                    notes.push((pre, k, velocity, (held * RATE) as usize));
                }
                if let Some(b) = second {
                    notes.push((pre + (0.5 * held * RATE) as usize, b, velocity, (0.5 * held * RATE) as usize));
                }
                // The bend is set each time, at the centre unless asked, as Electra keeps it from
                // one preset to the next.
                let b = bend.unwrap_or(8192);
                let messages = [(pre / 2, [0xE0, (b & 0x7f) as u8, (b >> 7) as u8])];
                let mut sound = electra.plugin.render_with(&notes, &messages, length, BLOCK);
                for c in &mut sound {
                    c.drain(..pre);
                }
                write_wav(Path::new(f[1]), &sound)?;
                println!("{}", f[1]);
            }
            Ok(())
        }
        "check" => {
            // Every preset under a folder read here and loaded into Electra: its parameters as
            // Electra holds them against the file's.
            let folder = PathBuf::from(args.get(1).ok_or("check takes a folder")?);
            let mut files = Vec::new();
            let mut todo = vec![folder];
            while let Some(dir) = todo.pop() {
                for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        todo.push(path);
                    } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("fxp")) {
                        files.push(path);
                    }
                }
            }
            files.sort();
            let electra = Electra::load(&plugin)?;
            let mut changed = vec![0usize; PARAMS];
            for path in &files {
                let file = std::fs::read(path).map_err(|e| e.to_string())?;
                let read = Preset::read(&file).map_err(|e| format!("{}: {e}", path.display()))?;
                electra.preset(&file)?;
                for (i, n) in changed.iter_mut().enumerate() {
                    if (electra.plugin.get(i) - read.params[i]).abs() > 1e-6 {
                        *n += 1;
                    }
                }
            }
            println!("{} presets; parameters Electra holds otherwise than written:", files.len());
            for (i, n) in changed.iter().enumerate().filter(|(_, n)| **n > 0) {
                println!("{i}\t{}\t{n}", NAMES[i]);
            }
            Ok(())
        }
        _ => Err("electra-host params | sweep | render | check; see its header".into()),
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("electra-host: {e}");
        std::process::exit(1);
    }
}
