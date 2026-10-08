//! Taps: a module's input or output listened to through a rendering, and what it did, said.

use std::path::Path;

use calmsynth_engine::{Document, End, Map, ModuleId, Tapped};
use calmsynth_protocol::Patch;

use crate::analysis;
use crate::play::Trace;
use crate::said::Said;
use crate::show;

/// A port to listen to, and how it is said.
pub struct Tap {
    pub tapped: Tapped,
    /// "\"filter1\" cutoff", as the player names it.
    pub name: String,
    /// "input, in hertz", or "output".
    pub what: String,
}

/// The port a player names: a module, then one of its inputs or outputs, then optionally "in" or
/// "out" where the module has an input and an output of the name; the output is taken where it
/// is not said. "filter1 cutoff", "voice sum audio in", "#3 out".
pub fn parse(patch: &Patch, text: &str) -> Result<Tap, String> {
    // The module may be quoted, as everywhere else on the command line: "'kick gate' out".
    let text = text.trim();
    if let Some(quote) = text.chars().next().filter(|c| *c == '\'' || *c == '"') {
        if let Some((module, rest)) = text[1..].split_once(quote) {
            let found = show::find_module(patch, module)?;
            let unquoted = format!("{} {}", found.name, rest.trim());
            return parse(patch, &unquoted);
        }
    }
    let whole: Vec<&str> = text.split_whitespace().collect();
    let side = match whole.last().map(|w| w.to_ascii_lowercase()) {
        Some(w) if w == "in" || w == "input" => Some(true),
        Some(w) if w == "out" || w == "output" => Some(false),
        _ => None,
    };
    // A last word of "in" or "out" says which side, unless no port is found that way and the
    // word is the port's own name, as a function's output "out" is: "free fn1 out".
    let mut tries = vec![(whole.clone(), None)];
    if side.is_some() && whole.len() > 2 {
        tries.insert(0, (whole[..whole.len() - 1].to_vec(), side));
    }
    let mut refused = None;
    for (words, side) in tries {
        match parse_words(patch, &words, side) {
            Ok(tap) => return Ok(tap),
            Err(reason) => refused.get_or_insert(reason),
        };
    }
    Err(refused.unwrap_or_else(|| "a tap is a module and then one of its inputs or outputs".into()))
}

fn parse_words(patch: &Patch, words: &[&str], side: Option<bool>) -> Result<Tap, String> {
    let mut refused = None;
    for split in (1..words.len()).rev() {
        let (module, port) = (words[..split].join(" "), words[split..].join(" "));
        let Ok(found) = show::find_module(patch, &module) else { continue };
        let input = show::find_input(found, &port);
        let output = show::find_output(found, &port);
        let take_input = match (side, &input, &output) {
            (Some(true), Ok(_), _) => true,
            (Some(false), _, Ok(_)) => false,
            (None, _, Ok(_)) => false,
            (None, Ok(_), Err(_)) => true,
            _ => {
                refused = Some(format!(
                    "\"{}\" has no {} called \"{port}\"; its inputs are {}, and its outputs {}",
                    found.name,
                    match side {
                        Some(true) => "input",
                        Some(false) => "output",
                        None => "input or output",
                    },
                    list(found.inputs.iter().map(|i| i.name.as_str())),
                    list(found.outputs.iter().map(|o| o.name.as_str())),
                ));
                continue;
            }
        };
        let end = End {
            module: ModuleId::from_number(found.id),
            port: if take_input { input? } else { output? } as usize,
        };
        let (tapped, port_name, what) = if take_input {
            let input = &found.inputs[end.port];
            let unit = if input.unit.is_empty() {
                String::new()
            } else {
                format!(", in {}", input.unit)
            };
            (Tapped::Input(end), &input.name, format!("input as the module hears it{unit}"))
        } else {
            (Tapped::Output(end), &found.outputs[end.port].name, "output".to_string())
        };
        return Ok(Tap {
            tapped,
            name: format!("\"{}\" {port_name}", found.name),
            what,
        });
    }
    if let Some(refused) = refused {
        return Err(refused);
    }
    // No module began it: say so, and the modules there are, as naming one would.
    let first = words.first().copied().unwrap_or_default();
    match show::find_module(patch, first) {
        Err(no_module) => Err(format!("{no_module}; a tap is a module and then one of its inputs or outputs, such as \"filter1 cutoff\"")),
        Ok(_) => Err(format!(
            "a tap is a module and then one of its inputs or outputs, such as \"filter1 cutoff\"; \"{}\" names none",
            words.join(" ")
        )),
    }
}

