//! Fitting a wavetable (docs/cli/analysis.md, section 10.1): a table of a few frames, solved for
//! each candidate of the fit rather than searched, as the table enters the sound linearly and
//! the curve through it does not (variable projection, after Golub and Pereyra).
//!
//! Every frame is given one set of phases, the target's own at its loudest period, each
//! harmonic's taken relative to the fundamental's; so between two frames each harmonic's size
//! moves in a straight line however the oscillator interpolates, and never hollows. What the
//! rest of the patch does to each harmonic is heard by playing the candidate with a probe, a
//! table of every harmonic alike, and dividing what comes out by what went in; where the frame
//! input stood is heard by a tap. Then each harmonic's sizes in the frames are a least-squares
//! solve, a small tridiagonal one, with a penalty on neighbouring frames differing:
//!
//! ```text
//! minimise, for each harmonic k, over the frames' sizes a[0..F]:
//!     sum over times j of (H[j][k] * ((1 - s[j]) a[f[j]] + s[j] a[f[j] + 1]) - T[j][k])^2
//!   + smooth * (sum over j of H[j][k]^2) / F * sum over f of (a[f + 1] - a[f])^2
//! where the frame input at time j is f[j] + s[j] frames along, H what the patch makes of a
//! harmonic of size 1, and T the target's harmonic.
//! ```
//!
//! What keeps it from copying the recording: few frames, the curve through them the patch's own
//! with few parameters, the smoothing, frames of one power unless told otherwise, and fitting
//! more than one note.

use std::sync::Arc;

use calmsynth_dsp::wavetable::{MOST_HARMONICS, Wavetable};
use calmsynth_engine::{Document, ModuleId, Tapped};
use calmsynth_wavetables::Table;
use calmsynth_wavetables::sound::{find_period, frames_from_sound};

use crate::analysis::{self, Sound};
use crate::fit::{Settings, Target};
use crate::play::{self, Tail};

/// The power of a table's frame, the sum of its harmonics' squared sizes: a saw's, near
/// enough, 0.64, an RMS of 0.57.
const AIM_POWER: f64 = 0.64;

/// The table to fit and how.
pub struct TableFit {
    pub module: u32,
    pub name: String,
    pub frames: usize,
    pub smooth: f64,
    /// Whether the frames may differ in level; otherwise each is brought to one power.
    pub levels: bool,
    /// Seconds of each target the table is solved from, from its start; all where none.
    pub until: Option<f64>,
    /// Whether the oscillator steps from frame to frame rather than crossfading.
    nearest: bool,
    tap: Tapped,
}

impl TableFit {
    pub fn new(
        patch: &calmsynth_protocol::Patch,
        module: &str,
        frames: usize,
        smooth: f64,
        levels: bool,
        until: Option<f64>,
    ) -> Result<Self, String> {
        let found = crate::show::find_module(patch, module)?;
        if found.kind != "wavetable oscillator" {
            return Err(format!("\"{}\" is a {}, not a wavetable oscillator", found.name, found.kind));
        }
        if frames < 1 {
            return Err("a table has a frame or more".into());
        }
        let nearest = found.settings.iter().any(|s| {
            s.name == "interpolation"
                && matches!(&s.value, calmsynth_protocol::SettingValue::Choice { chosen, options }
                    if options.get(*chosen as usize).is_some_and(|o| o.contains("step")))
        });
        let tap = crate::tap::parse(patch, &format!("#{} frame", found.id))?.tapped;
        Ok(Self {
            module: found.id,
            name: found.name.clone(),
            frames,
            smooth,
            levels,
            until,
            nearest,
            tap,
        })
    }
}

/// What is worked out of the targets once.
pub struct Prepared {
    /// Each target's period in samples, where each analysis frame begins, and its harmonics'
    /// sizes there.
    notes: Vec<Note>,
    harmonics: usize,
    /// Each harmonic's phase in cycles, relative to the fundamental's, from 1.
    phases: Vec<f64>,
    probe: Arc<Wavetable>,
    /// Each harmonic's size in the probe, from 1.
    probe_sizes: Vec<f64>,
}

