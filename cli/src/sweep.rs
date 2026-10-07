//! Sweeping one input, setting, or macro of a patch through values: a copy of the patch is
//! played at each, nothing kept, and each measure said step by step and then as a shape: where
//! it rises and falls, where it moves most, and where it moves less than an ear would hear.
//! Against a target, the distance at each step is a slice through what the fitter will search,
//! and its dips are said, as a fitter may settle in any of them.

use calmsynth_engine::Document;
use serde::Serialize;

use crate::analysis::{self, Report, Sound};
use crate::play::{self, Tail, Timed};

/// One value the sweep plays.
#[derive(Clone)]
pub struct Step {
    /// The value as said: "1260 Hz", "saw".
    pub label: String,
    /// Where it lies along the sweep, in its units, or as an octave count (log2) for a sweep by
    /// ratio; none for a choice, which has no between.
    pub coordinate: Option<f64>,
    /// The patch to play, changed to the value.
    pub document: Document,
    /// The macros to play it with.
    pub macros: Vec<(usize, f32)>,
}

/// How the sweep's values are spread, which is how a value between two steps is found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spacing {
    /// The same distance apart.
    Even,
    /// The same ratio apart, as hertz and seconds are heard.
    Ratio,
}

impl Spacing {
    pub fn value(self, coordinate: f64) -> f64 {
        match self {
            Spacing::Even => coordinate,
            Spacing::Ratio => coordinate.exp2(),
        }
    }

    pub fn coordinate(self, value: f64) -> f64 {
        match self {
            Spacing::Even => value,
            Spacing::Ratio => value.log2(),
        }
    }
}

/// `steps` values from `from` to `to`, both included.
pub fn spread(from: f64, to: f64, steps: usize, spacing: Spacing) -> Vec<f64> {
    let (a, b) = (spacing.coordinate(from), spacing.coordinate(to));
    if steps < 2 {
        return vec![from];
    }
    (0..steps)
        .map(|n| {
            let t = n as f64 / (steps - 1) as f64;
            spacing.value(a + (b - a) * t)
        })
        .collect()
}

/// A number as a player would write it: four figures at most, no trailing zeros.
pub fn number(value: f64) -> String {
    if value == 0.0 || !value.is_finite() {
        return format!("{value}");
    }
    let figures = 4 - 1 - value.abs().log10().floor() as i32;
    let text = format!("{:.*}", figures.max(0) as usize, value);
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    }
}

/// What can be measured at each step.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub enum Measure {
    Loudness,
    Peak,
    Pitch,
    Brightness,
    Rolloff,
    Flatness,
    Attack,
    Length,
    Decay,
    Width,
    Harmonic(usize),
    Distance,
    Heard,
}

pub const MEASURES: &str = "loudness, peak, pitch, brightness, rolloff, flatness, attack, length, decay, width, harmonic2 to harmonic32, and against a target, heard and distance";

