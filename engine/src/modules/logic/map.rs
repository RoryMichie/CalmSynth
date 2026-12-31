//! The map: a signal in, looked up in a table of entries, a value out; a table for steps, where the
//! function is a formula for curves. A pitch in semitones in and entries at a scale's notes, looked
//! up by nearest, is a quantizer; velocity layers and key splits look up by step; a curve of a few
//! points by line; a drum map gives a sampler's start points by key. Its input is taken straight
//! (docs/engine/graph.md); its voicing follows it.
//!
//! Each entry's `in` and `out` are inputs, so a macro or a sequencer can move an entry while the
//! patch plays. Each lookup is a scan of the entries, with no sorting, so they need no order and may
//! be typed in any order and moved freely. The output declares the lowest and highest of the
//! entries' outs as they rest in the patch, so a modulation made from it takes those as its ends.
//! Inserted into a path of sound or before a modulation, it takes the signal up by its in, a new
//! one's two entries at -1 and 1 where that goes below 0 (`ModuleSpec::shapes`,
//! `ModuleSpec::hearing`), as the formula does.
//!
//! Tested in testing/tests/modulators.rs: a scale typed out of order as a quantizer, ties to the
//! first entry, layers by step, points by line, the ends held, one entry alone
//! (`a_map_looks_its_input_up_by_nearest_step_or_line`); entries added and taken at the end
//! (`a_maps_entries_are_a_setting_that_adds_at_the_end`); the declared range following the rests,
//! taken by a modulation, and said in the patch message
//! (`a_maps_range_is_its_entries_outs_as_they_rest_and_a_modulation_takes_it`).
//!
//! Open: splitting and removing entries by place, as the MSEG's points have; with nearest lookup,
//! where order does not matter, adding and taking from the end has been enough.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing, lasting,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// How a map finds its input among its entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lookup {
    /// The entry whose `in` is nearest the input, which needs no order among the entries.
    Nearest,
    /// The entry with the greatest `in` at or below the input, held; below every entry, the
    /// lowest.
    Step,
    /// A straight line between the entries either side of the input; beyond the entries, the
    /// end's `out`.
    Linear,
}

const LOOKUPS: [Lookup; 3] = [Lookup::Nearest, Lookup::Step, Lookup::Linear];

/// A map: entries of an `in` and an `out`, as many as its setting says, adding at the end; in the
/// spirit of the MSEG with its unlimited points, but for discrete values. A new one has two, 0 to 0
/// and 1 to 1, looked up by nearest. The output declares the lowest and highest of the entries'
/// outs as they rest in the patch ([`ModuleSpec::output_range`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    /// Each entry's `in` and `out`, where they rest.
    pub entries: Vec<(f32, f32)>,
    pub lookup: Lookup,
}

/// The most entries a map takes: a guard against a slip of the keyboard, as the splitter's is.
pub const MOST_ENTRIES: usize = 1024;

impl Map {
    pub const IN: usize = 0;

    /// The input of entry `entry`'s `in`, from 0.
    pub const fn entry_in(entry: usize) -> usize {
        1 + 2 * entry
    }

    /// The input of entry `entry`'s `out`, from 0.
    pub const fn entry_out(entry: usize) -> usize {
        2 + 2 * entry
    }

    /// Two entries, 0 to 0 and 1 to 1, looked up by nearest.
    pub fn new() -> Self {
        Self { entries: vec![(0.0, 0.0), (1.0, 1.0)], lookup: Lookup::Nearest }
    }

    /// The same, with these entries and this lookup.
    pub fn of(entries: Vec<(f32, f32)>, lookup: Lookup) -> Self {
        let mut map = Self { entries, lookup };
        if map.entries.is_empty() {
            map.entries.push((0.0, 0.0));
        }
        map.entries.truncate(MOST_ENTRIES);
        map
    }

