//! The fitter (docs/cli/analysis.md, section 10): the parameters a player names, each within its
//! range, turned by CMA-ES until the patch is as close as it will come to one or more targets,
//! each a recording of one note. Nothing else in the patch is changed.
//!
//! Each parameter is searched from 0 to 1 across its range, in octaves for hertz and seconds,
//! so that a step means as much anywhere along it. A candidate beyond the range is played at
//! the range's edge and costs the square of how far beyond, which leads the cloud back. Each
//! note's distance is the mean of four, each over what it was at the start, so that 1 is where
//! the fit began and no one note or measure decides it: the spectral convergence, which the
//! loud moments rule; the mean dB apart; and, moment by moment with each moment alike however
//! quiet, the spectra's shapes and the levels, so that a fade steers the fit as the ear follows
//! it. The notes are averaged, or with `worst`, the worst is taken.
//!
//! A setting of options, the fitter's `choices`, is fitted by fitting each combination of the
//! options named, each from the same start and measured against the same start, and keeping
//! the best.

use calmsynth_engine::Document;

use std::sync::Arc;

use calmsynth_wavetables::Table;

use crate::analysis::Sound;
use crate::cmaes;
use crate::compare::{self, Spectra};
use crate::knob::{self, Found};
use crate::play::{self, Tail, Timed};
use crate::tablefit::{self, Prepared, TableFit};

/// A parameter the fitter may turn, and the range it keeps to.
#[derive(Clone)]
pub struct Parameter {
    pub found: Found,
    pub low: f64,
    pub high: f64,
    pub ratio: bool,
}

impl Parameter {
    pub fn value(&self, place: f64) -> f64 {
        let place = place.clamp(0.0, 1.0);
        if place == 1.0 {
            self.high
        } else if self.ratio {
            (self.low.log2() + place * (self.high.log2() - self.low.log2())).exp2()
        } else {
            self.low + place * (self.high - self.low)
        }
    }

    pub fn place(&self, value: f64) -> f64 {
        let place = if self.ratio {
            (value.max(1e-30).log2() - self.low.log2()) / (self.high.log2() - self.low.log2())
        } else {
            (value - self.low) / (self.high - self.low)
        };
        place.clamp(0.0, 1.0)
    }
}

/// A note and the recording it is fitted to.
pub struct Target {
    pub note: String,
    pub played: Vec<Timed>,
    pub sound: Sound,
    /// Seconds played after the last release, so that the rendering is the target's length.
    pub tail: f64,
    spectra: Spectra,
}

impl Target {
    pub fn new(note: String, played: Vec<Timed>, sound: Sound) -> Self {
        let last = played.iter().map(|t| t.seconds).fold(0.0, f64::max);
        Self { tail: (sound.seconds() - last).max(0.0), spectra: compare::spectra(&sound.mid()), note, played, sound }
    }
}

pub struct Settings {
    pub align: bool,
    pub level: bool,
    pub worst: bool,
    pub options: cmaes::Options,
}

/// How one candidate stood against one target.
#[derive(Clone, Copy, Debug, Default)]
pub struct Apart {
    pub convergence: f64,
    pub mean_db: f64,
    pub shape_db: f64,
    pub level_db: f64,
}

impl Apart {
    /// This, against where a fit began: the mean of each measure over its own there, leaving
    /// out a measure that was all but nothing there already, as two sounds of one shape that
    /// differ only in level have no shape to bring nearer.
    fn against(&self, start: &Apart) -> f64 {
        let pairs = [
            (self.convergence, start.convergence, 1e-4),
            (self.mean_db, start.mean_db, 0.01),
            (self.shape_db, start.shape_db, 0.01),
            (self.level_db, start.level_db, 0.01),
        ];
        let kept: Vec<f64> = pairs.iter().filter(|p| p.1 > p.2).map(|p| p.0 / p.1).collect();
        if kept.is_empty() { 0.0 } else { kept.iter().sum::<f64>() / kept.len() as f64 }
    }
}

/// The patch at these places of the parameters.
fn patched(
    document: &Document,
    macros: &[(usize, f32)],
    parameters: &[Parameter],
    places: &[f64],
) -> Result<(Document, Vec<(usize, f32)>), String> {
    let (mut document, mut macros) = (document.clone(), macros.to_vec());
    for (parameter, &place) in parameters.iter().zip(places) {
        parameter.found.knob.set(&mut document, &mut macros, parameter.value(place))?;
    }
    Ok((document, macros))
}

