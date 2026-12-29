//! The superfilter: many filters in series, each a bell, a shelf, a comb, or a vowel, set at
//! every one of its snapshots by a frequency, a gain, and a Q, and a morph from 0 to 1 that moves
//! the whole chain through the snapshots in turn (Rory and Claude, 19 October 2026, after an
//! idea of Virtual Riot's: some thirty random bells, with now and then a comb or a vowel, morphed
//! slowly, for a sound that seems to talk). The arithmetic, the sections and the path between
//! snapshots, is dsp/src/superfilter.rs.
//!
//! Its ports are a grid: filter by snapshot, each place three inputs, "filter 3 snapshot 2
//! frequency", in the category of its filter and across, the other way round, in that of its
//! snapshot, so the controller can show the chain by filter or by snapshot. Split point and
//! Remove point act on a filter, or across on a snapshot: a filter split is a copy after it at
//! 0 dB, which changes nothing heard until it is moved, and a snapshot split is a new one
//! halfway along the path to the next. The counts of filters and snapshots are settings, a new
//! filter a bell at 0 dB and a new snapshot a copy of the last; changing the count of snapshots
//! moves every port after the first filter's, and carries their rests and connections with them
//! (`ModuleSpec::with_setting_moving`).
//!
//! With auto gain on, as a new one has it, the chain is kept as loud as the sound it is given,
//! measured as loudness meters weigh it (calmsynth_dsp's `Makeup`), so a morph moves the tone
//! and not the level; the level input trims after it.
//!
//! The snapshots' inputs and the morph are read every [`STEP`] samples, counted by the voice
//! whatever its blocks, and the sections worked out afresh where they have moved: Randomize, a slow morph, and an
//! LFO on it are what it is for, and a chain of sixty-four filters is cheap only so. The two
//! channels share their sections' coefficients unless the morph differs between them.
//!
//! Tested in testing/tests/superfilter.rs: a new chain at 0 dB gives back the sound; the morph at
//! a snapshot is that snapshot's chain; a filter split changes nothing and one removed takes its
//! ports; a snapshot split keeps every snapshot's sound, the count of snapshots carrying the
//! rests; looped, 1 is the first snapshot again. The sections' gains in dsp/src/superfilter.rs.

use std::sync::Arc;

use calmsynth_dsp::line::Line;
use calmsynth_dsp::superfilter::{Heard, LOWEST_COMB, Makeup, Path, Point, Response, Section, Shape};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing, lasting, steady,
};
use crate::settings::{Reshape, Setting, SettingChange, SettingValue, options};

/// The most filters and snapshots the settings take: guards against a slip of the keyboard. A
/// chain of 64 filters by 32 snapshots is 6144 inputs.
pub const MOST_FILTERS: usize = 64;
pub const MOST_SNAPSHOTS: usize = 32;

/// How many samples a section's coefficients are held for while the morph moves.
pub const STEP: usize = 8;

const RESPONSES: [Response; 5] =
    [Response::Bell, Response::LowShelf, Response::HighShelf, Response::Comb, Response::Vowel];

/// The three inputs of each filter at each snapshot.
const PARTS: [&str; 3] = ["frequency", "gain", "Q"];

/// One filter of the chain: what it is, and where it is at each snapshot.
#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    pub response: Response,
    pub snapshots: Vec<Point>,
}

impl Band {
    /// A bell at 1000 Hz, 0 dB, Q 1 at every one of `count` snapshots: nothing heard.
    pub fn flat(count: usize) -> Self {
        Self { response: Response::Bell, snapshots: vec![FLAT; count] }
    }
}

const FLAT: Point = Point { frequency: 1000.0, gain: 0.0, q: 1.0 };

/// The chain, its path through the snapshots, and its morph and level at rest.
#[derive(Clone, Debug, PartialEq)]
pub struct Superfilter {
    /// At least one, each with as many snapshots as the first.
    pub filters: Vec<Band>,
    pub smooth: bool,
    pub looped: bool,
    /// Whether the chain is kept as loud as the sound it is given (calmsynth_dsp's `Makeup`).
    pub auto_gain: bool,
    pub morph: f32,
    /// dB, after the chain.
    pub level: f32,
}

