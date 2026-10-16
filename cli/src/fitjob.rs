//! The fitter as the controller runs it (docs/cli/analysis.md, section 10.3): the whole fit read from
//! a JSON file, `fit --setup <file>`, and what it does said a line of JSON at a time, for the
//! controller to show and speak. Nothing is kept: the last line says what was found, and the
//! controller writes it into the patch, or does not. A line `stop` on its input stops it early,
//! at the end of the generation it is in, and it says what it had found.
//!
//! Each parameter has a range, an expected value it starts from (where it stands, unless
//! given), and a confidence: how far the first candidates stray along it, low 0.35, middle
//! 0.15, high 0.05 of its range. What it says of a parameter each generation: where the cloud's
//! middle is, and the best's; how far the cloud still spreads along it, as a share of its
//! range; how far the score follows it among the generation's candidates, smoothed over
//! generations; and from those, in words, settled, searching, or making little difference.

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::analysis::Sound;
use crate::cmaes;
use crate::fit::{self, Parameter, Target};
use crate::knob;
use crate::session::Session;
use crate::tablefit;

/// Set by `stop` on the input, or by the time running out.
static STOP: AtomicBool = AtomicBool::new(false);

#[derive(Deserialize)]
pub struct Setup {
    pub targets: Vec<SetupTarget>,
    #[serde(default)]
    pub parameters: Vec<SetupParameter>,
    #[serde(default)]
    pub choices: Vec<SetupChoice>,
    #[serde(default)]
    pub table: Option<SetupTable>,
    /// Minutes the whole fit may take.
    #[serde(default = "three")]
    pub minutes: f64,
    #[serde(default)]
    pub worst: bool,
    #[serde(default = "yes")]
    pub level: bool,
    #[serde(default = "yes")]
    pub align: bool,
    #[serde(default = "one")]
    pub seed: u64,
    /// Threads to play on; 0 for all.
    #[serde(default)]
    pub threads: usize,
    #[serde(default = "one_second")]
    pub length: f64,
    #[serde(default = "velocity")]
    pub velocity: f32,
    /// Where the best is written to be heard as it improves; nowhere where none.
    #[serde(default)]
    pub listen: Option<PathBuf>,
}

fn three() -> f64 {
    3.0
}
fn yes() -> bool {
    true
}
fn one() -> u64 {
    1
}
fn one_second() -> f64 {
    1.0
}
fn velocity() -> f32 {
    0.8
}

#[derive(Deserialize)]
pub struct SetupTarget {
    /// The note as --notes writes a step: "C4:0.95".
    pub note: String,
    pub file: PathBuf,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    Low,
    Middle,
    High,
}

impl Confidence {
    /// How far the first candidates stray, as a share of the range.
    pub fn spread(self) -> f64 {
        match self {
            Confidence::Low => 0.35,
            Confidence::Middle => 0.15,
            Confidence::High => 0.05,
        }
    }
}

#[derive(Deserialize)]
pub struct SetupParameter {
    /// The module, or "macro".
    pub module: String,
    /// Its input, its setting, or the macro's number.
    pub what: String,
    pub low: f64,
    pub high: f64,
    #[serde(default)]
    pub expected: Option<f64>,
    #[serde(default = "middle")]
    pub confidence: Confidence,
}

fn middle() -> Confidence {
    Confidence::Middle
}

#[derive(Deserialize)]
pub struct SetupChoice {
    pub module: String,
    pub setting: String,
    /// The options allowed; every option where none.
    #[serde(default)]
    pub options: Vec<String>,
}

#[derive(Deserialize)]
pub struct SetupTable {
    pub module: String,
    #[serde(default = "eight")]
    pub frames: usize,
    #[serde(default = "smooth")]
    pub smooth: f64,
    #[serde(default)]
    pub levels: bool,
    #[serde(default)]
    pub until: Option<f64>,
    #[serde(default = "harmonics")]
    pub harmonics: usize,
}

fn eight() -> usize {
    8
}
fn smooth() -> f64 {
    0.1
}
fn harmonics() -> usize {
    256
}

/// A parameter as said each generation.
#[derive(Serialize)]
struct Said {
    name: String,
    /// Where the cloud's middle is, and the best so far, in the parameter's units.
    heading: f64,
    best: f64,
    unit: String,
    /// How far the cloud spreads along it, as a share of its range.
    spread: f64,
    /// How far the score follows it among the candidates, from 0 to 1, smoothed.
    follows: f64,
    /// "settled", "searching", or "little difference".
    state: &'static str,
}