/// Says a tapped input in the units the module is given it in, which an input's map changes: a
/// pitch is summed in semitones and heard in hertz, and an input in dB is heard as the gain the
/// dB are, a plain multiplier.
pub fn in_units_heard(tap: &mut Tap, document: &Document) {
    let Tapped::Input(end) = tap.tapped else { return };
    let Some(spec) = document.spec(end.module) else { return };
    let heard = match spec.inputs().get(end.port).map(|input| input.map) {
        Some(Map::Pitch { .. }) => ", in Hz",
        Some(Map::Decibels) => ", as the gain its dB are",
        _ => return,
    };
    tap.what = format!("input as the module hears it{heard}");
}

fn list<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let names: Vec<_> = names.collect();
    if names.is_empty() { "none".into() } else { names.join(", ") }
}

/// A key's name, C4 being key 60.
fn key_name(key: u8) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", NAMES[usize::from(key % 12)], i32::from(key / 12) - 1)
}

/// A number to four figures, without a tail of noughts.
fn number(value: f64) -> String {
    if !value.is_finite() {
        return "not finite".into();
    }
    if value == 0.0 {
        return "0".into();
    }
    let digits = (3 - value.abs().log10().floor() as i32).max(0) as usize;
    let text = format!("{value:.digits$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    };
    if text == "-0" { "0".into() } else { text }
}

/// The seconds after a trace's start it is told at, as far as it lasts.
const TOLD_AT: [f64; 15] = [
    0.0, 0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0,
];

/// What one side of a trace did, in words, without saying when it was.
fn side(samples: &[f32], rate: u32) -> String {
    let rate_f = f64::from(rate);
    let not_finite = samples.iter().filter(|s| !s.is_finite()).count();
    let finite: Vec<f64> = samples.iter().filter(|s| s.is_finite()).map(|&s| f64::from(s)).collect();
    if finite.is_empty() {
        return "not finite throughout".into();
    }
    let at_most = |better: fn(f64, f64) -> bool| {
        let mut best = 0;
        for (n, s) in samples.iter().enumerate() {
            if s.is_finite() && (!samples[best].is_finite() || better(f64::from(*s), f64::from(samples[best]))) {
                best = n;
            }
        }
        best
    };
    let (high, low) = (at_most(|a, b| a > b), at_most(|a, b| a < b));
    let (highest, lowest) = (f64::from(samples[high]), f64::from(samples[low]));
    // A number a millionth of the signal's size is its nought, as a sine's at its crossing.
    let size = highest.abs().max(lowest.abs());
    let number = |value: f64| number(if value.abs() < size * 1e-6 { 0.0 } else { value });
    let mean = finite.iter().sum::<f64>() / finite.len() as f64;
    let mut text = if number(highest) == number(lowest) {
        format!("steady at {}", number(highest))
    } else {
        let mut text = format!(
            "from {} to {}, mean {}; lowest at {:.3} s, highest at {:.3} s; at ",
            number(lowest),
            number(highest),
            number(mean),
            low as f64 / rate_f,
            high as f64 / rate_f,
        );
        let length = samples.len() as f64 / rate_f;
        let told: Vec<String> = TOLD_AT
            .iter()
            .filter(|&&t| t < length)
            .map(|&t| format!("{t} s {}", number(f64::from(samples[(t * rate_f) as usize]))))
            .chain(std::iter::once(format!(
                "the end {}",
                number(f64::from(samples[samples.len() - 1]))
            )))
            .collect();
        text.push_str(&told.join(", "));
        text.push_str(&repeats(samples, rate));
        text
    };
    if not_finite > 0 {
        text.push_str(&format!("; {not_finite} samples not finite"));
    }
    text
}

/// Whether a signal repeats, and how often: at a pitch, as a sound does, or slowly, as an LFO
/// does; said after a semicolon, or nothing where it does not.
fn repeats(samples: &[f32], rate: u32) -> String {
    let mut said = String::new();
    let mean = samples.iter().filter(|s| s.is_finite()).map(|&s| f64::from(s)).sum::<f64>()
        / samples.len() as f64;
    let centred: Vec<f32> = samples
        .iter()
        .map(|&s| if s.is_finite() { (f64::from(s) - mean) as f32 } else { 0.0 })
        .collect();
    if let Some(pitch) = analysis::pitch(&centred, rate, 0, centred.len()) {
        if pitch.hertz > 0.0 && pitch.periodicity > 0.8 {
            // What moves slowly within a sound is the modulation spectrum's to find, not this.
            return format!(
                "; repeats at {} Hz, {}, periodicity {:.2}",
                number(pitch.hertz),
                pitch.note,
                pitch.periodicity
            );
        }
    }
    // Slowly: smoothed by a mean over a millisecond taken three times, near enough a Gaussian,
    // which leaves little above 300 Hz to fold down, then a sample a millisecond; and one
    // period of YIN over all of it, the longest half the trace, so that at least two periods
    // are heard.
    const SLOW_RATE: usize = 1000;
    let block = (rate as usize / SLOW_RATE).max(1);
    let mut smooth: Vec<f64> = centred.iter().map(|&s| f64::from(s)).collect();
    for _ in 0..3 {
        smooth = running_mean(&smooth, block);
    }
    let slow: Vec<f32> = smooth.iter().step_by(block).map(|&s| s as f32).collect();
    let longest = slow.len() / 2;
    let shortest = SLOW_RATE / 30;
    if longest > shortest + 2 {
        let mut transform = analysis::Transform::new(analysis::bits_for(slow.len() + longest));
        if let Some((period, periodicity)) = analysis::yin(&slow, longest, shortest, &mut transform) {
            if periodicity > 0.8 {
                let seconds = period * block as f64 / f64::from(rate);
                said.push_str(&format!(
                    "; repeats every {} s, {} Hz, periodicity {:.2}",
                    number(seconds),
                    number(1.0 / seconds),
                    periodicity
                ));
            }
        }
    }
    said
}

/// The mean of each `length` samples about each sample, as far as there are samples.
fn running_mean(samples: &[f64], length: usize) -> Vec<f64> {
    let sums: Vec<f64> = std::iter::once(0.0)
        .chain(samples.iter().scan(0.0, |sum, &x| {
            *sum += x;
            Some(*sum)
        }))
        .collect();
    let half = length / 2;
    (0..samples.len())
        .map(|n| {
            let (from, to) = (n.saturating_sub(half), (n + length - half).min(samples.len()));
            (sums[to] - sums[from]) / (to - from) as f64
        })
        .collect()
}

/// What a trace did, both sides, without saying when or whose it was.
fn body(trace: &Trace, rate: u32) -> String {
    let left = side(&trace.left, rate);
    if trace.left == trace.right {
        left
    } else {
        format!("left {left}; right {}", side(&trace.right, rate))
    }
}

/// What the taps heard, as a tree: a branch for each tap, under it a line for its global trace,
/// or one for each note, notes alike said once with the others named.
pub fn said(taps: &[Tap], traces: &[Trace], rate: u32) -> Vec<Said> {
    let mut said = Vec::new();
    for (index, tap) in taps.iter().enumerate() {
        let of: Vec<&Trace> = traces.iter().filter(|t| t.tap == index).collect();
        if of.is_empty() {
            said.push(Said::leaf(format!(
                "tap {}, {}: heard nothing",
                tap.name, tap.what
            )));
            continue;
        }
        let mut heard: Vec<(String, Vec<String>)> = Vec::new();
        for trace in of {
            let start = trace.start as f64 / f64::from(rate);
            let end = start + trace.left.len() as f64 / f64::from(rate);
            let whose = match trace.voice {
                Some(voice) => format!("{} from {start:.3} s to {end:.3} s", key_name(voice.key)),
                None => format!("from {start:.3} s to {end:.3} s"),
            };
            let body = body(trace, rate);
            match heard.iter_mut().find(|(b, _)| *b == body) {
                Some((_, whose_too)) => whose_too.push(whose),
                None => heard.push((body, vec![whose])),
            }
        }
        let notes = heard
            .into_iter()
            .map(|(body, whose)| {
                let mut line = format!("{}: {body}", whose[0]);
                if whose.len() > 1 {
                    const NAMED: usize = 8;
                    let others: Vec<&str> =
                        whose[1..].iter().take(NAMED).map(String::as_str).collect();
                    line.push_str(&format!(
                        ". Alike for {} more: {}{}",
                        whose.len() - 1,
                        others.join("; "),
                        if whose.len() - 1 > NAMED {
                            "; and more"
                        } else {
                            ""
                        }
                    ));
                }
                Said::leaf(line)
            })
            .collect();
        said.push(Said::branch(
            format!("tap {}, {}", tap.name, tap.what),
            notes,
        ));
    }
    said
}

/// Writes each trace as a WAV file in `folder`, its numbers as they are, named for its tap and
/// note; says each file written.
pub fn write(folder: &Path, taps: &[Tap], traces: &[Trace], rate: u32) -> Result<(), String> {
    std::fs::create_dir_all(folder)
        .map_err(|error| format!("could not make {}: {error}", folder.display()))?;
    let mut counts = std::collections::HashMap::new();
    for trace in traces {
        let tap = &taps[trace.tap];
        let mut name: String = tap
            .name
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-')
            .collect();
        if let Some(voice) = trace.voice {
            name.push(' ');
            name.push_str(&key_name(voice.key).replace('#', " sharp"));
        }
        let count = counts.entry(name.clone()).or_insert(0);
        *count += 1;
        if *count > 1 {
            name.push_str(&format!(" {count}"));
        }
        let path = folder.join(format!("{}.wav", name.trim()));
        calmsynth_render::wav::write(&path, rate, &trace.left, &trace.right)
            .map_err(|error| format!("could not write {}: {error}", path.display()))?;
        println!("tap written: {}", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_to_four_figures() {
        assert_eq!(number(800.0), "800");
        assert_eq!(number(1234.567), "1235");
        assert_eq!(number(0.250_04), "0.25");
        assert_eq!(number(-3.14159), "-3.142");
        assert_eq!(number(0.0), "0");
    }

    /// A port named "out" or "in" is found, the last word being the port and not the side,
    /// where "free fn1 out" once read "out" as the side and "free" as the module.
    #[test]
    fn a_port_named_out_is_tapped_by_its_name() {
        use calmsynth_engine::modules::Function;
        let mut patch = calmsynth_engine::Document::new();
        let function = patch.add(Function::identity());
        patch.rename(function, "free fn1").unwrap();
        let said = calmsynth_editing::patch_message(&patch, None, 0, 0).patch;
        let _ = function;
        let out = parse(&said, "free fn1 out").unwrap();
        assert!(out.what.starts_with("output") && out.name.contains("free fn1"), "{} {}", out.name, out.what);
        let x = parse(&said, "free fn1 x").unwrap();
        assert!(x.what.starts_with("input"), "{}", x.what);
        let out_out = parse(&said, "free fn1 out out").unwrap();
        assert!(out_out.what.starts_with("output"), "{}", out_out.what);
        assert!(parse(&said, "free fn1 nothing").is_err());
    }

    #[test]
    fn keys_named() {
        assert_eq!(key_name(60), "C4");
        assert_eq!(key_name(69), "A4");
        assert_eq!(key_name(49), "C#3");
    }

    #[test]
    fn a_slow_sine_repeats_at_its_rate() {
        let rate = 48_000;
        let samples: Vec<f32> = (0..rate * 2)
            .map(|n| (std::f64::consts::TAU * 4.0 * n as f64 / f64::from(rate)).sin() as f32)
            .collect();
        let said = repeats(&samples, rate);
        assert!(said.contains("every 0.25 s, 4 Hz"), "{said}");
    }

    #[test]
    fn a_saw_repeats_at_its_pitch_alone() {
        let rate = 48_000;
        let samples: Vec<f32> = (0..rate)
            .map(|n| (2.0 * (130.81 * n as f64 / f64::from(rate)).fract() - 1.0) as f32)
            .collect();
        let said = repeats(&samples, rate);
        assert!(said.contains("C3"), "{said}");
        assert!(!said.contains("every"), "{said}");
    }

    #[test]
    fn a_fall_does_not_repeat() {
        let rate = 48_000;
        let samples: Vec<f32> = (0..rate).map(|n| (-(n as f32) / 4800.0).exp()).collect();
        assert_eq!(repeats(&samples, rate), "");
    }
}
