//! The host's parameters: every macro, by its module's name, at the top; then a pool of slots
//! that the patch's rests and settings take, each named "<module> <part>", "ladder1 cutoff".
//!
//! CLAP lets a parameter be added or taken away, or its range changed, only by a full rescan
//! while the plugin is deactivated, which cuts every note; but a parameter's name and whether it
//! is hidden may change at any time. So the pool is declared whole, every slot from 0 to 1 and
//! hidden until a part takes it, and an edit that gives a part a slot or takes one away is an
//! info rescan and nothing more. A slot maps 0 to 1 onto the part's own units, its automation
//! range (Input::automation_range), and the text the host shows is the value in those units. A
//! slot freed is not taken again until the pool has gone round, so that a lane drawn on it is
//! not quietly given to a stranger. The slots are saved with the host's state by their modules'
//! names, as the patch file names modules, and found again on load.
//!
//! A wavetable oscillator's table and a sampler's sample take a slot too, where the controller
//! has said which folders it keeps wavetables and samples in (the set_folders request): the
//! slot runs over the files in the folder, its text the file's name, and moving it loads that
//! file; at 0 it is whatever the module has, by the name it was given.
//!
//! The host lists every parameter, hidden or not, so the order they are declared in is the
//! order a player browses: named macros first, then the slots from 0, which parts take from
//! the bottom up, and the macros no module reads last. CLAP lets the order change only by a
//! full rescan while the plugin is deactivated, so it is set as the plugin is deactivated, and
//! a macro module added or taken away asks the host for a restart to bring it about; a state
//! loaded while the plugin is inactive sets it there and then.
//!
//! The table is behind a lock the main thread and the link take; the audio thread reads each
//! slot's target and range from atomics, and every thread reads and writes the values as
//! atomics, as the macros are.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use calmsynth_engine::settings::SettingValue;
use calmsynth_engine::{Document, End, Lane, MACROS, ModuleId};
use calmsynth_protocol as protocol;
use serde::{Deserialize, Serialize};

/// How many slots the pool has.
pub const POOL: usize = 1024;

/// The parameter ID of the first slot; the rest follow. Above every macro's ID
/// (crate::macro_id), which is tested.
pub const SLOT_BASE: u32 = 0x4000_0000;

pub fn slot_id(slot: usize) -> u32 {
    SLOT_BASE + slot as u32
}

/// The slot a parameter ID names, if it names one.
pub fn slot_of_id(id: u32) -> Option<usize> {
    let slot = id.checked_sub(SLOT_BASE)? as usize;
    (slot < POOL).then_some(slot)
}

/// What a slot is given to: a module's rest, by its port's name, or a setting, by its name.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Rest(String),
    Setting(String),
}

/// How a slot's value is shown and read.
#[derive(Clone, Debug, PartialEq)]
pub enum Text {
    Number {
        unit: &'static str,
    },
    Whole,
    Choice(&'static [&'static str]),
    /// A flow's choice control: its options from 1.
    Options(&'static [&'static str]),
    Switch,
    Key,
    /// A file among those in a folder, from 1; 0 is what the module has now, `current`.
    Files {
        kind: FileKind,
        files: Arc<Vec<String>>,
        current: String,
    },
}

/// What a folder holds: wavetables, for a table, or samples, for a sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Wavetable,
    Sample,
}

/// The folders the controller keeps wavetables and samples in, and the files in each: WAV and
/// .wt files for wavetables, WAV files for samples, each by file name, sorted without regard to
/// case.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Folders {
    pub wavetable_folder: Option<PathBuf>,
    pub sample_folder: Option<PathBuf>,
    pub wavetables: Arc<Vec<String>>,
    pub samples: Arc<Vec<String>>,
}

impl Folders {
    /// The files of `kind` in `folder`, by name, sorted: none where the folder cannot be read.
    fn list(folder: &Path, kind: FileKind) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return Vec::new();
        };
        let mut files: Vec<String> = entries
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|t| t.is_file()))
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| {
                let lower = name.to_ascii_lowercase();
                match kind {
                    FileKind::Wavetable => lower.ends_with(".wav") || lower.ends_with(".wt"),
                    FileKind::Sample => lower.ends_with(".wav"),
                }
            })
            .collect();
        files.sort_by_key(|name| name.to_ascii_lowercase());
        files
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub module: ModuleId,
    pub part: Part,
    /// "<module> <part>", as the host shows it.
    pub name: String,
    /// The units at 0 and at 1.
    pub lowest: f32,
    pub highest: f32,
    pub text: Text,
    /// For a rest, the port's index now.
    pub port: Option<usize>,
    /// Where the part rests as its kind declares it, from 0 to 1.
    pub default: f32,
    /// Its own curve from 0 to 1, where it is not a straight line from lowest to highest: an
    /// Airwindows effect's parameter along the plugin's knob (`Input::lane`).
    pub lane: Option<&'static Lane>,
}

impl Slot {
    /// The value in the part's units at `x` from 0 to 1.
    pub fn units(&self, x: f32) -> f32 {
        let value = match self.lane {
            Some(lane) => lane.units(x),
            None => self.lowest + x.clamp(0.0, 1.0) * (self.highest - self.lowest),
        };
        match self.text {
            Text::Number { .. } => value,
            _ => value.round(),
        }
    }

    /// Where `value`, in the part's units, is from 0 to 1.
    pub fn along(&self, value: f32) -> f32 {
        if let Some(lane) = self.lane {
            return lane.along(value);
        }
        if self.highest <= self.lowest {
            return 0.0;
        }
        ((value - self.lowest) / (self.highest - self.lowest)).clamp(0.0, 1.0)
    }

    /// The value at `x`, as the host shows it.
    pub fn text(&self, x: f32) -> String {
        let value = self.units(x);
        match &self.text {
            Text::Number { unit } => number_text(value, unit),
            Text::Whole => format!("{}", value as i64),
            Text::Choice(options) => {
                options.get(value as usize).map_or_else(String::new, |option| (*option).to_string())
            }
            Text::Options(options) => {
                options.get((value as usize).saturating_sub(1)).map_or_else(String::new, |option| (*option).to_string())
            }
            Text::Switch => (if value >= 0.5 { "on" } else { "off" }).to_string(),
            Text::Key => calmsynth_dsp::pitch::key_name(value.clamp(0.0, 127.0) as u8),
            Text::Files { files, current, .. } => match value as usize {
                0 => current.clone(),
                k => files.get(k - 1).cloned().unwrap_or_default(),
            },
        }
    }

