//! Comparing what a patch plays with a WAV file: rendered at the file's own rate, so nothing is
//! resampled; lined up where each begins, and brought to one loudness, unless told not to; then
//! measured side by side, each difference said as the patch against the target.

use std::path::{Path, PathBuf};

use calmsynth_dsp::fft::{Complex, ComplexFft, Direction};
use clap::Args;
use serde::Serialize;

use crate::analysis::{self, Report, Sound};
use crate::said::Said;

#[derive(Args, Clone)]
pub struct CompareArgs {
    /// The WAV file to compare with.
    #[arg(long, short)]
    pub against: PathBuf,
    /// Leaves the two where they are in time, where otherwise the patch is moved to begin where
    /// the target does.
    #[arg(long)]
    pub no_align: bool,
    /// Leaves the two as loud as they are, where otherwise the patch is brought to the target's
    /// loudness before the rest is measured.
    #[arg(long)]
    pub no_level: bool,
    /// Writes the patch's rendering, lined up and levelled as compared, to this WAV file.
    #[arg(long, short)]
    pub out: Option<PathBuf>,
    #[command(flatten)]
    pub options: analysis::Options,
}

/// The multi-resolution spectral distance: at each size of transform, how far apart the two
/// spectrograms are.
#[derive(Serialize, Debug, Clone)]
pub struct Distance {
    /// The mean over the sizes of the spectral convergence, the size of the difference of
    /// magnitudes over the size of the target's: 0 for the same, about 1 or more for unlike.
    pub convergence: f64,
    /// The mean over the sizes of how far apart the magnitudes are in dB, bin by bin, over the
    /// bins where either is within 80 dB of the loudest.
    pub mean_db: f64,
    /// Each size, with its convergence and mean dB.
    pub sizes: Vec<(usize, f64, f64)>,
    /// Moment by moment, each moment counting alike however quiet, so that a fade weighs as
    /// the ear follows it: how far apart the spectra's shapes are in dB, each moment's spectrum
    /// taken against its own loudness, over the bins within 60 dB of that moment's loudest; and
    /// how far apart the moments' loudness is in dB. Over the moments either is within 80 dB of
    /// its loudest moment, the mean over the sizes.
    pub shape_db: f64,
    pub level_db: f64,
}

#[derive(Serialize, Debug, Clone)]
pub struct Comparison {
    /// Samples the patch was moved later by to line up, less for earlier.
    pub shifted: i64,
    /// How much louder the patch was than the target, in dB RMS, before it was levelled.
    pub louder_db: f64,
    pub distance: Distance,
    /// Where and when the two would be heard to differ.
    pub regions: crate::regions::Regions,
    pub patch: Report,
    pub target: Report,
}

fn mean_square(samples: &[f32]) -> f64 {
    samples.iter().filter(|s| s.is_finite()).map(|&s| f64::from(s) * f64::from(s)).sum::<f64>()
        / samples.len().max(1) as f64
}

fn magnitudes(samples: &[f32], bits: u32) -> Vec<Vec<f64>> {
    let size = 1usize << bits;
    let hop = size / 4;
    let fft = ComplexFft::new(bits, Direction::Forward);
    let window: Vec<f32> = (0..size)
        .map(|n| {
            let x = std::f64::consts::PI * n as f64 / size as f64;
            (x.sin() * x.sin()) as f32
        })
        .collect();
    let mut buffer = vec![Complex::ZERO; size];
    let mut frames = Vec::new();
    let mut at = 0;
    while at < samples.len() {
        for (n, slot) in buffer.iter_mut().enumerate() {
            let x = samples.get(at + n).copied().unwrap_or(0.0);
            *slot = Complex::new(if x.is_finite() { x } else { 0.0 } * window[n], 0.0);
        }
        fft.run(&mut buffer);
        frames.push(buffer[..=size / 2].iter().map(|c| f64::from(c.abs())).collect());
        at += hop;
    }
    frames
}

/// A sound's magnitudes at each size of transform the distance uses, 256 to 4096 samples:
/// worked out once for a target that many sounds are measured against.
pub struct Spectra(Vec<Vec<Vec<f64>>>);

pub fn spectra(samples: &[f32]) -> Spectra {
    Spectra((8..=12).map(|bits| magnitudes(samples, bits)).collect())
}

