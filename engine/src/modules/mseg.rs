//! The MSEG: an oscillator whose wave is drawn as points (Rory, 2 October 2026).

use std::sync::Arc;

use calmsynth_dsp::mseg::{self, Curve};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing, lasting,
};
use crate::modules::Retrigger;
use crate::settings::{Reshape, Setting, SettingChange, SettingValue, options};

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
/// octave above it, and what was an envelope or an LFO is an oscillator (Rory's design).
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
        Self {
            start,
            length,
            curve: MsegCurve::Linear,
            halfway: 0.5,
            steps: 4,
            formula: None,
        }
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

impl Mseg {
    /// The speed.
    pub const SPEED: usize = 0;

    /// The input of point `point`'s start, from 0.
    pub const fn start(point: usize) -> usize {
        1 + 3 * point
    }

    /// The input of point `point`'s length.
    pub const fn length(point: usize) -> usize {
        2 + 3 * point
    }

    /// The input of point `point`'s halfway.
    pub const fn halfway(point: usize) -> usize {
        3 + 3 * point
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
        }
    }

    /// The same, with these points.
    pub fn with_points(self, points: Vec<MsegPoint>) -> Self {
        Self {
            points: Arc::from(points),
            ..self
        }
    }

    fn category(point: usize) -> &'static str {
        lasting(&format!("point {}", point + 1))
    }

    fn part_name(point: usize, part: &str) -> &'static str {
        lasting(&format!("point {} {part}", point + 1))
    }

    /// The point and the part a point's setting names: "point 3 curve" is 2 and "curve".
    fn point_setting(name: &str) -> Option<(usize, &str)> {
        let rest = name.strip_prefix("point ")?;
        let (number, part) = rest.split_once(' ')?;
        let point = number.parse::<usize>().ok()?.checked_sub(1)?;
        Some((point, part))
    }
}

impl ModuleSpec for Mseg {
    fn name(&self) -> &'static str {
        "MSEG"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    /// Free of anything, it plays its seconds as they are written, for all voices, and notes do
    /// not disturb it: an LFO.
    fn freed(&self) -> Option<Arc<dyn ModuleSpec>> {
        Some(Arc::new(Self {
            tracking: false,
            retrigger: Retrigger::Never,
            ..self.clone()
        }))
    }

