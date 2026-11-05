//! The control: one of a flow's ports, a pass-through, one side of which is outside the flow and the
//! other within. Outside, the flow shows it by its label, under its category, said by its
//! description, whose formulas in braces are worked out as it is said (docs/engine/flows.md,
//! section 6). A control in no flow is only a pass-through. Its type says what it carries and which
//! way it faces ([`ControlType`]); changing the type or the count of options changes its ports, and
//! is refused where something is connected to a port it would lose, as any setting is. Its settings
//! are listed in the order a patch file sets them in. Its voicing follows its inputs.
//!
//! A number is held to its range, so a panel's knob stops at its ends however far a modulation
//! pushes it, and every modulation made from it maps its lowest and highest. A choice gives each
//! option a level, so that each option's modules are multiplied by its level: a variant, an
//! arrangement of modules chosen whole. Its levels turn only where a chunk begins, so whether an
//! option is silent is known for the whole of a chunk before it is run, and what only a silent
//! option hears stands still (docs/engine/planning.md, section 9).
//!
//! Tested in testing/tests/flows.rs: held to its range at 12 and at -1; a choice from 1 to 3 fading
//! three in a straight line to 1e-5 over 240 samples while one falls, the two summing to 1, option
//! two 0 throughout, the choice 3 from the sample it is set; the same bits in any blocks, with an LFO
//! through its choice.
//!
//! Open: an option's modules stand still only where the choice plays for all voices; a choice per
//! voice, modulated by a voice's own modulator, runs every option.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing, lasting,
};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::{UNITS, unit_index, unit_is_exponential, unit_words};

/// What a control is: which way it faces, and what it carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlType {
    /// A number in a range and a unit, set from outside and heard within.
    Number,
    /// One of a list of options, set from outside: within, the option's number, and for each
    /// option a level that is 1 while it is chosen and 0 otherwise, crossfaded over
    /// [`CHOICE_FADE_SECONDS`] when the choice changes.
    Choice,
    /// Sound from outside into the flow.
    SoundIn,
    /// Sound, or any signal, from within the flow out of it.
    Out,
    /// A part of a module within the flow shown outside as it is, by the control's label: an
    /// input, with its own unit and range, nudges, and connections; a setting; or with no part
    /// named the whole module, an MSEG's points and all, with the module's own gestures. It has no
    /// ports and passes nothing: what is set on its line is set on the module. One that names no
    /// module within the flow shows nothing.
    Exposed,
    /// A choice of whole wavetables its maker gave it, with custom last, for a wavetable
    /// oscillator within the flow: choosing one puts that table into the oscillator, whole, so its
    /// frames can be swept (`flows::apply_wavetable_choice` in the editing crate), and custom
    /// leaves it the player's own, which choosing a table after it replaces. A table chosen
    /// rebuilds the oscillator, so it can click on a held note, and it is a setting, not
    /// modulated. It has no ports.
    Wavetable,
    /// A category of the flow's controls, named by its own category setting: its description,
    /// and the condition that shows or hides everything in it. It has no ports.
    Section,
}

/// The most tables a wavetable control holds.
pub const MOST_TABLES: usize = 16;

/// A wavetable control's tables, each with the name it was given.
#[derive(Clone, Default)]
pub struct ControlTables(pub Vec<(String, Arc<calmsynth_dsp::wavetable::Wavetable>)>);

impl std::fmt::Debug for ControlTables {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.0.iter().map(|(name, _)| name)).finish()
    }
}

impl PartialEq for ControlTables {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len() && self.0.iter().zip(&other.0).all(|((a, x), (b, y))| a == b && Arc::ptr_eq(x, y))
    }
}

const CONTROL_TYPES: [ControlType; 7] = [
    ControlType::Number,
    ControlType::Choice,
    ControlType::SoundIn,
    ControlType::Out,
    ControlType::Exposed,
    ControlType::Wavetable,
    ControlType::Section,
];
const CONTROL_TYPE_WORDS: &[&str] = &["number", "choice", "sound in", "out", "exposed", "wavetable", "section"];

/// The most options a choice has.
pub const MOST_OPTIONS: usize = 16;

/// How long a choice takes to fade from one option to the next, in seconds: as long as a rest
/// takes to glide, so that it does not click; 5 ms, 240 samples at 48 kHz.
pub const CHOICE_FADE_SECONDS: f64 = crate::module::REST_GLIDE_SECONDS;