struct Note {
    period: f64,
    starts: Vec<f64>,
    sizes: Vec<Vec<f64>>,
}

impl Note {
    /// The highest harmonic below half the rate.
    fn top(&self) -> usize {
        ((self.period / 2.0).ceil() as usize).saturating_sub(1).max(1)
    }
}

impl Prepared {
    pub fn harmonics(&self) -> usize {
        self.harmonics
    }

    pub fn periods(&self) -> Vec<f64> {
        self.notes.iter().map(|n| n.period).collect()
    }
}

/// The key a target's note begins with, and its frequency at A4 440 Hz.
fn note_hertz(target: &Target) -> Option<f64> {
    target.played.iter().find_map(|t| match t.played {
        calmsynth_engine::Played::Pressed { key, .. } => Some(440.0 * ((f64::from(key) - 69.0) / 12.0).exp2()),
        _ => None,
    })
}

/// Sizes of harmonics 1 to `harmonics` in each frame of a spectrum, as a table reads them.
fn sizes(spectra: Vec<Vec<calmsynth_dsp::fft::Complex>>, harmonics: usize) -> Vec<Vec<f64>> {
    let table = Table::from_spectra(spectra);
    (0..table.frames())
        .map(|j| (1..=harmonics).map(|k| table.harmonic(j, k).0).collect())
        .collect()
}

/// Every whole number of periods about 10 ms apart, from a period after the onset, where the
/// click of the sound's beginning is past, while a period fits.
fn starts(length: usize, onset: usize, period: f64, rate: u32) -> Vec<f64> {
    let step = (0.01 * f64::from(rate) / period).ceil().max(1.0) * period;
    let mut starts = Vec::new();
    let mut at = onset as f64 + period;
    while at + period <= length as f64 && starts.len() < 400 {
        starts.push(at);
        at += step;
    }
    starts
}

/// The period the whole note holds to on average, near `near`, which YIN found from one period
/// in the middle. A sound whose periods wander, as a buzz whose pitch jitters by a percent or two
/// from one to the next, repeats too loosely for a lag to say its mean, and the 400th harmonic
/// of a period 2 percent off is eight harmonics off; so the pitch is the one within 3 percent
/// whose harmonics, up to the 200th, gather the most of the note's spectrum from the onset on:
///
/// ```text
/// score(f) = sum over h from 1 to H of sqrt(|X(h f)|)
/// ```
///
/// the square root so that the many quiet high harmonics, which say the pitch most finely,
/// are not outweighed by the few loud low ones; in steps of a cent, between them by a parabola.
fn mean_period(samples: &[f32], onset: usize, near: f64, rate: f64) -> f64 {
    let start = onset + near.ceil() as usize;
    if start + 8 * near as usize > samples.len() {
        return near;
    }
    let held = &samples[start..];
    let size = (held.len() * 8).next_power_of_two();
    let mut padded = vec![0.0f32; size];
    for (n, (out, &x)) in padded.iter_mut().zip(held).enumerate() {
        let hann = 0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / held.len() as f64).cos();
        *out = x * hann as f32;
    }
    let magnitudes: Vec<f64> = calmsynth_dsp::fft::forward_real(&padded)
        .iter()
        .map(|c| f64::from(c.re.hypot(c.im)).sqrt())
        .collect();
    let bin = size as f64 / rate;
    let at = |hertz: f64| {
        let place = hertz * bin;
        let below = place.floor() as usize;
        let share = place - below as f64;
        magnitudes[below] * (1.0 - share) + magnitudes[(below + 1).min(magnitudes.len() - 1)] * share
    };
    let centre = rate / near;
    let harmonics = ((0.45 * rate / (centre * 1.03)) as usize).clamp(1, 200);
    let cent = 2f64.powf(1.0 / 1200.0);
    let steps = 52;
    let scores: Vec<f64> = (-steps..=steps)
        .map(|k| {
            let f = centre * cent.powi(k);
            (1..=harmonics).map(|h| at(h as f64 * f)).sum()
        })
        .collect();
    let Some(best) = (1..scores.len() - 1).max_by(|&a, &b| scores[a].total_cmp(&scores[b])) else {
        return near;
    };
    let (before, here, after) = (scores[best - 1], scores[best], scores[best + 1]);
    let bend = before - 2.0 * here + after;
    let nudge = if bend.abs() > 1e-12 { 0.5 * (before - after) / bend } else { 0.0 };
    rate / (centre * cent.powf(best as f64 - steps as f64 + nudge.clamp(-0.5, 0.5)))
}