    fn settings(&self) -> Vec<Setting> {
        let choice = |chosen: usize, options: &'static [&'static str]| SettingValue::Choice {
            chosen,
            options,
        };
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
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Switch(self.tracking),
            },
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
        ];
        for (k, point) in self.points.iter().enumerate() {
            let category = Self::category(k);
            settings.push(Setting {
                category,
                name: Self::part_name(k, "curve"),
                value: choice(
                    CURVES.iter().position(|&c| c == point.curve).unwrap_or(0),
                    options::MSEG_CURVES,
                ),
            });
            // The treads are a staircase's alone and the formula a formula's, and each is
            // offered only then; both are kept, and may be set, whatever the curve, so that a
            // saved patch loads in any order.
            match point.curve {
                MsegCurve::Steps => settings.push(Setting {
                    category,
                    name: Self::part_name(k, "steps"),
                    value: SettingValue::Whole {
                        value: i64::from(point.steps),
                        least: i64::from(mseg::FEWEST_STEPS),
                        most: i64::from(mseg::MOST_STEPS),
                    },
                }),
                MsegCurve::Formula => settings.push(Setting {
                    category,
                    name: Self::part_name(k, "formula"),
                    value: SettingValue::Formula {
                        text: point
                            .formula
                            .as_ref()
                            .map_or_else(|| "t".to_string(), |(text, _)| text.to_string()),
                    },
                }),
                _ => {}
            }
        }
        settings
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        let mut points = self.points.to_vec();
        match name {
            "points" => {
                let count = change.whole(FEWEST_POINTS as i64, MOST_POINTS as i64)? as usize;
                // A point that is new starts where the last one does, a straight line as long
                // as the last one's; one that goes is forgotten.
                points.truncate(count);
                while points.len() < count {
                    let last = points.last().expect("an MSEG has two points or more");
                    points.push(MsegPoint::new(last.start, last.length));
                }
            }
            "mode" => {
                changed.mode = [MsegMode::Loop, MsegMode::Oneshot][change.choice(options::MSEG_MODES)?]
            }
            "key tracking" => changed.tracking = change.switch()?,
            "retrigger" => {
                changed.retrigger =
                    Retrigger::for_oscillator(change.choice(options::OSCILLATOR_RETRIGGERS)?)
            }
            "range" => {
                changed.range =
                    [MsegRange::Bipolar, MsegRange::Unipolar][change.choice(options::MSEG_RANGES)?]
            }
            _ => {
                let (k, part) = Self::point_setting(name).ok_or(EditError::NoSuchSetting)?;
                let point = points.get_mut(k).ok_or(EditError::NoSuchSetting)?;
                match part {
                    "curve" => point.curve = CURVES[change.choice(options::MSEG_CURVES)?],
                    "steps" => {
                        point.steps = change
                            .whole(i64::from(mseg::FEWEST_STEPS), i64::from(mseg::MOST_STEPS))?
                            as u32
                    }
                    "formula" => match change {
                        SettingChange::Formula(table, text) if table.len() == mseg::TABLE + 1 => {
                            point.formula = Some((Arc::from(text.as_str()), Arc::clone(table)))
                        }
                        SettingChange::Formula(..) => return Err(EditError::OutOfRange),
                        _ => return Err(EditError::WrongKindOfValue),
                    },
                    _ => return Err(EditError::NoSuchSetting),
                }
            }
        }
        changed.points = Arc::from(points);
        Ok(Arc::new(changed))
    }

    fn reshaped(
        &self,
        change: Reshape,
        rests: &[f32],
    ) -> Result<(Arc<dyn ModuleSpec>, Vec<Option<usize>>), EditError> {
        let count = self.points.len();
        // The points as they rest in the patch.
        let rest = |port: usize, otherwise: f32| rests.get(port).copied().unwrap_or(otherwise);
        let mut points: Vec<MsegPoint> = self
            .points
            .iter()
            .enumerate()
            .map(|(k, point)| MsegPoint {
                start: rest(Self::start(k), point.start),
                length: rest(Self::length(k), point.length),
                halfway: rest(Self::halfway(k), point.halfway),
                ..point.clone()
            })
            .collect();
        let speed = rest(Self::SPEED, self.speed);
        let looping = self.mode == MsegMode::Loop;
        // Where each input goes: the speed stays, and a point's three go with their point.
        let mut moved: Vec<Option<usize>> = vec![Some(Self::SPEED)];
        let mut keep = |from: usize, to: Option<usize>| {
            debug_assert_eq!(moved.len(), Self::start(from));
            moved.extend([Self::start, Self::length, Self::halfway].map(|port| to.map(port)));
        };
        match change {
            Reshape::Split(k) => {
                if k >= count {
                    return Err(EditError::NoSuchPoint);
                }
                if count >= MOST_POINTS {
                    return Err(EditError::MostPoints);
                }
                // The new point is halfway along the segment, at the level the curve has
                // there; each half is half as long, by the same curve. A oneshot's last point
                // has no segment, and its half starts where it does.
                let towards = if looping || k + 1 < count {
                    points[(k + 1) % count].start
                } else {
                    points[k].start
                };
                let was = points[k].clone();
                let share = curve_of(&was, f64::from(was.halfway)).at(0.5) as f32;
                let half = MsegPoint {
                    start: was.start + share * (towards - was.start),
                    length: was.length / 2.0,
                    ..was.clone()
                };
                points[k].length = was.length / 2.0;
                points.insert(k + 1, half);
                for from in 0..count {
                    keep(from, Some(if from > k { from + 1 } else { from }));
                }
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
                // none before it, and its last has no length that is played.
                let removed = points.remove(k);
                let before = match (looping, k) {
                    (true, 0) => Some(count - 2),
                    (_, 0) => None,
                    (false, k) if k == count - 1 => None,
                    (_, k) => Some(k - 1),
                };
                if let Some(before) = before {
                    points[before].length += removed.length;
                }
                for from in 0..count {
                    keep(
                        from,
                        match from.cmp(&k) {
                            std::cmp::Ordering::Less => Some(from),
                            std::cmp::Ordering::Equal => None,
                            std::cmp::Ordering::Greater => Some(from - 1),
                        },
                    );
                }
            }
        }
        let reshaped = Self {
            points: Arc::from(points),
            speed,
            ..self.clone()
        };
        Ok((Arc::new(reshaped), moved))
    }

    fn inputs(&self) -> Vec<Input> {
        let mut inputs = vec![
            Input::parameter("speed", self.speed, Combines::Multiplies)
                .unit("times")
                .range(0.0, 4.0),
        ];
        for (k, point) in self.points.iter().enumerate() {
            let category = Self::category(k);
            inputs.extend([
                Input::parameter(Self::part_name(k, "start"), point.start, Combines::Adds)
                    .depth(0.0, 0.5)
                    .nudged_by(0.1)
                    .range(-1.0, 1.0)
                    .in_category(category),
                Input::parameter(Self::part_name(k, "length"), point.length, Combines::Adds)
                    .unit("seconds")
                    .depth(0.0, 0.1)
                    .nudged_by(0.01)
                    .in_category(category),
                Input::parameter(Self::part_name(k, "halfway"), point.halfway, Combines::Adds)
                    .depth(0.0, 0.25)
                    .nudged_by(0.05)
                    .in_category(category)
                    .used(point.curve == MsegCurve::Curved),
            ]);
        }
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        let lowest = match self.range {
            MsegRange::Bipolar => -1.0,
            MsegRange::Unipolar => 0.0,
        };
        vec![Output::stereo("audio", lowest, 1.0).sound()]
    }

    fn voicing(&self) -> Voicing {
        if self.tracking {
            Voicing::PerVoice
        } else {
            Voicing::Global
        }
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<MsegVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || MsegVoice {
            points: Arc::clone(&self.points),
            looping: self.mode == MsegMode::Loop,
            tracking: self.tracking,
            retrigger: self.retrigger,
            period: 1.0 / config.sample_rate,
            segment: 0,
            within: 0.0,
        })
    }
}