impl Measure {
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim().to_ascii_lowercase();
        Ok(match text.as_str() {
            "loudness" => Measure::Loudness,
            "peak" => Measure::Peak,
            "pitch" => Measure::Pitch,
            "brightness" => Measure::Brightness,
            "rolloff" => Measure::Rolloff,
            "flatness" => Measure::Flatness,
            "attack" => Measure::Attack,
            "length" => Measure::Length,
            "decay" => Measure::Decay,
            "width" => Measure::Width,
            "distance" => Measure::Distance,
            "heard" => Measure::Heard,
            _ => match text.strip_prefix("harmonic").and_then(|n| n.parse::<usize>().ok()) {
                Some(n) if (2..=32).contains(&n) => Measure::Harmonic(n),
                _ => return Err(format!("there is no measure \"{text}\"; there are {MEASURES}")),
            },
        })
    }

    pub fn name(self) -> String {
        match self {
            Measure::Loudness => "loudness".into(),
            Measure::Peak => "peak".into(),
            Measure::Pitch => "pitch".into(),
            Measure::Brightness => "brightness".into(),
            Measure::Rolloff => "rolloff".into(),
            Measure::Flatness => "flatness".into(),
            Measure::Attack => "attack".into(),
            Measure::Length => "length".into(),
            Measure::Decay => "decay".into(),
            Measure::Width => "width".into(),
            Measure::Harmonic(n) => format!("harmonic {n}"),
            Measure::Distance => "distance".into(),
            Measure::Heard => "heard".into(),
        }
    }

    pub fn needs_target(self) -> bool {
        matches!(self, Measure::Distance | Measure::Heard)
    }

    /// Whether it is heard by ratios, as hertz and seconds are, and so compared as octaves.
    fn by_ratio(self) -> bool {
        matches!(
            self,
            Measure::Pitch
                | Measure::Brightness
                | Measure::Rolloff
                | Measure::Attack
                | Measure::Length
                | Measure::Decay
        )
    }

    /// About the least change heard, in the measure's units, or in octaves where it is by
    /// ratio: rough figures from the literature on just-noticeable differences, Claude's
    /// choice. For the distances, the least change worth calling a dip.
    fn heard(self) -> f64 {
        match self {
            Measure::Loudness | Measure::Peak | Measure::Width | Measure::Harmonic(_) => 1.0,
            // 5 cents.
            Measure::Pitch => 5.0 / 1200.0,
            // 5 percent.
            Measure::Brightness | Measure::Rolloff => 1.05f64.log2(),
            // 10 percent.
            Measure::Attack | Measure::Length | Measure::Decay => 1.1f64.log2(),
            Measure::Flatness => 0.02,
            Measure::Distance => 0.01,
            Measure::Heard => 0.25,
        }
    }

    fn of(self, report: &Report, against: Option<&Against>) -> Option<f64> {
        match self {
            Measure::Loudness => Some(report.loudness.integrated.unwrap_or(report.level.rms_db)),
            Measure::Peak => Some(report.loudness.true_peak),
            Measure::Pitch => report.pitch.as_ref().map(|p| p.hertz).filter(|h| *h > 0.0),
            Measure::Brightness => Some(report.spectrum.centroid).filter(|c| *c > 0.0),
            Measure::Rolloff => Some(report.spectrum.rolloff).filter(|c| *c > 0.0),
            Measure::Flatness => Some(report.spectrum.flatness),
            Measure::Attack => report.envelope.as_ref().map(|e| e.peak_after.max(0.001)),
            Measure::Length => report.envelope.as_ref().map(|e| e.length.max(0.001)),
            Measure::Decay => report
                .envelope
                .as_ref()
                .and_then(|e| e.final_fall)
                .filter(|f| *f > 0.0)
                .map(|f| 60.0 / f),
            Measure::Width => report.stereo.side_below_mid_db.map(|d| -d),
            Measure::Harmonic(n) => report.harmonics.get(n - 2).copied(),
            Measure::Distance => against.map(|a| a.convergence),
            Measure::Heard => against.map(|a| a.heard_db),
        }
        .filter(|v| v.is_finite())
    }

    fn said(self, value: f64) -> String {
        let hertz = |v: f64| {
            if v >= 1000.0 {
                format!("{:.2} kHz", v / 1000.0)
            } else {
                format!("{v:.0} Hz")
            }
        };
        let seconds = |v: f64| {
            if v < 0.1 {
                format!("{:.1} ms", v * 1000.0)
            } else {
                format!("{v:.2} s")
            }
        };
        match self {
            Measure::Loudness => format!("{value:.1} LUFS"),
            Measure::Peak => format!("{value:.1} dBTP"),
            Measure::Pitch => format!("{value:.2} Hz"),
            Measure::Brightness | Measure::Rolloff => hertz(value),
            Measure::Flatness => format!("{value:.3}"),
            Measure::Attack | Measure::Length | Measure::Decay => seconds(value),
            Measure::Width => format!("sides {:.1} dB below the middle", -value),
            Measure::Harmonic(_) => format!("{value:.1} dB"),
            Measure::Distance => format!("{value:.3}"),
            Measure::Heard => format!("{value:.2} dB"),
        }
    }

    /// A change, said in the measure's own terms: cents for pitch, LU for loudness.
    fn change(self, from: f64, to: f64) -> String {
        match self {
            Measure::Pitch => format!("{:.1} cents", (1200.0 * (to / from).log2()).abs()),
            Measure::Loudness => format!("{:.1} LU", (to - from).abs()),
            Measure::Peak | Measure::Width | Measure::Harmonic(_) | Measure::Heard => {
                format!("{:.1} dB", (to - from).abs())
            }
            _ if self.by_ratio() => {
                let ratio = if to > from { to / from } else { from / to };
                format!("{ratio:.2} times")
            }
            _ => format!("{}", number((to - from).abs())),
        }
    }

    /// A value as compared: octaves where it is heard by ratio.
    fn compared(self, value: f64) -> f64 {
        if self.by_ratio() { value.log2() } else { value }
    }
}

