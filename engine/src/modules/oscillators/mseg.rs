//! The MSEG: an oscillator whose wave is drawn as points, as many as the player chooses, each a
//! start, a length in seconds, and a curve to the next point's start. Looping it is an LFO; as a
//! oneshot, an envelope of any number of stages; with key tracking, one second of the drawing is
//! one cycle of the note, so a loop whose lengths add up to 1 plays in tune as a drawn waveform.
//! Its short name is "MSEG".
//!
//! With key tracking it is per voice, the speed multiplied by the note's frequency (the gliding
//! frequency where the voice glides); without, global, playing its seconds as written. Inserted
//! free it is an LFO for all voices, its edges plain. Its curves, and what a meeting of two
//! segments is corrected by, are calmsynth_dsp::mseg. Its points' ports, settings, splitting, and
//! removing are [`PointSet`], which the wavetable oscillator's remap curve shares. Every part of a
//! point is an input, so a modulator may move a single point; a modulated length changes how long
//! the loop is, and so, with key tracking, its pitch, so a pulse whose width moves in tune needs
//! two modulations, one length growing as the other shrinks. There is no pitch or phase input: a
//! detune is a speed of 1.01, an octave a speed of 2.
//!
//! A formula curve is of t, from 0 to 1, in the wavetable editor's language
//! (docs/files/wavetables.md), 0 this point's level and 1 the next's; wavetables/src/curve.rs
//! makes its table of calmsynth_dsp::mseg::TABLE + 1 values when it is set, by the editing crate
//! for a request and by the patch file's loader, which saves the text. The engine knows no formulas and the audio
//! thread meets none; `rand` in a formula is drawn once, when the table is made.
//!
//! It costs about what the VA oscillator does for the same shape, and by the points it passes,
//! not the points it has; render/benches/mseg.rs measures it, and its header has the figures.
//!
//! Tested in testing/tests/mseg.rs: its seconds as written and the speed multiplying them; plain
//! edges on their levels at every sample; with key tracking a second-long loop the VA
//! oscillator's triangle, square, and saw within 0.0002, and a half-second one an octave up; a
//! oneshot staying at its last point, and ended; the retrigger; points moved by modulators the
//! same in any blocks and as the reference has them; splits, removals, and the connections that
//! move with them; the points setting; formulas; saving every part of a point; the halfway used
//! only while curved; and the range. The curves and corrections themselves in dsp/src/mseg.rs.
//!
//! A release section ([`MsegRelease`]) splits the points into those played while the key is held
//! and those played once it is let go, with a point between that is the way from one to the
//! other (Rory, 17 October 2026): an envelope of any stages with a looping sustain, or a waveform
//! that turns into another when the key comes up, in one module. Off, as every MSEG was made
//! before, it plays as it did, to the bit. The corner where the key is let go, and the jump of a
//! transition with no length, are not corrected, as neither can be foreseen and the sample before
//! is already played; every meeting after them is.
//!
//! Tested in testing/tests/mseg.rs as well: the held points looping and the released points
//! played once, a transition from wherever the wave was by its own length and curve, the
//! released points looping after it, the voice held until they end and ended opening then, a
//! release the same in any blocks, points split and removed about the transition, and the
//! release section saved and loaded.
//!
//! Open: correcting more than
//! the nearest point behind and ahead where several fall in one sample, and the jumps inside a
//! formula's table, which are steep lines; and a stereo phase offset, as Vital's LFO has.

use std::sync::Arc;

use std::cell::Cell;

use calmsynth_dsp::mseg::{self, Bend, Curve};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing, lasting,
};
use crate::modules::{Retrigger, Smoothing};

/// The smoothings, in the order the edge smoothing setting lists them.
const SMOOTHINGS_IN_ORDER: [Smoothing; 2] = [Smoothing::Smooth, Smoothing::None];
use crate::settings::{FormulaAbout, Reshape, Setting, SettingChange, SettingValue, options};

/// A wave drawn as points, as many as the player chooses. Each point has a start, the level its
/// segment starts from; a length, in seconds; and a curve, which says how the segment gets from
/// its start to the next point's. Every point has a curve, the last too.
///
/// Looping, the last point's segment goes back to the first point's start and the wave goes
/// round. As a oneshot it plays to the last point and stays at its start, the last point's
/// length and curve doing nothing, so that a shape may be drawn a point at a time.
///
/// It plays the seconds as they are written, times its speed. With key tracking it plays them
/// faster by the hertz of the note: a second of the drawing is then one cycle of the note, so a
/// loop whose lengths add up to 1 is in tune with the key, one that adds up to a half sounds an
/// octave above it, and what was an envelope or an LFO is an oscillator.
///
/// Where two segments meet, a jump and a corner are corrected as the VA oscillator's are, by
/// polyBLEP and polyBLAMP over the sample either side, so that the drawn wave does not alias
/// as a plain one would; at the rate of an LFO that is the drawing in all but name. A point with
/// no length is a jump of its own, and is corrected as one.
#[derive(Clone, Debug, PartialEq)]
pub struct Mseg {
    pub points: Arc<[MsegPoint]>,
    pub mode: MsegMode,
    /// Whether the note's hertz multiply the speed.
    pub tracking: bool,
    pub retrigger: Retrigger,
    /// Where the speed rests, in times.
    pub speed: f32,
    pub range: MsegRange,
    /// Whether the jumps and corners where segments meet are smoothed over the sample either
    /// side, as a sound wants, or left plain, as a modulator wants.
    pub smoothing: Smoothing,
    /// Where the points split into held and released, where they do.
    pub release: Option<MsegRelease>,
}