pub fn prepare(fit: &TableFit, targets: &[Target], most: usize) -> Result<Prepared, String> {
    let mut notes = Vec::new();
    for target in targets {
        let mid = target.sound.mid();
        let rate = f64::from(target.sound.rate);
        let expected = note_hertz(target).ok_or_else(|| format!("{} plays no note", target.note))?;
        // The note's pitch, as the target has it, searched within half an octave of the note
        // written, so that an octave's mistake cannot be made.
        let period = find_period(&mid, rate, expected / 2f64.sqrt(), expected * 2f64.sqrt())
            .unwrap_or(rate / expected);
        let length = fit.until.map_or(mid.len(), |s| ((s * rate) as usize).min(mid.len()));
        let period = mean_period(&mid[..length], analysis::onset(&target.sound), period, rate);
        let starts = starts(length, analysis::onset(&target.sound), period, target.sound.rate);
        if starts.is_empty() {
            return Err(format!("{} is shorter than a period of its note", target.note));
        }
        notes.push(Note {
            period,
            sizes: Vec::new(),
            starts,
        });
    }
    // Harmonics up to the highest any note carries below half its rate, and `most`; each
    // harmonic is solved from the notes that carry it.
    let harmonics = notes
        .iter()
        .map(|n| n.top())
        .max()
        .unwrap_or(1)
        .clamp(1, most.min(MOST_HARMONICS - 1));
    let mut phases = vec![0.0; harmonics];
    for (n, (note, target)) in notes.iter_mut().zip(targets).enumerate() {
        let spectra = frames_from_sound(&target.sound.mid(), note.period, &note.starts);
        if n == 0 {
            // The phases at the loudest frame of the first note, relative to its fundamental.
            let table = Table::from_spectra(spectra.clone());
            let loudest = (0..table.frames())
                .max_by(|&a, &b| {
                    let power = |j: usize| (1..=harmonics).map(|k| table.harmonic(j, k).0.powi(2)).sum::<f64>();
                    power(a).total_cmp(&power(b))
                })
                .unwrap_or(0);
            let first = table.harmonic(loudest, 1).1;
            for (k, phase) in phases.iter_mut().enumerate() {
                let p = table.harmonic(loudest, k + 1).1 - (k + 1) as f64 * first;
                *phase = p - p.floor();
            }
        }
        note.sizes = sizes(spectra, harmonics);
    }
    // The probe: shaped as the targets are on average, so that what saturates in the patch
    // meets something like the sound, with every harmonic at least 40 dB under the loudest so
    // that each is heard; in the target's phases, at a saw's power.
    let mut shape = vec![0.0f64; harmonics];
    for (k, value) in shape.iter_mut().enumerate() {
        let (mut sum, mut count) = (0.0, 0usize);
        for note in notes.iter().filter(|n| k < n.top()) {
            for frame in &note.sizes {
                sum += frame[k] * frame[k];
                count += 1;
            }
        }
        *value = if count > 0 { (sum / count as f64).sqrt() } else { 0.0 };
    }
    let loudest = shape.iter().copied().fold(0.0, f64::max).max(1e-12);
    let shape: Vec<f64> = shape.iter().map(|s| s.max(0.01 * loudest)).collect();
    let power: f64 = shape.iter().map(|s| s * s).sum();
    let probe_sizes: Vec<f64> = shape.iter().map(|s| s * (AIM_POWER / power).sqrt()).collect();
    let mut probe = Table::silent(fit.frames);
    for f in 0..fit.frames {
        for k in 1..=harmonics {
            probe.set_harmonic(f, k, probe_sizes[k - 1], phases[k - 1]);
        }
    }
    Ok(Prepared {
        notes,
        harmonics,
        phases,
        probe: Arc::new(probe.to_wavetable()),
        probe_sizes,
    })
}