/// Plays a patch for a target, lined up and levelled against it.
pub fn played(
    document: &Document,
    macros: &[(usize, f32)],
    target: &Target,
    settings: &Settings,
) -> Result<Sound, String> {
    let rendered = play::render(document, target.sound.rate, &target.played, macros, Tail::Seconds(target.tail), &[])?;
    let sound = Sound { rate: rendered.rate, left: rendered.left, right: rendered.right };
    Ok(compare::line_up(&sound, &target.sound, settings.align, settings.level).2)
}

fn apart(document: &Document, macros: &[(usize, f32)], target: &Target, settings: &Settings) -> Apart {
    match played(document, macros, target, settings) {
        Ok(sound) => {
            let distance = compare::distance_between(&compare::spectra(&sound.mid()), &target.spectra);
            Apart {
                convergence: distance.convergence,
                mean_db: distance.mean_db,
                shape_db: distance.shape_db,
                level_db: distance.level_db,
            }
        }
        Err(_) => FAR,
    }
}

/// Runs jobs on as many threads as there are, keeping their order.
/// The most threads a fit plays on, or 0 for as many as the machine has: the controller leaves
/// some to the host's audio.
pub static THREADS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Threads taken by [`in_parallel`] calls running now, beyond the threads that called them: all
/// of them share [`THREADS`], so jobs run at once from several threads (the engines of
/// imitate's best) hand threads to one another as their batches end, and do not each take as
/// many as the machine has.
static TAKEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub(crate) fn in_parallel<T: Send>(count: usize, job: impl Fn(usize) -> T + Sync) -> Vec<T> {
    use std::sync::atomic::Ordering;
    let next = std::sync::atomic::AtomicUsize::new(0);
    let most = match THREADS.load(Ordering::Relaxed) {
        0 => std::thread::available_parallelism().map_or(4, |n| n.get()),
        n => n,
    };
    // The calling thread works too; as many more as are free, up to one a job.
    let wanted = most.min(count).saturating_sub(1);
    let extra = TAKEN
        .fetch_update(Ordering::AcqRel, Ordering::Acquire, |taken| {
            let free = most.saturating_sub(1).saturating_sub(taken);
            Some(taken + wanted.min(free))
        })
        .map_or(0, |taken| wanted.min(most.saturating_sub(1).saturating_sub(taken)));
    let work = || {
        let mut done = Vec::new();
        loop {
            let n = next.fetch_add(1, Ordering::Relaxed);
            if n >= count {
                break;
            }
            done.push((n, job(n)));
        }
        done
    };
    let mut done: Vec<(usize, T)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..extra).map(|_| scope.spawn(work)).collect();
        let mut done = work();
        for w in workers {
            done.extend(w.join().expect("a fitting thread failed"));
        }
        done
    });
    TAKEN.fetch_sub(extra, Ordering::AcqRel);
    done.sort_by_key(|(n, _)| *n);
    done.into_iter().map(|(_, t)| t).collect()
}

/// What the fit came to.
pub struct Fitted {
    pub places: Vec<f64>,
    /// Each target, at the start and at the end.
    pub before: Vec<Apart>,
    pub after: Vec<Apart>,
    /// The fit's own measure at the end, 1 being where it began.
    pub value: f64,
    pub evaluations: usize,
    /// None where nothing was searched, only a table solved.
    pub stopped: Option<cmaes::Stopped>,
    /// The table solved, where one was fitted.
    pub table: Option<Table>,
    /// Where the fit's best, better by its own measure, was heard further from the targets than
    /// the start, and the start was kept: the heard distance at the start and at that best, in
    /// dB, each the mean over the targets.
    pub kept_by_ear: Option<(f64, f64)>,
}

/// A table to fit, and what was worked out of the targets for it.
pub type TableAim<'a> = Option<(&'a TableFit, &'a Prepared)>;

const FAR: Apart =
    Apart { convergence: f64::INFINITY, mean_db: f64::INFINITY, shape_db: f64::INFINITY, level_db: f64::INFINITY };