/// An MSEG's release section. Point `transition` is the way from the held points to the
/// released ones: when the key is let go the wave goes from wherever it is, by that point's
/// length and curve, to the start of the point after, its own start never heard. The points
/// before it are the held points, played by the MSEG's mode; those after it, the released
/// points, played by this mode, a loop going round them alone and not back through the
/// transition. Released points played once hold their voice until they end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MsegRelease {
    /// The transition, from 0: at least 1, so that a point is held, and at most two short of
    /// the count, so that a point is released.
    pub transition: usize,
    pub mode: MsegMode,
}

/// One point of an MSEG.
#[derive(Clone, Debug, PartialEq)]
pub struct MsegPoint {
    /// Where its segment starts, as a level.
    pub start: f32,
    /// How long its segment is, in seconds.
    pub length: f32,
    pub curve: MsegCurve,
    /// For a curved segment, how far of the way it has gone at half its time, from 0 to 1.
    pub halfway: f32,
    /// For a staircase, how many treads.
    pub steps: u32,
    /// For a formula, the formula as it was typed and the table made of it; with none typed
    /// yet, the segment is a straight line, which is the formula `t`.
    pub formula: Option<(Arc<str>, Arc<[f32]>)>,
}

impl MsegPoint {
    /// A point at `start` whose segment is `length` seconds long, by a straight line.
    pub fn new(start: f32, length: f32) -> Self {
        Self { start, length, curve: MsegCurve::Linear, halfway: 0.5, steps: 4, formula: None }
    }

    /// The same point with another curve.
    pub fn curved(self, curve: MsegCurve) -> Self {
        Self { curve, ..self }
    }
}

/// How a segment goes from its start to the next point's; `calmsynth_dsp::mseg::Curve` has
/// what each is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsegCurve {
    Linear,
    Square,
    SlowStartEnd,
    FastStart,
    FastEnd,
    Curved,
    Steps,
    Formula,
}

const CURVES: [MsegCurve; 8] = [
    MsegCurve::Linear,
    MsegCurve::Square,
    MsegCurve::SlowStartEnd,
    MsegCurve::FastStart,
    MsegCurve::FastEnd,
    MsegCurve::Curved,
    MsegCurve::Steps,
    MsegCurve::Formula,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsegMode {
    Loop,
    Oneshot,
}

/// What the levels run between, which the output declares as its lowest and highest, so that a
/// modulation made from it has its minimum at the lowest: from 0 for an envelope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsegRange {
    Bipolar,
    Unipolar,
}

/// The fewest points, and the most the setting takes: a guard against a slip of the keyboard,
/// as the splitter's bands have, every point being three inputs for every voice.
pub const FEWEST_POINTS: usize = 2;
pub const MOST_POINTS: usize = 1024;

/// How a run of points' inputs are made: their starts' range and the depths and nudges of their
/// starts and lengths, and the lengths' unit.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PointShape {
    pub start_range: (f32, f32),
    pub start_depth: (f32, f32),
    pub start_nudge: f32,
    pub length_unit: &'static str,
    pub length_depth: (f32, f32),
    pub length_nudge: f32,
}

/// A run of MSEG points made as ports and settings named under a prefix, each point a category
/// of its own: "point 3 start" for an MSEG's, "remap point 3 start" for a wavetable's remap
/// curve, so that whatever edits one edits the other.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PointSet {
    pub prefix: &'static str,
    pub shape: PointShape,
}