/// One line of what the fit is doing.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Line {
    Started {
        parameters: usize,
        notes: usize,
        population: usize,
        budget: usize,
        combinations: usize,
        table: Option<String>,
        pitches: Vec<f64>,
    },
    Choice {
        options: String,
        /// Of where it began, or none where it could not be played.
        value: Option<f64>,
        done: usize,
        of: usize,
    },
    Generation {
        number: usize,
        evaluations: usize,
        budget: usize,
        /// The fit's measure of the best, 1 where it began.
        best: f64,
        /// The heard distance of the best in dB, worked out every few generations.
        heard: Option<f64>,
        seconds: f64,
        parameters: Vec<Said>,
    },
    /// The best so far, written to be heard, as it has changed much.
    Listen {
        file: PathBuf,
        best: f64,
        heard: f64,
    },
    Done {
        stopped: String,
        best: f64,
        evaluations: usize,
        seconds: f64,
        /// Each parameter's value, and the command that sets it.
        parameters: Vec<Found>,
        choices: Vec<Chosen>,
        /// The table, written to this file, where one was fitted.
        table: Option<PathBuf>,
        notes: Vec<NoteResult>,
    },
    Error {
        message: String,
    },
}

#[derive(Serialize)]
struct Found {
    module: String,
    what: String,
    value: f64,
    command: String,
}

#[derive(Serialize)]
struct Chosen {
    module: String,
    setting: String,
    option: String,
}

#[derive(Serialize)]
struct NoteResult {
    note: String,
    heard_before: f64,
    heard_after: f64,
}

fn say(line: &Line) {
    if let Ok(text) = serde_json::to_string(line) {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{text}");
        let _ = out.flush();
    }
}

/// Runs a fit from its setup, saying each step; any refusal is said as a line too.
pub fn run(session: &mut dyn Session, path: &std::path::Path) -> Result<(), String> {
    match fit_from(session, path) {
        Ok(()) => Ok(()),
        Err(message) => {
            say(&Line::Error { message: message.clone() });
            Err(message)
        }
    }
}

/// Pearson's correlation of two series, 0 where either does not move.
fn correlation(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len().min(b.len()) as f64;
    if n < 2.0 {
        return 0.0;
    }
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        ab += (x - ma) * (y - mb);
        aa += (x - ma) * (x - ma);
        bb += (y - mb) * (y - mb);
    }
    if aa <= 0.0 || bb <= 0.0 { 0.0 } else { ab / (aa * bb).sqrt() }
}