/// One of a flow's ports: a pass-through, one side of which is outside the flow and the other
/// within. Its label, category, and description are what the player meets outside; the
/// description may hold formulas in braces, worked out when it is said.
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub kind: ControlType,
    /// What the player calls it, outside the flow; the module's name where empty.
    pub label: String,
    /// Where the flow shows it: categories within categories, separated by commas.
    pub category: String,
    /// What it is, for Alt+Space, with formulas in braces.
    pub description: String,
    /// A number's unit, of [`UNITS`].
    pub unit: usize,
    /// A number's lowest and highest: what it is held to, and the range of everything
    /// modulated from it. A lowest above the highest is taken as the range between them.
    pub lowest: f64,
    pub highest: f64,
    /// A choice's options, separated by commas.
    pub options: String,
    /// What an exposed control shows: a module of the flow, by its name, and its part, an input
    /// or a setting by its name, or empty for the whole module.
    pub exposes: String,
    pub part: String,
    /// A wavetable control's tables, and which is chosen: one of them, or past them, custom.
    pub tables: ControlTables,
    pub chosen: usize,
    /// The label of a choice control of the same flow that shows this one, or a section's
    /// category, only while it is on one of `shown_on`, options separated by commas; empty, or
    /// naming no choice, always shown. Hidden, it keeps its value, its connections, and its host
    /// parameter, and is only left out of the tree.
    pub shown_by: String,
    pub shown_on: String,
    /// How Randomize rolls it (docs/engine/flows.md, section 7): whether at all, as its maker
    /// says, and whether the player has pinned it, which keeps it as it is whatever the maker
    /// says.
    pub randomized: bool,
    pub pinned: bool,
    /// A number's distribution, and its range, the control's own where none is set; the
    /// normal's mean and sigma as shares of that range, in the unit's space.
    pub distribution: Distribution,
    pub random_lowest: Option<f64>,
    pub random_highest: Option<f64>,
    pub mean: f64,
    pub sigma: f64,
    /// A choice's or a wavetable control's weight for each option, separated by commas; one
    /// left out is 1, and a wavetable control's custom 0.
    pub weights: String,
    /// Whether the fitter in the controller chooses it at first, as its maker says, and how sure
    /// of its rest: a number's, or an exposed input's, from its own range (docs/engine/flows.md,
    /// section 8).
    pub fitted: Fitted,
}

/// Whether the fitter chooses a control at first, and how far from its rest the fit's first
/// candidates stray: low confidence, far; high, near.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fitted {
    No,
    Low,
    Middle,
    High,
}

const FITTED: [Fitted; 4] = [Fitted::No, Fitted::Low, Fitted::Middle, Fitted::High];
const FITTED_WORDS: &[&str] = &["no", "low confidence", "middle confidence", "high confidence"];

/// How Randomize draws a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distribution {
    Uniform,
    Normal,
}

const DISTRIBUTIONS: [Distribution; 2] = [Distribution::Uniform, Distribution::Normal];
const DISTRIBUTION_WORDS: &[&str] = &["uniform", "normal"];

impl Default for Control {
    fn default() -> Self {
        Self {
            kind: ControlType::Number,
            label: String::new(),
            category: String::new(),
            description: String::new(),
            unit: 0,
            lowest: 0.0,
            highest: 1.0,
            options: "off, on".to_string(),
            exposes: String::new(),
            part: String::new(),
            tables: ControlTables::default(),
            chosen: 0,
            shown_by: String::new(),
            shown_on: String::new(),
            randomized: true,
            pinned: false,
            distribution: Distribution::Uniform,
            random_lowest: None,
            random_highest: None,
            mean: 0.5,
            sigma: 0.25,
            weights: String::new(),
            fitted: Fitted::No,
        }
    }
}

impl Control {
    /// A number control from `lowest` to `highest`, in a unit of [`UNITS`].
    pub fn number(label: &str, lowest: f64, highest: f64, unit: &str) -> Self {
        Self { label: label.to_string(), lowest, highest, unit: unit_index(unit), ..Self::default() }
    }

    /// A choice control of these options.
    pub fn choice(label: &str, options: &str) -> Self {
        Self { kind: ControlType::Choice, label: label.to_string(), options: options.to_string(), ..Self::default() }
    }