    /// Where what the host typed is, from 0 to 1, if it can be read.
    pub fn from_text(&self, text: &str) -> Option<f32> {
        let text = text.trim();
        match &self.text {
            Text::Files { files, .. } => files
                .iter()
                .position(|file| file.eq_ignore_ascii_case(text) || stem(file).eq_ignore_ascii_case(text))
                .map(|k| self.along((k + 1) as f32))
                .or_else(|| text.parse::<f32>().ok().map(|value| self.along(value))),
            Text::Number { unit } => {
                let number = text.strip_suffix(unit).unwrap_or(text).trim();
                number.parse::<f32>().ok().map(|value| self.along(value))
            }
            Text::Whole => text.parse::<f32>().ok().map(|value| self.along(value)),
            Text::Choice(options) => options
                .iter()
                .position(|option| option.eq_ignore_ascii_case(text))
                .map(|chosen| self.along(chosen as f32))
                .or_else(|| text.parse::<f32>().ok().map(|value| self.along(value))),
            Text::Options(options) => options
                .iter()
                .position(|option| option.eq_ignore_ascii_case(text))
                .map(|chosen| self.along((chosen + 1) as f32))
                .or_else(|| text.parse::<f32>().ok().map(|value| self.along(value))),
            Text::Switch => match text.to_ascii_lowercase().as_str() {
                "on" | "true" | "yes" => Some(1.0),
                "off" | "false" | "no" => Some(0.0),
                _ => text.parse::<f32>().ok().map(|value| self.along(value)),
            },
            Text::Key => calmsynth_dsp::pitch::key_from_name(text)
                .map(|key| self.along(f32::from(key)))
                .or_else(|| text.parse::<f32>().ok().map(|value| self.along(value))),
        }
    }
}

/// A file's name without its extension.
fn stem(file: &str) -> &str {
    Path::new(file).file_stem().and_then(|stem| stem.to_str()).unwrap_or(file)
}

/// A number as the host shows it: as many decimals as its size wants, and its unit after it.
pub fn number_text(value: f32, unit: &str) -> String {
    let size = value.abs();
    let decimals = if size >= 100.0 {
        0
    } else if size >= 10.0 {
        1
    } else if size >= 1.0 {
        2
    } else {
        4
    };
    let mut text = format!("{value:.decimals$}");
    if text.contains('.') {
        text = text.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if text == "-0" {
        text = "0".into();
    }
    if unit.is_empty() { text } else { format!("{text} {unit}") }
}

/// A slot as the host's state keeps it: the module by its name, as the patch file names it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedSlot {
    pub slot: u32,
    pub module: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setting: Option<String>,
}

/// One parameter as the host counts them: a macro, or a slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Macro(usize),
    Slot(usize),
}

/// The table: which part each slot has, each macro's name, and the order the host counts
/// them in.
#[derive(Default)]
pub struct Table {
    pub slots: Vec<Option<Slot>>,
    /// Where the next slot is looked for.
    next: usize,
    /// Each macro's module's name, where a macro module reads it.
    pub macro_names: Vec<Option<String>>,
    /// Whether that module gives the macro out from -1 to 1, so that the host shows it so and
    /// its default is the middle of its travel.
    pub macro_bipolar: Vec<bool>,
    /// The parameters in the host's order: every slot and every macro once.
    pub order: Vec<Entry>,
}

/// The order for the macros `named`: those first, then every slot, then the rest of the macros.
fn ordered(named: &[bool]) -> Vec<Entry> {
    let mut order = Vec::with_capacity(POOL + MACROS);
    order.extend((0..MACROS).filter(|&i| named[i]).map(Entry::Macro));
    order.extend((0..POOL).map(Entry::Slot));
    order.extend((0..MACROS).filter(|&i| !named[i]).map(Entry::Macro));
    order
}

/// The parameters as every thread shares them.
pub struct Params {
    pub table: Mutex<Table>,
    /// The controller's folders of wavetables and samples, and what is in them.
    pub folders: Mutex<Folders>,
    /// Each slot's value from 0 to 1, as the bits of an f32.
    values: Box<[AtomicU32]>,
    /// Each slot's rest, for the audio thread: 0 for none, or a set top bit, the module's
    /// number, and the port.
    targets: Box<[AtomicU64]>,
    /// Each slot's lowest and highest, for the audio thread, as the bits of two f32s.
    ranges: Box<[AtomicU64]>,
    /// Each slot's lane, for the audio thread: null for a straight line over its range.
    lanes: Box<[AtomicPtr<Lane>]>,
    /// Whether the host must be told that names or hiddenness changed, or that values did other
    /// than by its own hand.
    pub info_changed: AtomicBool,
    pub values_changed: AtomicBool,
    /// Whether the order must change, which takes a restart: a macro module came or went.
    pub restart_wanted: AtomicBool,
    /// Each macro's value from 0 to 1, as the bits of an f32, set by the host or the controller.
    pub macros: Box<[AtomicU32]>,
    /// Each macro whose value was set other than by the host, which the audio thread is to tell
    /// the host of.
    macros_to_tell: Box<[AtomicBool]>,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            table: Mutex::new(Table {
                slots: (0..POOL).map(|_| None).collect(),
                next: 0,
                macro_names: (0..MACROS).map(|_| None).collect(),
                macro_bipolar: vec![false; MACROS],
                order: ordered(&vec![false; MACROS]),
            }),
            folders: Mutex::new(Folders::default()),
            values: (0..POOL).map(|_| AtomicU32::new(0.0f32.to_bits())).collect(),
            targets: (0..POOL).map(|_| AtomicU64::new(0)).collect(),
            ranges: (0..POOL).map(|_| AtomicU64::new(0)).collect(),
            lanes: (0..POOL).map(|_| AtomicPtr::new(std::ptr::null_mut())).collect(),
            info_changed: AtomicBool::new(false),
            values_changed: AtomicBool::new(false),
            restart_wanted: AtomicBool::new(false),
            macros: (0..MACROS).map(|_| AtomicU32::new(0.0f32.to_bits())).collect(),
            macros_to_tell: (0..MACROS).map(|_| AtomicBool::new(false)).collect(),
        }
    }
}

/// Each macro's name and whether it gives out -1 to 1: those of the first module that reads it.
fn macros_read(document: &Document) -> (Vec<Option<String>>, Vec<bool>) {
    let mut names: Vec<Option<String>> = (0..MACROS).map(|_| None).collect();
    let mut bipolar = vec![false; MACROS];
    for (id, spec) in document.modules() {
        if spec.name() != "macro" {
            continue;
        }
        let settings = spec.settings();
        let index = settings.iter().find_map(|setting| match setting.value {
            SettingValue::Whole { value, .. } if setting.name == "macro" => Some(value),
            _ => None,
        });
        let range = settings.iter().find_map(|setting| match setting.value {
            SettingValue::Choice { chosen, .. } if setting.name == "range" => Some(chosen),
            _ => None,
        });
        if let Some(index) = index.and_then(|n| usize::try_from(n - 1).ok()) {
            if index < MACROS && names[index].is_none() {
                names[index] = document.name(id).map(str::to_string);
                bipolar[index] = range == Some(1);
            }
        }
    }
    (names, bipolar)
}