impl PointSet {
    pub(crate) fn category(&self, k: usize) -> &'static str {
        lasting(&format!("{} {}", self.prefix, k + 1))
    }

    pub(crate) fn part_name(&self, k: usize, part: &str) -> &'static str {
        lasting(&format!("{} {} {part}", self.prefix, k + 1))
    }

    /// The point and the part a point's setting names: "point 3 curve" is 2 and "curve".
    pub(crate) fn parse<'a>(&self, name: &'a str) -> Option<(usize, &'a str)> {
        let rest = name.strip_prefix(self.prefix)?.strip_prefix(' ')?;
        let (number, part) = rest.split_once(' ')?;
        let point = number.parse::<usize>().ok()?.checked_sub(1)?;
        Some((point, part))
    }

    /// Each point's curve, and its treads or formula where its curve has them.
    pub(crate) fn settings(&self, points: &[MsegPoint]) -> Vec<Setting> {
        let mut settings = Vec::new();
        for (k, point) in points.iter().enumerate() {
            let category = self.category(k);
            settings.push(Setting {
                category,
                name: self.part_name(k, "curve"),
                value: SettingValue::Choice {
                    chosen: CURVES.iter().position(|&c| c == point.curve).unwrap_or(0),
                    options: options::MSEG_CURVES,
                },
            });
            // The treads are a staircase's alone and the formula a formula's, and each is
            // offered only then; both are kept, and may be set, whatever the curve, so that a
            // saved patch loads in any order.
            match point.curve {
                MsegCurve::Steps => settings.push(Setting {
                    category,
                    name: self.part_name(k, "steps"),
                    value: SettingValue::Whole {
                        value: i64::from(point.steps),
                        least: i64::from(mseg::FEWEST_STEPS),
                        most: i64::from(mseg::MOST_STEPS),
                    },
                }),
                MsegCurve::Formula => settings.push(Setting {
                    category,
                    name: self.part_name(k, "formula"),
                    value: SettingValue::Formula {
                        text: point.formula.as_ref().map_or_else(|| "t".to_string(), |(text, _)| text.to_string()),
                        about: FormulaAbout::Curve,
                    },
                }),
                _ => {}
            }
        }
        settings
    }

    /// Sets a point's setting, named as [`PointSet::settings`] names it.
    pub(crate) fn set(&self, points: &mut [MsegPoint], name: &str, change: &SettingChange) -> Result<(), EditError> {
        let (k, part) = self.parse(name).ok_or(EditError::NoSuchSetting)?;
        let point = points.get_mut(k).ok_or(EditError::NoSuchSetting)?;
        match part {
            "curve" => point.curve = CURVES[change.choice(options::MSEG_CURVES)?],
            "steps" => point.steps = change.whole(i64::from(mseg::FEWEST_STEPS), i64::from(mseg::MOST_STEPS))? as u32,
            "formula" => match change {
                SettingChange::Formula(table, text) if table.len() == mseg::TABLE + 1 => {
                    point.formula = Some((Arc::from(text.as_str()), Arc::clone(table)))
                }
                SettingChange::Formula(..) => return Err(EditError::OutOfRange),
                _ => return Err(EditError::WrongKindOfValue),
            },
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(())
    }

    /// Three inputs a point, its start, length, and halfway, in its category; `used`, whether
    /// the module listens to them as it is set now.
    pub(crate) fn inputs(&self, points: &[MsegPoint], used: bool) -> Vec<Input> {
        let shape = self.shape;
        let mut inputs = Vec::with_capacity(3 * points.len());
        for (k, point) in points.iter().enumerate() {
            let category = self.category(k);
            inputs.extend([
                Input::parameter(self.part_name(k, "start"), point.start, Combines::Adds)
                    .depth(shape.start_depth.0, shape.start_depth.1)
                    .nudged_by(shape.start_nudge)
                    .range(shape.start_range.0, shape.start_range.1)
                    .in_category(category)
                    .used(used),
                Input::parameter(self.part_name(k, "length"), point.length, Combines::Adds)
                    .unit(shape.length_unit)
                    .depth(shape.length_depth.0, shape.length_depth.1)
                    .nudged_by(shape.length_nudge)
                    .in_category(category)
                    .used(used),
                Input::parameter(self.part_name(k, "halfway"), point.halfway, Combines::Adds)
                    .depth(0.0, 0.25)
                    .nudged_by(0.05)
                    .in_category(category)
                    .used(used && point.curve == MsegCurve::Curved),
            ]);
        }
        inputs
    }

    /// The points as they rest in the patch, `first` the input of the first point's start.
    pub(crate) fn resting(points: &[MsegPoint], rests: &[f32], first: usize) -> Vec<MsegPoint> {
        let rest = |port: usize, otherwise: f32| rests.get(port).copied().unwrap_or(otherwise);
        points
            .iter()
            .enumerate()
            .map(|(k, point)| MsegPoint {
                start: rest(first + 3 * k, point.start),
                length: rest(first + 3 * k + 1, point.length),
                halfway: rest(first + 3 * k + 2, point.halfway),
                ..point.clone()
            })
            .collect()
    }

    /// A point split in two or removed: the points after, and for each point before, the point
    /// it is after, or none for the one removed. `next` is the point whose start each point's
    /// segment goes to, none where its segment is never played, as a oneshot's last point's is.
    pub(crate) fn reshape(
        mut points: Vec<MsegPoint>,
        change: Reshape,
        next: &dyn Fn(usize) -> Option<usize>,
        most: usize,
    ) -> Result<(Vec<MsegPoint>, Vec<Option<usize>>), EditError> {
        let count = points.len();
        let mut moved = Vec::with_capacity(count);
        match change {
            Reshape::Split(k) => {
                if k >= count {
                    return Err(EditError::NoSuchPoint);
                }
                if count >= most {
                    return Err(EditError::MostPoints);
                }
                // The new point is halfway along the segment, at the level the curve has
                // there; each half is half as long, by the same curve. A oneshot's last point
                // has no segment, and its half starts where it does.
                let towards = next(k).map_or(points[k].start, |n| points[n].start);
                let was = points[k].clone();
                let share = curve_of(&was, Bend::new(f64::from(was.halfway))).at(0.5) as f32;
                let half = MsegPoint {
                    start: was.start + share * (towards - was.start),
                    length: was.length / 2.0,
                    ..was.clone()
                };
                points[k].length = was.length / 2.0;
                points.insert(k + 1, half);
                moved.extend((0..count).map(|from| Some(if from > k { from + 1 } else { from })));
            }
            Reshape::Remove(k) => {
                if k >= count {
                    return Err(EditError::NoSuchPoint);
                }
                if count <= FEWEST_POINTS {
                    return Err(EditError::FewestPoints);
                }
                // Its length goes to the segment before it, so that everything after keeps
                // its time: the last point's, for the first of a loop. A oneshot's first has
                // none before it, and its last has no length that is played. Where two
                // segments go to it, the one just before it in the list has it: a released
                // loop's first point follows the transition once and the last after.
                let before = next(k).and_then(|_| {
                    if k > 0 && next(k - 1) == Some(k) {
                        Some(k - 1)
                    } else {
                        (0..count).find(|&j| j != k && next(j) == Some(k))
                    }
                });
                let before = before.map(|j| if j > k { j - 1 } else { j });
                let removed = points.remove(k);
                if let Some(before) = before {
                    points[before].length += removed.length;
                }
                moved.extend((0..count).map(|from| match from.cmp(&k) {
                    std::cmp::Ordering::Less => Some(from),
                    std::cmp::Ordering::Equal => None,
                    std::cmp::Ordering::Greater => Some(from - 1),
                }));
            }
            Reshape::SplitAcross(_) | Reshape::RemoveAcross(_) => return Err(EditError::NoPoints),
        }
        Ok((points, moved))
    }
}

