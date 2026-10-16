//! The morph: one position that moves many things, each along a path of its own. Each target holds a
//! value for each of several snapshots, spaced evenly along the position from the first at 0 to the
//! last at 1, and the morph gives out each target's value at the position, straight into whatever
//! the target is connected to, in that input's units (`Output::in_units`). Modulate the position to
//! sweep the whole set at once: a growl's one knob moving a filter, a drive, and a warp, each as its
//! maker drew it. Only the targets something hears are worked out. Its voicing follows its input.
//!
//! A target connected to a parameter is joined straight, adding, never by way of a modulation. The
//! first connection from a target takes up the input as it stands: every snapshot is set to the
//! input's rest, the unit to the input's, and the space to the one the unit suits; and the input
//! then rests at 0, so the sum is what it was and nothing is heard to change until a snapshot is
//! (`take_up` in engine/src/gestures.rs). A second connection from the same target takes nothing
//! up, so one target can move two inputs alike.
//!
//! Tested in testing/tests/flows.rs: three snapshots at positions 0, 0.25, 0.5, 0.75, 1, and 1.5, a
//! straight target 0, 5, 10, 7, 4, 4 and an exponential one 100, 400, 1600, 800, 400, 400; connected
//! to a cutoff, every snapshot 800 Hz, exponential, the cutoff resting at 0, and the patch the same
//! to the bit; the same bits in any blocks.
//!
//! Open: snapshots are evenly spaced, where places of the player's own would need a place setting
//! for each; and a snapshot is typed number by number, where "Take snapshot", setting every target
//! of one snapshot from where its input would be without the morph, would let a player tune the
//! patch by ear and keep it.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing, lasting,
};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::{UNITS, unit_index, unit_is_exponential, unit_words};

/// How a morph moves a target between two snapshots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MorphSpace {
    /// In equal steps: for dB, semitones, and plain numbers.
    Straight,
    /// In equal ratios, so that equal turns are equal steps heard: for hertz, times, and
    /// multipliers. It is a straight line between the logarithms, exp(lerp(ln a, ln b, u)): from
    /// 100 Hz to 1600 Hz, a quarter of the way is 200 Hz and halfway 400 Hz, where a straight line
    /// would spend most of the turn in the top octave. Between two values not both above 0 it goes
    /// straight.
    Exponential,
}

const MORPH_SPACES: [MorphSpace; 2] = [MorphSpace::Straight, MorphSpace::Exponential];
const MORPH_SPACE_WORDS: &[&str] = &["straight", "exponential"];

/// The most snapshots a morph has.
pub const MOST_SNAPSHOTS: usize = 8;
/// The most targets a morph has.
pub const MOST_TARGETS: usize = 16;

/// One of a morph's targets: its value at each snapshot, how it goes between them, and its
/// unit, which is only for saying its values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MorphTarget {
    pub unit: usize,
    pub space: MorphSpace,
    pub at: [f64; MOST_SNAPSHOTS],
}

impl Default for MorphTarget {
    fn default() -> Self {
        Self { unit: 0, space: MorphSpace::Straight, at: [0.0; MOST_SNAPSHOTS] }
    }
}

impl MorphTarget {
    /// A target resting at `value` in every snapshot, in a unit as an input says it, moving in
    /// the space its unit suits.
    pub fn resting(value: f64, unit: &str) -> Self {
        Self {
            unit: unit_index(unit),
            space: if unit_is_exponential(unit) { MorphSpace::Exponential } else { MorphSpace::Straight },
            at: [value; MOST_SNAPSHOTS],
        }
    }
}

/// Moves between snapshots: each target is a value at each of several snapshots evenly spaced
/// along the position, from the first at 0 to the last at 1, and the morph gives out each
/// target's value at the position, in its own space, to whatever input it goes to, in that
/// input's units. The position may be modulated like any parameter, so one knob, or an LFO,
/// moves many things each along its own path.
#[derive(Clone, Debug, PartialEq)]
pub struct Morph {
    pub snapshots: usize,
    pub targets: Vec<MorphTarget>,
}

impl Default for Morph {
    fn default() -> Self {
        Self { snapshots: 2, targets: vec![MorphTarget::default()] }
    }
}

impl Morph {
    pub const POSITION: usize = 0;

    /// The value of `target` at `position`, from 0 to 1, as the morph gives it out: between the
    /// two snapshots either side, in the target's space.
    pub fn value(&self, target: usize, position: f64) -> f64 {
        let target = &self.targets[target];
        let last = self.snapshots - 1;
        let along = position.clamp(0.0, 1.0) * last as f64;
        let i = (along.floor() as usize).min(last - 1);
        let u = along - i as f64;
        between(target.space, target.at[i], target.at[i + 1], u)
    }

    fn category(target: usize) -> &'static str {
        lasting(&format!("target {}", target + 1))
    }

    fn part(target: usize, part: &str) -> &'static str {
        lasting(&format!("target {} {part}", target + 1))
    }

    /// The target and part a setting names: "target 3 snapshot 2" is 2 and "snapshot 2".
    fn parse(name: &str) -> Option<(usize, &str)> {
        let rest = name.strip_prefix("target ")?;
        let (number, part) = rest.split_once(' ')?;
        Some((number.parse::<usize>().ok()?.checked_sub(1)?, part))
    }
}