/// How a step's sound stands against the target's.
#[derive(Serialize, Clone, Debug)]
pub struct Against {
    /// The spectral convergence, mean over the sizes of transform: 0 for the same.
    pub convergence: f64,
    /// How far apart the two are in dB, as heard, over the cells either is heard in.
    pub heard_db: f64,
}

/// What was measured at one step.
#[derive(Serialize, Clone, Debug)]
pub struct Measured {
    pub label: String,
    pub coordinate: Option<f64>,
    /// Each measure's value, in order; none where there was nothing to measure.
    pub values: Vec<Option<f64>>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Swept {
    pub measures: Vec<String>,
    pub steps: Vec<Measured>,
}

/// Plays every step, as many at once as there are threads, and measures each.
pub fn sweep(
    steps: &[Step],
    rate: u32,
    played: &[Timed],
    tail: Tail,
    measures: &[Measure],
    target: Option<&Sound>,
) -> Result<Swept, String> {
    let options = analysis::Options {
        json: false,
        tree: false,
        linear: false,
        harmonics: measures
            .iter()
            .map(|m| if let Measure::Harmonic(n) = m { *n } else { 0 })
            .max()
            .unwrap_or(0)
            .max(8),
        png: None,
    };
    let next = std::sync::atomic::AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(steps.len());
    let mut results: Vec<Option<Result<Measured, String>>> = vec![None; steps.len()];
    let done: Vec<(usize, Result<Measured, String>)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let n = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(step) = steps.get(n) else { break };
                        done.push((n, measure(step, rate, played, tail, measures, target, &options)));
                    }
                    done
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap_or_default())
            .collect()
    });
    for (n, result) in done {
        results[n] = Some(result);
    }
    let steps = results
        .into_iter()
        .map(|r| r.unwrap_or_else(|| Err("a step was not played".into())))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Swept {
        measures: measures.iter().map(|m| m.name()).collect(),
        steps,
    })
}

fn measure(
    step: &Step,
    rate: u32,
    played: &[Timed],
    tail: Tail,
    measures: &[Measure],
    target: Option<&Sound>,
    options: &analysis::Options,
) -> Result<Measured, String> {
    let rendered = play::render(&step.document, rate, played, &step.macros, tail, &[])
        .map_err(|error| format!("at {}: {error}", step.label))?;
    let sound = Sound {
        rate: rendered.rate,
        left: rendered.left,
        right: rendered.right,
    };
    let report = analysis::analyze(&sound, options);
    let against = target.map(|target| {
        let (_, _, lined) = crate::compare::line_up(&sound, target, true, true);
        let (mid, aim) = (lined.mid(), target.mid());
        Against {
            convergence: crate::compare::distance(&mid, &aim).convergence,
            heard_db: crate::regions::regions(&mid, &aim, target.rate).mean_db,
        }
    });
    Ok(Measured {
        label: step.label.clone(),
        coordinate: step.coordinate,
        values: measures.iter().map(|m| m.of(&report, against.as_ref())).collect(),
    })
}

/// The turning points of a sequence, its first point among them, by a zigzag that turns only
/// where the values come back by `least` or more; so a wobble smaller than an ear would hear is
/// not a turn. Each is the index into `points`.
fn turns(points: &[(usize, f64)], least: f64) -> Vec<usize> {
    let mut turns = vec![0];
    let mut direction = 0.0f64;
    let mut extreme = 0;
    for (n, &(_, value)) in points.iter().enumerate().skip(1) {
        let at = points[extreme].1;
        if direction == 0.0 {
            if (value - at).abs() >= least {
                direction = (value - at).signum();
                extreme = n;
            }
        } else if (value - at) * direction > 0.0 {
            extreme = n;
        } else if (at - value) * direction >= least {
            turns.push(extreme);
            direction = -direction;
            extreme = n;
        }
    }
    if direction != 0.0 {
        turns.push(extreme);
    }
    turns
}