    /// A control of sound into the flow, or of anything out of it.
    pub fn sound(label: &str, kind: ControlType) -> Self {
        Self { kind, label: label.to_string(), ..Self::default() }
    }

    /// A choice's options, in order: its text cut at commas, each trimmed, the empty left out,
    /// and no more than [`MOST_OPTIONS`]; one called "option 1" where there are none.
    pub fn option_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .options
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .take(MOST_OPTIONS)
            .collect();
        if names.is_empty() {
            names.push("option 1".to_string());
        }
        names
    }

    /// The range Randomize draws a number from: its own where its maker set one, and otherwise
    /// the control's, lowest first.
    pub fn random_range(&self) -> (f64, f64) {
        let (low, high) = (self.lowest.min(self.highest), self.lowest.max(self.highest));
        let (a, b) = (self.random_lowest.unwrap_or(low), self.random_highest.unwrap_or(high));
        (a.min(b), a.max(b))
    }

    /// Whether Randomize draws this number in equal ratios, as a frequency or a time is heard:
    /// in such a unit and above 0 all through its range.
    pub fn random_in_ratios(&self) -> bool {
        let (low, high) = self.random_range();
        unit_is_exponential(unit_words(self.unit)) && low > 0.0 && high > 0.0
    }

    /// A choice's or a wavetable control's weights, one for each of `count` options.
    pub fn option_weights(&self, count: usize) -> Vec<f64> {
        let given: Vec<f64> = self
            .weights
            .split(',')
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .map(|w| w.parse::<f64>().ok().filter(|w| w.is_finite() && *w >= 0.0).unwrap_or(1.0))
            .collect();
        (0..count)
            .map(|k| match given.get(k) {
                Some(&weight) => weight,
                // A wavetable control's custom is the player's own, never rolled to.
                None if self.kind == ControlType::Wavetable && k + 1 == count => 0.0,
                None => 1.0,
            })
            .collect()
    }

    /// A wavetable control's options: its tables' names, then custom.
    pub fn table_options(&self) -> Vec<String> {
        self.tables.0.iter().map(|(name, _)| name.clone()).chain(std::iter::once("custom".to_string())).collect()
    }

    /// The setting that holds a wavetable control's table `k`, from 0.
    fn table_setting(k: usize) -> &'static str {
        lasting(&format!("table {}", k + 1))
    }

    /// How many options, counted without allocating, as a module is built.
    fn option_count(&self) -> usize {
        let count = self.options.split(',').filter(|name| !name.trim().is_empty()).count();
        count.clamp(1, MOST_OPTIONS)
    }

    /// The input that faces outside for a number or a choice, or the sound coming in.
    pub const VALUE: usize = 0;
}