/// The MSEG's own points: levels from -1 to 1 and lengths in seconds.
pub(crate) const MSEG_POINTS: PointSet = PointSet {
    prefix: "point",
    shape: PointShape {
        start_range: (-1.0, 1.0),
        start_depth: (0.0, 0.5),
        start_nudge: 0.1,
        length_unit: "seconds",
        length_depth: (0.0, 0.1),
        length_nudge: 0.01,
    },
};

impl Mseg {
    /// The speed.
    pub const SPEED: usize = 0;
    /// The trigger, used where the retrigger is every trigger: before the points, so that it
    /// keeps its number however many there are.
    pub const TRIGGER: usize = 1;

    /// The output that opens once a oneshot has played through, at the sample it reaches its
    /// last point, and stays open until a note sends it back; looping, it is always closed. With
    /// a release section it is the released points that play through, and held points waiting
    /// for the key never open it. The
    /// Serum import stops a oneshot LFO's smoothing with it (docs/cli/import.md).
    pub const ENDED: usize = 1;

    /// The input of point `point`'s start, from 0.
    pub const fn start(point: usize) -> usize {
        2 + 3 * point
    }

    /// The input of point `point`'s length.
    pub const fn length(point: usize) -> usize {
        3 + 3 * point
    }

    /// The input of point `point`'s halfway.
    pub const fn halfway(point: usize) -> usize {
        4 + 3 * point
    }

    /// A triangle, a second long, that follows the keyboard: from -1 up to 1 and back, half a
    /// second each way.
    pub fn triangle() -> Self {
        Self {
            points: Arc::from(vec![MsegPoint::new(-1.0, 0.5), MsegPoint::new(1.0, 0.5)]),
            mode: MsegMode::Loop,
            tracking: true,
            retrigger: Retrigger::EveryNote,
            speed: 1.0,
            range: MsegRange::Bipolar,
            smoothing: Smoothing::Smooth,
            release: None,
        }
    }

    /// The same, with these points.
    pub fn with_points(self, points: Vec<MsegPoint>) -> Self {
        Self { points: Arc::from(points), ..self }
    }

    /// The point whose start a point's segment goes to, as the points are drawn: none for the
    /// last point of a oneshot, held or released, whose segment is never played.
    fn next_point(&self, point: usize) -> Option<usize> {
        let count = self.points.len();
        let (looping, first, last) = match self.release {
            Some(release) if point < release.transition => (self.mode == MsegMode::Loop, 0, release.transition - 1),
            Some(release) => (release.mode == MsegMode::Loop, release.transition + 1, count - 1),
            None => (self.mode == MsegMode::Loop, 0, count - 1),
        };
        if point < last { Some(point + 1) } else { looping.then_some(first) }
    }

    /// The points whose segments are never played: a oneshot's last, held or released.
    fn unplayed(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.points.len()).filter(|&point| self.next_point(point).is_none())
    }
}

impl ModuleSpec for Mseg {
    fn name(&self) -> &'static str {
        "oscillators/mseg"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    /// Free of anything, it plays its seconds as they are written, for all voices, and notes do
    /// not disturb it: an LFO, its edges plain, so that it is its drawing at every sample.
    fn freed(&self) -> Option<Arc<dyn ModuleSpec>> {
        Some(Arc::new(Self {
            tracking: false,
            retrigger: Retrigger::Never,
            smoothing: Smoothing::None,
            ..self.clone()
        }))
    }