impl Default for Superfilter {
    /// Eight bells at four snapshots, drawn at random once and kept, so a new one is heard
    /// moving: from 80 Hz to 12 kHz in equal ratios, 9 dB either way, Q from 0.7 to 4.
    fn default() -> Self {
        let mut seed = 0x5EED_F11E_u64;
        let mut uniform = move || {
            // splitmix64.
            seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = seed;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            ((z ^ (z >> 31)) >> 11) as f32 / (1u64 << 53) as f32
        };
        let filters = (0..8)
            .map(|_| Band {
                response: Response::Bell,
                snapshots: (0..4)
                    .map(|_| Point {
                        frequency: (80.0 * 150f32.powf(uniform())).round(),
                        gain: (18.0 * uniform() - 9.0).round(),
                        q: (0.7 * (4.0f32 / 0.7).powf(uniform()) * 10.0).round() / 10.0,
                    })
                    .collect(),
            })
            .collect();
        Self { filters, smooth: true, looped: false, auto_gain: true, morph: 0.0, level: 0.0 }
    }
}

impl Superfilter {
    pub const AUDIO: usize = 0;
    pub const MORPH: usize = 1;
    pub const LEVEL: usize = 2;
    pub const FREQUENCY: usize = 0;
    pub const GAIN: usize = 1;
    pub const Q: usize = 2;

    /// A chain of `filters` flat bells at `snapshots` snapshots.
    pub fn flat(filters: usize, snapshots: usize) -> Self {
        Self { filters: vec![Band::flat(snapshots); filters], ..Self::default() }
    }

    pub fn snapshots(&self) -> usize {
        self.filters.first().map_or(1, |band| band.snapshots.len())
    }

    /// The input `part`, of [`Superfilter::FREQUENCY`] to [`Superfilter::Q`], of filter `k` at
    /// snapshot `s`, both from 0.
    pub fn input(&self, k: usize, s: usize, part: usize) -> usize {
        Self::place(k, s, part, self.snapshots())
    }

    const fn place(k: usize, s: usize, part: usize, snapshots: usize) -> usize {
        3 + PARTS.len() * (k * snapshots + s) + part
    }