impl ModuleSpec for Control {
    fn name(&self) -> &'static str {
        "flows/control"
    }

    fn short_name(&self) -> &'static str {
        "control"
    }

    fn as_control(&self) -> Option<&Control> {
        Some(self)
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        if self.shown_by.is_empty() { vec!["shown on"] } else { Vec::new() }
    }

    fn settings(&self) -> Vec<Setting> {
        let text =
            |name, text: &String| Setting { category: "", name, value: SettingValue::Text { text: text.clone() } };
        let mut settings = vec![
            Setting {
                category: "",
                name: "type",
                value: SettingValue::Choice {
                    chosen: CONTROL_TYPES.iter().position(|&kind| kind == self.kind).unwrap_or(0),
                    options: CONTROL_TYPE_WORDS,
                },
            },
            text("label", &self.label),
            text("category", &self.category),
            text("description", &self.description),
            text("shown by", &self.shown_by),
            text("shown on", &self.shown_on),
        ];
        match self.kind {
            ControlType::Number => {
                let unit = unit_words(self.unit);
                settings.push(Setting {
                    category: "",
                    name: "unit",
                    value: SettingValue::Choice { chosen: self.unit.min(UNITS.len() - 1), options: UNITS },
                });
                settings.push(Setting {
                    category: "",
                    name: "lowest",
                    value: SettingValue::Number { value: self.lowest, unit },
                });
                settings.push(Setting {
                    category: "",
                    name: "highest",
                    value: SettingValue::Number { value: self.highest, unit },
                });
            }
            ControlType::Choice => settings.push(text("options", &self.options)),
            ControlType::Exposed => {
                settings.push(text("exposes", &self.exposes));
                settings.push(text("part", &self.part));
            }
            ControlType::Wavetable => {
                settings.push(text("exposes", &self.exposes));
                settings.push(Setting {
                    category: "",
                    name: "tables",
                    value: SettingValue::Whole {
                        value: self.tables.0.len() as i64,
                        least: 1,
                        most: MOST_TABLES as i64,
                    },
                });
                for (k, (name, _)) in self.tables.0.iter().enumerate() {
                    settings.push(Setting {
                        category: "",
                        name: Self::table_setting(k),
                        value: SettingValue::Table { name: name.clone() },
                    });
                }
                let options = crate::module::lasting_options(self.table_options());
                settings.push(Setting {
                    category: "",
                    name: "chosen",
                    value: SettingValue::Choice { chosen: self.chosen.min(options.len() - 1), options },
                });
            }
            ControlType::SoundIn | ControlType::Out | ControlType::Section => {}
        }
        if matches!(self.kind, ControlType::Number | ControlType::Choice | ControlType::Wavetable) {
            let switch = |name, on| Setting { category: "", name, value: SettingValue::Switch(on) };
            settings.push(switch("randomized", self.randomized));
            settings.push(switch("pinned", self.pinned));
            if self.randomized && self.kind == ControlType::Number {
                let unit = unit_words(self.unit);
                let number = |name, value| Setting { category: "", name, value: SettingValue::Number { value, unit } };
                let plain =
                    |name, value| Setting { category: "", name, value: SettingValue::Number { value, unit: "" } };
                settings.push(Setting {
                    category: "",
                    name: "distribution",
                    value: SettingValue::Choice {
                        chosen: DISTRIBUTIONS.iter().position(|&d| d == self.distribution).unwrap_or(0),
                        options: DISTRIBUTION_WORDS,
                    },
                });
                let (lowest, highest) = self.random_range();
                settings.push(number("random lowest", lowest));
                settings.push(number("random highest", highest));
                if self.distribution == Distribution::Normal {
                    settings.push(plain("mean", self.mean));
                    settings.push(plain("sigma", self.sigma));
                }
            } else if self.randomized {
                settings.push(text("weights", &self.weights));
            }
        }
        if matches!(self.kind, ControlType::Number | ControlType::Exposed) {
            settings.push(Setting {
                category: "",
                name: "fitted",
                value: SettingValue::Choice {
                    chosen: FITTED.iter().position(|&f| f == self.fitted).unwrap_or(0),
                    options: FITTED_WORDS,
                },
            });
        }
        settings
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "type" => {
                changed.kind = CONTROL_TYPES[change.choice(CONTROL_TYPE_WORDS)?];
                // A wavetable control starts with one table, a sine, as a new oscillator does, and
                // is not randomized unless its maker says, as a table swapped can click.
                if changed.kind == ControlType::Wavetable && changed.tables.0.is_empty() {
                    changed.tables.0.push(("sine".to_string(), crate::kinds::sine_table()));
                    changed.randomized = false;
                }
            }
            "label" => changed.label = change.text()?.trim().to_string(),
            "category" => changed.category = change.text()?.trim().to_string(),
            "description" => changed.description = change.text()?.to_string(),
            "options" => changed.options = change.text()?.to_string(),
            "exposes" => changed.exposes = change.text()?.trim().to_string(),
            "shown by" => changed.shown_by = change.text()?.trim().to_string(),
            "randomized" => changed.randomized = change.switch()?,
            "pinned" => changed.pinned = change.switch()?,
            "distribution" => changed.distribution = DISTRIBUTIONS[change.choice(DISTRIBUTION_WORDS)?],
            "weights" => changed.weights = change.text()?.to_string(),
            "fitted" => changed.fitted = FITTED[change.choice(FITTED_WORDS)?],
            "random lowest" | "random highest" | "mean" | "sigma" => {
                let value = change.number()?;
                if !value.is_finite() || (name == "sigma" && value < 0.0) {
                    return Err(EditError::OutOfRange);
                }
                match name {
                    "random lowest" => changed.random_lowest = Some(value),
                    "random highest" => changed.random_highest = Some(value),
                    "mean" => changed.mean = value,
                    _ => changed.sigma = value,
                }
            }
            "shown on" => changed.shown_on = change.text()?.to_string(),
            "tables" => {
                let count = change.whole(1, MOST_TABLES as i64)? as usize;
                let sine = crate::kinds::sine_table();
                changed.tables.0.resize_with(count, || ("sine".to_string(), Arc::clone(&sine)));
                changed.chosen = changed.chosen.min(count);
            }
            "chosen" => changed.chosen = change.choice(crate::module::lasting_options(self.table_options()))?,
            "part" => changed.part = change.text()?.trim().to_string(),
            "unit" => changed.unit = change.choice(UNITS)?,
            "lowest" | "highest" => {
                let value = change.number()?;
                if !value.is_finite() {
                    return Err(EditError::OutOfRange);
                }
                if name == "lowest" {
                    changed.lowest = value;
                } else {
                    changed.highest = value;
                }
            }
            _ => {
                let k = name
                    .strip_prefix("table ")
                    .and_then(|number| number.parse::<usize>().ok())
                    .and_then(|number| number.checked_sub(1))
                    .filter(|&k| k < changed.tables.0.len())
                    .ok_or(EditError::NoSuchSetting)?;
                let SettingChange::Table(table, called) = change else {
                    return Err(EditError::WrongKindOfValue);
                };
                changed.tables.0[k] = (called.clone(), Arc::clone(table));
            }
        }
        Ok(Arc::new(changed))
    }

    fn tables(&self) -> Vec<(&'static str, Arc<calmsynth_dsp::wavetable::Wavetable>)> {
        self.tables.0.iter().enumerate().map(|(k, (_, table))| (Self::table_setting(k), Arc::clone(table))).collect()
    }

    fn own_inputs(&self) -> Vec<Input> {
        match self.kind {
            ControlType::Number => {
                let (lowest, highest) = (self.lowest as f32, self.highest as f32);
                let span = highest - lowest;
                vec![
                    Input::parameter("value", lowest, Combines::Adds)
                        .unit(unit_words(self.unit))
                        .range(lowest.min(highest), lowest.max(highest))
                        .depth(-0.1 * span, 0.1 * span),
                ]
            }
            ControlType::Choice => {
                let count = self.option_count() as f32;
                vec![
                    Input { step: Some(1.0), ..Input::parameter("choice", 1.0, Combines::Adds) }
                        .range(1.0, count)
                        .depth(0.0, count - 1.0)
                        .stepping(),
                ]
            }
            ControlType::SoundIn | ControlType::Out => vec![Input::audio("audio")],
            ControlType::Exposed | ControlType::Wavetable | ControlType::Section => Vec::new(),
        }
    }

    fn outputs(&self) -> Vec<Output> {
        match self.kind {
            ControlType::Number => {
                let (lowest, highest) = (self.lowest as f32, self.highest as f32);
                vec![Output::mono("value", lowest.min(highest), lowest.max(highest)).sound()]
            }
            ControlType::Choice => {
                let count = self.option_count();
                let mut outputs = vec![Output::mono("choice", 1.0, count as f32).sound()];
                outputs.extend((1..=count).map(|k| Output::mono(lasting(&format!("option {k}")), 0.0, 1.0).sound()));
                outputs
            }
            ControlType::SoundIn | ControlType::Out => vec![Output::audio("audio")],
            ControlType::Exposed | ControlType::Wavetable | ControlType::Section => Vec::new(),
        }
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ControlVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (lowest, highest) = (self.lowest as f32, self.highest as f32);
        let fade = (CHOICE_FADE_SECONDS * config.sample_rate).round().max(1.0) as f32;
        let kind = self.kind;
        let options = self.option_count();
        Each::build(numbering.count, || ControlVoice {
            kind,
            lowest: lowest.min(highest),
            highest: lowest.max(highest),
            options,
            step: 1.0 / fade,
            levels: [0.0; MOST_OPTIONS],
            target: usize::MAX,
            latest: usize::MAX,
            snap: true,
        })
    }

    fn chunked(&self) -> bool {
        self.kind == ControlType::Choice
    }
}