    fn settings(&self) -> Vec<Setting> {
        let choice = |chosen: usize, options: &'static [&'static str]| SettingValue::Choice { chosen, options };
        let mut settings = vec![
            Setting {
                category: "",
                name: "points",
                value: SettingValue::Whole {
                    value: self.points.len() as i64,
                    least: FEWEST_POINTS as i64,
                    most: MOST_POINTS as i64,
                },
            },
            Setting {
                category: "",
                name: "mode",
                value: choice(
                    match self.mode {
                        MsegMode::Loop => 0,
                        MsegMode::Oneshot => 1,
                    },
                    options::MSEG_MODES,
                ),
            },
            Setting { category: "", name: "release section", value: SettingValue::Switch(self.release.is_some()) },
        ];
        // Offered only with a release section, and so saved only with one: a patch loads them
        // once the switch has made them, as it does any setting a module lists only later.
        if let Some(release) = self.release {
            settings.extend([
                Setting {
                    category: "",
                    name: "transition point",
                    value: SettingValue::Whole {
                        value: release.transition as i64 + 1,
                        least: 2,
                        most: self.points.len() as i64 - 1,
                    },
                },
                Setting {
                    category: "",
                    name: "release mode",
                    value: choice(
                        match release.mode {
                            MsegMode::Loop => 0,
                            MsegMode::Oneshot => 1,
                        },
                        options::MSEG_MODES,
                    ),
                },
            ]);
        }
        settings.extend([
            Setting { category: "", name: "key tracking", value: SettingValue::Switch(self.tracking) },
            Setting {
                category: "",
                name: "retrigger",
                value: choice(self.retrigger.oscillator_choice(), options::OSCILLATOR_RETRIGGERS),
            },
            Setting {
                category: "",
                name: "range",
                value: choice(
                    match self.range {
                        MsegRange::Bipolar => 0,
                        MsegRange::Unipolar => 1,
                    },
                    options::MSEG_RANGES,
                ),
            },
            Setting {
                category: "",
                name: "edge smoothing",
                value: choice(
                    SMOOTHINGS_IN_ORDER.iter().position(|&smoothing| smoothing == self.smoothing).unwrap_or(0),
                    options::SMOOTHINGS,
                ),
            },
        ]);
        settings.extend(MSEG_POINTS.settings(&self.points));
        settings
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        let mut points = self.points.to_vec();
        match name {
            "points" => {
                let count = change.whole(FEWEST_POINTS as i64, MOST_POINTS as i64)? as usize;
                // A release section keeps its transition and a point after it.
                if self.release.is_some_and(|release| count < release.transition + 2) {
                    return Err(EditError::ReleaseSection);
                }
                // A point that is new starts where the last one does, a straight line as long
                // as the last one's; one that goes is forgotten.
                points.truncate(count);
                extend_to(&mut points, count);
            }
            "mode" => changed.mode = [MsegMode::Loop, MsegMode::Oneshot][change.choice(options::MSEG_MODES)?],
            "release section" => {
                // Turned on, the last point is released and the one before it the transition,
                // a point added at the end where there are too few for one held.
                changed.release = match (change.switch()?, self.release) {
                    (false, _) => None,
                    (true, Some(release)) => Some(release),
                    (true, None) => {
                        extend_to(&mut points, 3);
                        Some(MsegRelease { transition: points.len() - 2, mode: MsegMode::Oneshot })
                    }
                };
            }
            "transition point" => {
                let release = changed.release.as_mut().ok_or(EditError::NoSuchSetting)?;
                release.transition = change.whole(2, points.len() as i64 - 1)? as usize - 1;
            }
            "release mode" => {
                let release = changed.release.as_mut().ok_or(EditError::NoSuchSetting)?;
                release.mode = [MsegMode::Loop, MsegMode::Oneshot][change.choice(options::MSEG_MODES)?];
            }
            "key tracking" => changed.tracking = change.switch()?,
            "retrigger" => {
                changed.retrigger = Retrigger::for_oscillator(change.choice(options::OSCILLATOR_RETRIGGERS)?)
            }
            "range" => {
                changed.range = [MsegRange::Bipolar, MsegRange::Unipolar][change.choice(options::MSEG_RANGES)?]
            }
            "edge smoothing" => changed.smoothing = SMOOTHINGS_IN_ORDER[change.choice(options::SMOOTHINGS)?],
            _ => MSEG_POINTS.set(&mut points, name, change)?,
        }
        changed.points = Arc::from(points);
        Ok(Arc::new(changed))
    }

    fn reshaped(&self, change: Reshape, rests: &[f32]) -> Result<(Arc<dyn ModuleSpec>, Vec<Option<usize>>), EditError> {
        let points = PointSet::resting(&self.points, rests, Self::start(0));
        let speed = rests.get(Self::SPEED).copied().unwrap_or(self.speed);
        // A release section keeps a held point, its transition, and a released point; the
        // transition is moved by its setting, and the points about it move it as they come
        // and go before it.
        let mut release = self.release;
        if let (Some(release), Reshape::Remove(k)) = (&release, change) {
            let count = self.points.len();
            if k == release.transition {
                return Err(EditError::TransitionPoint);
            }
            if (k < release.transition && release.transition == 1)
                || (k > release.transition && k < count && count - release.transition == 2)
            {
                return Err(EditError::ReleaseSection);
            }
        }
        let (points, after) = PointSet::reshape(points, change, &|k| self.next_point(k), MOST_POINTS)?;
        if let Some(release) = &mut release {
            match change {
                Reshape::Split(k) if k < release.transition => release.transition += 1,
                Reshape::Remove(k) if k < release.transition => release.transition -= 1,
                _ => {}
            }
        }
        // Where each input goes: the speed stays, and a point's three go with their point.
        let mut moved: Vec<Option<usize>> = vec![Some(Self::SPEED), Some(Self::TRIGGER)];
        for to in after {
            moved.extend([Self::start, Self::length, Self::halfway].map(|port| to.map(port)));
        }
        let reshaped = Self { points: Arc::from(points), speed, release, ..self.clone() };
        Ok((Arc::new(reshaped), moved))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let mut inputs = vec![
            Input::parameter("speed", self.speed, Combines::Multiplies).unit("times").range(0.0, 4.0),
            self.retrigger.input(),
        ];
        inputs.extend(MSEG_POINTS.inputs(&self.points, true));
        // A oneshot stays at its last point's start, held or released, so that point's length
        // and halfway do nothing; the transition starts wherever the wave was, so its own start
        // does nothing.
        for point in self.unplayed() {
            inputs[Self::length(point)].used = false;
            inputs[Self::halfway(point)].used = false;
        }
        if let Some(release) = self.release {
            inputs[Self::start(release.transition)].used = false;
        }
        inputs
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        self.unplayed()
            .flat_map(|point| ["curve", "steps", "formula"].map(|part| MSEG_POINTS.part_name(point, part)))
            .collect()
    }

    fn outputs(&self) -> Vec<Output> {
        let lowest = match self.range {
            MsegRange::Bipolar => -1.0,
            MsegRange::Unipolar => 0.0,
        };
        vec![Output::stereo("audio", lowest, 1.0).sound(), Output::mono("ended", 0.0, 1.0).sound()]
    }

    fn voicing(&self) -> Voicing {
        if self.tracking { Voicing::PerVoice } else { Voicing::Global }
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<MsegVoice>::memory(voices) + self.retrigger.memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let module = Each::build(numbering.count, || MsegVoice {
            drawing: Drawing {
                points: Arc::clone(&self.points),
                looping: self.mode == MsegMode::Loop,
                release: self.release,
                released: false,
                from: 0.0,
                wrapped: Cell::new(false),
                smoothed: self.smoothing == Smoothing::Smooth,
                bend: Cell::new((0.5f32.to_bits(), Bend::STRAIGHT)),
            },
            tracking: self.tracking,
            retrigger: self.retrigger,
            period: 1.0 / config.sample_rate,
            segment: 0,
            within: 0.0,
        });
        self.retrigger.wrap(module, Mseg::TRIGGER, numbering)
    }
}