/// The minimum of the parabola through three points, where it has one between the outer two.
fn vertex((a, fa): (f64, f64), (b, fb): (f64, f64), (c, fc): (f64, f64)) -> Option<f64> {
    let p = (b - a) * (fb - fc);
    let q = (b - c) * (fb - fa);
    let denominator = p - q;
    if denominator.abs() < 1e-300 {
        return None;
    }
    let x = b - 0.5 * ((b - a) * p - (b - c) * q) / denominator;
    // A minimum, not a maximum, and between the outer points.
    let curvature = ((fc - fb) / (c - b) - (fb - fa) / (b - a)) / (c - a);
    (curvature > 0.0 && x > a.min(c) && x < a.max(c)).then_some(x)
}

/// The sweep, step by step and then each measure's shape, in words.
pub fn lines(swept: &Swept, measures: &[Measure], spacing: Spacing, unit: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for step in &swept.steps {
        let said: Vec<String> = measures
            .iter()
            .zip(&step.values)
            .map(|(m, v)| format!("{} {}", m.name(), v.map_or("none".into(), |v| m.said(v))))
            .collect();
        lines.push(format!("at {}: {}", step.label, said.join(", ")));
    }
    for (index, &m) in measures.iter().enumerate() {
        lines.push(shape(swept, index, m, spacing, unit));
    }
    lines
}

fn shape(swept: &Swept, index: usize, m: Measure, spacing: Spacing, unit: &str) -> String {
    let name = m.name();
    let points: Vec<(usize, f64)> = swept
        .steps
        .iter()
        .enumerate()
        .filter_map(|(n, s)| s.values[index].map(|v| (n, v)))
        .collect();
    let label = |n: usize| swept.steps[n].label.as_str();
    let missing = swept.steps.len() - points.len();
    let missing = if missing > 0 {
        format!("; none at {missing} of the steps")
    } else {
        String::new()
    };
    if points.len() < 2 {
        return format!("{name}: too few steps measured to say how it moves{missing}");
    }
    let compared: Vec<(usize, f64)> = points.iter().map(|&(n, v)| (n, m.compared(v))).collect();
    let least = m.heard();
    let turning = turns(&compared, least);
    let mut parts = Vec::new();
    // Options of a choice have no order, so no rise or fall between them.
    let ordered = swept.steps.iter().all(|s| s.coordinate.is_some());
    if !ordered {
        let highest = points.iter().fold(points[0], |a, &b| if b.1 > a.1 { b } else { a });
        let lowest = points.iter().fold(points[0], |a, &b| if b.1 < a.1 { b } else { a });
        let heard = m.compared(highest.1) - m.compared(lowest.1) >= least;
        parts.push(if m.needs_target() {
            format!("lowest at {}, {}", label(lowest.0), m.said(lowest.1))
        } else if heard {
            format!(
                "highest at {}, {}; lowest at {}, {}; {} apart",
                label(highest.0),
                m.said(highest.1),
                label(lowest.0),
                m.said(lowest.1),
                m.change(lowest.1, highest.1)
            )
        } else {
            format!("no heard change, from {} to {}", m.said(lowest.1), m.said(highest.1))
        });
        return format!("{name}: {}{missing}", parts.join("; "));
    }
    if m.needs_target() {
        parts.push(dips(swept, &points, &compared, &turning, m, spacing, unit));
    } else if turning.len() < 2 {
        let lowest = points.iter().map(|p| p.1).fold(f64::MAX, f64::min);
        let highest = points.iter().map(|p| p.1).fold(f64::MIN, f64::max);
        parts.push(format!(
            "no heard change over the sweep, from {} to {}",
            m.said(lowest),
            m.said(highest)
        ));
    } else if turning.len() <= 5 {
        let mut said = format!("{} at {}", m.said(points[turning[0]].1), label(points[turning[0]].0));
        for pair in turning.windows(2) {
            let (from, to) = (points[pair[0]], points[pair[1]]);
            said += &format!(
                ", {} {} to {} at {}",
                if to.1 > from.1 { "rises" } else { "falls" },
                m.change(from.1, to.1),
                m.said(to.1),
                label(to.0)
            );
        }
        parts.push(said);
    } else {
        let highest = points.iter().fold(points[0], |a, &b| if b.1 > a.1 { b } else { a });
        let lowest = points.iter().fold(points[0], |a, &b| if b.1 < a.1 { b } else { a });
        parts.push(format!(
            "turns {} times; highest {} at {}, lowest {} at {}",
            turning.len() - 1,
            m.said(highest.1),
            label(highest.0),
            m.said(lowest.1),
            label(lowest.0)
        ));
    }
    if !m.needs_target() && turning.len() >= 2 && points.len() >= 3 {
        // Where it moves most from one step to the next.
        let most = compared
            .windows(2)
            .enumerate()
            .max_by(|a, b| {
                let (x, y) = ((a.1[1].1 - a.1[0].1).abs(), (b.1[1].1 - b.1[0].1).abs());
                x.total_cmp(&y)
            })
            .map(|(n, _)| n)
            .unwrap_or(0);
        let (from, to) = (points[most], points[most + 1]);
        parts.push(format!(
            "moves most from {} to {}, {}",
            label(from.0),
            label(to.0),
            m.change(from.1, to.1)
        ));
        // Runs of three steps or more over which it changes less than is heard.
        let mut start = 0;
        while start < compared.len() {
            let (mut low, mut high) = (compared[start].1, compared[start].1);
            let mut end = start;
            while end + 1 < compared.len() {
                let v = compared[end + 1].1;
                if high.max(v) - low.min(v) >= least {
                    break;
                }
                low = low.min(v);
                high = high.max(v);
                end += 1;
            }
            if end >= start + 2 {
                parts.push(format!(
                    "no heard change from {} to {}",
                    label(points[start].0),
                    label(points[end].0)
                ));
            }
            start = end + 1;
        }
    }
    format!("{name}: {}{missing}", parts.join("; "))
}