const TARGET_SET: u64 = 1 << 63;

impl Params {
    pub fn macro_value(&self, index: usize) -> f32 {
        f32::from_bits(self.macros[index].load(Ordering::Relaxed))
    }

    /// Takes up a macro's value from the host, held to 0 to 1.
    pub fn set_macro(&self, index: usize, value: f32) {
        let value = if value.is_nan() { 0.0 } else { value.clamp(0.0, 1.0) };
        self.macros[index].store(value.to_bits(), Ordering::Relaxed);
    }

    /// Sets a macro's value other than by the host's hand, as the controller does: the audio
    /// thread tells the host at its next block, and the host shows it.
    pub fn move_macro(&self, index: usize, value: f32) {
        self.set_macro(index, value);
        self.macros_to_tell[index].store(true, Ordering::Relaxed);
        self.values_changed.store(true, Ordering::Relaxed);
    }

    /// Whether the host is to be told of macro `index`, for the audio thread, which tells it.
    pub fn take_macro_to_tell(&self, index: usize) -> bool {
        self.macros_to_tell[index].load(Ordering::Relaxed) && self.macros_to_tell[index].swap(false, Ordering::Relaxed)
    }

    /// The host's 0 to 1 for macro `index` as its module gives it out: 2 value - 1 where its
    /// range is -1 to 1.
    pub fn macro_heard(&self, index: usize, value: f32) -> f32 {
        let bipolar = self.table.lock().expect("never poisoned").macro_bipolar[index];
        if bipolar { 2.0 * value - 1.0 } else { value }
    }

    pub fn value(&self, slot: usize) -> f32 {
        f32::from_bits(self.values[slot].load(Ordering::Relaxed))
    }