/// What a candidate made of the probe at one target: each analysis frame's place along the
/// table, and what the patch makes of a harmonic of size 1 there.
pub struct Heard {
    rows: Vec<(f64, Vec<f64>)>,
}

/// Puts a table into a patch.
pub fn with_table(document: &Document, module: u32, table: Arc<Wavetable>, name: &str) -> Result<Document, String> {
    let mut document = document.clone();
    calmsynth_editing::set_table(&mut document, ModuleId::from_number(module), table, name.to_string())?;
    Ok(document)
}

/// Plays the candidate with the probe at a target, and hears what it does to each harmonic.
pub fn listen(
    fit: &TableFit,
    prepared: &Prepared,
    document: &Document,
    macros: &[(usize, f32)],
    target: &Target,
    index: usize,
    settings: &Settings,
) -> Result<Heard, String> {
    let probed = with_table(document, fit.module, prepared.probe.clone(), "probe")?;
    let rendered = play::render(
        &probed,
        target.sound.rate,
        &target.played,
        macros,
        Tail::Seconds(target.tail),
        std::slice::from_ref(&fit.tap),
    )?;
    let trace = rendered.traces.first().ok_or("the frame was not heard")?;
    let sound = Sound {
        rate: rendered.rate,
        left: rendered.left,
        right: rendered.right,
    };
    let shift = if settings.align {
        analysis::onset(&target.sound) as f64 - analysis::onset(&sound) as f64
    } else {
        0.0
    };
    let note = &prepared.notes[index];
    let starts: Vec<f64> = note.starts.iter().map(|s| s - shift).collect();
    let heard = sizes(frames_from_sound(&sound.mid(), note.period, &starts), prepared.harmonics);
    let rows = starts
        .iter()
        .zip(heard)
        .map(|(&start, sizes)| {
            let middle = (start + note.period / 2.0) as i64 - trace.start;
            let place = if trace.left.is_empty() {
                0.0
            } else {
                f64::from(trace.left[middle.clamp(0, trace.left.len() as i64 - 1) as usize])
            };
            // Before the patch begins, nothing it makes can be heard there.
            let made = if start < 0.0 {
                vec![0.0; sizes.len()]
            } else {
                sizes.iter().zip(&prepared.probe_sizes).map(|(s, p)| s / p).collect()
            };
            (place.clamp(0.0, 1.0), made)
        })
        .collect();
    Ok(Heard { rows })
}

/// Solves `a x = d` for a symmetric tridiagonal `a`, its diagonal and the one beside it, by
/// Thomas's algorithm.
fn tridiagonal(diagonal: &[f64], beside: &[f64], right: &[f64]) -> Vec<f64> {
    let n = diagonal.len();
    let (mut c, mut d) = (vec![0.0; n], vec![0.0; n]);
    for i in 0..n {
        let lower = if i > 0 { beside[i - 1] } else { 0.0 };
        let denominator = diagonal[i] - lower * if i > 0 { c[i - 1] } else { 0.0 };
        c[i] = if i + 1 < n { beside[i] / denominator } else { 0.0 };
        d[i] = (right[i] - lower * if i > 0 { d[i - 1] } else { 0.0 }) / denominator;
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        x[i] = d[i] - if i + 1 < n { c[i] * x[i + 1] } else { 0.0 };
    }
    x
}