    fn filter_name(k: usize) -> &'static str {
        lasting(&format!("filter {}", k + 1))
    }

    fn snapshot_name(s: usize) -> &'static str {
        lasting(&format!("snapshot {}", s + 1))
    }

    /// Which filter, from 0, a name such as "filter 3 type" is of, and the rest of it.
    fn filter_setting(name: &str) -> Option<(usize, &str)> {
        let rest = name.strip_prefix("filter ")?;
        let (number, part) = rest.split_once(' ')?;
        Some((number.parse::<usize>().ok()?.checked_sub(1)?, part))
    }

    /// The same chain, every point and its morph and level where `rests` has them.
    fn at(&self, rests: &[f32]) -> Self {
        let mut chain = self.clone();
        let count = self.snapshots();
        let rest = |port: usize, was: f32| rests.get(port).copied().unwrap_or(was);
        chain.morph = rest(Self::MORPH, self.morph);
        chain.level = rest(Self::LEVEL, self.level);
        for (k, band) in chain.filters.iter_mut().enumerate() {
            for (s, point) in band.snapshots.iter_mut().enumerate() {
                point.frequency = rest(Self::place(k, s, Self::FREQUENCY, count), point.frequency);
                point.gain = rest(Self::place(k, s, Self::GAIN, count), point.gain);
                point.q = rest(Self::place(k, s, Self::Q, count), point.q);
            }
        }
        chain
    }

    /// Where each of this chain's inputs is among those of a chain of `filters` by `snapshots`,
    /// filter k now `filter(k)` and snapshot s `snapshot(s)` there, or gone.
    fn moved(
        &self,
        filters: impl Fn(usize) -> Option<usize>,
        snapshot: impl Fn(usize) -> Option<usize>,
        snapshots: usize,
    ) -> Vec<Option<usize>> {
        let mut moved = vec![Some(Self::AUDIO), Some(Self::MORPH), Some(Self::LEVEL)];
        for k in 0..self.filters.len() {
            for s in 0..self.snapshots() {
                for part in 0..PARTS.len() {
                    moved.push(filters(k).zip(snapshot(s)).map(|(k, s)| Self::place(k, s, part, snapshots)));
                }
            }
        }
        moved
    }

    /// The point halfway along the path from snapshot `s` of `band` to the next, or the last
    /// again where there is no next.
    fn halfway(&self, band: &Band, s: usize) -> Point {
        let count = band.snapshots.len();
        if !self.looped && s + 1 >= count {
            return band.snapshots[s];
        }
        let path = Path { smooth: self.smooth, looped: self.looped };
        let morph = if self.looped { (s as f32 + 0.5) / count as f32 } else { (s as f32 + 0.5) / (count - 1) as f32 };
        let heard = path.at(morph, count, |j| Heard::of(band.snapshots[j]));
        let point = heard.point();
        // Rounded as a player sets them, so the new snapshot reads plainly.
        Point {
            frequency: point.frequency.round(),
            gain: (point.gain * 10.0).round() / 10.0,
            q: (point.q * 100.0).round() / 100.0,
        }
    }

    /// The same chain with `count` snapshots, a new one a copy of the last.
    fn with_snapshots(&self, count: usize) -> Self {
        let mut chain = self.clone();
        for band in &mut chain.filters {
            let last = *band.snapshots.last().expect("a filter has a snapshot");
            band.snapshots.resize(count, last);
        }
        chain
    }

    /// The comb filters' lines' length, in samples.
    fn comb_samples(config: &EngineConfig) -> usize {
        (config.sample_rate / f64::from(LOWEST_COMB)).ceil() as usize + 2
    }

    fn combs(&self) -> usize {
        self.filters.iter().filter(|band| band.response == Response::Comb).count()
    }
}