/// A point's curve, with its halfway as it is heard.
fn curve_of(point: &MsegPoint, halfway: f64) -> Curve<'_> {
    match point.curve {
        MsegCurve::Linear => Curve::Linear,
        MsegCurve::Square => Curve::Square,
        MsegCurve::SlowStartEnd => Curve::SlowStartEnd,
        MsegCurve::FastStart => Curve::FastStart,
        MsegCurve::FastEnd => Curve::FastEnd,
        MsegCurve::Curved => Curve::Curved(halfway),
        MsegCurve::Steps => Curve::Steps(point.steps),
        MsegCurve::Formula => match &point.formula {
            Some((_, table)) => Curve::Formula(table),
            None => Curve::Linear,
        },
    }
}

struct MsegVoice {
    /// The points, for their curves; where each starts and how long it is are heard at the
    /// inputs.
    points: Arc<[MsegPoint]>,
    looping: bool,
    tracking: bool,
    retrigger: Retrigger,
    period: f64,
    /// The point whose segment is being played; for a oneshot at its end, the last.
    segment: usize,
    /// How far into the segment, in seconds of the drawing; for a oneshot at its end, how long
    /// since it got there.
    within: f64,
}

/// A segment where it meets its neighbours: the level it starts and ends at, and its slope at
/// each, in levels for each second of the drawing.
struct Meets {
    first: f64,
    last: f64,
    slope_first: f64,
    slope_last: f64,
}

impl MsegVoice {
    fn level(&self, inputs: &VoiceInputs<'_>, point: usize, at: usize) -> f64 {
        f64::from(inputs.mono(Mseg::start(point))[at])
    }

    /// A segment's length as it is heard: never less than nothing.
    fn length(&self, inputs: &VoiceInputs<'_>, point: usize, at: usize) -> f64 {
        f64::from(inputs.mono(Mseg::length(point))[at]).max(0.0)
    }