/// The distance between two sounds of one length, at transforms of 256 to 4096 samples.
pub fn distance(patch: &[f32], target: &[f32]) -> Distance {
    distance_between(&spectra(patch), &spectra(target))
}

/// The distance between two sounds of one length, from their spectra.
pub fn distance_between(patch: &Spectra, target: &Spectra) -> Distance {
    let (mut sizes, mut shapes, mut levels) = (Vec::new(), Vec::new(), Vec::new());
    for (bits, (p, t)) in (8..=12).zip(patch.0.iter().zip(&target.0)) {
        let loudest = p.iter().chain(t).flatten().copied().fold(0.0, f64::max);
        let floor = loudest * 1e-4;
        let (mut difference, mut size) = (0.0, 0.0);
        let (mut db_sum, mut db_count) = (0.0, 0usize);
        for (p, t) in p.iter().zip(t) {
            for (&p, &t) in p.iter().zip(t) {
                difference += (t - p) * (t - p);
                size += t * t;
                if p.max(t) > floor {
                    db_sum += (20.0 * (p.max(floor) / t.max(floor)).log10()).abs();
                    db_count += 1;
                }
            }
        }
        let convergence = if size > 0.0 { (difference / size).sqrt() } else { 0.0 };
        let mean_db = if db_count > 0 { db_sum / db_count as f64 } else { 0.0 };
        sizes.push((1usize << bits, convergence, mean_db));
        let (shape, level) = by_moment(p, t);
        shapes.push(shape);
        levels.push(level);
    }
    let n = sizes.len() as f64;
    Distance {
        convergence: sizes.iter().map(|s| s.1).sum::<f64>() / n,
        mean_db: sizes.iter().map(|s| s.2).sum::<f64>() / n,
        sizes,
        shape_db: shapes.iter().sum::<f64>() / n,
        level_db: levels.iter().sum::<f64>() / n,
    }
}

/// How far apart two spectrograms are moment by moment, each moment alike: the shapes of their
/// spectra in dB, and their loudness in dB.
fn by_moment(patch: &[Vec<f64>], target: &[Vec<f64>]) -> (f64, f64) {
    let energy = |frame: &Vec<f64>| frame.iter().map(|m| m * m).sum::<f64>();
    let (pe, te): (Vec<f64>, Vec<f64>) = (patch.iter().map(energy).collect(), target.iter().map(energy).collect());
    let loudest = pe.iter().chain(&te).copied().fold(0.0, f64::max);
    let (mut shapes, mut levels, mut moments) = (0.0, 0.0, 0usize);
    for (n, (p, t)) in patch.iter().zip(target).enumerate() {
        let (ep, et) = (pe[n], te[n]);
        if ep.max(et) <= loudest * 1e-8 || loudest <= 0.0 {
            continue;
        }
        // Each against its own loudness; one silent where the other is not is as far as a
        // moment's floor allows.
        let floor_e = loudest * 1e-8;
        levels += (10.0 * (ep.max(floor_e) / et.max(floor_e)).log10()).abs();
        let (sp, st) = (1.0 / ep.max(floor_e).sqrt(), 1.0 / et.max(floor_e).sqrt());
        let peak = p.iter().zip(t).map(|(&a, &b)| (a * sp).max(b * st)).fold(0.0, f64::max);
        let floor = peak * 1e-3;
        let (mut sum, mut count) = (0.0, 0usize);
        for (&a, &b) in p.iter().zip(t) {
            let (a, b) = (a * sp, b * st);
            if a.max(b) > floor {
                sum += (20.0 * (a.max(floor) / b.max(floor)).log10()).abs();
                count += 1;
            }
        }
        if count > 0 {
            shapes += sum / count as f64;
        }
        moments += 1;
    }
    if moments == 0 { (0.0, 0.0) } else { (shapes / moments as f64, levels / moments as f64) }
}

/// Moves a channel later by `shift` samples, or earlier for less, keeping its length.
fn shifted(channel: &[f32], shift: i64, length: usize) -> Vec<f32> {
    (0..length)
        .map(|n| {
            let from = n as i64 - shift;
            if from >= 0 { channel.get(from as usize).copied().unwrap_or(0.0) } else { 0.0 }
        })
        .collect()
}