impl ModuleSpec for Superfilter {
    fn name(&self) -> &'static str {
        "superfilter"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![
            Setting {
                category: "",
                name: "filters",
                value: SettingValue::Whole { value: self.filters.len() as i64, least: 1, most: MOST_FILTERS as i64 },
            },
            Setting {
                category: "",
                name: "snapshots",
                value: SettingValue::Whole { value: self.snapshots() as i64, least: 1, most: MOST_SNAPSHOTS as i64 },
            },
            Setting { category: "", name: "smooth", value: SettingValue::Switch(self.smooth) },
            Setting { category: "", name: "loop", value: SettingValue::Switch(self.looped) },
            Setting { category: "", name: "auto gain", value: SettingValue::Switch(self.auto_gain) },
        ];
        for (k, band) in self.filters.iter().enumerate() {
            settings.push(Setting {
                category: Self::filter_name(k),
                name: lasting(&format!("filter {} type", k + 1)),
                value: SettingValue::Choice {
                    chosen: RESPONSES.iter().position(|&r| r == band.response).unwrap_or(0),
                    options: options::SUPERFILTER_RESPONSES,
                },
            });
        }
        settings
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "filters" => {
                let count = change.whole(1, MOST_FILTERS as i64)? as usize;
                changed.filters.resize(count, Band::flat(self.snapshots()));
            }
            "snapshots" => {
                changed = self.with_snapshots(change.whole(1, MOST_SNAPSHOTS as i64)? as usize);
            }
            "smooth" => changed.smooth = change.switch()?,
            "loop" => changed.looped = change.switch()?,
            "auto gain" => changed.auto_gain = change.switch()?,
            _ => {
                let (k, part) = Self::filter_setting(name).ok_or(EditError::NoSuchSetting)?;
                let band = changed.filters.get_mut(k).ok_or(EditError::NoSuchSetting)?;
                match part {
                    "type" => band.response = RESPONSES[change.choice(options::SUPERFILTER_RESPONSES)?],
                    _ => return Err(EditError::NoSuchSetting),
                }
            }
        }
        Ok(Arc::new(changed))
    }

    /// A type drawn by Randomize is mostly a bell, as Virtual Riot's chain is: of twenty
    /// draws, fourteen bells, two combs, two vowels, and a shelf of each kind.
    fn drawn_options(&self, setting: &str) -> Option<Vec<usize>> {
        Self::filter_setting(setting).filter(|(_, part)| *part == "type")?;
        let mut drawn = vec![0; 14];
        drawn.extend([1, 2, 3, 3, 4, 4]);
        Some(drawn)
    }

    fn with_setting_moving(
        &self,
        name: &str,
        change: &SettingChange,
        rests: &[f32],
    ) -> Option<Result<(Arc<dyn ModuleSpec>, Vec<Option<usize>>), EditError>> {
        if name != "snapshots" {
            return None;
        }
        Some(change.whole(1, MOST_SNAPSHOTS as i64).map(|count| {
            let count = count as usize;
            let changed = self.at(rests).with_snapshots(count);
            let moved = self.moved(Some, |s| (s < count).then_some(s), count);
            (Arc::new(changed) as Arc<dyn ModuleSpec>, moved)
        }))
    }

    fn reshaped(&self, change: Reshape, rests: &[f32]) -> Result<(Arc<dyn ModuleSpec>, Vec<Option<usize>>), EditError> {
        let mut chain = self.at(rests);
        let (filters, snapshots) = (self.filters.len(), self.snapshots());
        let moved = match change {
            // A filter split: a copy after it, flat at every snapshot, heard as nothing until it
            // is moved.
            Reshape::Split(k) if k < filters && filters < MOST_FILTERS => {
                let mut copy = chain.filters[k].clone();
                for point in &mut copy.snapshots {
                    point.gain = 0.0;
                }
                chain.filters.insert(k + 1, copy);
                self.moved(|j| Some(if j > k { j + 1 } else { j }), Some, snapshots)
            }
            Reshape::Remove(k) if k < filters && filters > 1 => {
                chain.filters.remove(k);
                self.moved(|j| (j != k).then(|| if j > k { j - 1 } else { j }), Some, snapshots)
            }
            // A snapshot split: a new one halfway along the path to the next.
            Reshape::SplitAcross(s) if s < snapshots && snapshots < MOST_SNAPSHOTS => {
                for band in &mut chain.filters {
                    let halfway = self.halfway(band, s);
                    band.snapshots.insert(s + 1, halfway);
                }
                self.moved(Some, |j| Some(if j > s { j + 1 } else { j }), snapshots + 1)
            }
            Reshape::RemoveAcross(s) if s < snapshots && snapshots > 1 => {
                for band in &mut chain.filters {
                    band.snapshots.remove(s);
                }
                self.moved(Some, |j| (j != s).then(|| if j > s { j - 1 } else { j }), snapshots - 1)
            }
            Reshape::Split(k) | Reshape::Remove(k) if k >= filters => return Err(EditError::NoSuchPoint),
            Reshape::SplitAcross(s) | Reshape::RemoveAcross(s) if s >= snapshots => {
                return Err(EditError::NoSuchPoint);
            }
            _ => return Err(EditError::OutOfRange),
        };
        Ok((Arc::new(chain), moved))
    }

    fn own_inputs(&self) -> Vec<Input> {
        // Kept once made (`module::kept`): there are many, each named at run time, and they
        // are asked for at every turn of a patch's loading and planning.
        crate::module::kept(self, Self::make_inputs)
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let (n, places) = (self.filters.len(), self.filters.len() * self.snapshots());
        let lines = 2 * self.combs();
        let each = n * size_of::<BandVoice>()
            + places * size_of::<Kept>()
            + lines * (size_of::<Line>() + Line::storage_len(Self::comb_samples(config)) * size_of::<f32>());
        Each::<SuperfilterVoice>::memory(voices) + voices * each
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let snapshots = self.snapshots();
        let period = (1.0 / config.sample_rate) as f32;
        let combs = self.combs();
        Each::build(numbering.count, || {
            let mut next_line = 0;
            SuperfilterVoice {
                bands: self
                    .filters
                    .iter()
                    .map(|band| {
                        let line = if band.response == Response::Comb {
                            next_line += 2;
                            Some(next_line - 2)
                        } else {
                            None
                        };
                        BandVoice {
                            response: band.response,
                            line,
                            sections: [Section::new(); 2],
                            shapes: [Shape::default(); 2],
                        }
                    })
                    .collect::<Vec<_>>()
                    .into_boxed_slice(),
                kept: vec![Kept::default(); self.filters.len() * snapshots].into_boxed_slice(),
                lines: (0..2 * combs)
                    .map(|_| Line::new(Self::comb_samples(config)))
                    .collect::<Vec<_>>()
                    .into_boxed_slice(),
                snapshots,
                path: Path { smooth: self.smooth, looped: self.looped },
                period,
                morph: [f32::NAN; 2],
                fresh: false,
                until: 0,
                makeup: self.auto_gain.then(|| Makeup::new(period)),
            }
        })
    }
}