    fn category(entry: usize) -> &'static str {
        lasting(&format!("entry {}", entry + 1))
    }

    /// The lowest and highest of some outs; 0 to 0 of none.
    fn reach(outs: impl Iterator<Item = f32>) -> (f32, f32) {
        let mut lowest = f32::INFINITY;
        let mut highest = f32::NEG_INFINITY;
        for out in outs {
            lowest = lowest.min(out);
            highest = highest.max(out);
        }
        if lowest > highest { (0.0, 0.0) } else { (lowest, highest) }
    }

    fn part_name(entry: usize, part: &str) -> &'static str {
        lasting(&format!("entry {} {part}", entry + 1))
    }
}

impl Default for Map {
    fn default() -> Self {
        Self::new()
    }
}

struct MapVoice {
    lookup: Lookup,
    /// The entries as they are heard, gathered for the lookup: one in and out for each.
    now: Box<[(f32, f32)]>,
}

impl ModuleSpec for Map {
    fn name(&self) -> &'static str {
        "lookup table"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "entries",
                value: SettingValue::Whole { value: self.entries.len() as i64, least: 1, most: MOST_ENTRIES as i64 },
            },
            Setting {
                category: "",
                name: "lookup",
                value: SettingValue::Choice {
                    chosen: LOOKUPS.iter().position(|&l| l == self.lookup).unwrap_or(0),
                    options: options::LOOKUPS,
                },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "entries" => {
                let count = change.whole(1, MOST_ENTRIES as i64)? as usize;
                // An entry that is new is one past the last, in and out; one that goes is
                // forgotten.
                changed.entries.truncate(count);
                while changed.entries.len() < count {
                    let (last_in, last_out) = changed.entries.last().copied().unwrap_or((-1.0, -1.0));
                    changed.entries.push((last_in + 1.0, last_out + 1.0));
                }
            }
            "lookup" => changed.lookup = LOOKUPS[change.choice(options::LOOKUPS)?],
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let mut inputs = vec![Input::straight("in", 0.0)];
        for (k, &(entry_in, entry_out)) in self.entries.iter().enumerate() {
            let category = Self::category(k);
            let part = |part: &str, rest: f32| {
                Input::parameter(Self::part_name(k, part), rest, Combines::Adds)
                    .range(-1.0, 1.0)
                    .depth(0.0, 1.0)
                    .nudged_by(0.1)
                    .in_category(category)
            };
            inputs.push(part("in", entry_in));
            inputs.push(part("out", entry_out));
        }
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        let (lowest, highest) = Self::reach(self.entries.iter().map(|&(_, out)| out));
        vec![Output::stereo("out", lowest, highest).sound()]
    }

    /// The lowest and highest of the entries' outs as they rest in the patch, which is what a
    /// modulation made from the map takes as its ends.
    fn output_range(&self, _: usize, rests: &[f32]) -> (f32, f32) {
        let outs = (0..self.entries.len()).filter_map(|k| rests.get(Self::entry_out(k)).copied());
        if rests.len() < Self::entry_out(self.entries.len() - 1) + 1 {
            return Self::reach(self.entries.iter().map(|&(_, out)| out));
        }
        Self::reach(outs)
    }

    /// Put into a path of sound or before a modulation, the in is what takes the signal up.
    fn shapes(&self) -> Option<usize> {
        Some(Self::IN)
    }

    /// A new one's entries, 0 and 1, are -1 and 1 before anything that goes below 0; entries
    /// already someone's are left.
    fn hearing(&self, lowest: f32, _: f32) -> Option<Arc<dyn ModuleSpec>> {
        (lowest < 0.0 && self.entries == Self::new().entries)
            .then(|| Arc::new(Self { entries: vec![(-1.0, -1.0), (1.0, 1.0)], ..self.clone() }) as Arc<dyn ModuleSpec>)
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<MapVoice>::memory(voices) + voices * self.entries.len() * size_of::<(f32, f32)>()
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || MapVoice {
            lookup: self.lookup,
            now: vec![(0.0, 0.0); self.entries.len()].into_boxed_slice(),
        })
    }
}