/// Lines up and levels the patch's sound against the target's, made as long as the target:
/// how many samples later it was moved, how much louder it was before levelling, and the
/// sound as lined up.
pub fn line_up(patch: &Sound, target: &Sound, align: bool, level: bool) -> (i64, f64, Sound) {
    let length = target.left.len();
    let shift = if align { analysis::onset(target) as i64 - analysis::onset(patch) as i64 } else { 0 };
    let mut lined = Sound {
        rate: patch.rate,
        left: shifted(&patch.left, shift, length),
        right: shifted(&patch.right, shift, length),
    };
    // By integrated loudness, as the ear weighs it; by RMS where either is too short or quiet to
    // be gated.
    let lufs = |s: &Sound| crate::loudness::loudness(&s.left, &s.right, s.rate).integrated;
    let louder_db = match (lufs(&lined), lufs(target)) {
        (Some(p), Some(t)) => p - t,
        _ => {
            let (p, t) = (mean_square(&lined.mid()), mean_square(&target.mid()));
            if p > 0.0 && t > 0.0 { 10.0 * (p / t).log10() } else { 0.0 }
        }
    };
    if level && louder_db != 0.0 {
        let gain = 10f64.powf(-louder_db / 20.0) as f32;
        lined.left.iter_mut().chain(&mut lined.right).for_each(|s| *s *= gain);
    }
    (shift, louder_db, lined)
}

/// Lines up and levels the patch's sound against the target's, both made as long as the
/// target, and measures the two side by side.
pub fn compare(patch: &Sound, target: &Sound, args: &CompareArgs) -> (Comparison, Sound) {
    let (shift, louder_db, lined) = line_up(patch, target, !args.no_align, !args.no_level);
    let comparison = Comparison {
        shifted: shift,
        louder_db,
        distance: distance(&lined.mid(), &target.mid()),
        regions: crate::regions::regions(&lined.mid(), &target.mid(), target.rate),
        patch: analysis::analyze(&lined, &args.options),
        target: analysis::analyze(target, &args.options),
    };
    (comparison, lined)
}

fn signed(value: f64) -> String {
    if value.abs() < 0.05 { "0.0".into() } else { format!("{value:+.1}") }
}

fn seconds(value: f64) -> String {
    if value < 0.1 { format!("{:.1} ms", value * 1000.0) } else { format!("{value:.2} s") }
}