/// Each candidate against each target, and the table solved for it: the probe played at every
/// target side by side, each candidate's table solved, then every candidate played again with
/// its table, side by side.
fn measured(
    document: &Document,
    macros: &[(usize, f32)],
    parameters: &[Parameter],
    targets: &[Target],
    table: TableAim,
    settings: &Settings,
    candidates: &[Vec<f64>],
) -> Vec<(Vec<Apart>, Option<Table>)> {
    let (count, notes) = (candidates.len(), targets.len());
    let patches: Vec<Option<(Document, Vec<(usize, f32)>)>> =
        candidates.iter().map(|c| patched(document, macros, parameters, c).ok()).collect();
    let tables: Vec<Option<Table>> = match table {
        None => (0..count).map(|_| None).collect(),
        Some((fit, prepared)) => {
            let heard = in_parallel(count * notes, |job| {
                let (c, t) = (job / notes, job % notes);
                patches[c]
                    .as_ref()
                    .and_then(|(d, m)| tablefit::listen(fit, prepared, d, m, &targets[t], t, settings).ok())
            });
            (0..count)
                .map(|c| {
                    let each: Option<Vec<&tablefit::Heard>> =
                        heard[c * notes..(c + 1) * notes].iter().map(Option::as_ref).collect();
                    each.map(|each| tablefit::solve(fit, prepared, &each))
                })
                .collect()
        }
    };
    let played: Vec<Option<(Document, Vec<(usize, f32)>)>> = patches
        .into_iter()
        .zip(&tables)
        .map(|(patch, solved)| match (patch, solved, table) {
            (Some(p), None, None) => Some(p),
            (Some((d, m)), Some(t), Some((fit, _))) => {
                tablefit::with_table(&d, fit.module, Arc::new(t.to_wavetable()), "fitted").ok().map(|d| (d, m))
            }
            _ => None,
        })
        .collect();
    let aparts = in_parallel(count * notes, |job| {
        let (c, t) = (job / notes, job % notes);
        played[c].as_ref().map_or(FAR, |(d, m)| apart(d, m, &targets[t], settings))
    });
    tables.into_iter().enumerate().map(|(c, t)| (aparts[c * notes..(c + 1) * notes].to_vec(), t)).collect()
}

/// Why a candidate measured as unplayable: `measured` keeps only that it was, so each step is
/// taken again here, keeping what went wrong.
fn unplayable(
    document: &Document,
    macros: &[(usize, f32)],
    parameters: &[Parameter],
    targets: &[Target],
    table: TableAim,
    settings: &Settings,
    places: &[f64],
) -> String {
    let (mut d, m) = match patched(document, macros, parameters, places) {
        Ok(p) => p,
        Err(e) => return format!("setting the parameters, {e}"),
    };
    if let Some((fit, prepared)) = table {
        let mut heard = Vec::new();
        for (t, target) in targets.iter().enumerate() {
            match tablefit::listen(fit, prepared, &d, &m, target, t, settings) {
                Ok(h) => heard.push(h),
                Err(e) => {
                    return format!("hearing what the patch does to {}'s table at {}, {e}", fit.name, target.note);
                }
            }
        }
        let each: Vec<&tablefit::Heard> = heard.iter().collect();
        let solved = tablefit::solve(fit, prepared, &each).to_wavetable();
        if (0..solved.frames()).flat_map(|f| solved.spectrum(f)).any(|c| !c.re.is_finite() || !c.im.is_finite()) {
            return format!("the table solved for {} is not all numbers", fit.name);
        }
        d = match tablefit::with_table(&d, fit.module, Arc::new(solved), "fitted") {
            Ok(d) => d,
            Err(e) => return format!("putting the solved table into {}, {e}", fit.name),
        };
    }
    for target in targets {
        match played(&d, &m, target, settings) {
            Err(e) => return format!("at {}, {e}", target.note),
            Ok(sound) if sound.left.iter().chain(&sound.right).any(|s| !s.is_finite()) => {
                return format!("at {}, it plays samples that are not numbers", target.note);
            }
            Ok(_) => {}
        }
    }
    "it played when tried again, so the fault comes and goes".into()
}