struct ControlVoice {
    kind: ControlType,
    lowest: f32,
    highest: f32,
    options: usize,
    /// How far an option's level moves in a sample while the choice fades.
    step: f32,
    /// Each option's level, moving towards 1 for the target and 0 for the rest.
    levels: [f32; MOST_OPTIONS],
    /// The option the levels move towards, from 0: the one chosen where the chunk began, or
    /// `usize::MAX` before a voice's first sample, which takes the choice at once.
    target: usize,
    /// The option chosen at the latest sample, from 0, which becomes the target where the next
    /// chunk begins; `usize::MAX` before the first.
    latest: usize,
    /// Whether the levels are to be set to the target at once, at a note's first sample, so that
    /// a note never fades in from another option.
    snap: bool,
}

impl Voice for ControlVoice {
    fn note_on(&mut self, _: bool) {
        self.snap = true;
    }

    /// A voice let go forgets its choice, so its next note takes the choice at its first sample.
    fn ended(&mut self) {
        self.target = usize::MAX;
        self.latest = usize::MAX;
        self.snap = true;
    }

    /// Forgetting what rings keeps the choice: a choice that stood still turns where a chunk
    /// begins, as ever.
    fn forget(&mut self) {}

    fn chunk_begins(&mut self) {
        if self.latest != usize::MAX {
            self.target = self.latest;
        }
    }