/// The comparison as a tree, each line beginning with what it is about; differences are the
/// patch's less the target's.
pub fn said(c: &Comparison, rate: u32) -> Vec<Said> {
    let (p, t) = (&c.patch, &c.target);
    let mut said = Vec::new();
    said.push(Said::branch(
        "distance",
        vec![
            Said::leaf(format!(
                "convergence {:.3}, magnitudes {:.1} dB apart on average (0 and 0 are the same)",
                c.distance.convergence, c.distance.mean_db
            )),
            Said::list(
                "by transform size, convergence and dB",
                c.distance
                    .sizes
                    .iter()
                    .map(|(size, conv, db)| format!("{size} {conv:.3} {db:.1} dB")),
            ),
            Said::leaf(format!(
                "moment by moment, each alike however quiet: the spectra's shapes {:.1} dB apart, the levels {:.1} dB apart",
                c.distance.shape_db, c.distance.level_db
            )),
        ],
    ));
    said.push(crate::regions::said(&c.regions, "the patch", 8));
    said.push(Said::leaf(format!(
        "lined up: patch moved {} {}; it was {} LU against the target before levelling by integrated loudness",
        seconds((c.shifted.unsigned_abs() as f64) / f64::from(rate)),
        if c.shifted >= 0 { "later" } else { "earlier" },
        signed(c.louder_db)
    )));
    match (&p.envelope, &t.envelope) {
        (Some(pe), Some(te)) => {
            let fall = |f: Option<f64>| f.map_or("none".into(), |f| seconds(60.0 / f));
            said.push(Said::branch(
                "envelope",
                vec![
                    Said::leaf(format!(
                        "peaks {} after the onset, target {}; sounds {}, target {}",
                        seconds(pe.peak_after),
                        seconds(te.peak_after),
                        seconds(pe.length),
                        seconds(te.length)
                    )),
                    Said::list(
                        "dB from each one's peak, the patch less the target",
                        pe.checkpoints.iter().zip(&te.checkpoints).map(|((time, a), (_, b))| {
                            format!("{} {} ({:.1} against {:.1})", seconds(*time), signed(a - b), a, b)
                        }),
                    ),
                    Said::leaf(format!(
                        "the last falls 60 dB in {}, target {}",
                        fall(pe.final_fall),
                        fall(te.final_fall)
                    )),
                ],
            ));
        }
        (None, Some(_)) => said.push(Said::leaf("envelope: the patch is silent")),
        (Some(_), None) => said.push(Said::leaf("envelope: the target is silent")),
        (None, None) => said.push(Said::leaf("envelope: both are silent")),
    }
    said.push(Said::leaf(match (&p.pitch, &t.pitch) {
        (Some(pp), Some(tp)) if pp.hertz > 0.0 && tp.hertz > 0.0 => format!(
            "pitch: {:.2} Hz, target {:.2} Hz, {} cents; strays {:.1} cents, target {:.1}; periodicity {:.2}, target {:.2}",
            pp.hertz,
            tp.hertz,
            signed(1200.0 * (pp.hertz / tp.hertz).log2()),
            pp.spread_cents,
            tp.spread_cents,
            pp.periodicity,
            tp.periodicity
        ),
        (pp, tp) => format!(
            "pitch: {}, target {}",
            pp.as_ref().map_or("none".into(), |p| p.note.clone()),
            tp.as_ref().map_or("none".into(), |p| p.note.clone())
        ),
    }));
    if !p.harmonics.is_empty() && !t.harmonics.is_empty() {
        said.push(Said::list(
            "harmonics, dB from each one's first, the patch less the target",
            p.harmonics.iter().zip(&t.harmonics).enumerate().map(|(n, (a, b))| {
                // A level under the analyser's floor is the window's leakage: said as that, and
                // no difference is made of it.
                let under = |levels: &analysis::Report, level: f64| {
                    levels.harmonic_floor.get(n).is_some_and(|&floor| analysis::under_floor(level, floor))
                };
                let said =
                    |level: f64, under: bool| if under { "under the floor".to_string() } else { format!("{level:.1}") };
                let (pu, tu) = (under(p, *a), under(t, *b));
                if pu && tu {
                    format!("{} both under the analyser's floor", n + 2)
                } else if pu || tu {
                    format!("{} ({} against {})", n + 2, said(*a, pu), said(*b, tu))
                } else {
                    format!("{} {} ({:.1} against {:.1})", n + 2, signed(a - b), a, b)
                }
            }),
        ));
    }
    said.push(Said::leaf(format!(
        "spectrum: centroid {:.0} Hz, target {:.0} Hz; 85 percent below {:.0} Hz, target {:.0} Hz; flatness {:.3}, target {:.3}",
        p.spectrum.centroid,
        t.spectrum.centroid,
        p.spectrum.rolloff,
        t.spectrum.rolloff,
        p.spectrum.flatness,
        t.spectrum.flatness
    )));
    // Bands, as dB of the whole each: comparable when the two are levelled.
    let loudest_p = p.spectrum.bands.iter().map(|b| b.1).fold(f64::MIN, f64::max);
    let loudest_t = t.spectrum.bands.iter().map(|b| b.1).fold(f64::MIN, f64::max);
    said.push(Said::list(
        "bands, third octaves within 80 dB of the loudest, the patch less the target in dB",
        p.spectrum.bands.iter().zip(&t.spectrum.bands).filter(|(a, b)| a.1 > -80.0 || b.1 > -80.0).map(
            |((centre, a), (_, b))| {
                let name =
                    if *centre >= 1000.0 { format!("{:.2} kHz", centre / 1000.0) } else { format!("{centre:.0} Hz") };
                format!("{name} {}", signed((a - loudest_p) - (b - loudest_t)))
            },
        ),
    ));
    if !p.brightness.is_empty() && !t.brightness.is_empty() {
        said.push(Said::list(
            "brightness, centroid by time from the onset",
            p.brightness
                .iter()
                .zip(&t.brightness)
                .map(|((time, a), (_, b))| format!("{} {:.0} against {:.0} Hz", seconds(*time), a, b)),
        ));
    }
    let side = |s: Option<f64>| s.map_or("mono".into(), |s| format!("sides {s:.1} dB below the middle"));
    said.push(Said::leaf(format!(
        "stereo: correlation {:.3}, target {:.3}; {}, target {}",
        p.stereo.correlation,
        t.stereo.correlation,
        side(p.stereo.side_below_mid_db),
        side(t.stereo.side_below_mid_db)
    )));
    said
}