#[allow(clippy::too_many_arguments)]
pub fn fit(
    document: &Document,
    macros: &[(usize, f32)],
    parameters: &[Parameter],
    targets: &[Target],
    table: TableAim,
    settings: &Settings,
    baseline: Option<&[Apart]>,
    mut progress: impl FnMut(&cmaes::Generation, &dyn Fn(&[f64]) -> Option<(Sound, f64)>),
) -> Result<Fitted, String> {
    let start: Vec<f64> = parameters.iter().map(|p| p.place(p.found.now)).collect();
    let (first, first_macros) = patched(document, macros, parameters, &start)?;
    for target in targets {
        played(&first, &first_macros, target, settings).map_err(|e| format!("at the start, {}: {e}", target.note))?;
    }
    // Where it began is the patch as it stands, its own table and all; or, among choices, the
    // patch before any was made, so that every combination is measured alike.
    let before: Vec<Apart> = match baseline {
        Some(b) => b.to_vec(),
        None => in_parallel(targets.len(), |t| apart(&first, &first_macros, &targets[t], settings)),
    };
    let score = |aparts: &[Apart]| -> f64 {
        let each = aparts.iter().zip(&before).map(|(a, b)| a.against(b));
        if settings.worst { each.fold(0.0, f64::max) } else { each.sum::<f64>() / aparts.len() as f64 }
    };
    let measure =
        |candidates: &[Vec<f64>]| measured(document, macros, parameters, targets, table, settings, candidates);
    let (places, evaluations, stopped) = if parameters.is_empty() {
        (start.clone(), 1, None)
    } else {
        let found = cmaes::minimise(
            &start,
            &settings.options,
            |candidates| {
                measure(candidates)
                    .into_iter()
                    .zip(candidates)
                    .map(|((aparts, _), places)| {
                        let beyond: f64 = places.iter().map(|p| (p - p.clamp(0.0, 1.0)).powi(2)).sum();
                        score(&aparts) + 4.0 * beyond
                    })
                    .collect()
            },
            |g: &cmaes::Generation| {
                let audition =
                    |places: &[f64]| heard_at(document, macros, parameters, targets, table, settings, places);
                progress(g, &audition)
            },
        );
        // The start itself is never among the cloud's candidates; where nothing the cloud met
        // beat it, it stands, so that a brief fit is never worse than where it began.
        let started = measure(std::slice::from_ref(&start)).pop().map_or(f64::INFINITY, |(a, _)| score(&a));
        if started <= found.value {
            (start.clone(), found.evaluations + 1, Some(found.stopped))
        } else {
            (
                found.best.iter().map(|p| p.clamp(0.0, 1.0)).collect::<Vec<_>>(),
                found.evaluations + 1,
                Some(found.stopped),
            )
        }
    };
    // The fit's own measure is of spectra, and can fall where the sound is heard further off: a
    // best heard further from the targets than the start does not replace it.
    let mut kept_by_ear = None;
    let places = if places != start {
        let heard = |places: &[f64]| heard_over(document, macros, parameters, targets, table, settings, places);
        match (heard(&start), heard(&places)) {
            (Some(began), Some(ended)) if ended > began => {
                kept_by_ear = Some((began, ended));
                start.clone()
            }
            _ => places,
        }
    } else {
        places
    };
    let (after, solved) = measure(std::slice::from_ref(&places)).pop().ok_or("nothing was measured")?;
    if after.iter().any(|a| !a.convergence.is_finite()) {
        return Err(format!(
            "the fitted patch could not be played: {}",
            unplayable(document, macros, parameters, targets, table, settings, &places)
        ));
    }
    Ok(Fitted { value: score(&after), places, before, after, evaluations, stopped, table: solved, kept_by_ear })
}

/// The patch at these places, its table solved where one is fitted: how far it is heard from the
/// targets, in dB, the mean over them.
fn heard_over(
    document: &Document,
    macros: &[(usize, f32)],
    parameters: &[Parameter],
    targets: &[Target],
    table: TableAim,
    settings: &Settings,
    places: &[f64],
) -> Option<f64> {
    let (d, m) = with_solved_table(document, macros, parameters, targets, table, settings, places)?;
    let each: Vec<f64> = in_parallel(targets.len(), |t| {
        let target = &targets[t];
        played(&d, &m, target, settings).map_or(f64::NAN, |sound| {
            crate::regions::regions(&sound.mid(), &target.sound.mid(), target.sound.rate).mean_db
        })
    });
    let mean = each.iter().sum::<f64>() / each.len().max(1) as f64;
    mean.is_finite().then_some(mean)
}