    /// An option's level holds throughout a chunk where it is already where it turns to as the
    /// chunk begins: 0 where the option is not the target, 1 where it is; the target changes
    /// only where a chunk begins.
    fn held(&self, port: usize) -> Option<f32> {
        if self.kind != ControlType::Choice || port == 0 || self.target == usize::MAX {
            return None;
        }
        let towards = if self.target == port - 1 { 1.0 } else { 0.0 };
        self.levels.get(port - 1).is_some_and(|&level| level == towards).then_some(towards)
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        match self.kind {
            ControlType::Number => {
                let heard = inputs.mono(Control::VALUE);
                let (lowest, highest) = (self.lowest, self.highest);
                for (sample, &value) in outputs.mono(0).iter_mut().zip(heard) {
                    // A number not a number stays so, to be found and told of.
                    *sample = if value.is_nan() { value } else { value.clamp(lowest, highest) };
                }
            }
            ControlType::Exposed | ControlType::Wavetable | ControlType::Section => {}
            ControlType::SoundIn | ControlType::Out => {
                let heard = inputs.stereo(Control::VALUE);
                for (made, heard) in outputs.stereo(0).into_iter().zip(heard) {
                    made.copy_from_slice(heard);
                }
            }
            ControlType::Choice => {
                // The choice's number at once, from the sample it is set; each level a straight
                // line towards the target, which turns only where a chunk begins, so a choice is
                // heard to change up to a chunk late (0.7 ms at 48 kHz). A change while fading moves
                // every level towards its new target from where it is, so they stay between 0 and 1
                // and a single change keeps them summing to 1. Linear and not equal-power, because
                // two options of a flow are often much the same sound, where equal power would bump
                // by 3 dB; over the fade the dip of two different ones is not heard.
                let heard = inputs.mono(Control::VALUE);
                let count = self.options;
                let span = heard.len();
                let mut choices = [0.0f32; crate::module::CHUNK];
                let mut levels = [[0.0f32; crate::module::CHUNK]; MOST_OPTIONS];
                for (at, &value) in heard.iter().enumerate() {
                    let chosen =
                        if value.is_finite() { (value.round().clamp(1.0, count as f32) as usize) - 1 } else { 0 };
                    if self.target == usize::MAX {
                        self.target = chosen;
                    }
                    if self.snap {
                        self.levels = [0.0; MOST_OPTIONS];
                        self.levels[self.target] = 1.0;
                        self.snap = false;
                    }
                    self.latest = chosen;
                    for (option, level) in self.levels[..count].iter_mut().enumerate() {
                        let target = if option == self.target { 1.0 } else { 0.0 };
                        *level += (target - *level).clamp(-self.step, self.step);
                        levels[option][at] = *level;
                    }
                    choices[at] = (chosen + 1) as f32;
                }
                if outputs.heard(0) {
                    outputs.mono(0).copy_from_slice(&choices[..span]);
                }
                for option in 0..count {
                    if outputs.heard(1 + option) {
                        outputs.mono(1 + option).copy_from_slice(&levels[option][..span]);
                    }
                }
            }
        }
    }
}