/// Writes the four pictures: the two beside each other, the target on the left; the patch's;
/// the target's; and where they differ.
pub fn pictures(patch: &Sound, target: &Sound, png: &Path, view: crate::picture::View) -> Result<Vec<PathBuf>, String> {
    let named = |which: &str| {
        let stem = png.file_stem().map_or("compare".into(), |s| s.to_string_lossy().into_owned());
        png.with_file_name(format!("{stem}.{which}.png"))
    };
    let (pair, a, b, c) = (named("pair"), named("patch"), named("target"), named("difference"));
    crate::picture::pair(target, patch, &pair, view)?;
    crate::picture::spectrogram(patch, &a, view)?;
    crate::picture::spectrogram(target, &b, view)?;
    crate::picture::difference(patch, target, &c, view)?;
    Ok(vec![pair, a, b, c])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saw(hertz: f64, delay: usize, gain: f32) -> Sound {
        let rate = 48_000;
        let samples: Vec<f32> = (0..rate as usize)
            .map(|n| {
                if n < delay {
                    return 0.0;
                }
                let t = (n - delay) as f64 / f64::from(rate);
                gain * (2.0 * (t * hertz).fract() - 1.0) as f32
            })
            .collect();
        Sound { rate, left: samples.clone(), right: samples }
    }

    fn args() -> CompareArgs {
        CompareArgs {
            against: PathBuf::new(),
            no_align: false,
            no_level: false,
            out: None,
            options: analysis::Options {
                json: false,
                tree: false,
                linear: false,
                resolution: Default::default(),
                harmonics: 8,
                png: None,
            },
        }
    }

    #[test]
    fn a_sound_later_and_quieter_is_lined_up_and_levelled_to_nothing_apart() {
        let (comparison, _) = compare(&saw(110.0, 0, 0.25), &saw(110.0, 480, 0.5), &args());
        assert_eq!(comparison.shifted, 480);
        assert!((comparison.louder_db + 6.02).abs() < 0.1, "{}", comparison.louder_db);
        assert!(comparison.distance.convergence < 1e-3, "{:?}", comparison.distance);
        assert!(comparison.distance.mean_db < 0.01, "{:?}", comparison.distance);
    }

    #[test]
    fn a_fade_differing_40_db_down_is_heard_moment_by_moment() {
        // A saw, then 40 dB down for as long: in one a saw still, in the other a sine.
        let sound = |fade_saw: bool| -> Vec<f32> {
            (0..48_000)
                .map(|n| {
                    let t = n as f64 / 48_000.0;
                    let x = if n < 24_000 || fade_saw {
                        2.0 * (t * 220.0).fract() - 1.0
                    } else {
                        (std::f64::consts::TAU * 220.0 * t).sin()
                    };
                    (x * if n < 24_000 { 0.5 } else { 0.005 }) as f32
                })
                .collect()
        };
        let (a, b) = (sound(true), sound(false));
        let same = distance(&a, &a);
        assert!(same.shape_db < 1e-9 && same.level_db < 1e-9, "{same:?}");
        let apart = distance(&a, &b);
        assert!(apart.convergence < 0.02, "the loud half hides it from the convergence: {apart:?}");
        // Half the moments are the fade, a sine against a saw: some 18 dB apart in shape each.
        assert!(apart.shape_db > 7.0, "{apart:?}");
        assert!(apart.shape_db > 3.0 * apart.mean_db, "{apart:?}");
    }

    #[test]
    fn another_pitch_is_far_apart() {
        let (comparison, _) = compare(&saw(110.0, 0, 0.5), &saw(123.0, 0, 0.5), &args());
        assert!(comparison.distance.convergence > 0.5, "{:?}", comparison.distance);
    }
}