/// The patch at these places, with the table solved for it where one is fitted.
fn with_solved_table(
    document: &Document,
    macros: &[(usize, f32)],
    parameters: &[Parameter],
    targets: &[Target],
    table: TableAim,
    settings: &Settings,
    places: &[f64],
) -> Option<(Document, Vec<(usize, f32)>)> {
    let (mut d, m) = patched(document, macros, parameters, places).ok()?;
    if let Some((fit, prepared)) = table {
        let heard: Option<Vec<tablefit::Heard>> = targets
            .iter()
            .enumerate()
            .map(|(t, target)| tablefit::listen(fit, prepared, &d, &m, target, t, settings).ok())
            .collect();
        let heard = heard?;
        let each: Vec<&tablefit::Heard> = heard.iter().collect();
        let solved = tablefit::solve(fit, prepared, &each);
        d = tablefit::with_table(&d, fit.module, Arc::new(solved.to_wavetable()), "fitted").ok()?;
    }
    Some((d, m))
}

/// The patch at these places, its table solved where one is fitted, played at the first
/// target, lined up and levelled, with how far it is heard to be from it in dB.
pub fn heard_at(
    document: &Document,
    macros: &[(usize, f32)],
    parameters: &[Parameter],
    targets: &[Target],
    table: TableAim,
    settings: &Settings,
    places: &[f64],
) -> Option<(Sound, f64)> {
    let (d, m) = with_solved_table(document, macros, parameters, targets, table, settings, places)?;
    let target = targets.first()?;
    let sound = played(&d, &m, target, settings).ok()?;
    let heard = crate::regions::regions(&sound.mid(), &target.sound.mid(), target.sound.rate).mean_db;
    Some((sound, heard))
}

/// Where a patch stands against each target, for measuring choices alike.
pub fn baseline(document: &Document, macros: &[(usize, f32)], targets: &[Target], settings: &Settings) -> Vec<Apart> {
    in_parallel(targets.len(), |t| apart(document, macros, &targets[t], settings))
}

/// A setting of options the fitter chooses among: the module, the setting, and the options'
/// words, with the command that makes each.
pub struct Choice {
    pub module: u32,
    pub name: String,
    pub setting: String,
    pub options: Vec<(String, calmsynth_protocol::SettingChange)>,
}

impl Choice {
    pub fn set(&self, document: &mut Document, option: usize) -> Result<(), String> {
        calmsynth_editing::edit(
            document,
            calmsynth_protocol::Command::SetSetting {
                module: self.module,
                setting: self.setting.clone(),
                value: self.options[option].1.clone(),
            },
        )
        .map(drop)
    }
}

/// Each combination of the choices fitted briefly, from one start and measured against
/// `baseline`, each said as it ends with its value, or none where it could not be played; then
/// the patch with the best combination made, the parameters starting where its brief fit came
/// to, and which option of each choice it is.
#[allow(clippy::too_many_arguments)]
pub fn choose(
    document: &Document,
    macros: &[(usize, f32)],
    parameters: &[Parameter],
    targets: &[Target],
    table: TableAim,
    brief: &Settings,
    choices: &[Choice],
    baseline: &[Apart],
    mut said: impl FnMut(&str, Option<f64>),
) -> Result<(Document, Vec<Parameter>, Vec<usize>), String> {
    let combinations: usize = choices.iter().map(|c| c.options.len()).product();
    let mut best: Option<(f64, Vec<usize>, Vec<f64>)> = None;
    for combination in 0..combinations {
        let mut picks = Vec::new();
        let mut rest = combination;
        for c in choices {
            picks.push(rest % c.options.len());
            rest /= c.options.len();
        }
        let mut tried = document.clone();
        for (c, &pick) in choices.iter().zip(&picks) {
            c.set(&mut tried, pick)?;
        }
        let words: Vec<String> = choices
            .iter()
            .zip(&picks)
            .map(|(c, &pick)| format!("{} {} {}", c.name, c.setting, c.options[pick].0))
            .collect();
        match fit(&tried, macros, parameters, targets, table, brief, Some(baseline), |_, _| {}) {
            Ok(f) => {
                said(&words.join(", "), Some(f.value));
                let values: Vec<f64> = parameters.iter().zip(&f.places).map(|(p, &place)| p.value(place)).collect();
                if best.as_ref().is_none_or(|b| f.value < b.0) {
                    best = Some((f.value, picks.clone(), values));
                }
            }
            Err(_) => said(&words.join(", "), None),
        }
    }
    let (_, picks, values) = best.ok_or("no combination of choices could be played")?;
    let mut tried = document.clone();
    for (c, &pick) in choices.iter().zip(&picks) {
        c.set(&mut tried, pick)?;
    }
    let mut started = parameters.to_vec();
    for (p, v) in started.iter_mut().zip(values) {
        p.found.now = v;
    }
    Ok((tried, started, picks))
}