/// Where a distance is lowest, how many dips it has, and where a fitter might settle.
fn dips(
    swept: &Swept,
    points: &[(usize, f64)],
    compared: &[(usize, f64)],
    turning: &[usize],
    m: Measure,
    spacing: Spacing,
    unit: &str,
) -> String {
    let label = |n: usize| swept.steps[n].label.as_str();
    let best = (0..points.len())
        .min_by(|&a, &b| points[a].1.total_cmp(&points[b].1))
        .unwrap_or(0);
    let mut said = format!("lowest at {}, {}", label(points[best].0), m.said(points[best].1));
    // Between steps, by a parabola through the lowest and its neighbours, where all three have
    // a place along the sweep.
    if best > 0 && best + 1 < points.len() {
        let place = |n: usize| swept.steps[points[n].0].coordinate;
        if let (Some(a), Some(b), Some(c)) = (place(best - 1), place(best), place(best + 1)) {
            if let Some(x) = vertex(
                (a, compared[best - 1].1),
                (b, compared[best].1),
                (c, compared[best + 1].1),
            ) {
                let value = spacing.value(x);
                said += &format!(
                    "; between the steps about it, a parabola puts the lowest at {}{}",
                    number(value),
                    if unit.is_empty() { String::new() } else { format!(" {unit}") }
                );
            }
        }
    }
    // The dips are the zigzag's lowest turns, and an end where the sweep leaves it rising.
    let mut lows: Vec<usize> = Vec::new();
    if turning.len() < 2 {
        said += "; no dip deeper than the rest";
        return said;
    }
    for (k, &t) in turning.iter().enumerate() {
        let before = k.checked_sub(1).map(|j| points[turning[j]].1);
        let after = turning.get(k + 1).map(|&j| points[j].1);
        let value = points[t].1;
        if before.is_none_or(|b| b > value) && after.is_none_or(|a| a > value) {
            lows.push(t);
        }
    }
    // The end of the sweep, past the last turn, where the last stretch falls to it.
    let last = points.len() - 1;
    if *turning.last().unwrap_or(&0) != last && !lows.contains(&last) {
        let at = turning.last().copied().unwrap_or(0);
        if points[last].1 < points[at].1 {
            lows.push(last);
        }
    }
    if lows.len() <= 1 {
        said += "; one dip, so a fitter would find it from anywhere along this sweep";
    } else {
        let each: Vec<String> = lows
            .iter()
            .map(|&n| format!("{} ({})", label(points[n].0), m.said(points[n].1)))
            .collect();
        said += &format!(
            "; {} dips, at {}: a fitter started beyond a rise between them may settle in the nearer",
            lows.len(),
            each.join(", ")
        );
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spread_by_ratio_doubles_evenly() {
        let values = spread(100.0, 1600.0, 5, Spacing::Ratio);
        for (v, want) in values.iter().zip([100.0, 200.0, 400.0, 800.0, 1600.0]) {
            assert!((v - want).abs() < 1e-9, "{values:?}");
        }
    }

    #[test]
    fn a_parabola_finds_the_lowest_between_steps() {
        let f = |x: f64| (x - 1.3) * (x - 1.3) + 2.0;
        let x = vertex((1.0, f(1.0)), (1.5, f(1.5)), (2.5, f(2.5))).unwrap();
        assert!((x - 1.3).abs() < 1e-12, "{x}");
        assert!(vertex((0.0, 0.0), (1.0, 1.0), (2.0, 0.0)).is_none(), "a peak is not a dip");
    }

    #[test]
    fn a_wobble_smaller_than_heard_is_not_a_turn() {
        let points: Vec<(usize, f64)> =
            [0.0, 2.0, 4.0, 3.6, 6.0, 8.0, 3.0].iter().copied().enumerate().collect();
        assert_eq!(turns(&points, 1.0), vec![0, 5, 6]);
        let flat: Vec<(usize, f64)> = [0.0, 0.3, -0.2, 0.4].iter().copied().enumerate().collect();
        assert_eq!(turns(&flat, 1.0), vec![0]);
    }

    /// The starting patch with one input's rest set at each value.
    fn steps(module: &str, input: &str, values: &[f64]) -> Vec<Step> {
        let document = calmsynth_editing::starting_patch();
        let patch = calmsynth_editing::patch_message(&document, None, 0, 0).patch;
        let found = patch.modules.iter().find(|m| m.name == module).unwrap();
        let port = found.inputs.iter().position(|i| i.name == input).unwrap() as u32;
        values
            .iter()
            .map(|&v| {
                let mut changed = document.clone();
                calmsynth_editing::edit(
                    &mut changed,
                    calmsynth_protocol::Command::SetRest {
                        module: found.id,
                        port,
                        value: v as f32,
                    },
                )
                .unwrap();
                Step {
                    label: number(v),
                    coordinate: Some(v),
                    document: changed,
                    macros: Vec::new(),
                }
            })
            .collect()
    }

    fn played() -> Vec<Timed> {
        crate::play::notes("C3", 0.5, 0.0, 0.8).unwrap()
    }

    #[test]
    fn a_louder_sum_is_measured_louder_by_as_much() {
        let swept = sweep(
            &steps("voice sum", "dB", &[-12.0, -6.0, 0.0]),
            48_000,
            &played(),
            Tail::Seconds(0.1),
            &[Measure::Loudness],
            None,
        )
        .unwrap();
        let loudness: Vec<f64> = swept.steps.iter().map(|s| s.values[0].unwrap()).collect();
        assert!((loudness[1] - loudness[0] - 6.0).abs() < 0.1, "{loudness:?}");
        assert!((loudness[2] - loudness[1] - 6.0).abs() < 0.1, "{loudness:?}");
        let said = lines(&swept, &[Measure::Loudness], Spacing::Even, "dB");
        assert!(said.last().unwrap().contains("rises 12.0 LU"), "{said:?}");
    }

    #[test]
    fn against_a_target_the_distance_is_lowest_at_its_value() {
        let target = &steps("VA1", "pitch", &[0.5])[0];
        let rendered =
            play::render(&target.document, 48_000, &played(), &[], Tail::Seconds(0.1), &[]).unwrap();
        let target = Sound {
            rate: rendered.rate,
            left: rendered.left,
            right: rendered.right,
        };
        let values: Vec<f64> = (0..9).map(|n| -1.0 + 0.25 * f64::from(n)).collect();
        let measures = [Measure::Distance];
        let swept = sweep(
            &steps("VA1", "pitch", &values),
            48_000,
            &played(),
            Tail::Seconds(0.1),
            &measures,
            Some(&target),
        )
        .unwrap();
        let distance: Vec<f64> = swept.steps.iter().map(|s| s.values[0].unwrap()).collect();
        assert!(distance[6] < 1e-3, "{distance:?}");
        assert!(distance.iter().enumerate().all(|(n, d)| n == 6 || *d > 0.1), "{distance:?}");
        let said = lines(&swept, &measures, Spacing::Even, "semitones");
        assert!(said.last().unwrap().starts_with("distance: lowest at 0.5,"), "{said:?}");
    }

    #[test]
    fn numbers_are_said_to_four_figures() {
        assert_eq!(number(1259.92), "1260");
        assert_eq!(number(0.012346), "0.01235");
        assert_eq!(number(200.0), "200");
        assert_eq!(number(-12.5), "-12.5");
    }
}