/// The table that best makes the targets through what the candidate was heard to do.
pub fn solve(fit: &TableFit, prepared: &Prepared, heard: &[&Heard]) -> Table {
    let frames = fit.frames;
    let mut table = Table::silent(frames);
    let mut sizes = vec![vec![0.0; prepared.harmonics]; frames];
    // How much the patch hears of each harmonic, over every note and time.
    let heard_of = |k: usize| -> f64 {
        heard
            .iter()
            .zip(&prepared.notes)
            .filter(|(_, note)| k < note.top())
            .flat_map(|(heard, _)| heard.rows.iter().map(move |(_, made)| made[k] * made[k]))
            .sum()
    };
    let weights: Vec<f64> = (0..prepared.harmonics).map(heard_of).collect();
    let mean_weight = weights.iter().sum::<f64>() / weights.len().max(1) as f64;
    for k in 0..prepared.harmonics {
        let (mut diagonal, mut beside, mut right) = (vec![0.0; frames], vec![0.0; frames.saturating_sub(1)], vec![0.0; frames]);
        let mut weight = 0.0;
        for (heard, note) in heard.iter().zip(&prepared.notes) {
            if k + 1 > note.top() {
                continue;
            }
            for ((place, made), target) in heard.rows.iter().zip(&note.sizes) {
                let h = made[k];
                let along = place * (frames - 1) as f64;
                let (f, s) = if fit.nearest || frames == 1 {
                    ((along.round() as usize).min(frames - 1), 0.0)
                } else {
                    let f = (along.floor() as usize).min(frames - 2);
                    (f, along - f as f64)
                };
                // The row is h (1 - s) at f and h s at f + 1, its aim the target's size.
                let (u, v) = (h * (1.0 - s), h * s);
                diagonal[f] += u * u;
                right[f] += u * target[k];
                if s > 0.0 {
                    diagonal[f + 1] += v * v;
                    beside[f] += u * v;
                    right[f + 1] += v * target[k];
                }
                weight += h * h;
            }
        }
        // The smoothing, in proportion to how much the data says; and a ridge too small to
        // matter, so that a frame no candidate reached is still solved.
        let lambda = fit.smooth * weight / frames as f64;
        for f in 0..frames.saturating_sub(1) {
            diagonal[f] += lambda;
            diagonal[f + 1] += lambda;
            beside[f] -= lambda;
        }
        // A pull toward nothing, 40 dB under what the patch hears of an average harmonic: a
        // harmonic the patch all but silences, as above a filter's cutoff, is left out rather
        // than made of noise, and one it hears is not touched.
        let ridge = (1e-4 * mean_weight + 1e-9 * weight).max(1e-12) / frames as f64;
        diagonal.iter_mut().for_each(|d| *d += ridge);
        let solved = tridiagonal(&diagonal, &beside, &right);
        for (f, a) in solved.into_iter().enumerate() {
            sizes[f][k] = a.max(0.0);
        }
    }
    // Each frame at the probe's power unless the frames may differ; otherwise the loudest so.
    let power = |frame: &[f64]| frame.iter().map(|a| a * a).sum::<f64>();
    let aim = AIM_POWER;
    let loudest = sizes.iter().map(|f| power(f)).fold(0.0, f64::max);
    for (f, frame) in sizes.iter().enumerate() {
        let p = if fit.levels { loudest } else { power(frame) };
        let gain = if p > 0.0 { (aim / p).sqrt() } else { 0.0 };
        for (k, a) in frame.iter().enumerate() {
            table.set_harmonic(f, k + 1, a * gain, prepared.phases[k]);
        }
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::fit::{self, Settings, Target};
    use calmsynth_protocol::Command;

    /// The starting patch with a wavetable oscillator for its VA, its frame resting at 0.3.
    fn wavetable_patch() -> (Document, calmsynth_protocol::Patch) {
        let mut document = calmsynth_editing::starting_patch();
        let patch = calmsynth_editing::patch_message(&document, None, 0, 0).patch;
        let va = patch.modules.iter().find(|m| m.name == "VA1").unwrap().id;
        calmsynth_editing::edit(&mut document, Command::Replace { module: va, module_kind: "wavetable".into() }).unwrap();
        let patch = calmsynth_editing::patch_message(&document, None, 0, 0).patch;
        let wt = patch.modules.iter().find(|m| m.kind == "wavetable oscillator").unwrap();
        let port = wt.inputs.iter().position(|i| i.name == "frame").unwrap() as u32;
        calmsynth_editing::edit(&mut document, Command::SetRest { module: wt.id, port, value: 0.3 }).unwrap();
        let patch = calmsynth_editing::patch_message(&document, None, 0, 0).patch;
        (document, patch)
    }

    fn rendered(document: &Document, note: &str) -> Target {
        let played = play::notes(note, 0.6, 0.0, 0.8).unwrap();
        let r = play::render(document, 48_000, &played, &[], Tail::Seconds(0.1), &[]).unwrap();
        Target::new(note.into(), played, Sound { rate: r.rate, left: r.left, right: r.right })
    }

    #[test]
    fn a_table_between_a_saw_and_a_square_is_solved_from_two_notes() {
        let (document, patch) = wavetable_patch();
        let module = patch.modules.iter().find(|m| m.kind == "wavetable oscillator").unwrap();
        // The target's table: a saw, then a square, heard 0.3 of the way between them.
        let mut aimed = Table::silent(2);
        for k in 1..=300 {
            aimed.set_harmonic(0, k, 0.6 / k as f64, 0.0);
            aimed.set_harmonic(1, k, if k % 2 == 1 { 0.6 / k as f64 } else { 0.0 }, 0.0);
        }
        let target_patch = with_table(&document, module.id, Arc::new(aimed.to_wavetable()), "aimed").unwrap();
        let targets = vec![rendered(&target_patch, "C3"), rendered(&target_patch, "C5")];
        let table = TableFit::new(&patch, &module.name, 4, 0.1, false, None).unwrap();
        let prepared = prepare(&table, &targets, 256).unwrap();
        let settings = Settings {
            align: true,
            level: true,
            worst: false,
            options: crate::cmaes::Options { sigma: 0.25, budget: 10, population: None, seed: 1, tolerance: 1e-4, scales: None, stop: None },
        };
        let fitted = fit::fit(&document, &[], &[], &targets, Some((&table, &prepared)), &settings, None, |_, _| {}).unwrap();
        let solved = fitted.table.unwrap();
        for (after, before) in fitted.after.iter().zip(&fitted.before) {
            assert!(after.convergence < 0.1 * before.convergence, "{after:?} from {before:?}");
        }
        // Heard 0.3 of the way along four frames, between the first and second: each harmonic
        // there is the target's, so the second harmonic is 0.7 of a saw's against the first.
        let along = 0.3 * 3.0;
        let at = |k: usize| (1.0 - along) * solved.harmonic(0, k).0 + along * solved.harmonic(1, k).0;
        let second = at(2) / at(1);
        assert!((second - 0.35).abs() < 0.03, "{second}");
        let third = at(3) / at(1);
        assert!((third - 1.0 / 3.0).abs() < 0.03, "{third}");
    }

    #[test]
    fn thomas_solves_a_tridiagonal_system() {
        let (diagonal, beside) = (vec![4.0, 5.0, 6.0, 3.0], vec![1.0, -2.0, 0.5]);
        let x = [1.0, -2.0, 0.5, 3.0];
        let right: Vec<f64> = (0..4)
            .map(|i| {
                diagonal[i] * x[i]
                    + if i > 0 { beside[i - 1] * x[i - 1] } else { 0.0 }
                    + if i < 3 { beside[i] * x[i + 1] } else { 0.0 }
            })
            .collect();
        let solved = tridiagonal(&diagonal, &beside, &right);
        for (a, b) in solved.iter().zip(x) {
            assert!((a - b).abs() < 1e-12, "{solved:?}");
        }
    }
}