/// A parameter as written: its module, its input or setting, and its range, "ladder1 cutoff
/// 200..8000"; a module's name may have spaces, and the longest that names a module is taken.
pub fn parameter(patch: &calmsynth_protocol::Patch, macros: &[(usize, f32)], text: &str) -> Result<Parameter, String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let range = words
        .last()
        .and_then(|w| w.split_once(".."))
        .ok_or_else(|| format!("\"{text}\" wants a range at its end, as \"ladder1 cutoff 200..8000\""))?;
    let read = |t: &str| {
        t.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("\"{t}\" is not a number, in \"{text}\""))
    };
    let (low, high) = (read(range.0)?, read(range.1)?);
    if low >= high {
        return Err(format!("\"{text}\": a range runs from the lower to the higher"));
    }
    let mut refused = format!("\"{text}\" names a module and its input or setting before its range");
    for split in (1..words.len().saturating_sub(1)).rev() {
        let (module, what) = (words[..split].join(" "), words[split..words.len() - 1].join(" "));
        match knob::find(patch, macros, &module, &what) {
            Ok(Some(found)) => {
                return Ok(Parameter { ratio: knob::by_ratio(&found.unit, low), found, low, high });
            }
            Ok(None) => {
                return Err(format!(
                    "\"{module}\" \"{what}\" is not a number, and the fitter turns only numbers; sweep it to choose"
                ));
            }
            Err(error) => {
                if !error.starts_with("there is no module") {
                    refused = error;
                }
            }
        }
    }
    Err(refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rest(module: &str, input: &str, low: f64, high: f64, now: f64) -> Parameter {
        let document = calmsynth_editing::saw_patch();
        let patch = calmsynth_editing::patch_message(&document, None, 0, 0).patch;
        let mut p = parameter(&patch, &[], &format!("{module} {input} {low}..{high}")).unwrap();
        p.found.now = now;
        p
    }

    fn target(document: &Document, note: &str) -> Target {
        let played = play::notes(note, 0.5, 0.0, 0.8).unwrap();
        let rendered = play::render(document, 48_000, &played, &[], Tail::Seconds(0.1), &[]).unwrap();
        Target::new(note.into(), played, Sound { rate: rendered.rate, left: rendered.left, right: rendered.right })
    }

    fn settings() -> Settings {
        Settings {
            align: true,
            level: true,
            worst: false,
            options: cmaes::Options {
                sigma: 0.25,
                budget: 400,
                population: None,
                seed: 1,
                tolerance: 1e-4,
                scales: None,
                stop: None,
            },
        }
    }

    #[test]
    fn a_range_by_ratio_is_searched_in_octaves() {
        let p = rest("waves1", "frequency", 100.0, 1600.0, 400.0);
        assert!(p.ratio);
        assert!((p.place(400.0) - 0.5).abs() < 1e-12);
        assert!((p.value(0.75) - 800.0).abs() < 1e-9);
        assert_eq!(p.value(1.5), 1600.0, "held at the range's edge");
    }

    #[test]
    fn a_module_with_spaces_in_its_name_is_found() {
        let p = rest("voice sum", "dB", -12.0, 0.0, 0.0);
        assert_eq!(p.found.full, "voice sum dB");
        assert!(!p.ratio);
    }

    #[test]
    fn the_level_a_target_was_made_at_is_found_again() {
        // Unlevelled, so that the level is what differs: two notes, from 7 dB off.
        let document = calmsynth_editing::saw_patch();
        let parameters = vec![rest("voice sum", "dB", -24.0, 6.0, 0.0)];
        let (aimed, _) = patched(&document, &[], &parameters, &[parameters[0].place(-7.0)]).unwrap();
        let targets = vec![target(&aimed, "C3"), target(&aimed, "C5")];
        let settings = Settings { level: false, ..settings() };
        let fitted = fit(&document, &[], &parameters, &targets, None, &settings, None, |_, _| {}).unwrap();
        let found = parameters[0].value(fitted.places[0]);
        assert!((found + 7.0).abs() < 0.05, "{found}, stopped {:?}", fitted.stopped);
        assert!(fitted.value < 0.01, "{}", fitted.value);
        assert!(fitted.after.iter().zip(&fitted.before).all(|(a, b)| a.convergence < 0.01 * b.convergence));
    }
}