/// One filter of a voice: its sections, a channel each, and the shapes they run.
struct BandVoice {
    response: Response,
    /// Its first of two lines, a comb's.
    line: Option<usize>,
    sections: [Section; 2],
    shapes: [Shape; 2],
}

/// A snapshot's inputs as last read, and the point they make in the path's terms.
#[derive(Clone, Copy, Default)]
struct Kept {
    bits: [u32; 3],
    heard: Heard,
}

struct SuperfilterVoice {
    bands: Box<[BandVoice]>,
    /// Filter by snapshot.
    kept: Box<[Kept]>,
    lines: Box<[Line]>,
    snapshots: usize,
    path: Path,
    period: f32,
    /// The morph the shapes were worked out at, a channel each.
    morph: [f32; 2],
    /// Whether the shapes are those of the snapshots as kept.
    fresh: bool,
    /// Samples until the snapshots and the morph are read again.
    until: usize,
    /// With auto gain, what keeps the chain as loud as what comes in.
    makeup: Option<Makeup>,
}

impl SuperfilterVoice {
    /// Every filter's shapes at the morph, a channel each, the second the first's where the
    /// morph is the same.
    fn shape(&mut self, morph: [f32; 2]) {
        let count = self.snapshots;
        for (k, band) in self.bands.iter_mut().enumerate() {
            let kept = &self.kept[k * count..(k + 1) * count];
            let at = |m: f32| {
                let heard = self.path.at(m, count, |s| kept[s].heard);
                Shape::new(band.response, heard.point(), self.period)
            };
            band.shapes[0] = at(morph[0]);
            band.shapes[1] = if morph[1].to_bits() == morph[0].to_bits() { band.shapes[0] } else { at(morph[1]) };
        }
        self.morph = morph;
        self.fresh = true;
    }
}