/// From `a` to `b`, `u` of the way, in `space`.
fn between(space: MorphSpace, a: f64, b: f64, u: f64) -> f64 {
    match space {
        MorphSpace::Exponential if a > 0.0 && b > 0.0 => a * (b / a).powf(u),
        _ => a + (b - a) * u,
    }
}

impl ModuleSpec for Morph {
    fn name(&self) -> &'static str {
        "morph"
    }

    fn short_name(&self) -> &'static str {
        "morph"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![
            Setting {
                category: "",
                name: "snapshots",
                value: SettingValue::Whole { value: self.snapshots as i64, least: 2, most: MOST_SNAPSHOTS as i64 },
            },
            Setting {
                category: "",
                name: "targets",
                value: SettingValue::Whole { value: self.targets.len() as i64, least: 1, most: MOST_TARGETS as i64 },
            },
        ];
        for (k, target) in self.targets.iter().enumerate() {
            let category = Self::category(k);
            let unit = unit_words(target.unit);
            for (snapshot, &value) in target.at[..self.snapshots].iter().enumerate() {
                settings.push(Setting {
                    category,
                    name: Self::part(k, &format!("snapshot {}", snapshot + 1)),
                    value: SettingValue::Number { value, unit },
                });
            }
            settings.push(Setting {
                category,
                name: Self::part(k, "space"),
                value: SettingValue::Choice {
                    chosen: MORPH_SPACES.iter().position(|&space| space == target.space).unwrap_or(0),
                    options: MORPH_SPACE_WORDS,
                },
            });
            settings.push(Setting {
                category,
                name: Self::part(k, "unit"),
                value: SettingValue::Choice { chosen: target.unit.min(UNITS.len() - 1), options: UNITS },
            });
        }
        settings
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "snapshots" => changed.snapshots = change.whole(2, MOST_SNAPSHOTS as i64)? as usize,
            "targets" => {
                let count = change.whole(1, MOST_TARGETS as i64)? as usize;
                changed.targets.resize(count, MorphTarget::default());
            }
            _ => {
                let (k, part) = Self::parse(name).ok_or(EditError::NoSuchSetting)?;
                let target = changed.targets.get_mut(k).ok_or(EditError::NoSuchSetting)?;
                match part {
                    "space" => target.space = MORPH_SPACES[change.choice(MORPH_SPACE_WORDS)?],
                    "unit" => target.unit = change.choice(UNITS)?,
                    _ => {
                        let snapshot = part
                            .strip_prefix("snapshot ")
                            .and_then(|number| number.parse::<usize>().ok())
                            .and_then(|number| number.checked_sub(1))
                            .filter(|&snapshot| snapshot < MOST_SNAPSHOTS)
                            .ok_or(EditError::NoSuchSetting)?;
                        let value = change.number()?;
                        if !value.is_finite() {
                            return Err(EditError::OutOfRange);
                        }
                        target.at[snapshot] = value;
                    }
                }
            }
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![Input::parameter("position", 0.0, Combines::Adds).range(0.0, 1.0).depth(0.0, 1.0)]
    }

    fn outputs(&self) -> Vec<Output> {
        self.targets
            .iter()
            .enumerate()
            .map(|(k, target)| {
                let values = &target.at[..self.snapshots];
                let lowest = values.iter().copied().fold(f64::INFINITY, f64::min) as f32;
                let highest = values.iter().copied().fold(f64::NEG_INFINITY, f64::max) as f32;
                Output {
                    in_units: true,
                    ..Output::mono(Self::category(k), lowest, highest).sound()
                }
            })
            .collect()
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<MorphVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let mut targets = [([0.0f32; MOST_SNAPSHOTS], MorphSpace::Straight); MOST_TARGETS];
        for (made, target) in targets.iter_mut().zip(&self.targets) {
            for (value, &at) in made.0.iter_mut().zip(&target.at) {
                *value = at as f32;
            }
            made.1 = target.space;
        }
        let (snapshots, count) = (self.snapshots, self.targets.len());
        Each::build(numbering.count, || MorphVoice { snapshots, count, targets })
    }
}

struct MorphVoice {
    snapshots: usize,
    count: usize,
    targets: [([f32; MOST_SNAPSHOTS], MorphSpace); MOST_TARGETS],
}

impl Voice for MorphVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let position = inputs.mono(Morph::POSITION);
        let last = (self.snapshots - 1) as f32;
        for (k, (at, space)) in self.targets[..self.count].iter().enumerate() {
            if !outputs.heard(k) {
                continue;
            }
            for (sample, &position) in outputs.mono(k).iter_mut().zip(position) {
                let along = if position.is_nan() { position } else { position.clamp(0.0, 1.0) * last };
                let i = (along.floor() as usize).min(self.snapshots - 2);
                let u = along - i as f32;
                let (a, b) = (at[i], at[i + 1]);
                *sample = match space {
                    MorphSpace::Exponential if a > 0.0 && b > 0.0 => a * (b / a).powf(u),
                    _ => a + (b - a) * u,
                };
            }
        }
    }
}