fn fit_from(session: &mut dyn Session, path: &std::path::Path) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let setup: Setup = serde_json::from_str(&text).map_err(|e| format!("the setup cannot be read: {e}"))?;
    fit::THREADS.store(setup.threads, Ordering::Relaxed);
    // Found in the copy that is played, numbered as it is, not as the instance is.
    let (document, patch) = session.copy()?;
    let macros = session.macros();

    let mut parameters = Vec::new();
    let mut spreads = Vec::new();
    for p in &setup.parameters {
        let found = knob::find(&patch, &macros, &p.module, &p.what)?.ok_or_else(|| {
            format!("\"{}\" \"{}\" is not a number; choose among its options instead", p.module, p.what)
        })?;
        if p.low >= p.high {
            return Err(format!("{}: a range runs from the lower to the higher", found.full));
        }
        let mut parameter = Parameter { ratio: knob::by_ratio(&found.unit, p.low), found, low: p.low, high: p.high };
        if let Some(expected) = p.expected {
            parameter.found.now = expected;
        }
        spreads.push(p.confidence.spread());
        parameters.push(parameter);
    }
    let choices = setup
        .choices
        .iter()
        .map(|c| {
            let text = if c.options.is_empty() {
                format!("{} {}", c.module, c.setting)
            } else {
                format!("{} {}={}", c.module, c.setting, c.options.join(","))
            };
            crate::fit_choice(&patch, &text)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let combinations: usize = choices.iter().map(|c| c.options.len()).product();
    if combinations > 64 {
        return Err(format!("{combinations} combinations of choices is more than 64"));
    }
    let targets = setup
        .targets
        .iter()
        .map(|t| {
            let played = crate::play::notes(t.note.trim(), setup.length, 0.0, setup.velocity)?;
            Ok(Target::new(t.note.trim().to_string(), played, Sound::read(&t.file)?))
        })
        .collect::<Result<Vec<_>, String>>()?;
    if targets.is_empty() {
        return Err("a fit has a target or more".into());
    }
    if parameters.is_empty() && setup.table.is_none() && choices.is_empty() {
        return Err("choose something to fit".into());
    }
    let table = setup
        .table
        .as_ref()
        .map(|t| tablefit::TableFit::new(&patch, &t.module, t.frames, t.smooth, t.levels, t.until))
        .transpose()?;
    let prepared = match (&table, &setup.table) {
        (Some(t), Some(s)) => Some(tablefit::prepare(t, &targets, s.harmonics)?),
        _ => None,
    };
    let aim = table.as_ref().zip(prepared.as_ref());

    // The spread of each parameter: the widest is the step, the others a share of it.
    let sigma = spreads.iter().copied().fold(0.0, f64::max).max(1e-6);
    let n = parameters.len();
    let population = cmaes::population(n.max(1));
    let mut settings = fit::Settings {
        align: setup.align,
        level: setup.level,
        worst: setup.worst,
        options: cmaes::Options {
            sigma,
            budget: usize::MAX,
            population: Some(population),
            seed: setup.seed,
            tolerance: 1e-4,
            scales: Some(spreads.iter().map(|s| s / sigma).collect()),
            stop: Some(&STOP),
        },
    };

    // How many evaluations the minutes allow: one evaluation timed, the start, and a
    // generation's evaluations played side by side on the threads there are.
    let began = Instant::now();
    let baseline = fit::baseline(&document, &macros, &targets, &settings);
    let one = began.elapsed().as_secs_f64().max(1e-3);
    let threads = match setup.threads {
        0 => std::thread::available_parallelism().map_or(4, |n| n.get()),
        t => t,
    };
    let per_generation =
        one * (population * targets.len()).div_ceil(threads) as f64 * if table.is_some() { 2.0 } else { 1.0 };
    let budget = ((setup.minutes * 60.0 / per_generation) as usize * population).max(population * 2);
    settings.options.budget = budget;
    say(&Line::Started {
        parameters: n,
        notes: targets.len(),
        population,
        budget,
        combinations: combinations.max(1),
        table: table.as_ref().map(|t| t.name.clone()),
        pitches: prepared.as_ref().map_or_else(Vec::new, |p| {
            targets.iter().zip(p.periods()).map(|(t, period)| f64::from(t.sound.rate) / period).collect()
        }),
    });

    // The input, read on a thread of its own: `stop` stops the fit.
    std::thread::spawn(|| {
        for line in std::io::stdin().lock().lines() {
            match line {
                Ok(line) if line.trim().eq_ignore_ascii_case("stop") => STOP.store(true, Ordering::Relaxed),
                Ok(_) => {}
                Err(_) => break,
            }
        }
    });
    // The time running out stops it too.
    let deadline = setup.minutes * 60.0;
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs_f64(deadline.max(1.0)));
        STOP.store(true, Ordering::Relaxed);
    });

    let original = document.clone();
    let (document, parameters, picks) = if choices.is_empty() {
        (document, parameters, Vec::new())
    } else {
        let brief = fit::Settings {
            options: cmaes::Options {
                budget: (budget / 4 / combinations).max(population),
                stop: None,
                ..settings.options.clone()
            },
            ..settings
        };
        let mut done = 0;
        fit::choose(&document, &macros, &parameters, &targets, aim, &brief, &choices, &baseline, |options, value| {
            done += 1;
            say(&Line::Choice { options: options.to_string(), value, done, of: combinations });
        })?
    };

    let mut follows = vec![0.0f64; parameters.len()];
    let mut last_heard: Option<f64> = None;
    let mut listened_at: (f64, Instant) = (1.0, Instant::now());
    let mut listened = 0usize;
    let fitted =
        fit::fit(&document, &macros, &parameters, &targets, aim, &settings, Some(&baseline), |g, audition| {
            for (i, f) in follows.iter_mut().enumerate() {
                let xs: Vec<f64> = g.candidates.iter().map(|c| c[i]).collect();
                let finite: Vec<f64> = g.values.iter().map(|v| v.min(10.0)).collect();
                *f = 0.7 * *f + 0.3 * correlation(&xs, &finite).abs();
            }
            // Every fifth generation, and whenever the best has come a tenth nearer than when it
            // was last heard, the best is played and measured; heard only after three seconds.
            let improved = g.best < 0.9 * listened_at.0;
            if g.number % 5 == 1 || improved {
                if let Some((sound, heard)) = audition(g.best_at) {
                    last_heard = Some(heard);
                    if improved && listened_at.1.elapsed().as_secs_f64() >= 3.0 {
                        if let Some(folder) = &setup.listen {
                            listened += 1;
                            let file = folder.join(format!("best {listened}.wav"));
                            if calmsynth_render::wav::write(&file, sound.rate, &sound.left, &sound.right).is_ok() {
                                say(&Line::Listen { file, best: g.best, heard });
                            }
                        }
                        listened_at = (g.best, Instant::now());
                    }
                }
            }
            let said = parameters
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let spread = g.spreads.get(i).copied().unwrap_or(0.0);
                    let state = if spread < 0.03 {
                        "settled"
                    } else if g.number >= 5 && follows[i] < 0.15 {
                        "little difference"
                    } else {
                        "searching"
                    };
                    Said {
                        name: p.found.full.clone(),
                        heading: p.value(g.mean.get(i).copied().unwrap_or(0.0)),
                        best: p.value(g.best_at.get(i).copied().unwrap_or(0.0)),
                        unit: p.found.unit.clone(),
                        spread,
                        follows: follows[i],
                        state,
                    }
                })
                .collect();
            say(&Line::Generation {
                number: g.number,
                evaluations: g.evaluations,
                budget,
                best: g.best,
                heard: last_heard,
                seconds: began.elapsed().as_secs_f64(),
                parameters: said,
            });
        })?;

    // What was found, for the controller to keep or not.
    let found = parameters
        .iter()
        .zip(&fitted.places)
        .map(|(p, &place)| {
            let value = p.value(place);
            let module = p.found.full.strip_suffix(&p.found.short).unwrap_or(&p.found.full).trim().to_string();
            Found { module, what: p.found.short.clone(), value, command: p.found.knob.command(&p.found, value) }
        })
        .collect();
    let chosen = choices
        .iter()
        .zip(&picks)
        .map(|(c, &pick)| Chosen {
            module: c.name.clone(),
            setting: c.setting.clone(),
            option: c.options[pick].0.clone(),
        })
        .collect();
    let table_file = match (&table, &fitted.table) {
        (Some(t), Some(solved)) => {
            let file = std::env::temp_dir().join(format!("{} fitted.wav", t.name));
            std::fs::write(&file, calmsynth_wavetables::wav::to_wav(solved))
                .map_err(|e| format!("could not write {}: {e}", file.display()))?;
            Some(file)
        }
        _ => None,
    };
    // Each note heard from the patch as it stood, and from the patch as found.
    let mut after = document.clone();
    let mut after_macros = macros.clone();
    for (p, &place) in parameters.iter().zip(&fitted.places) {
        p.found.knob.set(&mut after, &mut after_macros, p.value(place))?;
    }
    if let (Some(t), Some(solved)) = (&table, &fitted.table) {
        after = tablefit::with_table(&after, t.module, std::sync::Arc::new(solved.to_wavetable()), "fitted")?;
    }
    let heard = |d: &calmsynth_engine::Document, m: &[(usize, f32)], target: &Target| {
        fit::played(d, m, target, &settings).map_or(f64::NAN, |sound| {
            crate::regions::regions(&sound.mid(), &target.sound.mid(), target.sound.rate).mean_db
        })
    };
    let notes = targets
        .iter()
        .map(|target| NoteResult {
            note: target.note.clone(),
            heard_before: heard(&original, &macros, target),
            heard_after: heard(&after, &after_macros, target),
        })
        .collect();
    say(&Line::Done {
        stopped: match fitted.stopped {
            Some(cmaes::Stopped::Asked) if began.elapsed().as_secs_f64() >= deadline => "time".into(),
            Some(cmaes::Stopped::Asked) => "asked".into(),
            Some(cmaes::Stopped::Budget) => "budget".into(),
            Some(cmaes::Stopped::Settled) => "settled".into(),
            Some(cmaes::Stopped::Still) => "still".into(),
            Some(cmaes::Stopped::Exact) => "exact".into(),
            None => "nothing to search".into(),
        },
        best: fitted.value,
        evaluations: fitted.evaluations,
        seconds: began.elapsed().as_secs_f64(),
        parameters: found,
        choices: chosen,
        table: table_file,
        notes,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correlation_is_one_for_a_line_and_nothing_for_a_flat() {
        assert!((correlation(&[1.0, 2.0, 3.0], &[2.0, 4.0, 6.0]) - 1.0).abs() < 1e-12);
        assert!((correlation(&[1.0, 2.0, 3.0], &[3.0, 2.0, 1.0]) + 1.0).abs() < 1e-12);
        assert_eq!(correlation(&[1.0, 2.0, 3.0], &[5.0, 5.0, 5.0]), 0.0);
    }

    #[test]
    fn a_setup_is_read_with_its_defaults() {
        let setup: Setup = serde_json::from_str(
            r#"{"targets":[{"note":"C3","file":"t.wav"}],
                "parameters":[{"module":"ladder1","what":"cutoff","low":100,"high":8000,"confidence":"high"}]}"#,
        )
        .unwrap();
        assert_eq!(setup.parameters[0].confidence, Confidence::High);
        assert_eq!(setup.parameters[0].confidence.spread(), 0.05);
        assert!(setup.parameters[0].expected.is_none());
        assert_eq!((setup.minutes, setup.level, setup.align, setup.threads), (3.0, true, true, 0));
    }
}