/// Adds points at the end until there are `count`, each where the last one starts, a straight
/// line as long as the last one's.
fn extend_to(points: &mut Vec<MsegPoint>, count: usize) {
    while points.len() < count {
        let last = points.last().expect("an MSEG has two points or more");
        points.push(MsegPoint::new(last.start, last.length));
    }
}

/// A point's curve, bent as given where it is curved.
pub(crate) fn curve_of(point: &MsegPoint, bend: Bend) -> Curve<'_> {
    match point.curve {
        MsegCurve::Linear => Curve::Linear,
        MsegCurve::Square => Curve::Square,
        MsegCurve::SlowStartEnd => Curve::SlowStartEnd,
        MsegCurve::FastStart => Curve::FastStart,
        MsegCurve::FastEnd => Curve::FastEnd,
        MsegCurve::Curved => Curve::Curved(bend),
        MsegCurve::Steps => Curve::Steps(point.steps),
        MsegCurve::Formula => match &point.formula {
            Some((_, table)) => Curve::Formula(table),
            None => Curve::Linear,
        },
    }
}

struct MsegVoice {
    drawing: Drawing,
    tracking: bool,
    retrigger: Retrigger,
    period: f64,
    /// The point whose segment is being played; for a oneshot at its end, the last.
    segment: usize,
    /// How far into the segment, in seconds of the drawing; for a oneshot at its end, how long
    /// since it got there.
    within: f64,
}

/// What a voice plays, apart from where it is in it.
///
/// It plays one run of points at a time: all of them, or with a release section the held points
/// until the key is let go, then the transition once and the released points.
struct Drawing {
    /// The points, for their curves; where each starts and how long it is are heard at the
    /// inputs.
    points: Arc<[MsegPoint]>,
    /// Whether the points, or the held points, go round.
    looping: bool,
    release: Option<MsegRelease>,
    /// Whether the key has been let go, and the voice plays the transition and released points.
    released: bool,
    /// The level the wave had when the key was let go, where the transition starts.
    from: f64,
    /// Whether the released points have gone round, so that their first point's segment follows
    /// their last's, and no longer the transition's.
    wrapped: Cell<bool>,
    /// Whether the meetings of segments are smoothed; plain, nothing is added near them.
    smoothed: bool,
    /// The halfway last heard, to the bit, and the bend it makes: a halfway at rest is turned
    /// into its bend once, and not every sample (benchmarked by render/benches/mseg.rs).
    bend: Cell<(u32, Bend)>,
}

/// A segment where it meets its neighbours: the level it starts and ends at, and its slope at
/// each, in levels for each second of the drawing.
#[derive(Clone, Copy)]
struct Meets {
    first: f64,
    last: f64,
    slope_first: f64,
    slope_last: f64,
}

impl Meets {
    /// A segment from `a` to `b` by `curve`, `length` seconds long.
    fn of(a: f64, b: f64, curve: &Curve<'_>, length: f64) -> Self {
        let ends = curve.ends();
        let steepness = if length > 0.0 { (b - a) / length } else { 0.0 };
        Self {
            first: a + ends.first * (b - a),
            last: a + ends.last * (b - a),
            slope_first: ends.slope_first * steepness,
            slope_last: ends.slope_last * steepness,
        }
    }

    /// Where a oneshot ends, and stays.
    fn staying(level: f64) -> Self {
        Self { first: level, last: level, slope_first: 0.0, slope_last: 0.0 }
    }
}

impl Drawing {
    /// The first point of the run being played.
    #[inline]
    fn first(&self) -> usize {
        match self.release {
            Some(release) if self.released => release.transition + 1,
            _ => 0,
        }
    }

    /// The last point of the run being played.
    #[inline]
    fn last(&self) -> usize {
        match self.release {
            Some(release) if !self.released => release.transition - 1,
            _ => self.points.len() - 1,
        }
    }

    /// Whether the run being played goes round.
    #[inline]
    fn loops(&self) -> bool {
        match self.release {
            Some(release) if self.released => release.mode == MsegMode::Loop,
            _ => self.looping,
        }
    }

    /// The transition, once the key is let go: played once, from where the wave was, into the
    /// released points.
    #[inline]
    fn lead(&self) -> Option<usize> {
        self.release.filter(|_| self.released).map(|release| release.transition)
    }

    /// Whether reaching the end of the run being played is the end of the whole drawing, at
    /// which ended opens and the voice is no longer held: not where held points played once
    /// wait for the key.
    fn finishes(&self) -> bool {
        self.release.is_none() || self.released
    }