impl MapVoice {
    /// The entry for `x` among `entries`, by the lookup: a scan of the entries, which needs no
    /// order among them. Ties go to the first entry.
    #[inline]
    fn look_up(lookup: Lookup, entries: &[(f32, f32)], x: f32) -> f32 {
        let entry_in = |k: usize| entries[k].0;
        let entry_out = |k: usize| entries[k].1;
        match lookup {
            Lookup::Nearest => {
                let mut best = 0;
                let mut nearest = f32::INFINITY;
                for k in 0..entries.len() {
                    let distance = (entry_in(k) - x).abs();
                    if distance < nearest {
                        nearest = distance;
                        best = k;
                    }
                }
                entry_out(best)
            }
            Lookup::Step | Lookup::Linear => {
                // The greatest in at or below x, and the least above it; with none below, the
                // least of all, and with none above, the greatest of all.
                let (mut below, mut above) = (None, None);
                let (mut lowest, mut highest) = (0, 0);
                for k in 0..entries.len() {
                    let here = entry_in(k);
                    if here < entry_in(lowest) {
                        lowest = k;
                    }
                    if here > entry_in(highest) {
                        highest = k;
                    }
                    if here <= x && below.is_none_or(|b| here > entry_in(b)) {
                        below = Some(k);
                    }
                    if here > x && above.is_none_or(|a| here < entry_in(a)) {
                        above = Some(k);
                    }
                }
                match (lookup, below, above) {
                    (_, None, _) => entry_out(lowest),
                    (Lookup::Step, Some(b), _) | (_, Some(b), None) => entry_out(b),
                    (_, Some(b), Some(a)) => {
                        let (from, to) = (entry_in(b), entry_in(a));
                        let share = if to > from { (x - from) / (to - from) } else { 0.0 };
                        entry_out(b) + (entry_out(a) - entry_out(b)) * share
                    }
                }
            }
        }
    }
}

impl Voice for MapVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let x = inputs.stereo(Map::IN);
        let [left, right] = outputs.stereo(0);
        let lookup = self.lookup;
        // The entries gathered once a span where none moves within it, which is nearly always,
        // and once a sample where one does: reading each of them through the layout for every
        // sample, several times over in the scan, was most of what the map cost, 51 ns a sample a
        // voice for 16 still entries, about 11 points of the piano patch's load
        // (docs/engine/performance.md, section 8). An in that stands for the span, as a key does,
        // is looked up once.
        let standing =
            (0..self.now.len()).all(|k| match (inputs.steady(Map::entry_in(k)), inputs.steady(Map::entry_out(k))) {
                (Some(entry_in), Some(entry_out)) => {
                    self.now[k] = (entry_in, entry_out);
                    true
                }
                _ => false,
            });
        let alike = crate::modules::same(x[0], x[1]);
        for (channel, made) in [left, right].into_iter().enumerate().take(if alike { 1 } else { 2 }) {
            let x = x[channel];
            if standing {
                match crate::module::steady(x) {
                    Some(x) => made.fill(Self::look_up(lookup, &self.now, x)),
                    None => {
                        for (sample, &x) in made.iter_mut().zip(x) {
                            *sample = Self::look_up(lookup, &self.now, x);
                        }
                    }
                }
            } else {
                for (at, sample) in made.iter_mut().enumerate() {
                    for (k, now) in self.now.iter_mut().enumerate() {
                        *now = (inputs.mono(Map::entry_in(k))[at], inputs.mono(Map::entry_out(k))[at]);
                    }
                    *sample = Self::look_up(lookup, &self.now, x[at]);
                }
            }
        }
        if alike {
            let [left, right] = outputs.stereo(0);
            right.copy_from_slice(left);
        }
    }
}