    pub fn set_value(&self, slot: usize, x: f32) {
        self.values[slot].store(x.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    /// The rest slot `slot` sets, and its value in the input's units at `x`, for the audio
    /// thread: nothing where the slot is not a rest's.
    pub fn rest_target(&self, slot: usize, x: f32) -> Option<(End, f32)> {
        let target = self.targets[slot].load(Ordering::Relaxed);
        if target & TARGET_SET == 0 {
            return None;
        }
        let module = ModuleId::from_number((target >> 32) as u32 & 0x7FFF_FFFF);
        let port = (target & 0xFFFF_FFFF) as usize;
        let range = self.ranges[slot].load(Ordering::Relaxed);
        let (lowest, highest) = (f32::from_bits((range >> 32) as u32), f32::from_bits(range as u32));
        let lane = self.lanes[slot].load(Ordering::Relaxed);
        // SAFETY: a lane is 'static (`Input::lane`), and is never written through.
        let value = match unsafe { lane.as_ref() } {
            Some(lane) => lane.units(x),
            None => lowest + x.clamp(0.0, 1.0) * (highest - lowest),
        };
        Some((module.port(port), value))
    }

    fn publish_target(&self, slot: usize, entry: Option<&Slot>) {
        let (target, range, lane) = match entry {
            Some(Slot { module, port: Some(port), lowest, highest, lane, .. }) => (
                TARGET_SET | (u64::from(module.number()) << 32) | *port as u64,
                (u64::from(lowest.to_bits()) << 32) | u64::from(highest.to_bits()),
                lane.map_or(std::ptr::null_mut(), |lane| std::ptr::from_ref(lane).cast_mut()),
            ),
            _ => (0, 0, std::ptr::null_mut()),
        };
        // The lane before the target, so the audio thread never reads a new target by an old
        // lane's curve for long; a block at most hears the two apart.
        self.lanes[slot].store(lane, Ordering::Relaxed);
        self.targets[slot].store(target, Ordering::Relaxed);
        self.ranges[slot].store(range, Ordering::Relaxed);
    }

    /// Notes that module `module`'s rest at port `port` is `value`, in its units, set other than
    /// by the host: the slot that has it, whose value is now set, if one does.
    pub fn note_rest(&self, module: ModuleId, port: usize, value: f32) -> Option<usize> {
        let table = self.table.lock().expect("never poisoned");
        let (slot, entry) = table.slots.iter().enumerate().find_map(|(slot, entry)| {
            entry.as_ref().filter(|entry| entry.module == module && entry.port == Some(port)).map(|entry| (slot, entry))
        })?;
        self.set_value(slot, entry.along(value));
        Some(slot)
    }

    /// Takes the controller's folders, each a path or none, and lists what is in them; the
    /// slots follow at the next [`Params::reconcile`].
    pub fn set_folders(&self, wavetables: Option<&str>, samples: Option<&str>) {
        let wavetable_folder = wavetables.map(PathBuf::from);
        let sample_folder = samples.map(PathBuf::from);
        let list = |folder: &Option<PathBuf>, kind| {
            Arc::new(folder.as_deref().map_or_else(Vec::new, |folder| Folders::list(folder, kind)))
        };
        *self.folders.lock().expect("never poisoned") = Folders {
            wavetables: list(&wavetable_folder, FileKind::Wavetable),
            samples: list(&sample_folder, FileKind::Sample),
            wavetable_folder,
            sample_folder,
        };
    }

    /// Gives every rest and setting of the patch a slot, takes the slots of what has gone, and
    /// names each as its module is named now; and names each macro after the module that reads
    /// it. Says whether the host must be told of names or hiddenness; a value that moved other
    /// than by the host's hand is noted in `values_changed`.
    pub fn reconcile(&self, document: &Document) -> bool {
        let folders = self.folders.lock().expect("never poisoned").clone();
        let mut table = self.table.lock().expect("never poisoned");
        let mut changed = false;
        let wanted = wanted(document, &folders);
        // What has gone, or is no longer where it was.
        for slot in 0..POOL {
            let Some(entry) = &table.slots[slot] else { continue };
            let still = wanted.iter().any(|want| want.module == entry.module && want.part == entry.part);
            if !still {
                table.slots[slot] = None;
                self.publish_target(slot, None);
                changed = true;
            }
        }
        for want in wanted {
            let taken = table.slots.iter().position(|slot| {
                slot.as_ref().is_some_and(|slot| slot.module == want.module && slot.part == want.part)
            });
            let slot = match taken {
                Some(slot) => slot,
                None => {
                    // The next free slot after the last given, round the pool.
                    let Some(free) =
                        (0..POOL).map(|k| (table.next + k) % POOL).find(|&slot| table.slots[slot].is_none())
                    else {
                        continue;
                    };
                    table.next = (free + 1) % POOL;
                    changed = true;
                    free
                }
            };
            let value = want.value;
            let entry = want.slot;
            let was = table.slots[slot].replace(entry);
            let now = table.slots[slot].as_ref().expect("just put");
            if was.as_ref().map(|was| &was.name) != Some(&now.name) {
                changed = true;
            }
            // A file slot's words change with the file chosen, and the host shows them anew.
            if was.as_ref().map(|was| &was.text) != Some(&now.text) {
                self.values_changed.store(true, Ordering::Relaxed);
            }
            if was.as_ref().map(|was| (was.port, was.lowest, was.highest, was.lane))
                != Some((now.port, now.lowest, now.highest, now.lane))
            {
                self.publish_target(slot, Some(now));
            }
            if (self.value(slot) - value).abs() > 1e-5 {
                self.set_value(slot, value);
                self.values_changed.store(true, Ordering::Relaxed);
            }
        }
        // Each macro's name and range: the first module that reads it. A macro read whose range
        // changes goes to where the patch is as designed, the middle of -1 to 1 or 0 of 0 to 1,
        // and the host is told.
        let (names, bipolar) = macros_read(document);
        if bipolar != table.macro_bipolar {
            for index in 0..MACROS {
                if bipolar[index] != table.macro_bipolar[index] && names[index].is_some() {
                    self.move_macro(index, if bipolar[index] { 0.5 } else { 0.0 });
                }
            }
            table.macro_bipolar = bipolar;
            changed = true;
        }
        if names != table.macro_names {
            let named_before: Vec<bool> = table.macro_names.iter().map(Option::is_some).collect();
            let named_now: Vec<bool> = names.iter().map(Option::is_some).collect();
            table.macro_names = names;
            changed = true;
            // A macro named or unnamed goes to the top of the host's list or leaves it, which
            // only a restart can do; a macro renamed keeps its place.
            if named_before != named_now {
                self.restart_wanted.store(true, Ordering::Relaxed);
            }
        }
        if changed {
            self.info_changed.store(true, Ordering::Relaxed);
        }
        changed
    }

    /// Puts the parameters in the order the host should list them, named macros first and the
    /// rest last, as the table names them now, or as `named` says where given: for the plugin
    /// being deactivated, or a state loaded while it is inactive, the two moments CLAP allows
    /// a full rescan. Says whether the order changed, and so whether the host must rescan.
    pub fn reorder(&self, named: Option<&[bool]>) -> bool {
        let mut table = self.table.lock().expect("never poisoned");
        let from_table: Vec<bool> = table.macro_names.iter().map(Option::is_some).collect();
        let order = ordered(named.unwrap_or(&from_table));
        if order == table.order {
            return false;
        }
        table.order = order;
        self.restart_wanted.store(false, Ordering::Relaxed);
        true
    }

    /// Which macros a saved patch's modules read, for the order before it is loaded.
    pub fn named_in(saved: &calmsynth_patchfile::SavedPatch) -> Vec<bool> {
        let mut named = vec![false; MACROS];
        for module in &saved.modules {
            if module.kind != "macro" {
                continue;
            }
            if let Some(number) = module.settings.get("macro").and_then(|v| v.as_u64()) {
                if let Some(index) = (number as usize).checked_sub(1).filter(|&i| i < MACROS) {
                    named[index] = true;
                }
            }
        }
        named
    }

    /// Puts back the slots the host's state saved, by their modules' names in `document`, before
    /// [`Params::reconcile`] fills them in; a slot whose module or part is not there is left
    /// free.
    pub fn restore(&self, saved: &[SavedSlot], document: &Document) {
        let mut table = self.table.lock().expect("never poisoned");
        // The ranges as saved, so that reconciling does not take the macros' saved values for
        // ranges just changed.
        table.macro_bipolar = macros_read(document).1;
        for slot in 0..POOL {
            table.slots[slot] = None;
            self.publish_target(slot, None);
        }
        table.next = 0;
        for saved in saved {
            let slot = saved.slot as usize;
            if slot >= POOL {
                continue;
            }
            let Some((module, _)) =
                document.modules().find(|(id, _)| document.name(*id) == Some(saved.module.as_str()))
            else {
                continue;
            };
            let part = match (&saved.rest, &saved.setting) {
                (Some(rest), _) => Part::Rest(rest.clone()),
                (None, Some(setting)) => Part::Setting(setting.clone()),
                (None, None) => continue,
            };
            table.slots[slot] = Some(Slot {
                module,
                part,
                name: String::new(),
                lowest: 0.0,
                highest: 1.0,
                text: Text::Number { unit: "" },
                port: None,
                default: 0.0,
                lane: None,
            });
            table.next = (slot + 1) % POOL;
        }
    }

    /// The slots as the host's state saves them, by their modules' names.
    pub fn saved(&self, document: &Document) -> Vec<SavedSlot> {
        let table = self.table.lock().expect("never poisoned");
        table
            .slots
            .iter()
            .enumerate()
            .filter_map(|(slot, entry)| {
                let entry = entry.as_ref()?;
                let module = document.name(entry.module)?.to_string();
                let (rest, setting) = match &entry.part {
                    Part::Rest(name) => (Some(name.clone()), None),
                    Part::Setting(name) => (None, Some(name.clone())),
                };
                Some(SavedSlot { slot: slot as u32, module, rest, setting })
            })
            .collect()
    }

    /// The edit a host's value for slot `slot` asks for, where the slot is a setting's.
    pub fn host_change(&self, slot: usize, x: f32) -> Option<HostChange> {
        let table = self.table.lock().expect("never poisoned");
        let entry = table.slots[slot].as_ref()?;
        let Part::Setting(name) = &entry.part else {
            return None;
        };
        let value = entry.units(x);
        let change = match &entry.text {
            Text::Number { .. } => protocol::SettingChange::Number { value: f64::from(value) },
            Text::Whole | Text::Key => protocol::SettingChange::Whole { value: value as i64 },
            Text::Choice(_) => protocol::SettingChange::Choice { chosen: value as u32 },
            // A control's choice is a rest, never a setting.
            Text::Options(_) => return None,
            Text::Switch => protocol::SettingChange::Switch { on: value >= 0.5 },
            Text::Files { kind, files, .. } => {
                // 0 is what the module has: nothing to do.
                let file = files.get((value as usize).checked_sub(1)?)?;
                let folders = self.folders.lock().expect("never poisoned");
                let folder = match kind {
                    FileKind::Wavetable => folders.wavetable_folder.as_ref()?,
                    FileKind::Sample => folders.sample_folder.as_ref()?,
                };
                let path = folder.join(file).to_string_lossy().into_owned();
                let module = entry.module.number();
                return Some(HostChange::Command(match kind {
                    FileKind::Wavetable => protocol::Command::LoadWavetable { module, path },
                    FileKind::Sample => protocol::Command::LoadSample { module, path },
                }));
            }
        };
        Some(HostChange::Setting { module: entry.module, name: name.clone(), change })
    }
}

/// What a host's value for a setting's slot asks for: the setting changed, or a file loaded.
#[derive(Clone, Debug, PartialEq)]
pub enum HostChange {
    Setting { module: ModuleId, name: String, change: protocol::SettingChange },
    Command(protocol::Command),
}

impl HostChange {
    /// As a command to the editing side.
    pub fn command(self) -> protocol::Command {
        match self {
            Self::Setting { module, name, change } => {
                protocol::Command::SetSetting { module: module.number(), setting: name, value: change }
            }
            Self::Command(command) => command,
        }
    }
}

/// A part that wants a slot: the slot to give it, and its value now from 0 to 1.
struct Wanted {
    module: ModuleId,
    part: Part,
    slot: Slot,
    value: f32,
}

/// Every rest of a parameter in use, and every setting that is a number, a whole number, a
/// choice, a switch, or a key, in the patch's order; and a table or a sample where the
/// controller has given the folder to choose from.
fn wanted(document: &Document, folders: &Folders) -> Vec<Wanted> {
    let mut wanted = Vec::new();
    for (id, spec) in document.modules() {
        let Some(module_name) = document.name(id) else { continue };
        // Within a flow, nothing takes a slot but the controls of a flow that no flow holds,
        // each its outside port alone, named for the flow and its label; a flow's and a
        // control's settings are their maker's, and take none anywhere.
        if let Some(flow) = document.flow(id) {
            if document.flow(flow).is_none() {
                wanted.extend(control_slot(document, flow, id));
                wanted.extend(exposed_slots(document, folders, flow, id));
            }
            continue;
        }
        if matches!(spec.name(), "flow" | "control") {
            continue;
        }
        wanted.extend(module_slots(document, folders, id, spec, &|part| format!("{module_name} {part}"), None));
    }
    // A part exposed twice, by itself and with its whole module, keeps the first slot it was
    // given a name for.
    let mut seen = std::collections::HashSet::new();
    wanted.retain(|want| seen.insert((want.module, want.part.clone())));
    wanted
}

/// The slots of one module's rests and settings, named by `named` from each part's name, or of
/// the one part `only` names.
fn module_slots(
    document: &Document,
    folders: &Folders,
    id: ModuleId,
    spec: &dyn calmsynth_engine::ModuleSpec,
    named: &dyn Fn(&str) -> String,
    only: Option<&str>,
) -> Vec<Wanted> {
    let mut slots = Vec::new();
    let is_modulation = spec.name() == "modulation";
    for (port, input) in spec.inputs().into_iter().enumerate() {
        if input.audio || !input.used || only.is_some_and(|only| only != input.name) {
            continue;
        }
        let (lowest, highest) = if is_modulation {
            modulation_range(document, id).unwrap_or_else(|| input.automation_range())
        } else {
            input.automation_range()
        };
        let mut slot = Slot {
            module: id,
            part: Part::Rest(input.name.to_string()),
            name: named(input.name),
            lowest,
            highest,
            // An input that is a choice, as a minimixer's auto gain, shows its options from 0.
            text: if input.options.is_empty() {
                Text::Number { unit: input.unit }
            } else {
                Text::Choice(input.options)
            },
            port: Some(port),
            default: 0.0,
            // A modulation's minimum and maximum move by the input's units in straight lines.
            lane: if is_modulation { None } else { input.lane },
        };
        slot.default = slot.along(input.rest);
        let value = slot.along(document.rest_set(id.port(port)).unwrap_or(input.rest));
        slots.push(Wanted { module: id, part: slot.part.clone(), slot, value });
    }
    for setting in spec.settings() {
        if only.is_some_and(|only| only != setting.name) {
            continue;
        }
        let (lowest, highest, text, value) = match setting.value {
            SettingValue::Number { value, unit } => {
                let (lowest, highest) = match unit {
                    "Hz" => (0.0, 20_000.0),
                    "seconds" => (0.0, 10.0),
                    "semitones" => (-48.0, 48.0),
                    _ => (0.0, 2.0),
                };
                (lowest, highest, Text::Number { unit }, value as f32)
            }
            SettingValue::Whole { value, least, most } => (least as f32, most as f32, Text::Whole, value as f32),
            SettingValue::Choice { chosen, options } => {
                (0.0, options.len().saturating_sub(1) as f32, Text::Choice(options), chosen as f32)
            }
            SettingValue::Switch(on) => (0.0, 1.0, Text::Switch, if on { 1.0 } else { 0.0 }),
            SettingValue::Key { value } => (0.0, 127.0, Text::Key, f32::from(value)),
            SettingValue::Table { ref name } if folders.wavetable_folder.is_some() => {
                let files = Arc::clone(&folders.wavetables);
                let chosen =
                    files.iter().position(|file| stem(file).eq_ignore_ascii_case(name)).map_or(0.0, |k| (k + 1) as f32);
                let text = Text::Files { kind: FileKind::Wavetable, files: Arc::clone(&files), current: name.clone() };
                (0.0, files.len() as f32, text, chosen)
            }
            SettingValue::Sample { ref name, .. } if folders.sample_folder.is_some() => {
                let files = Arc::clone(&folders.samples);
                let chosen = files
                    .iter()
                    .position(|file| file.eq_ignore_ascii_case(name) || stem(file).eq_ignore_ascii_case(name))
                    .map_or(0.0, |k| (k + 1) as f32);
                let text = Text::Files { kind: FileKind::Sample, files: Arc::clone(&files), current: name.clone() };
                (0.0, files.len() as f32, text, chosen)
            }
            _ => continue,
        };
        let slot = Slot {
            module: id,
            part: Part::Setting(setting.name.to_string()),
            name: named(setting.name),
            lowest,
            highest,
            text,
            port: None,
            default: 0.0,
            lane: None,
        };
        let value = slot.along(value);
        slots.push(Wanted { module: id, part: slot.part.clone(), slot, value });
    }
    slots
}

/// The slot of a flow's control that takes a number or a choice from outside, named "<flow>
/// <label>", or none for any other module.
fn control_slot(document: &Document, flow: ModuleId, control: ModuleId) -> Option<Wanted> {
    use calmsynth_engine::modules::ControlType;
    let face = calmsynth_engine::flows::interface(document, flow).into_iter().find(|face| face.control == control)?;
    if !matches!(face.kind, ControlType::Number | ControlType::Choice) {
        return None;
    }
    let spec = document.module(control)?;
    let input = spec.inputs().into_iter().next()?;
    let (lowest, highest) = input.automation_range();
    let text = match face.kind {
        ControlType::Choice => {
            let options = spec.settings().into_iter().find_map(|setting| match setting.value {
                SettingValue::Text { text } if setting.name == "options" => Some(text),
                _ => None,
            });
            let names = calmsynth_engine::modules::Control::choice("", &options.unwrap_or_default()).option_names();
            Text::Options(calmsynth_engine::lasting_options(names))
        }
        _ => Text::Number { unit: input.unit },
    };
    let mut slot = Slot {
        module: control,
        part: Part::Rest(input.name.to_string()),
        name: format!("{} {}", document.name(flow)?, face.label),
        lowest,
        highest,
        text,
        port: Some(0),
        default: 0.0,
        lane: input.lane,
    };
    slot.default = slot.along(input.rest);
    let value = slot.along(document.rest_set(control.port(0)).unwrap_or(input.rest));
    Some(Wanted { module: control, part: slot.part.clone(), slot, value })
}

/// The slots of what an exposed control of a flow that no flow holds shows: the part it names,
/// "<flow> <label>", or every part of the whole module, "<flow> <label> <part>".
fn exposed_slots(document: &Document, folders: &Folders, flow: ModuleId, control: ModuleId) -> Vec<Wanted> {
    let Some((target, part)) = calmsynth_engine::flows::exposed(document, flow, control) else {
        return Vec::new();
    };
    let Some(face) =
        calmsynth_engine::flows::interface(document, flow).into_iter().find(|face| face.control == control)
    else {
        return Vec::new();
    };
    let (Some(flow_name), Some(spec)) = (document.name(flow), document.module(target)) else {
        return Vec::new();
    };
    // A wavetable control's slot is its own choice of table, which puts the table into its
    // oscillator.
    if face.kind == calmsynth_engine::modules::ControlType::Wavetable {
        let Some(own) = document.module(control) else {
            return Vec::new();
        };
        return module_slots(
            document,
            folders,
            control,
            own,
            &|_| format!("{flow_name} {}", face.label),
            Some("chosen"),
        );
    }
    if part.is_empty() {
        module_slots(document, folders, target, spec, &|each| format!("{flow_name} {} {each}", face.label), None)
    } else {
        module_slots(document, folders, target, spec, &|_| format!("{flow_name} {}", face.label), Some(&part))
    }
}

/// The automation range of what a modulation module moves: its output's connection's input's,
/// so that its minimum and maximum are in that input's units and reach.
fn modulation_range(document: &Document, modulation: ModuleId) -> Option<(f32, f32)> {
    let (_, connection) = document.connections().find(|(_, connection)| connection.from.module == modulation)?;
    let spec = document.module(connection.to.module)?;
    let input = spec.inputs().into_iter().nth(connection.to.port)?;
    Some(input.automation_range())
}

#[cfg(test)]
mod tests {
    use super::*;
    use calmsynth_engine::modules::{Gain, Ladder, Macro, Oscillator};
    use calmsynth_engine::settings::SettingChange;

    fn patch() -> (Document, ModuleId, ModuleId) {
        let mut document = Document::new();
        let saw = document.add(Oscillator::hertz(440.0));
        let ladder = document.add(Ladder::low_pass(1000.0));
        let output = document.output();
        document.connect(saw.port(0), ladder.port(0)).unwrap();
        document.connect(ladder.port(0), output.port(0)).unwrap();
        (document, saw, ladder)
    }

    fn named<'a>(table: &'a Table, name: &str) -> (usize, &'a Slot) {
        table
            .slots
            .iter()
            .enumerate()
            .find_map(|(slot, entry)| entry.as_ref().filter(|e| e.name == name).map(|e| (slot, e)))
            .unwrap_or_else(|| panic!("no slot called {name}"))
    }

    #[test]
    fn an_input_that_is_a_choice_shows_its_options() {
        let (document, _, _) = patch();
        let params = Params::default();
        assert!(params.reconcile(&document));
        let table = params.table.lock().unwrap();
        let auto_gain = table
            .slots
            .iter()
            .flatten()
            .find(|slot| slot.name.ends_with("minimixer auto gain"))
            .expect("the ladder's minimixer's auto gain");
        assert_eq!((auto_gain.lowest, auto_gain.highest), (0.0, 2.0));
        assert_eq!(auto_gain.text(auto_gain.along(2.0)), "static");
        assert_eq!(auto_gain.from_text("measured"), Some(auto_gain.along(1.0)));
    }

    #[test]
    fn a_flow_s_controls_take_slots_named_for_the_flow_and_nothing_within_it_does() {
        use calmsynth_engine::modules::{Control, Flow};
        let (mut document, saw, ladder) = patch();
        let flow = document.add(Flow::default());
        document.rename(flow, "Mini").unwrap();
        let cutoff = document.add(Control::number("filter cutoff", 0.0, 10.0, ""));
        let shape = document.add(Control::choice("shape", "triangle, saw, square"));
        for module in [saw, ladder, cutoff, shape] {
            document.set_flow(module, Some(flow)).unwrap();
        }
        document.set_rest(shape.port(0), 2.0).unwrap();
        let params = Params::default();
        assert!(params.reconcile(&document));
        let table = params.table.lock().unwrap();
        let names: Vec<&str> = table.slots.iter().flatten().map(|slot| slot.name.as_str()).collect();
        assert_eq!(names.len(), 2, "{names:?}");
        let (_, number) = named(&table, "Mini filter cutoff");
        assert_eq!((number.lowest, number.highest), (0.0, 10.0));
        let (_, choice) = named(&table, "Mini shape");
        assert_eq!(choice.text(choice.along(2.0)), "saw");
        assert_eq!(choice.from_text("square"), Some(choice.along(3.0)));
    }

    #[test]
    fn an_exposed_part_takes_the_slot_of_the_part_and_a_whole_module_one_for_each() {
        use calmsynth_engine::modules::{Control, ControlType, Flow};
        use calmsynth_engine::settings::SettingChange;
        let (mut document, saw, ladder) = patch();
        let flow = document.add(Flow::default());
        document.rename(flow, "Mini").unwrap();
        for module in [saw, ladder] {
            document.set_flow(module, Some(flow)).unwrap();
        }
        let expose = |document: &mut Document, label: &str, part: &str| {
            let control = document.add(Control { kind: ControlType::Exposed, ..Control::default() });
            document.set_flow(control, Some(flow)).unwrap();
            for (setting, text) in [("label", label), ("exposes", "ladder1"), ("part", part)] {
                let spec =
                    document.spec(control).unwrap().with_setting(setting, &SettingChange::Text(text.into())).unwrap();
                document.replace(control, spec).unwrap();
            }
        };
        expose(&mut document, "tone", "cutoff");
        expose(&mut document, "filter", "");
        let params = Params::default();
        assert!(params.reconcile(&document));
        let table = params.table.lock().unwrap();
        let (_, tone) = named(&table, "Mini tone");
        assert_eq!((tone.module, tone.part.clone()), (ladder, Part::Rest("cutoff".into())));
        named(&table, "Mini filter Q");
        named(&table, "Mini filter response");
    }

    /// An Airwindows effect of the library is automated along the plugin's own knob (Rory, 10
    /// November 2026), so a lane draws as the plugin's does and one drawn while the parameter was
    /// the knob means what it did: Distortion's mode is floor(knob * 4.999), Drive from 0.2 to
    /// 0.4 and not where a straight line over five options would put it, and its input is the
    /// knob's -12 to 12 dB.
    #[test]
    fn a_library_effect_is_automated_along_the_plugin_s_knob() {
        let mut document = Document::new();
        let kind = calmsynth_engine::kinds::by_key("Distortion (Airwindows)").unwrap();
        let distortion = document.add_named((kind.make)(), "dist".into());
        let params = Params::default();
        assert!(params.reconcile(&document));
        let table = params.table.lock().unwrap();
        let (slot, mode) = named(&table, "dist mode");
        assert!(mode.lane.is_some());
        assert_eq!(mode.text(0.15), "Density");
        assert_eq!(mode.text(0.3), "Drive");
        assert_eq!(mode.text(0.95), "Dyno");
        assert!((0.2..0.4).contains(&mode.from_text("Drive").unwrap()));
        let port = mode.port.unwrap();
        assert_eq!(params.rest_target(slot, 0.3), Some((distortion.port(port), 1.0)));
        let (slot, input) = named(&table, "dist input");
        assert_eq!(input.text(0.75), "6 dB");
        assert!((input.along(6.0) - 0.75).abs() < 1e-5);
        let (_, at) = params.rest_target(slot, 0.25).unwrap();
        assert!((at + 6.0).abs() < 1e-4);
    }

    #[test]
    fn no_macro_id_is_a_slot_id() {
        for index in 0..MACROS {
            assert!(slot_of_id(crate::macro_id(index)).is_none(), "macro {index}");
        }
        assert_eq!(slot_of_id(slot_id(0)), Some(0));
        assert_eq!(slot_of_id(slot_id(POOL - 1)), Some(POOL - 1));
        assert_eq!(slot_of_id(slot_id(POOL)), None);
    }

    #[test]
    fn every_rest_and_setting_takes_a_slot_named_after_its_module() {
        let (document, _, ladder) = patch();
        let params = Params::default();
        assert!(params.reconcile(&document));
        let table = params.table.lock().unwrap();
        let (slot, cutoff) = named(&table, "ladder1 cutoff");
        assert_eq!(cutoff.part, Part::Rest("cutoff".into()));
        assert_eq!((cutoff.lowest, cutoff.highest), (0.0, 20_000.0));
        assert_eq!(cutoff.text(params.value(slot)), "1000 Hz");
        assert_eq!(params.rest_target(slot, 0.5), Some((ladder.port(cutoff.port.unwrap()), 10_000.0)));
        let (slot, response) = named(&table, "ladder1 response");
        assert!(matches!(response.text, Text::Choice(_)));
        assert_eq!(response.text(params.value(slot)), "low pass 24 dB");
        assert_eq!(response.from_text("band pass"), Some(response.along(2.0)));
        assert!(params.rest_target(slot, 0.5).is_none());
        // The output's gain, and an input for sound, take none.
        assert!(!table.slots.iter().flatten().any(|slot| slot.name == "ladder1 audio"));
        assert!(!params.info_changed.swap(false, Ordering::Relaxed) == false);
    }

    #[test]
    fn a_gone_module_frees_its_slots_and_they_are_not_taken_again_until_the_pool_goes_round() {
        let (mut document, _, ladder) = patch();
        let params = Params::default();
        params.reconcile(&document);
        let slots_before: Vec<usize> = {
            let table = params.table.lock().unwrap();
            table
                .slots
                .iter()
                .enumerate()
                .filter(|(_, e)| e.as_ref().is_some_and(|e| e.module == ladder))
                .map(|(s, _)| s)
                .collect()
        };
        assert!(!slots_before.is_empty());
        document.remove(ladder).unwrap();
        assert!(params.reconcile(&document));
        assert!(!params.reconcile(&document), "nothing changed the second time");
        let gain = document.add(Gain { amplitude: 0.5 });
        params.reconcile(&document);
        let table = params.table.lock().unwrap();
        let (slot, _) = named(&table, "gain1 amplitude");
        assert!(!slots_before.contains(&slot), "the freed slots are passed over");
        assert!(table.slots.iter().flatten().all(|e| e.module != ladder));
        let _ = gain;
    }

    #[test]
    fn a_renamed_module_renames_its_slots() {
        let (mut document, _, ladder) = patch();
        let params = Params::default();
        params.reconcile(&document);
        params.info_changed.store(false, Ordering::Relaxed);
        document.rename(ladder, "bass filter").unwrap();
        assert!(params.reconcile(&document));
        assert!(params.info_changed.load(Ordering::Relaxed));
        let table = params.table.lock().unwrap();
        named(&table, "bass filter cutoff");
    }

    #[test]
    fn a_macro_is_named_after_the_module_that_reads_it() {
        let (mut document, _, _) = patch();
        let params = Params::default();
        params.reconcile(&document);
        assert!(params.table.lock().unwrap().macro_names.iter().all(Option::is_none));
        let timbre = document.add(Macro::new(4));
        document.rename(timbre, "Timbre").unwrap();
        assert!(params.reconcile(&document));
        assert_eq!(params.table.lock().unwrap().macro_names[4].as_deref(), Some("Timbre"));
    }

    #[test]
    fn a_macro_whose_range_changes_goes_to_where_the_patch_is_as_designed_and_the_host_is_told() {
        let (mut document, _, _) = patch();
        let params = Params::default();
        let timbre = document.add(Macro::new(4));
        params.reconcile(&document);
        params.set_macro(4, 0.8);
        assert!(!params.take_macro_to_tell(4));
        // To -1 to 1: its middle, which the host shows as 0, and rests at by default.
        let range = |document: &mut Document, chosen| {
            let spec = document.spec(timbre).unwrap();
            let changed =
                spec.with_setting("range", &calmsynth_engine::settings::SettingChange::Choice(chosen)).unwrap();
            document.replace(timbre, changed).unwrap();
        };
        range(&mut document, 1);
        params.values_changed.store(false, Ordering::Relaxed);
        assert!(params.reconcile(&document));
        assert_eq!(params.macro_value(4), 0.5);
        assert!(params.take_macro_to_tell(4), "the audio thread tells the host");
        assert!(!params.take_macro_to_tell(4), "once");
        assert!(params.values_changed.load(Ordering::Relaxed));
        assert!(params.table.lock().unwrap().macro_bipolar[4]);
        assert_eq!(params.macro_heard(4, 0.25), -0.5);
        // Unchanged, it stays where the host puts it.
        params.set_macro(4, 0.9);
        params.reconcile(&document);
        assert_eq!(params.macro_value(4), 0.9);
        // Back to 0 to 1: at 0.
        range(&mut document, 0);
        params.reconcile(&document);
        assert_eq!(params.macro_value(4), 0.0);
        assert!(params.take_macro_to_tell(4));
    }

    #[test]
    fn a_state_restored_keeps_its_macros_whatever_their_ranges() {
        let (mut document, _, _) = patch();
        let timbre = document.add(Macro { index: 4, bipolar: true });
        document.rename(timbre, "Timbre").unwrap();
        // As a host's state loads: the macros first, then the patch and its slots.
        let params = Params::default();
        params.set_macro(4, 0.3);
        params.restore(&[], &document);
        params.reconcile(&document);
        assert_eq!(params.macro_value(4), 0.3);
        assert!(!params.take_macro_to_tell(4));
    }

    #[test]
    fn slots_are_saved_by_name_and_found_again() {
        let (mut document, _, ladder) = patch();
        let params = Params::default();
        params.reconcile(&document);
        document.rename(ladder, "bass filter").unwrap();
        params.reconcile(&document);
        let cutoff_slot = named(&params.table.lock().unwrap(), "bass filter cutoff").0;
        let saved = params.saved(&document);
        assert!(saved.iter().any(|s| s.slot as usize == cutoff_slot
            && s.module == "bass filter"
            && s.rest.as_deref() == Some("cutoff")));
        // Loaded afresh, the modules have other numbers, and the slots find them by name.
        let text = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&document, None));
        let mut loaded = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&text).unwrap()).unwrap();
        let again = Params::default();
        again.restore(&saved, &loaded);
        again.reconcile(&loaded);
        let table = again.table.lock().unwrap();
        assert_eq!(named(&table, "bass filter cutoff").0, cutoff_slot);
        drop(table);
        let _ = &mut loaded;
    }

    #[test]
    fn a_setting_slot_makes_the_change_the_host_asks_for() {
        let (document, _, ladder) = patch();
        let params = Params::default();
        params.reconcile(&document);
        let slot = named(&params.table.lock().unwrap(), "ladder1 response").0;
        // Six responses, from 0 to 1 in fifths: 0.4 is the third.
        let change = params.host_change(slot, 2.0 / 5.0).unwrap();
        assert_eq!(
            change,
            HostChange::Setting {
                module: ladder,
                name: "response".into(),
                change: protocol::SettingChange::Choice { chosen: 2 }
            }
        );
        let _: SettingChange = SettingChange::Choice(2);
    }

    #[test]
    fn a_wavetable_folder_gives_each_table_a_slot_over_its_files() {
        use calmsynth_engine::modules::WavetableOscillator;
        let folder = std::env::temp_dir().join(format!("calmsynth-tables-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for name in ["Zebra.wav", "basic.WT", "notes.txt", "alpha.wav"] {
            std::fs::write(folder.join(name), b"").unwrap();
        }
        let mut document = Document::new();
        let table = document.add(WavetableOscillator::ratio(calmsynth_engine::kinds::default_table(), 1.0));
        let params = Params::default();
        params.reconcile(&document);
        assert!(params.table.lock().unwrap().slots.iter().flatten().all(|s| s.part != Part::Setting("table".into())));
        params.set_folders(Some(folder.to_str().unwrap()), None);
        assert!(params.reconcile(&document));
        let (slot, entry) = {
            let table = params.table.lock().unwrap();
            let (slot, entry) = named(&table, "WT1 table");
            (slot, entry.clone())
        };
        let Text::Files { files, .. } = &entry.text else { panic!("a file slot") };
        assert_eq!(files.as_slice(), ["alpha.wav", "basic.WT", "Zebra.wav"]);
        assert_eq!((entry.lowest, entry.highest), (0.0, 3.0));
        // The table is not one of the files, so the slot is at 0 and says the table's name.
        assert_eq!(params.value(slot), 0.0);
        assert_eq!(entry.text(0.0), "wavetable");
        assert_eq!(entry.text(1.0), "Zebra.wav");
        assert_eq!(entry.from_text("basic"), Some(entry.along(2.0)));
        let change = params.host_change(slot, 2.0 / 3.0).unwrap();
        assert_eq!(
            change,
            HostChange::Command(protocol::Command::LoadWavetable {
                module: table.number(),
                path: folder.join("basic.WT").to_string_lossy().into_owned()
            })
        );
        assert_eq!(params.host_change(slot, 0.0), None, "0 keeps what the module has");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_modulation_takes_the_range_of_what_it_moves() {
        let (mut document, saw, ladder) = patch();
        let lfo = document.add(Oscillator::hertz(2.0));
        let cutoff = ladder.port(1);
        document.modulate(lfo.port(0), cutoff, 200.0, 4000.0).unwrap();
        let params = Params::default();
        params.reconcile(&document);
        let table = params.table.lock().unwrap();
        let (_, minimum) = named(&table, "mod1 minimum");
        assert_eq!((minimum.lowest, minimum.highest), (0.0, 20_000.0));
        let _ = saw;
    }

    #[test]
    fn the_host_lists_named_macros_first_then_the_slots_then_the_rest() {
        let (mut document, _, _) = patch();
        let params = Params::default();
        params.reconcile(&document);
        assert!(!params.restart_wanted.load(Ordering::Relaxed));
        {
            let table = params.table.lock().unwrap();
            assert_eq!(table.order[0], Entry::Slot(0));
            assert_eq!(table.order[POOL], Entry::Macro(0));
            assert_eq!(table.order.len(), POOL + MACROS);
        }
        let timbre = document.add(Macro::new(4));
        document.rename(timbre, "Timbre").unwrap();
        params.reconcile(&document);
        assert!(params.restart_wanted.load(Ordering::Relaxed), "a macro named asks for a restart");
        // Renamed, it keeps its place.
        params.restart_wanted.store(false, Ordering::Relaxed);
        document.rename(timbre, "Tone").unwrap();
        params.reconcile(&document);
        assert!(!params.restart_wanted.load(Ordering::Relaxed));
        assert!(params.reorder(None));
        assert!(!params.reorder(None), "the same order the second time");
        let table = params.table.lock().unwrap();
        assert_eq!(table.order[0], Entry::Macro(4));
        assert_eq!(table.order[1], Entry::Slot(0));
        assert_eq!(table.order[POOL + 1], Entry::Macro(0));
        assert_eq!(table.order.iter().filter(|e| matches!(e, Entry::Macro(4))).count(), 1);
        drop(table);
        // The same order from the patch as it is saved, before it is loaded.
        let saved = calmsynth_patchfile::save(&document, None);
        let named = Params::named_in(&saved);
        assert!(named[4] && !named[3]);
        assert_eq!(ordered(&named), params.table.lock().unwrap().order);
    }

    #[test]
    fn numbers_are_shown_with_as_many_decimals_as_their_size_wants() {
        assert_eq!(number_text(1000.0, "Hz"), "1000 Hz");
        assert_eq!(number_text(0.005, "seconds"), "0.005 seconds");
        assert_eq!(number_text(0.7071, ""), "0.7071");
        assert_eq!(number_text(-6.0206, "dB"), "-6.02 dB");
        assert_eq!(number_text(12.5, "milliseconds"), "12.5 milliseconds");
    }
}