impl Voice for SuperfilterVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let span = inputs.span();
        let count = self.snapshots;
        let sound = inputs.stereo(Superfilter::AUDIO);
        let morph = inputs.stereo(Superfilter::MORPH);
        let level = inputs.mono(Superfilter::LEVEL);
        let [left, right] = outputs.stereo(0);
        left.copy_from_slice(&sound[0][..span]);
        right.copy_from_slice(&sound[1][..span]);
        let mut at = 0;
        while at < span {
            // Every STEP samples of the voice's own count, whatever the blocks, the snapshots
            // and the morph are read, and the shapes worked out again where they have moved.
            if self.until == 0 {
                for (k, s) in (0..self.bands.len()).flat_map(|k| (0..count).map(move |s| (k, s))) {
                    let read = |part| inputs.mono(Superfilter::place(k, s, part, count))[at];
                    let point = Point {
                        frequency: read(Superfilter::FREQUENCY),
                        gain: read(Superfilter::GAIN),
                        q: read(Superfilter::Q),
                    };
                    let bits = [point.frequency.to_bits(), point.gain.to_bits(), point.q.to_bits()];
                    let kept = &mut self.kept[k * count + s];
                    if kept.bits != bits || !self.fresh {
                        *kept = Kept { bits, heard: Heard::of(point) };
                        self.fresh = false;
                    }
                }
                let now = [morph[0][at], morph[1][at]];
                if !self.fresh
                    || now[0].to_bits() != self.morph[0].to_bits()
                    || now[1].to_bits() != self.morph[1].to_bits()
                {
                    self.shape(now);
                }
                self.until = STEP;
            }
            let end = (at + self.until).min(span);
            for band in self.bands.iter_mut() {
                for (c, out) in [&mut *left, &mut *right].into_iter().enumerate() {
                    let mut line = band.line.map(|first| &mut self.lines[first + c]);
                    let (section, shape) = (&mut band.sections[c], &band.shapes[c]);
                    for y in &mut out[at..end] {
                        *y = section.next(shape, *y, line.as_deref_mut());
                    }
                }
            }
            self.until -= end - at;
            at = end;
        }
        if let Some(makeup) = &mut self.makeup {
            for at in 0..span {
                let gain = makeup.next([sound[0][at], sound[1][at]], [left[at], right[at]]);
                left[at] *= gain;
                right[at] *= gain;
            }
        }
        let gain = |db: f32| libm::powf(10.0, db / 20.0);
        match steady(level) {
            Some(db) if db == 0.0 => {}
            Some(db) => {
                let g = gain(db);
                left.iter_mut().chain(right.iter_mut()).for_each(|y| *y *= g);
            }
            None => {
                for (at, &db) in level.iter().enumerate() {
                    let g = gain(db);
                    left[at] *= g;
                    right[at] *= g;
                }
            }
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        for band in self.bands.iter_mut() {
            band.sections = [Section::new(); 2];
        }
        for line in self.lines.iter_mut() {
            line.clear();
        }
        self.until = 0;
        if let Some(makeup) = &mut self.makeup {
            *makeup = Makeup::new(self.period);
        }
    }
}

impl Superfilter {
    /// The inputs, made: [`ModuleSpec::own_inputs`] keeps them.
    fn make_inputs(&self) -> Vec<Input> {
        let mut inputs = vec![
            Input::audio("audio"),
            Input::stereo_parameter("morph", self.morph, Combines::Adds).range(0.0, 1.0).nudged_by(0.05),
            // Randomize brings it back to 0 dB, where auto gain keeps the chain as loud as
            // what comes in, rather than drawing a trim that would only jump.
            Input::parameter("level", self.level, Combines::Adds)
                .range(-36.0, 12.0)
                .random(0.0, 0.0)
                .unit("dB")
                .depth(-3.0, 3.0)
                .nudged_by(1.0),
        ];
        for (k, band) in self.filters.iter().enumerate() {
            let category = Self::filter_name(k);
            for (s, point) in band.snapshots.iter().enumerate() {
                let across = Self::snapshot_name(s);
                let name = |part: &str| lasting(&format!("filter {} snapshot {} {part}", k + 1, s + 1));
                inputs.extend(
                    [
                        // Held from 1 Hz to 0.499 of the rate; a comb from 20 Hz to 0.45.
                        Input::parameter(name("frequency"), point.frequency, Combines::Adds)
                            .unit("Hz")
                            .depth(0.0, 1000.0)
                            .nudged_by(50.0)
                            .random(40.0, 16_000.0),
                        // Held within 36 dB either way.
                        Input::parameter(name("gain"), point.gain, Combines::Adds)
                            .unit("dB")
                            .range(-36.0, 36.0)
                            .depth(-6.0, 6.0)
                            .nudged_by(1.0)
                            .random(-12.0, 12.0),
                        // Held from 0.1 to 25.
                        Input::parameter(name("Q"), point.q, Combines::Adds)
                            .range(0.1, 25.0)
                            .depth(0.0, 1.0)
                            .nudged_by(0.1)
                            .random(0.5, 4.0),
                    ]
                    .map(|input| input.in_category(category).across(across)),
                );
            }
        }
        inputs
    }
}