    /// Lets the key go: the transition begins from the wave as it is drawn at `within` seconds
    /// into the segment at `here`, before anything is corrected.
    fn let_go(&mut self, inputs: &VoiceInputs<'_>, here: usize, within: f64) {
        let a = self.level(inputs, here, 0);
        self.from = if self.ends_at(here) {
            a
        } else {
            let b = self.level(inputs, self.next(here), 0);
            let length = self.length(inputs, here, 0);
            let t = if length > 0.0 { (within / length).min(1.0) } else { 0.0 };
            a + self.curve(inputs, here, 0).at(t) * (b - a)
        };
        self.released = true;
        self.wrapped.set(false);
    }

    fn level(&self, inputs: &VoiceInputs<'_>, point: usize, at: usize) -> f64 {
        if self.lead() == Some(point) {
            return self.from;
        }
        f64::from(inputs.mono(Mseg::start(point))[at])
    }

    /// A segment's length as it is heard: never less than nothing.
    fn length(&self, inputs: &VoiceInputs<'_>, point: usize, at: usize) -> f64 {
        f64::from(inputs.mono(Mseg::length(point))[at]).max(0.0)
    }

    /// The bend a halfway makes, kept from the sample before where the halfway is the same.
    #[inline]
    fn bent(&self, halfway: f32) -> Bend {
        let (bits, kept) = self.bend.get();
        if bits == halfway.to_bits() {
            return kept;
        }
        let bend = Bend::new(f64::from(halfway));
        self.bend.set((halfway.to_bits(), bend));
        bend
    }