    fn curve(&self, inputs: &VoiceInputs<'_>, point: usize, at: usize) -> Curve<'_> {
        let halfway = match self.points[point].curve {
            MsegCurve::Curved => f64::from(inputs.mono(Mseg::halfway(point))[at]),
            _ => 0.5,
        };
        curve_of(&self.points[point], halfway)
    }

    /// Whether the point is where a oneshot ends, and stays.
    fn ends_at(&self, point: usize) -> bool {
        !self.looping && point + 1 == self.points.len()
    }

    fn meets(&self, inputs: &VoiceInputs<'_>, point: usize, at: usize) -> Meets {
        let a = self.level(inputs, point, at);
        if self.ends_at(point) {
            return Meets {
                first: a,
                last: a,
                slope_first: 0.0,
                slope_last: 0.0,
            };
        }
        let b = self.level(inputs, (point + 1) % self.points.len(), at);
        let ends = self.curve(inputs, point, at).ends();
        let length = self.length(inputs, point, at);
        let steepness = if length > 0.0 { (b - a) / length } else { 0.0 };
        Meets {
            first: a + ends.first * (b - a),
            last: a + ends.last * (b - a),
            slope_first: ends.slope_first * steepness,
            slope_last: ends.slope_last * steepness,
        }
    }

    /// The segment before `point` that has any length, going back past those that have none,
    /// which are jumps; none where a oneshot has nothing before it, or nothing has any length.
    fn before(&self, inputs: &VoiceInputs<'_>, point: usize, at: usize) -> Option<usize> {
        let count = self.points.len();
        let mut k = point;
        for _ in 0..count {
            if k == 0 && !self.looping {
                return None;
            }
            k = (k + count - 1) % count;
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
            k = (k + 1) % count;
            if self.ends_at(k) || self.length(inputs, k, at) > 0.0 {
                return Some(k);
            }
        }
        None
    }

    /// What the meeting of two segments adds to a sample `apart` samples from it: by how far
    /// the wave jumps there, and by how much its slope, a sample, changes.
    fn corrected(
        &self,
        inputs: &VoiceInputs<'_>,
        (before, after): (usize, usize),
        at: usize,
        rate: f64,
        apart: f64,
        passed: bool,
    ) -> f64 {
        let (left, right) = (self.meets(inputs, before, at), self.meets(inputs, after, at));
        mseg::correction(
            apart,
            passed,
            right.first - left.last,
            (right.slope_first - left.slope_last) * rate,
        )
    }

    /// The wave where the voice is, when it moves `rate` seconds of the drawing a sample.
    fn sample(&self, inputs: &VoiceInputs<'_>, at: usize, rate: f64) -> f64 {
        let here = self.segment;
        let staying = self.ends_at(here);
        let a = self.level(inputs, here, at);
        let (mut value, left) = if staying {
            (a, f64::INFINITY)
        } else {
            let b = self.level(inputs, (here + 1) % self.points.len(), at);
            let length = self.length(inputs, here, at);
            let t = if length > 0.0 {
                (self.within / length).min(1.0)
            } else {
                0.0
            };
            let share = self.curve(inputs, here, at).at(t);
            (a + share * (b - a), (length - self.within).max(0.0))
        };
        if rate > 0.0 {
            // The point just passed, and the point about to be.
            if self.within < rate {
                if let Some(before) = self.before(inputs, here, at) {
                    let apart = self.within / rate;
                    value += self.corrected(inputs, (before, here), at, rate, apart, true);
                }
            }
            if left < rate {
                if let Some(after) = self.after(inputs, here, at) {
                    let apart = left / rate;
                    value += self.corrected(inputs, (here, after), at, rate, apart, false);
                }
            }
        }
        value
    }

    /// Moves on by `rate` seconds of the drawing, through as many points as that passes.
    fn advance(&mut self, inputs: &VoiceInputs<'_>, at: usize, rate: f64) {
        self.within += rate;
        let count = self.points.len();
        // Every point passed once at most in a sample: where no segment has any length there
        // is nowhere to be, and it stays where it is.
        for _ in 0..=count {
            if self.ends_at(self.segment) {
                return;
            }
            let length = self.length(inputs, self.segment, at);
            if self.within < length {
                return;
            }
            self.within -= length;
            self.segment = (self.segment + 1) % count;
        }
        self.within = 0.0;
    }
}

impl Voice for MsegVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let speed = inputs.mono(Mseg::SPEED);
        // With key tracking, a second of the drawing is a cycle of the note.
        let keyed = if self.tracking { note.frequency } else { 1.0 };
        let [left, right] = outputs.stereo(0);
        for (at, sample) in left.iter_mut().enumerate() {
            let rate = f64::from(speed[at]).max(0.0) * keyed * self.period;
            *sample = self.sample(&inputs, at, rate) as f32;
            self.advance(&inputs, at, rate);
        }
        right.copy_from_slice(left);
    }

    fn note_on(&mut self, first: bool) {
        if self.retrigger.restarts(first) {
            self.segment = 0;
            self.within = 0.0;
        }
    }
}