    fn curve(&self, inputs: &VoiceInputs<'_>, point: usize, at: usize) -> Curve<'_> {
        let bend = match self.points[point].curve {
            MsegCurve::Curved => self.bent(inputs.mono(Mseg::halfway(point))[at]),
            _ => Bend::STRAIGHT,
        };
        curve_of(&self.points[point], bend)
    }

    /// The point after `point`, round to the first of its run; by a comparison, as a remainder
    /// is a division, and a point passed asked for several (benchmarked by
    /// render/benches/mseg.rs). The transition's is the first released point, the one after it.
    #[inline]
    fn next(&self, point: usize) -> usize {
        if point == self.last() { self.first() } else { point + 1 }
    }

    /// Whether the point is where a oneshot ends, and stays.
    #[inline]
    fn ends_at(&self, point: usize) -> bool {
        !self.loops() && point == self.last()
    }

    /// The point whose segment comes before `point`'s: none for the first of a oneshot, and
    /// none for the transition, whose start is wherever the key was let go.
    #[inline]
    fn previous(&self, point: usize) -> Option<usize> {
        if self.lead() == Some(point) {
            return None;
        }
        if point == self.first() {
            if let Some(lead) = self.lead()
                && !self.wrapped.get()
            {
                return Some(lead);
            }
            return self.loops().then(|| self.last());
        }
        Some(point - 1)
    }

    fn meets(&self, inputs: &VoiceInputs<'_>, point: usize, at: usize) -> Meets {
        let a = self.level(inputs, point, at);
        if self.ends_at(point) {
            return Meets::staying(a);
        }
        let b = self.level(inputs, self.next(point), at);
        let length = self.length(inputs, point, at);
        Meets::of(a, b, &self.curve(inputs, point, at), length)
    }

    /// The segment before `point` that has any length, going back past those that have none,
    /// which are jumps; none where a oneshot has nothing before it, or nothing has any length.
    fn before(&self, inputs: &VoiceInputs<'_>, point: usize, at: usize) -> Option<usize> {
        let count = self.points.len();
        let mut k = point;
        for _ in 0..count {
            k = self.previous(k)?;
            if self.length(inputs, k, at) > 0.0 {
                return Some(k);
            }
        }
        None
    }

    /// The segment after `point` that has any length, or the end of a oneshot.
    fn after(&self, inputs: &VoiceInputs<'_>, point: usize, at: usize) -> Option<usize> {
        let count = self.points.len();
        let mut k = point;
        for _ in 0..count {
            k = self.next(k);
            if self.ends_at(k) || self.length(inputs, k, at) > 0.0 {
                return Some(k);
            }
        }
        None
    }

    /// The wave where a oneshot has come to its end, at `here`, `within` seconds ago, when it
    /// moved `rate` seconds of the drawing a sample to get there: only the point it came to
    /// rest at is near, and only at first.
    fn stayed(&self, inputs: &VoiceInputs<'_>, at: usize, rate: f64, here: usize, within: f64) -> f64 {
        let a = self.level(inputs, here, at);
        if self.smoothed && within < rate {
            if let Some(before) = self.before(inputs, here, at) {
                let (left, right) = (self.meets(inputs, before, at), Meets::staying(a));
                return a + met(&left, &right, rate, within / rate, true);
            }
        }
        a
    }

    /// What the points either side of the segment at `here` add to a sample `within` seconds
    /// into it, with `left` to go, where either is less than a sample away: the point just
    /// passed, and the point about to be.
    #[allow(clippy::too_many_arguments)]
    fn near(
        &self,
        inputs: &VoiceInputs<'_>,
        at: usize,
        rate: f64,
        here: usize,
        (within, left): (f64, f64),
        mine: Meets,
    ) -> f64 {
        let mut added = 0.0;
        if !self.smoothed {
            return added;
        }
        if within < rate {
            if let Some(before) = self.before(inputs, here, at) {
                let theirs = self.meets(inputs, before, at);
                added += met(&theirs, &mine, rate, within / rate, true);
            }
        }
        if left < rate {
            if let Some(after) = self.after(inputs, here, at) {
                let theirs = self.meets(inputs, after, at);
                added += met(&mine, &theirs, rate, left / rate, false);
            }
        }
        added
    }

    /// Moves on from a segment that has run out, through as many points as the sample passed.
    fn pass(&self, inputs: &VoiceInputs<'_>, at: usize, segment: &mut usize, within: &mut f64) {
        let count = self.points.len();
        // Every point passed once at most in a sample: where no segment has any length there
        // is nowhere to be, and it stays where it is.
        for _ in 0..=count {
            if self.ends_at(*segment) {
                return;
            }
            let length = self.length(inputs, *segment, at);
            if *within < length {
                return;
            }
            *within -= length;
            if *segment == self.last() && self.released {
                self.wrapped.set(true);
            }
            *segment = self.next(*segment);
        }
        *within = 0.0;
    }
}

/// What the meeting of two segments adds to a sample `apart` samples from it: by how far the
/// wave jumps there, and by how much its slope, a sample, changes.
#[inline]
fn met(left: &Meets, right: &Meets, rate: f64, apart: f64, passed: bool) -> f64 {
    mseg::correction(apart, passed, right.first - left.last, (right.slope_first - left.slope_last) * rate)
}

impl Voice for MsegVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        // A key let go is heard at the start of a span, as the player splits spans at notes.
        if let Some(release) = self.drawing.release
            && !note.gate
            && !self.drawing.released
        {
            self.drawing.let_go(&inputs, self.segment, self.within);
            self.segment = release.transition;
            self.within = 0.0;
            // A transition with no length is a jump straight to the released points.
            self.drawing.pass(&inputs, 0, &mut self.segment, &mut self.within);
        }
        let speed = inputs.mono(Mseg::SPEED);
        // With key tracking, a second of the drawing is a cycle of the note.
        let scale = if self.tracking { note.frequency } else { 1.0 } * self.period;
        let drawing = &self.drawing;
        let [left, right] = outputs.stereo(0);
        let span = left.len();
        // The first sample at a oneshot's end, from which "ended" is open.
        let mut ended = span;
        let mut at = 0;
        while at < span {
            let here = self.segment;
            if drawing.ends_at(here) {
                if drawing.finishes() {
                    ended = at;
                }
                for (at, sample) in left.iter_mut().enumerate().skip(at) {
                    let rate = f64::from(speed[at]).max(0.0) * scale;
                    *sample = drawing.stayed(&inputs, at, rate, here, self.within) as f32;
                    self.within += rate;
                }
                break;
            }
            // Where the segment starts, where it is going, how long it is, and how it goes,
            // found once for as long as the voice is in it and not every sample (benchmarked by
            // render/benches/mseg.rs).
            let starts = inputs.mono(Mseg::start(here));
            // The transition starts where the wave was when the key was let go.
            let from = (drawing.lead() == Some(here)).then_some(drawing.from);
            let nexts = inputs.mono(Mseg::start(drawing.next(here)));
            let lengths = inputs.mono(Mseg::length(here));
            let point = &drawing.points[here];
            let halfways = (point.curve == MsegCurve::Curved).then(|| inputs.mono(Mseg::halfway(here)));
            let plain = curve_of(point, Bend::STRAIGHT);
            while at < span && self.segment == here {
                let rate = f64::from(speed[at]).max(0.0) * scale;
                let (a, b) = (from.unwrap_or_else(|| f64::from(starts[at])), f64::from(nexts[at]));
                let length = f64::from(lengths[at]).max(0.0);
                let curve = match halfways {
                    Some(halfways) => Curve::Curved(drawing.bent(halfways[at])),
                    None => plain,
                };
                let t = if length > 0.0 { (self.within / length).min(1.0) } else { 0.0 };
                let mut value = a + curve.at(t) * (b - a);
                // Away from its points, which is most samples, the wave is the drawing.
                let to_go = (length - self.within).max(0.0);
                if self.within < rate || to_go < rate {
                    let mine = Meets::of(a, b, &curve, length);
                    value += drawing.near(&inputs, at, rate, here, (self.within, to_go), mine);
                }
                left[at] = value as f32;
                self.within += rate;
                if self.within >= length {
                    drawing.pass(&inputs, at, &mut self.segment, &mut self.within);
                }
                at += 1;
            }
        }
        right.copy_from_slice(left);
        if outputs.heard(Mseg::ENDED) {
            for (at, gate) in outputs.mono(Mseg::ENDED).iter_mut().enumerate() {
                *gate = if at >= ended { 1.0 } else { 0.0 };
            }
        }
    }

    fn note_on(&mut self, first: bool) {
        if self.retrigger.restarts(first) {
            self.restart();
        }
    }

    /// Back to the start of the first segment, held again.
    fn restart(&mut self) {
        self.segment = 0;
        self.within = 0.0;
        self.drawing.released = false;
        self.drawing.wrapped.set(false);
    }

    /// Released points played once hold the voice until they end.
    fn holds(&self) -> bool {
        match self.drawing.release {
            Some(release) if release.mode == MsegMode::Oneshot => {
                !(self.drawing.released && self.drawing.ends_at(self.segment))
            }
            _ => false,
        }
    }

    /// A voice let go begins its next note among its held points, from the first, whatever its
    /// retrigger: a note given to a voice is a key held.
    fn ended(&mut self) {
        if self.drawing.released {
            self.restart();
        }
    }
}
