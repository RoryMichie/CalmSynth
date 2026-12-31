//! What a module is, to the engine.

use std::fmt::Debug;

use calmsynth_dsp::{decibels, pitch};

/// The most samples a module is ever asked for at once.
pub const CHUNK: usize = 32;

/// The most voices a patch can have.
pub const MOST_VOICES: usize = 64;

/// The voices a new patch has beyond its own (Rory, 10 October 2026: 8 suits more of the usual
/// sounds), for notes that are let go to ring out in, and taken notes to fade out in, while the
/// notes that took them begin.
pub const SPARE_VOICES: usize = 8;

/// The most spares a patch can have.
pub const MOST_SPARES: usize = 32;

/// The most voices the engine runs at once: a patch's, and the spares.
pub const MOST_RUNNING_VOICES: usize = MOST_VOICES + MOST_SPARES;

/// The most channels a source of notes has, and the most copies of any kind a module may have:
/// MIDI notes has one for every key.
pub const MOST_LANES: usize = 128;

/// The most groups a plan has (docs/ideas.md, section 2.6), each with a board the engine makes
/// with it: of voices, the patch's own and each flow with voices of its own, at most
/// [`MOST_VOICE_GROUPS`]; and of a source's notes, at most [`MOST_NOTE_SOURCES`]. Past them, a
/// flow's voices are its group's around it, and a source plays as a global module
/// (`Document::groups`, `Document::voice_groups`).
pub const MOST_GROUPS: usize = 16;
pub const MOST_VOICE_GROUPS: usize = 8;
pub const MOST_NOTE_SOURCES: usize = MOST_GROUPS - MOST_VOICE_GROUPS;

/// How many macros there are: values the host sets, which a patch reads by macro modules. So
/// many that no patch runs short (Rory, 30 September 2026); each costs the engine four bytes.
pub const MACROS: usize = 1024;

/// The MIDI controllers the engine keeps: 128 for any channel, the latest whatever its channel,
/// then 128 for each of the 16 channels, each 0 to 1 ([`midi_place`]).
pub const MIDI_CONTROLS: usize = 17 * 128;

/// Where controller `number` of `channel` (1 to 16, or none for any) is among the
/// [`MIDI_CONTROLS`].
pub const fn midi_place(channel: Option<u8>, number: u8) -> usize {
    let channel = match channel {
        Some(channel) => channel as usize,
        None => 0,
    };
    channel * 128 + (number & 0x7F) as usize
}

/// One channel of one port, for one voice, for one chunk.
pub type Buffer = [f32; CHUNK];

/// What the engine is running at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineConfig {
    /// Samples per second: the host's, or, for a module within an oversampled flow, the host's
    /// times the flow's oversampling (docs/engine/flows.md, section 9).
    pub sample_rate: f64,
    /// The oversampling the module is built under: one at the host's rate, and the flow's factor
    /// within an oversampled flow, so that a module that oversamples itself may leave to the flow
    /// what the flow already does ([`EngineConfig::beyond`]).
    pub oversampled: calmsynth_dsp::oversample::Factor,
}

impl EngineConfig {
    /// At the host's rate, `sample_rate`.
    pub const fn at(sample_rate: f64) -> Self {
        Self { sample_rate, oversampled: calmsynth_dsp::oversample::Factor::One }
    }

    /// The same, built within a flow oversampled by `factor` of the host's rate.
    pub fn within(self, factor: calmsynth_dsp::oversample::Factor) -> Self {
        Self { sample_rate: self.host_rate() * factor.times() as f64, oversampled: factor }
    }

    /// The host's own rate, whatever the module is built under.
    pub fn host_rate(&self) -> f64 {
        self.sample_rate / self.oversampled.times() as f64
    }

    /// What is left for a module to do of the oversampling `wanted` of the host's rate, given
    /// what it is built under: `wanted` at the host's rate, and within a flow oversampled by as
    /// much or more, one, its own raising and lowering then passing the sound straight through
    /// (`Factor::beyond`). A module whose own rate is the host's times `wanted` runs at
    /// `sample_rate` times what this gives either way, and so counts the same time.
    pub fn beyond(&self, wanted: calmsynth_dsp::oversample::Factor) -> calmsynth_dsp::oversample::Factor {
        wanted.beyond(self.oversampled)
    }
}

/// How many channels a port has. Every port carries a stream of numbers at the same rate, and
/// any output may be connected to any input; sound and parameters differ in nothing else.
///
/// Where a connection joins the two, a mono signal is heard alike on both channels of a stereo
/// input, and a stereo signal reaches a mono input as the mean of its two channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// Two channels, left and right: sound, and the parameters that pay for having two.
    Stereo,
    /// One channel.
    Mono,
    /// So many channels, for the hidden link of a module of two halves alone ([`half_ports`]):
    /// never a port the patch sees, and a connection copies channel for channel between two
    /// ports of the same number.
    Many(usize),
    /// Partials (docs/engine/partials.md, engine/src/partials.rs): a list of up to
    /// [`crate::partials::MOST`] sines. It joins only another such port, two or more into one input merged, and
    /// never reaches the planner: a chain of modules joined by partials is played as one module,
    /// which keeps the lists in memory of its own.
    Partials,
    /// A port of so many channels within a flow oversampled by so much (docs/engine/flows.md,
    /// section 10): never a port the patch sees, but how the planner lays out a body in an
    /// oversampled flow. Each of the host's samples carries the flow's samples within it, the
    /// earliest first, each with every channel: channel `phase * channels + channel` of so many
    /// channels times the factor. A connection between two such ports of the same factor joins
    /// them phase by phase as two ports of one phase are joined.
    Phased(usize, usize),
}

impl Signal {
    pub const fn channels(self) -> usize {
        match self {
            Self::Stereo => 2,
            Self::Mono => 1,
            Self::Many(channels) => channels,
            // A cable of partials never reaches the planner: a chain of them is one module there.
            Self::Partials => 1,
            Self::Phased(channels, factor) => channels * factor,
        }
    }

    /// The channels of one phase: all of them, but within an oversampled flow.
    pub const fn base(self) -> usize {
        match self {
            Self::Phased(channels, _) => channels,
            other => other.channels(),
        }
    }

    /// How many samples each of the host's carries: one, but within an oversampled flow.
    pub const fn factor(self) -> usize {
        match self {
            Self::Phased(_, factor) => factor,
            _ => 1,
        }
    }

    /// A signal of `channels` channels, `factor` samples to each of the host's.
    pub const fn of(channels: usize, factor: usize) -> Self {
        match (channels, factor) {
            (1, 0 | 1) => Self::Mono,
            (2, 0 | 1) => Self::Stereo,
            (_, 0 | 1) => Self::Many(channels),
            _ => Self::Phased(channels, factor),
        }
    }
}

/// What a connection does to the input it arrives at.
///
/// An input hears its resting value plus every connection that adds, taken through the input's
/// [`Map`], times every connection that multiplies:
///
/// ```text
/// heard = map(rest + s1 + s2 + ...) * t1 * t2 * ...
/// ```
///
/// where each `s` is the signal of a connection that adds and each `t` the signal of one that
/// multiplies. The adding is done in the order the connections were made, and then the
/// multiplying likewise. How far a modulator moves an input is set by a
/// [`Modulation`](crate::modules::Modulation) between them, not by the connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combines {
    Adds,
    Multiplies,
}

/// What an input does with the sum of its rest and the connections that add, before those that
/// multiply are taken up. Every input is in its own units, in which adding moves it by so much
/// and multiplying scales it; for most the units are what the module uses, and the map does
/// nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Map {
    /// The sum is what the module uses.
    Nothing,
    /// A pitch: the sum is in semitones, and the module is given hertz. With a key tracking of 1
    /// the semitones are counted from the note the voice is playing, and with 0 from the A above
    /// middle C at 440 Hz; between, the note moves the pitch by that share of its distance from
    /// the A.
    Pitch { tracking: f64 },
    /// A gain in dB: the sum is in dB, and the module is given the gain they are, 10^(dB / 20).
    /// So what adds, adds dB, and what multiplies scales the gain, through nothing to silence,
    /// which no number of dB is (Rory, 2 October 2026).
    Decibels,
}

impl Map {
    /// Takes a run of sums through the map, for one voice playing `note`.
    pub fn apply(self, sums: &mut [f32], note: &Note) {
        match self {
            Self::Nothing => {}
            Self::Decibels => {
                for sum in sums {
                    *sum = decibels::gain(*sum);
                }
            }
            Self::Pitch { tracking } => {
                let from = pitch::tracked(note.frequency, tracking);
                for sum in sums {
                    *sum = pitch::semitones_from(from, f64::from(*sum)) as f32;
                }
            }
        }
    }
}

/// The tempo at which a module synced to the host's tempo plays as it would unsynced: REAPER's
/// own, so that turning tempo sync on in a new project changes nothing, and a second is a minim.
pub const SYNC_TEMPO: f64 = 120.0;

/// What a metamodule does to the modules it governs (docs/engine/metamodules.md).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Governs {
    /// Their time: every input in hertz multiplied, and every one in seconds, milliseconds, or
    /// beats divided, by what the time multiplier hears.
    Time,
    /// Their rate, raised: built and run at so many times the host's, as an oversampled flow's
    /// modules are.
    Faster(calmsynth_dsp::oversample::Factor),
    /// Their rate, lowered: built at the host's over `divisor` and run once in so many samples
    /// (engine/src/slowed.rs), low-passed at the edges as `antialiasing` says.
    Slower { divisor: usize, antialiasing: Antialiasing },
    /// Their sound, compressed where it enters them and expanded where it leaves
    /// (engine/src/companded.rs): by `ratio`, its followers' `attack` and `release` in seconds.
    Compand { ratio: f32, attack: f32, release: f32 },
    /// A part of their sound alone worked on, the mid, or the side where `side`, the other going
    /// by untouched (engine/src/mid_sided.rs).
    Part { side: bool },
    /// Both parts of their sound worked on, each by a copy of them: the mid by the modules
    /// themselves and the side by a copy of each, the two added (engine/src/mid_sided.rs). The
    /// copies are a stack's, as the mid side processor itself says ([`ModuleSpec::as_stacker`]).
    Parts,
    /// How many of them are played, and how joined (engine/src/grouped.rs), as the autostack
    /// metamodule itself says ([`ModuleSpec::as_stacker`]).
    Stack,
}

/// How sound entering and leaving undersampled modules is low-passed (engine/src/slowed.rs), the
/// later the steeper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Antialiasing {
    /// Not at all: what is above half the lower rate folds back, and the held steps ring.
    #[default]
    Off,
    /// A Butterworth of order 8 at 0.7 of half the lower rate: smooth, with no ripple and little
    /// ringing, 25 dB down at half the lower rate.
    Gentle,
    /// A Chebyshev of order 12 with 0.1 dB of ripple, at 0.8 of half the lower rate: 50 dB down
    /// there.
    Steep,
    /// A Chebyshev of order 16 with 0.5 dB of ripple, at 0.9 of half the lower rate: 50 dB down
    /// there, keeping the most below it and ringing the most at its edge.
    Brickwall,
}

impl Governs {
    /// Whether it is a builder's, done as the patch is planned, and not a warper's, done by
    /// signals while it plays (docs/engine/metamodules.md, section 1).
    pub fn builds(self) -> bool {
        !matches!(self, Self::Time)
    }
}

/// How an input of a module synced to the host's tempo follows it. The module is played at
/// `pace = tempo / SYNC_TEMPO`: what is in hertz is multiplied by the pace, and what is in seconds
/// or milliseconds divided by it, after everything else the input hears. A semitone is not a
/// time, so a pitch following the key is left in tune.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    /// Not a time, or the module is not synced.
    Free,
    /// Hertz.
    Rate,
    /// Seconds or milliseconds.
    Duration,
    /// Beats of the host's tempo, heard as seconds whether the module is synced or not.
    Beats,
}

impl Pace {
    /// What an input heard is multiplied by at `pace`.
    #[inline]
    pub fn factor(self, pace: f32) -> f32 {
        match self {
            Self::Free => 1.0,
            Self::Rate => pace,
            Self::Duration => 1.0 / pace,
            // A beat is half a second at SYNC_TEMPO, 120 a minute.
            Self::Beats => 0.5 / pace,
        }
    }
}

/// A name made at run time and kept for good, so that a module whose ports are numbered by a
/// setting may have as many as it likes: the same text gives the same `'static` name every
/// time, and a name is leaked once. For the editing side; never called on the audio thread.
pub fn lasting(text: &str) -> &'static str {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static NAMES: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    thread_local! {
        /// The names this thread has asked for before, found without the lock all threads
        /// share: a kit names its settings and ports some thousands of times as a patch is
        /// built, and patches built on several threads at once (a host opening a project)
        /// otherwise wait on one another at every name.
        static SEEN: std::cell::RefCell<HashSet<&'static str>> = std::cell::RefCell::new(HashSet::new());
    }
    if let Some(name) = SEEN.with(|seen| seen.borrow().get(text).copied()) {
        return name;
    }
    let name = {
        let mut names = NAMES.get_or_init(Default::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match names.get(text) {
            Some(name) => *name,
            None => {
                let name: &'static str = Box::leak(text.to_owned().into_boxed_str());
                names.insert(name);
                name
            }
        }
    };
    SEEN.with(|seen| seen.borrow_mut().insert(name));
    name
}

/// What `make` makes of a module's spec, kept from the last time it was asked of a spec that is
/// the same: for a kind whose inputs are many and named at run time, as a kit's or the
/// superfilter's, which made them anew at every asking, and a patch's loading and planning ask
/// at every rest, setting and connection (Rory, 11 December 2026: a tree slow to the point of
/// being unusable with such modules in a patch, each edit planning the whole patch again; the
/// sound script cost 4 ms of every edit, and the superfilter 2). Kept for each thread, by where
/// the spec is, and given only where the spec kept with it equals the one asked of, so that
/// nothing kept is ever given for a spec that has changed or for another at the same place.
/// For the editing side; never called on the audio thread.
pub fn kept<S, T>(spec: &S, make: impl Fn(&S) -> T) -> T
where
    S: Clone + PartialEq + 'static,
    T: Clone + PartialEq + 'static,
{
    use std::any::{Any, TypeId};
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static KEPT: RefCell<HashMap<(TypeId, usize), Box<dyn Any>>> = RefCell::new(HashMap::new());
    }
    let key = (TypeId::of::<(S, T)>(), std::ptr::from_ref(spec) as usize);
    let found = KEPT.with(|kept| {
        kept.borrow()
            .get(&key)
            .and_then(|entry| entry.downcast_ref::<(S, T)>())
            .filter(|(of, _)| of == spec)
            .map(|(_, made)| made.clone())
    });
    if let Some(found) = found {
        // In a build that checks itself, as every test is: what was kept is what would be made.
        debug_assert!(found == make(spec), "what was kept of a spec is not what it makes");
        return found;
    }
    let made = make(spec);
    KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        // Specs come and go as a patch is edited; what was kept of those gone is let go whole.
        if kept.len() >= 256 {
            kept.clear();
        }
        kept.insert(key, Box::new((spec.clone(), made.clone())));
    });
    made
}

/// A list of options made at run time and kept for good, as [`lasting`] keeps a name: the same
/// list gives the same slice every time. For a setting whose choices depend on another setting,
/// as what an operator of the FM kit feeds depends on how many operators there are.
pub fn lasting_options(items: impl IntoIterator<Item = String>) -> &'static [&'static str] {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static LISTS: OnceLock<Mutex<HashMap<String, &'static [&'static str]>>> = OnceLock::new();
    let items: Vec<String> = items.into_iter().collect();
    let key = items.join("\u{1f}");
    let mut lists = LISTS.get_or_init(Default::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(list) = lists.get(&key) {
        return list;
    }
    let list: Vec<&'static str> = items.iter().map(|item| lasting(item)).collect();
    let list: &'static [&'static str] = Box::leak(list.into_boxed_slice());
    lists.insert(key, list);
    list
}

/// An input port.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Input {
    pub name: &'static str,
    pub signal: Signal,
    /// Whether it is for sound, or a parameter. The two carry the same kind of signal; the
    /// difference is in how the controller joins them, a modulation being made between anything
    /// but sound and sound.
    pub audio: bool,
    /// What the input hears with nothing connected to it, in its own units.
    pub rest: f32,
    /// The input's units, as spoken after a number, such as "semitones"; empty where it is a
    /// plain number, a share or a factor.
    pub unit: &'static str,
    /// What a new connection to the input does, until the patch says otherwise.
    pub usually: Combines,
    pub map: Map,
    /// Where a modulation made for a new connection to it starts, as its minimum and maximum,
    /// in the input's units: audible, and modest.
    pub depth: (f32, f32),
    /// Whether the module listens to it as it is set now. One that is not keeps its rest and its
    /// connections, and is saved, so that nothing is lost when a setting takes it up again; the
    /// controller does not show it. An oscillator's pitch is not used with a key tracking of 0,
    /// and its frequency is used only then.
    pub used: bool,
    /// How far one nudge moves the rest, where the input says; otherwise [`Input::nudge`] works it
    /// out from the depth.
    pub step: Option<f32>,
    /// Whether it hears what is connected to it as it is, never through a modulation: a gate or
    /// a trigger, where a minimum and maximum would only move where it opens, and the inputs of
    /// comparing, logic, and arithmetic, which are about the signals themselves.
    pub straight: bool,
    /// The lowest and highest a host's automation of the rest reaches, in the input's units,
    /// where the input says; otherwise [`Input::automation_range`] works it out from the unit.
    /// The rest may be set beyond it by hand; it is only how far a lane from 0 to 1 goes.
    pub range: Option<(f32, f32)>,
    /// The category the controller's tree shows it under, "operator 3", or empty for none: a
    /// module with many ports groups them. A port whose name begins with its category is spoken
    /// without it inside the category.
    pub category: &'static str,
    /// The category it is shown under the other way round, or empty for none: a module whose
    /// ports form a grid, a superfilter's filters by its snapshots, groups them by either, the
    /// controller choosing which (docs/controller/tree.md, section 4.1). A port without one
    /// keeps its category either way.
    pub across: &'static str,
    /// Which half of a module of two halves it is in; the voice half for every port of a module
    /// of one.
    pub half: Half,
    /// Whether a rest set while playing is heard at once, rather than in a straight line over
    /// [`REST_GLIDE_SECONDS`]: a choice, whose line would pass through the options between.
    pub steps: bool,
    /// The lowest and highest Randomize draws the rest from, in the input's units, where the
    /// input says; otherwise [`Input::random_range`] works it out from the automation range.
    pub random: Option<(f32, f32)>,
    /// What each of its values is called, from 0, where it is a choice rather than a number: a
    /// minimixer's auto gain is off, measured, or static. Empty for a number.
    pub options: &'static [&'static str],
    /// Whether, being in hertz, it is a pitch rather than a time, and so not moved by tempo sync:
    /// the filter wheel's frequency, synced for its rate.
    pub pitched: bool,
    /// What the controller calls it, where that changes with a setting and its name, which a
    /// patch and the host keep, cannot: Twist's harmonics is "detune" in one engine and "bank"
    /// in another, as Surge labels it. Empty to be called by its name.
    pub label: &'static str,
    /// The setting it is shown after, by the setting's name, or empty for none: that setting is
    /// then shown among the inputs, straight before the first input in use that follows it, and
    /// not among the settings, so that a mode is read with what the mode has (Rory, 12 December
    /// 2026, of the spectral waves: "putting the modes' parameters next to the mode list").
    pub follows: &'static str,
    /// What it is, where that changes with a setting, in place of what engine/src/about.rs says
    /// of it by its name. Empty for that.
    pub about: &'static str,
    /// How a host's lane from 0 to 1 is the input's value, where it is not a straight line over
    /// [`Input::automation_range`]: an Airwindows effect's parameter along the plugin's own knob,
    /// so that a lane draws as the plugin's does (Rory, 10 November 2026).
    pub lane: Option<&'static Lane>,
}

/// A host's lane from 0 to 1 as an input's value along a curve of its own: the value at each of
/// evenly spaced places, read between them in straight lines, or where `stepped` as the nearest
/// place's. The places only rise or only fall, or are steps each in one run.
#[derive(Debug, PartialEq)]
pub struct Lane {
    pub places: Vec<f32>,
    pub stepped: bool,
}

impl Lane {
    /// The input's value at `along`, 0 to 1.
    pub fn units(&self, along: f32) -> f32 {
        let along = if along.is_finite() { along.clamp(0.0, 1.0) } else { 0.0 };
        let last = self.places.len() - 1;
        let at = along * last as f32;
        if self.stepped || last == 0 {
            return self.places[(at.round() as usize).min(last)];
        }
        let below = (at.floor() as usize).min(last - 1);
        self.places[below] + (self.places[below + 1] - self.places[below]) * (at - below as f32)
    }

    /// Where on the lane, 0 to 1, the input's `value` is: between the places about it, or the
    /// middle of those at it or, stepped, nearest it.
    pub fn along(&self, value: f32) -> f32 {
        let last = self.places.len() - 1;
        if last == 0 {
            return 0.0;
        }
        let place = |k: f32| k / last as f32;
        let middle = |of: &mut dyn Iterator<Item = usize>| {
            let all: Vec<usize> = of.collect();
            all.first().map(|&first| place((first + all[all.len() - 1]) as f32 / 2.0))
        };
        if self.stepped {
            let nearest = self.places.iter().map(|&p| (p - value).abs()).fold(f32::INFINITY, f32::min);
            return middle(&mut (0..=last).filter(|&k| (self.places[k] - value).abs() == nearest)).unwrap_or(0.0);
        }
        let sign = if self.places[last] >= self.places[0] { 1.0 } else { -1.0 };
        let (value, at) = (sign * value, |k: usize| sign * self.places[k]);
        if let Some(at_it) = middle(&mut (0..=last).filter(|&k| at(k) == value)) {
            return at_it;
        }
        if value < at(0) {
            return 0.0;
        }
        if value > at(last) {
            return 1.0;
        }
        let above = (0..=last).find(|&k| at(k) > value).expect("below the last");
        let below = above - 1;
        place(below as f32 + (value - at(below)) / (at(above) - at(below)))
    }
}

/// Where Randomize draws an input's rest from (docs/engine/randomize.md, section 3): from
/// `lowest` to `highest` in the input's units, evenly in their logarithms where `ratios`, as a
/// frequency or a time is heard, and evenly in the numbers themselves otherwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RandomRange {
    pub lowest: f32,
    pub highest: f32,
    pub ratios: bool,
}

impl Input {
    /// The same input, in the whole half of a module of two halves.
    pub const fn whole(self) -> Self {
        Self { half: Half::Whole, ..self }
    }

    /// An input for sound. It rests at silence, and what is connected to it is mixed.
    pub const fn audio(name: &'static str) -> Self {
        Self {
            name,
            signal: Signal::Stereo,
            audio: true,
            rest: 0.0,
            unit: "",
            usually: Combines::Adds,
            map: Map::Nothing,
            depth: (0.0, 1.0),
            used: true,
            step: None,
            straight: false,
            range: None,
            category: "",
            across: "",
            half: Half::Voice,
            steps: false,
            random: None,
            options: &[],
            pitched: false,
            label: "",
            follows: "",
            about: "",
            lane: None,
        }
    }

    /// An input for sound of one channel, as a mid or a side is: a sound of two channels
    /// connected to it is heard as their average.
    pub const fn mono_audio(name: &'static str) -> Self {
        Self { signal: Signal::Mono, ..Self::audio(name) }
    }

    /// An input for partials (docs/engine/partials.md): heard as it comes, two or more connections merged.
    /// With nothing connected it hears no partials.
    pub const fn partials(name: &'static str) -> Self {
        Self { signal: Signal::Partials, straight: true, ..Self::audio(name) }
    }

    /// A parameter: a setting of the module that may be connected to. It has one channel. A
    /// modulation made to it starts at a tenth either way where it adds, and from 1 to 2 where
    /// it multiplies, as a multiplier is best never a divider.
    pub const fn parameter(name: &'static str, rest: f32, usually: Combines) -> Self {
        Self {
            name,
            signal: Signal::Mono,
            audio: false,
            rest,
            unit: "",
            usually,
            map: Map::Nothing,
            depth: match usually {
                Combines::Adds => (-0.1, 0.1),
                Combines::Multiplies => (1.0, 2.0),
            },
            used: true,
            step: None,
            straight: false,
            range: None,
            category: "",
            across: "",
            half: Half::Voice,
            steps: false,
            random: None,
            options: &[],
            pitched: false,
            label: "",
            follows: "",
            about: "",
            lane: None,
        }
    }

    /// A gate, in one channel, resting at `rest`: open from [`GATE_OPENS`] up, and closed again
    /// only below [`GATE_CLOSES`], so that a signal hovering at the line does not chatter. What
    /// is connected to it is taken straight, adding or multiplying as `usually` says.
    pub const fn gate(name: &'static str, rest: f32, usually: Combines) -> Self {
        Self { straight: true, depth: (0.0, 1.0), step: Some(1.0), ..Self::parameter(name, rest, usually) }
    }

    /// A signal taken as it is, in two channels, resting at `rest`, what is connected adding:
    /// the inputs of comparing and arithmetic.
    pub const fn straight(name: &'static str, rest: f32) -> Self {
        Self { straight: true, ..Self::stereo_parameter(name, rest, Combines::Adds) }
    }

    /// The same input with another depth for the modulations made to it.
    pub const fn depth(self, minimum: f32, maximum: f32) -> Self {
        Self { depth: (minimum, maximum), ..self }
    }

    /// The same input with the range a host's automation of its rest reaches, in its units.
    pub const fn range(self, lowest: f32, highest: f32) -> Self {
        Self { range: Some((lowest, highest)), ..self }
    }

    /// The lowest and highest a host's automation of the rest reaches, in the input's units: as
    /// the input says, or else by its unit, 0 to 20 kHz, 0 to 10 seconds, 0 to 100 ms, four
    /// octaves of semitones either way, -60 to 24 dB, a cycle; and for a plain number, -1 to 1
    /// where it is taken straight, 0 to 2 where it multiplies, and 0 to 1 where it adds.
    pub fn automation_range(&self) -> (f32, f32) {
        if let Some(range) = self.range {
            return range;
        }
        match self.unit {
            "Hz" => (0.0, 20_000.0),
            "seconds" => (0.0, 10.0),
            "milliseconds" => (0.0, 100.0),
            "semitones" => (-48.0, 48.0),
            "dB" => (-60.0, 24.0),
            "cycles" => (0.0, 1.0),
            _ if self.straight => (-1.0, 1.0),
            _ => match self.usually {
                Combines::Multiplies => (0.0, 2.0),
                Combines::Adds => (0.0, 1.0),
            },
        }
    }

    /// Whether Randomize rolls the rest: a parameter the module listens to, and not one taken
    /// straight, as a gate or a comparison's input is, whose rest is a signal rather than a
    /// setting; nor a minimixer's, which is the player's mix and not the sound's design.
    pub fn rolls(&self) -> bool {
        !self.audio && !self.straight && self.used && self.category != crate::minimixer::CATEGORY
    }

    /// The same input, its rest drawn by Randomize from `lowest` to `highest`.
    pub const fn random(self, lowest: f32, highest: f32) -> Self {
        Self { random: Some((lowest, highest)), ..self }
    }

    /// Where Randomize draws the rest from: as the input says, or else its automation range,
    /// with a frequency or a time drawn in equal ratios from a thousandth of its highest, a
    /// level in dB from -36 to 12 at most, and a Q in equal ratios from 0.5 to 12, as the whole
    /// of their automation ranges are mostly silent, harsh, or whistling.
    pub fn random_range(&self) -> RandomRange {
        let in_ratios = matches!(self.unit, "Hz" | "seconds" | "milliseconds");
        if let Some((lowest, highest)) = self.random {
            let (lowest, highest) = (lowest.min(highest), lowest.max(highest));
            return RandomRange { lowest, highest, ratios: in_ratios && lowest > 0.0 };
        }
        let (lowest, highest) = self.automation_range();
        let whole = RandomRange { lowest: lowest.min(highest), highest: lowest.max(highest), ratios: false };
        let narrowed = if in_ratios && whole.highest > 0.0 {
            RandomRange { lowest: whole.lowest.max(whole.highest / 1000.0), ratios: true, ..whole }
        } else if self.unit == "dB" || self.name.ends_with("dB") {
            RandomRange { lowest: whole.lowest.max(-36.0), highest: whole.highest.min(12.0), ratios: false }
        } else if self.name == "Q" {
            RandomRange { lowest: whole.lowest.max(0.5), highest: whole.highest.min(12.0), ratios: true }
        } else {
            whole
        };
        // A range narrowed to nothing, as a level whose whole range is below -36 dB, is drawn whole.
        if narrowed.lowest < narrowed.highest { narrowed } else { whole }
    }

    /// How far the controller moves the rest in one nudge, in the input's units, or nothing for
    /// sound. Where the input adds, it is as far as a new modulation reaches either way; where
    /// it multiplies, whose modulations run from 1 to 2, it is a tenth.
    pub fn nudge(&self) -> f32 {
        if let (false, Some(step)) = (self.audio, self.step) {
            return step;
        }
        match (self.audio, self.usually) {
            (true, _) => 0.0,
            (false, Combines::Adds) => (self.depth.1 - self.depth.0) / 2.0,
            (false, Combines::Multiplies) => 0.1,
        }
    }

    /// The same input, nudged by `step`.
    pub const fn nudged_by(self, step: f32) -> Self {
        Self { step: Some(step), ..self }
    }

    /// The same input, shown under a category in the controller's tree.
    pub const fn in_category(self, category: &'static str) -> Self {
        Self { category, ..self }
    }

    /// The same input, shown under `across` where the controller groups the module's ports the
    /// other way round ([`Input::across`]).
    pub const fn across(self, across: &'static str) -> Self {
        Self { across, ..self }
    }

    /// The same input, used or not.
    pub const fn used(self, used: bool) -> Self {
        Self { used, ..self }
    }

    /// The same input, called `label` and described by `about` as a setting has made it; see
    /// [`Input::label`].
    pub const fn shown_as(self, label: &'static str, about: &'static str) -> Self {
        Self { label, about, ..self }
    }

    /// The same input, shown after the setting `setting` ([`Input::follows`]).
    pub const fn following(self, setting: &'static str) -> Self {
        Self { follows: setting, ..self }
    }

    /// The same input, a rest set while playing heard at once ([`Input::steps`]).
    pub const fn stepping(self) -> Self {
        Self { steps: true, ..self }
    }

    /// The same input, a choice among `options`, its values 0, 1, and on, each called by its
    /// option: nudged one at a time, heard at once when set, and reached whole by automation and
    /// a new modulation.
    pub const fn choosing(self, options: &'static [&'static str]) -> Self {
        let last = options.len().saturating_sub(1) as f32;
        Self { options, steps: true, step: Some(1.0), range: Some((0.0, last)), depth: (0.0, last), ..self }
    }

    /// The option a value of the input chooses, where it is a choice: the nearest, held to the
    /// first and the last.
    pub fn option(&self, value: f32) -> Option<&'static str> {
        let last = self.options.len().checked_sub(1)?;
        let chosen = if value.is_finite() { value.round().clamp(0.0, last as f32) as usize } else { 0 };
        Some(self.options[chosen])
    }

    /// A frequency, in two channels, in hertz, resting at `rest`: what an oscillator plays with no
    /// key tracking. What is connected to it adds, from 1 Hz either way.
    pub const fn frequency(name: &'static str, rest: f32) -> Self {
        Self { depth: (-1.0, 1.0), unit: "Hz", ..Self::stereo_parameter(name, rest, Combines::Adds) }
    }

    /// A gain in dB, in one channel, resting at `rest` dB, which the module is given as the gain
    /// the dB are. What is connected adds, in dB; a modulation made to it starts from 0 to 6 dB,
    /// which is the 1 to 2 of one that multiplies, and a nudge is 1 dB.
    pub const fn decibels(name: &'static str, rest: f32) -> Self {
        Self {
            map: Map::Decibels,
            unit: "dB",
            depth: (0.0, 6.0),
            step: Some(1.0),
            ..Self::parameter(name, rest, Combines::Adds)
        }
    }

    /// How the input follows the host's tempo where its module is synced to it, by its units.
    pub fn pace(&self) -> Pace {
        match self.unit {
            _ if self.pitched => Pace::Free,
            "Hz" => Pace::Rate,
            "seconds" | "milliseconds" => Pace::Duration,
            "beats" => Pace::Beats,
            _ => Pace::Free,
        }
    }

    /// The same input, in hertz but a pitch rather than a time, not moved by tempo sync.
    pub const fn pitched(self) -> Self {
        Self { pitched: true, ..self }
    }

    /// The same input in other units.
    pub const fn unit(self, unit: &'static str) -> Self {
        Self { unit, ..self }
    }

    /// A parameter with two channels, which may be moved differently on each side.
    pub const fn stereo_parameter(name: &'static str, rest: f32, usually: Combines) -> Self {
        Self { signal: Signal::Stereo, ..Self::parameter(name, rest, usually) }
    }

    /// A pitch, in two channels, resting at so many semitones: from the note with a key tracking
    /// of 1, and from 440 Hz with one of 0. What is connected to it adds.
    pub const fn pitch(name: &'static str, rest: f32, tracking: f64) -> Self {
        Self {
            map: Map::Pitch { tracking },
            depth: (-1.0, 1.0),
            unit: "semitones",
            ..Self::stereo_parameter(name, rest, Combines::Adds)
        }
    }
}

/// Where a gate opens: at this or above.
pub const GATE_OPENS: f32 = 0.5;
/// Where an open gate closes: below this.
pub const GATE_CLOSES: f32 = 0.45;

/// A gate as it is heard, open or closed, with the gap between where it opens and where it
/// closes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gate {
    pub open: bool,
}

impl Gate {
    /// Hears the next sample, and says whether the gate opened at it.
    #[inline]
    pub fn hear(&mut self, sample: f32) -> bool {
        if self.open {
            if sample < GATE_CLOSES {
                self.open = false;
            }
            false
        } else {
            self.open = sample >= GATE_OPENS;
            self.open
        }
    }
}

/// How long a resting value set while the patch plays, or a macro's new value, takes to arrive,
/// in a straight line, in seconds, so that turning a knob does not click.
pub const REST_GLIDE_SECONDS: f64 = 0.005;

/// How many samples a resting value takes to arrive, at `sample_rate`; at least one.
pub fn rest_glide_samples(sample_rate: f64) -> u32 {
    (REST_GLIDE_SECONDS * sample_rate).round().max(1.0) as u32
}

/// Where an input rests, on its way in a straight line to where it was last set. The `k`th
/// sample after it was set hears `from + (to - from) * k / length`, and from the `length`th on,
/// `to` exactly; the engine and the reference both hear it by [`Rest::ahead`], so that they
/// agree to the bit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rest {
    from: f32,
    to: f32,
    /// Samples heard since it was set, never more than `length`.
    done: u32,
    length: u32,
}

impl Rest {
    /// Resting at `value`, and not moving.
    pub const fn at(value: f32) -> Self {
        Self { from: value, to: value, done: 1, length: 1 }
    }

    /// Where it is going, or is.
    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn moving(&self) -> bool {
        self.done < self.length
    }

    /// What the sample `ahead` samples from now hears; 0 is the next sample.
    #[inline]
    pub fn ahead(&self, ahead: usize) -> f32 {
        self.heard_at(self.done as u64 + ahead as u64 + 1)
    }

    fn heard_at(&self, k: u64) -> f32 {
        if k >= u64::from(self.length) {
            self.to
        } else {
            self.from + (self.to - self.from) * (k as f32 / self.length as f32)
        }
    }

    /// Sets off towards `value` from where it is, to arrive in `length` samples.
    pub fn set(&mut self, value: f32, length: u32) {
        self.from = self.heard_at(u64::from(self.done));
        self.to = value;
        self.done = 0;
        self.length = length.max(1);
    }

    /// Moves on by so many samples heard.
    pub fn advance(&mut self, samples: usize) {
        self.done = (u64::from(self.done) + samples as u64).min(u64::from(self.length)) as u32;
    }
}

/// An output port.
///
/// Every output says where its signal usually lies, from its lowest to its highest, so that a
/// modulation made from it knows which of its values are the ends. Sound, and anything else,
/// may go beyond them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Output {
    pub name: &'static str,
    pub signal: Signal,
    /// Whether it is sound, or a signal for parameters.
    pub audio: bool,
    pub lowest: f32,
    pub highest: f32,
    /// The category the controller's tree shows it under, or empty for none, as an input's.
    pub category: &'static str,
    /// Which half of a module of two halves it is in; the voice half for every port of a module
    /// of one.
    pub half: Half,
    /// Whether it gives out a value in the units of whatever input it goes to, as a morph's
    /// targets do, so that a connection from it to a parameter is made straight, never by way
    /// of a modulation.
    pub in_units: bool,
    /// Whether it gives note numbers, as a gate does that carries them (docs/ideas.md, section
    /// 2.2): connected straight, never by way of a modulation, and heard as numbers by an input
    /// it alone reaches ([`Numbering::numbers`]).
    pub numbers: bool,
}

impl Output {
    /// The same output, in the whole half of a module of two halves.
    pub const fn whole(self) -> Self {
        Self { half: Half::Whole, ..self }
    }

    /// Sound, swinging from -1 to 1.
    pub const fn audio(name: &'static str) -> Self {
        Self { audio: true, ..Self::stereo(name, -1.0, 1.0) }
    }

    /// Partials (docs/engine/partials.md), for an input that takes them.
    pub const fn partials(name: &'static str) -> Self {
        Self { audio: true, signal: Signal::Partials, ..Self::stereo(name, 0.0, 1.0) }
    }

    /// A signal for parameters, in two channels.
    pub const fn stereo(name: &'static str, lowest: f32, highest: f32) -> Self {
        Self {
            name,
            signal: Signal::Stereo,
            audio: false,
            lowest,
            highest,
            category: "",
            half: Half::Voice,
            in_units: false,
            numbers: false,
        }
    }

    /// The same output, shown under a category in the controller's tree.
    pub const fn in_category(self, category: &'static str) -> Self {
        Self { category, ..self }
    }

    /// The same output, giving note numbers.
    pub const fn giving_numbers(self) -> Self {
        Self { numbers: true, ..self }
    }

    /// The same output, given out as sound: connected to an input for sound it goes straight in,
    /// and to a parameter by way of a modulation, as sound does (Rory, 29 September 2026: every
    /// modulator gives out sound, as it hurts nobody and lets uses nobody foresaw just work). Its
    /// lowest and highest are kept, so a modulation made from it still knows its ends.
    pub const fn sound(self) -> Self {
        Self { audio: true, ..self }
    }

    /// A signal for parameters, in one channel.
    pub const fn mono(name: &'static str, lowest: f32, highest: f32) -> Self {
        Self {
            name,
            signal: Signal::Mono,
            audio: false,
            lowest,
            highest,
            category: "",
            half: Half::Voice,
            in_units: false,
            numbers: false,
        }
    }
}

/// Which half of a module of two halves a port belongs to (docs/engine/graph.md, section 5;
/// engine/src/modules/kits/instrument.rs, the header): the voice half, run for each sounding
/// voice as a per-voice module is, or the whole
/// half, run once for the patch after it as a global module is, hearing what the voice half gives
/// it summed over the voices by a hidden connection, the link. A module of one half, which every
/// module is unless [`ModuleSpec::link_channels`] says otherwise, has every port in its voice
/// half, and its voicing is the patch's to say.
///
/// A module whose minimixer is in use (engine/src/minimixer.rs) is played as two bodies more,
/// laid out by [`Shape::ports`](crate::minimixer::Shape::ports): the minimixer's input before
/// it, on its first input for sound, and the rest after it, on its first output for sound. Its
/// inputs are in those halves, and a module's own are never.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Half {
    #[default]
    Voice,
    Whole,
    MixerIn,
    MixerOut,
}

impl Half {
    /// Whether it is one of the minimixer's bodies, rather than the module's own.
    pub const fn mixer(self) -> bool {
        matches!(self, Self::MixerIn | Self::MixerOut)
    }
}

/// The ports of one half of a module, as a body of the module is laid out: those of the module's
/// ports that are in the half, in the module's order, and then, for a module of two halves, the
/// hidden link, which is the last output of the voice half and the last input of the whole half.
/// With each port, the module's own index for it, or nothing for the link. The planner and the
/// reference scheduler both lay a body out by this, and a module of two halves numbers its ports
/// in each body by it.
#[derive(Clone, Debug)]
pub struct HalfPorts {
    pub inputs: Vec<Input>,
    pub outputs: Vec<Output>,
    pub input_index: Vec<Option<usize>>,
    pub output_index: Vec<Option<usize>>,
}

/// The ports of `half` of `spec`, [`HalfPorts`], as a module with no minimixer in use has them.
pub fn half_ports(spec: &dyn ModuleSpec, half: Half) -> HalfPorts {
    body_ports(spec, half, None)
}

/// The ports of the body `half` of `spec`, where `mixer` is the minimixer in use: the
/// minimixer's own bodies by [`Shape::ports`](crate::minimixer::Shape::ports), and the module's
/// own as [`half_ports`] has them, but for the first input and output for sound, which the
/// minimixer's bodies take in their place and join to by hidden connections, and so have no
/// index of the module's.
pub fn body_ports(spec: &dyn ModuleSpec, half: Half, mixer: Option<&crate::minimixer::Shape>) -> HalfPorts {
    if half.mixer() {
        return mixer.expect("a minimixer's body only where it is in use").ports(half);
    }
    let link = spec.link_channels();
    let mut ports =
        HalfPorts { inputs: Vec::new(), outputs: Vec::new(), input_index: Vec::new(), output_index: Vec::new() };
    let taken_in = mixer.filter(|mixer| mixer.before()).and_then(|mixer| mixer.input).map(|(port, _)| port);
    let taken_out = mixer.filter(|mixer| mixer.after()).and_then(|mixer| mixer.output).map(|(port, _)| port);
    for (index, input) in spec.inputs().into_iter().enumerate() {
        if !input.half.mixer() && (link == 0 || input.half == half) {
            ports.inputs.push(input);
            ports.input_index.push((Some(index) != taken_in).then_some(index));
        }
    }
    for (index, output) in spec.outputs().into_iter().enumerate() {
        if link == 0 || output.half == half {
            ports.outputs.push(output);
            ports.output_index.push((Some(index) != taken_out).then_some(index));
        }
    }
    // A shaper reckoning its own static auto gain hears the minimixer's input gain and gives
    // its makeup, by hidden connections after its own ports (crate::minimixer::Shape::reckons).
    if link == 0 && mixer.is_some_and(|mixer| mixer.reckons) {
        ports.inputs.push(Input::parameter("input gain", 1.0, Combines::Adds));
        ports.input_index.push(None);
        ports.outputs.push(Output::mono("makeup", 0.0, f32::INFINITY));
        ports.output_index.push(None);
    }
    if link > 0 {
        let signal = match link {
            1 => Signal::Mono,
            2 => Signal::Stereo,
            _ => Signal::Many(link),
        };
        match half {
            Half::Voice => {
                ports.outputs.push(Output { signal, ..Output::stereo("link", f32::NEG_INFINITY, f32::INFINITY) });
                ports.output_index.push(None);
            }
            Half::Whole => {
                ports.inputs.push(Input { signal, ..Input::audio("link") });
                ports.input_index.push(None);
            }
            Half::MixerIn | Half::MixerOut => unreachable!("laid out by the minimixer"),
        }
    }
    ports
}

/// Whether there is one of a module's state for every voice, or one for the whole patch.
///
/// A per-voice module is still one module, with one set of settings; every voice passes through
/// it separately. A global module is one the voices reach already mixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voicing {
    PerVoice,
    Global,
    /// Per voice if anything connected to the module's inputs gives it a signal for every
    /// voice, and global if not; or per input note where what feeds it is (docs/ideas.md,
    /// section 2.3).
    Follow,
    /// Once for every channel of the notes that feed it, before any group's voices: a source of
    /// notes is so, MIDI notes, and what follows one (docs/ideas.md, section 2.3).
    PerInputNote,
}

/// Where the notes' random values begin (the note module's "random seed" and "seed"): at a
/// number of the patch's, the same sequence every time the patch is loaded, or at one drawn from
/// the clock when the instance is made, a new sequence each time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteSeed {
    Fixed(u32),
    ByTime,
}

/// The note a voice is playing.
///
/// A global module has one voice, and its note is made of all of them: the pitch and velocity of
/// the key pressed most lately, and a gate that is open while any key is held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    /// In hertz: where the pitch is, gliding or not.
    pub frequency: f64,
    /// The key played, or glided to, as MIDI numbers keys: 69 is the A at 440 Hz.
    pub key: u8,
    /// From 0 to 1.
    pub velocity: f32,
    /// Whether the key is held.
    pub gate: bool,
    /// Whether the sustain pedal is down, which is the patch's and not the voice's: while it is,
    /// the engine keeps every key's release back, so the gate stays open, and the note module
    /// says so for a patch that wants to do something of its own with it.
    pub pedal: bool,
    /// The pitch wheel, -1 to 1, as the frequency has it bent by the note's bend range. The
    /// patch's, not the voice's.
    pub bend: f32,
    /// The mod wheel, controller 1 on any channel, 0 to 1. The patch's.
    pub wheel: f32,
    /// Channel pressure, 0 to 1. The patch's.
    pub aftertouch: f32,
    /// The pressure on this note's own key, 0 to 1: poly aftertouch, or the host's pressure
    /// expression; nothing when the key goes down.
    pub pressure: f32,
    /// Drawn when the note began, -1 to 1, from a fixed sequence over the notes, so that a
    /// rendering is the same every time.
    pub random: f32,
    /// A second, drawn alongside it from a stream of its own.
    pub random_2: f32,
    /// How many keys were held when the note began, plus one; and how many voices sounded,
    /// their tails among them, plus one.
    pub held_order: f32,
    pub sounding_order: f32,
    /// How many keys are held now, as the group hears them before every span.
    pub keys_held: f32,
    /// The channel of its source the note came by, the key for MIDI notes, and its number there
    /// (docs/ideas.md, section 2.2), counted from 1 over all the source's channels; 0 where it
    /// is none.
    pub lane: u8,
    pub number: u32,
    /// Whether a module outside the chains of partials holds the voice, as an envelope moving a
    /// source's level does through its release: set where each chunk begins. A chain hears what
    /// comes in while this or its key is (`Context::live`), so a delay in it hears that release.
    pub held: bool,
    /// What the host's score says of the note (docs/engine/voices.md, section 1.2); as no host
    /// said, [`NoteTiming::UNTOLD`].
    pub timing: NoteTiming,
}

impl Note {
    pub const NONE: Self = Self {
        frequency: 440.0,
        key: 69,
        velocity: 0.0,
        gate: false,
        pedal: false,
        bend: 0.0,
        wheel: 0.0,
        aftertouch: 0.0,
        pressure: 0.0,
        random: 0.0,
        random_2: 0.0,
        held_order: 1.0,
        sounding_order: 1.0,
        keys_held: 0.0,
        lane: 0,
        number: 0,
        held: false,
        timing: NoteTiming::UNTOLD,
    };
}

/// What a host that has the score says of a note as it begins, which a key alone does not say
/// (Rory, 15 December 2026; docs/engine/voices.md, section 1.2): each a time in minims, which is
/// seconds at the tempo sync's 120 beats a minute, so that 1 into a synced input in seconds is a
/// minim at any tempo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteTiming {
    /// How long the note is written.
    pub length: f32,
    /// How far into the song it begins.
    pub song: f32,
    /// How far into its section of the song it begins.
    pub section: f32,
    /// How long after it begins the next note does.
    pub next: f32,
}

impl NoteTiming {
    /// What a note has where no host has said: a crotchet at the start, the next a crotchet on.
    pub const UNTOLD: Self = Self { length: 0.5, song: 0.0, section: 0.0, next: 0.5 };

    /// The same with anything that is not a number, or is below nothing, put at nothing.
    pub fn sound(self) -> Self {
        let sound = |value: f32| if value.is_finite() && value > 0.0 { value } else { 0.0 };
        Self {
            length: sound(self.length),
            song: sound(self.song),
            section: sound(self.section),
            next: sound(self.next),
        }
    }
}

/// Something a module has to tell the player, such as a probe's reading. A module keeps what it
/// has to say until the engine asks for it, after every span, in room it made when it was built.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    /// The patch's number for the voice it is about. The engine makes it none for a global
    /// module.
    pub voice: Option<usize>,
    /// The sample of the span it was made at.
    pub at: usize,
    /// Whether it is to be told only where its voice plays the note most lately pressed.
    pub latest_only: bool,
    /// Whether it is told though no voice sounds, which a probe's is not: the object-based kit's
    /// happenings, as a ball bounces long after its key is let go.
    pub always: bool,
    /// What it measured, in the words of the module's setting: "peak".
    pub reads: &'static str,
    /// How many of each channel's numbers mean something: two for a range, one otherwise.
    pub values: usize,
    pub left: [f32; 2],
    pub right: [f32; 2],
}

/// Which of the patch's voices a module is built with. Built whole, its voice j is the patch's
/// voice j; where the voices are split among tasks, each task's modules have every `stride`th
/// voice from `first`, so that voice j is the patch's voice `first + j * stride`. Whatever a
/// voice starts from that differs from voice to voice, a random seed or a stagger, is worked out
/// from the patch's number, so that a voice starts the same however the voices are split.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Numbering {
    /// How many voices the module has.
    pub count: usize,
    pub first: usize,
    pub stride: usize,
    /// How many voices the patch has.
    pub patch: usize,
    /// Which of the module's inputs, a bit for each from the first, hear note numbers: each
    /// reached by one connection alone, from an output that gives them (`Output::numbers`), so
    /// that a change from one number to another is a new note (docs/ideas.md, section 2.2).
    pub numbers: u64,
    /// Which copy of a stacked module it is (engine/src/grouped.rs), from 0, the module itself
    /// and every module not stacked: what it draws at random it draws by [`Numbering::seed`], so
    /// that the copies draw apart.
    pub copy: usize,
    /// The number that names the module in its patch ([`crate::document::ModuleId::number`]), 0
    /// where it has none: for a module whose voices draw apart from another's of its kind.
    pub module: u32,
}

/// How far apart in [`Numbering::seed`] two copies of a stacked module are: more than a patch
/// has voices, so that no copy's voice has another's.
const COPY_SEEDS: usize = 1 << 10;

impl Numbering {
    /// So many voices, the patch's own, unsplit.
    pub fn all(count: usize) -> Self {
        Self { count, first: 0, stride: 1, patch: count, numbers: 0, copy: 0, module: 0 }
    }

    /// The same, for copy `copy` of a stacked module.
    pub fn copied(self, copy: usize) -> Self {
        Self { copy, ..self }
    }

    /// What the module's voice `voice` seeds what it draws at random by: the patch's number for
    /// it, and for a copy of a stacked module past the first, one no voice of another copy has.
    pub fn seed(&self, voice: usize) -> usize {
        self.number(voice) + self.copy * COPY_SEEDS
    }

    /// The time seed a note is begun with ([`Module::note_on_at`]) as copy `copy` of a stacked
    /// module is given it: as it is for the first, and another for each copy after.
    pub fn time_seed(time_seed: u64, copy: usize) -> u64 {
        time_seed ^ (copy as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
    }

    /// The same, its inputs `numbers` hearing note numbers.
    pub fn hearing(self, numbers: u64) -> Self {
        Self { numbers, ..self }
    }

    /// Whether input `port` hears note numbers.
    pub fn hears_numbers(&self, port: usize) -> bool {
        port < 64 && self.numbers & (1 << port) != 0
    }

    /// The patch's number for the module's voice `voice`.
    pub fn number(&self, voice: usize) -> usize {
        self.first + voice * self.stride
    }
}

/// The voices a module is to advance, and what each is playing; and the macros as they are.
#[derive(Clone, Copy)]
pub struct Voices<'a> {
    sounding: &'a [usize],
    notes: &'a [Note],
    macros: &'a [f32; MACROS],
    /// The patch's sounding voices and every voice's note, for a global module, whose own voice
    /// is one and whose note is the latest key: the whole half of an instrument kit needs to
    /// know which keys are held, for the dampers of its sympathetic strings. A per-voice module
    /// is given its own voices here.
    patch_sounding: &'a [usize],
    patch_notes: &'a [Note],
    /// The MIDI controllers, nothing until [`Voices::with_midi`] gives them.
    midi: &'a [f32; MIDI_CONTROLS],
    /// The host's tempo over [`SYNC_TEMPO`], 1 until [`Voices::with_pace`] gives it.
    pace: f32,
    /// Where the host's song is, and the sample of the stream the span's first sample is.
    transport: Transport,
    now: u64,
    /// The keys held, by MIDI notes' channels, rising, and every key's note: for an
    /// arpeggiator, which plays them (engine/src/modules/notes/arpeggiator.rs).
    keys_held: &'a [usize],
    keys: &'a [Note],
    /// What the host sends in, for the host input module.
    host_input: HostInput<'a>,
}

/// How many channels the host may send in: the plugin's stereo ports, the main and three
/// sidechains, then the track's channels 1 and 2, in order, left then right (Rory, 6 and 7
/// November 2026).
pub const HOST_INPUT_CHANNELS: usize = 10;

/// What the host sends in over a stretch of the stream: for each channel it sends, its samples
/// from sample `start` of the stream. A channel the host does not send is not here, and is
/// silence; so is anything outside the stretch, which an oversampled flow, counting its own
/// samples, always is (docs/engine/host-input.md).
#[derive(Clone, Copy, Debug, Default)]
pub struct HostInput<'a> {
    pub start: u64,
    pub channels: &'a [&'a [f32]],
}

impl<'a> HostInput<'a> {
    /// Nothing sent in.
    pub const NONE: HostInput<'static> = HostInput { start: 0, channels: &[] };

    /// Channel `channel`'s `length` samples from sample `at` of the stream, where the host sent
    /// them all.
    pub fn at(&self, channel: usize, at: u64, length: usize) -> Option<&'a [f32]> {
        let samples = *self.channels.get(channel)?;
        let from = usize::try_from(at.checked_sub(self.start)?).ok()?;
        samples.get(from..from.checked_add(length)?)
    }
}

/// Where the host's song is: the beat it was at at sample `at` of the stream, an anchor from which,
/// while it plays, it goes on at the host's pace, so that the beat at any sample is worked out
/// afresh and comes out the same whatever the host's blocks; the beat its current bar began on,
/// and how many beats a bar is by its time signature (four without one); and whether it plays. A
/// beat is a crotchet, as hosts count them.
///
/// The plugin tells the engine where the song is at the start of every block (`Played::Position`,
/// from CLAP's transport, `position_of` in plugin/src/lib.rs). A tempo changing moves the anchor to
/// where the song is then. A position told is taken only where it is not where the song had got
/// to, within a thousandth of a beat, or where the song starts or stops, so a host telling it every
/// block changes nothing, and a jump or a loop is taken at once. Each module is given the anchor
/// and the sample its span begins at (`Voices::transport`); the transport module gives it out as
/// signals (engine/src/modules/notes/transport.rs). Until the host tells it, the song is stopped
/// at its start, four beats a bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transport {
    pub anchor: f64,
    pub at: u64,
    pub pace: f32,
    pub bar_start: f64,
    pub bar_length: f64,
    pub playing: bool,
}

impl Transport {
    /// Stopped at the song's start, four beats a bar, at 120 a minute.
    pub const START: Self = Self { anchor: 0.0, at: 0, pace: 1.0, bar_start: 0.0, bar_length: 4.0, playing: false };

    /// The beat at sample `sample` of the stream, at `sample_rate`.
    pub fn beats_at(&self, sample: u64, sample_rate: f64) -> f64 {
        if self.playing {
            // Two beats a second at the pace of 1, 120 a minute.
            self.anchor + sample.saturating_sub(self.at) as f64 * 2.0 * f64::from(self.pace) / sample_rate
        } else {
            self.anchor
        }
    }

    /// The tempo changes at sample `now`: the song goes on from where it is at the new pace.
    pub fn retime(&mut self, now: u64, pace: f32, sample_rate: f64) {
        self.anchor = self.beats_at(now, sample_rate);
        self.at = now;
        self.pace = pace;
    }

    /// The host says where its song is at sample `now`. Where that is where the song had got to,
    /// within a thousandth of a beat, and it plays as it did, the song goes on as it was, so that
    /// a host telling it every block changes nothing; otherwise it is taken.
    pub fn told(&mut self, now: u64, beats: f64, bar_start: f64, bar_length: f64, playing: bool, sample_rate: f64) {
        if !beats.is_finite() || !bar_start.is_finite() {
            return;
        }
        if playing != self.playing || (beats - self.beats_at(now, sample_rate)).abs() > 1e-3 {
            self.anchor = beats;
            self.at = now;
        }
        self.playing = playing;
        self.bar_start = bar_start;
        if bar_length.is_finite() && bar_length > 0.0 {
            self.bar_length = bar_length;
        }
    }
}

/// No MIDI controller moved.
static NO_MIDI: [f32; MIDI_CONTROLS] = [0.0; MIDI_CONTROLS];

impl<'a> Voices<'a> {
    /// The same, with the MIDI controllers as they are.
    pub fn with_midi(self, midi: &'a [f32; MIDI_CONTROLS]) -> Self {
        Self { midi, ..self }
    }

    /// The same, at the host's pace, its tempo over [`SYNC_TEMPO`].
    pub fn with_pace(self, pace: f32) -> Self {
        Self { pace, ..self }
    }

    /// The host's tempo over [`SYNC_TEMPO`]: a sequencer's beats are so much shorter.
    pub fn pace(&self) -> f32 {
        self.pace
    }

    /// The same, the host's song where `transport` has it, the span's first sample being
    /// sample `now` of the stream.
    pub fn with_transport(self, transport: Transport, now: u64) -> Self {
        Self { transport, now, ..self }
    }

    /// Where the host's song is, and the sample of the stream the span's first sample is.
    pub fn transport(&self) -> (&Transport, u64) {
        (&self.transport, self.now)
    }

    /// The same, with what the host sends in.
    pub fn with_host_input(self, host_input: HostInput<'a>) -> Self {
        Self { host_input, ..self }
    }

    /// Channel `channel` of what the host sends in, over the `length` samples of the span from
    /// its first, where the host sent them all ([`HostInput::at`]).
    pub fn host_input(&self, channel: usize, length: usize) -> Option<&'a [f32]> {
        self.host_input.at(channel, self.now, length)
    }

    /// The same, the keys held, by their channels, rising, and every key's note.
    pub fn with_keys(self, keys_held: &'a [usize], keys: &'a [Note]) -> Self {
        Self { keys_held, keys, ..self }
    }

    /// The notes of the keys held, by their channels, rising.
    pub fn keys_held(&self) -> impl Iterator<Item = &'a Note> + '_ {
        self.keys_held.iter().map(|&key| &self.keys[key])
    }

    /// Controller `number` of `channel`, or of any channel for none, 0 to 1.
    pub fn midi_value(&self, channel: Option<u8>, number: u8) -> f32 {
        self.midi[midi_place(channel, number)]
    }

    /// The controller at `place` ([`midi_place`]), 0 to 1.
    pub fn midi_at(&self, place: usize) -> f32 {
        self.midi[place]
    }

    /// `sounding` is the numbers of the voices to advance, rising; `notes` has a note for every
    /// voice the module has, sounding or not; `macros` is the macros' values.
    pub fn new(sounding: &'a [usize], notes: &'a [Note], macros: &'a [f32; MACROS]) -> Self {
        Self {
            sounding,
            notes,
            macros,
            patch_sounding: sounding,
            patch_notes: notes,
            midi: &NO_MIDI,
            pace: 1.0,
            transport: Transport::START,
            now: 0,
            keys_held: &[],
            keys: &[],
            host_input: HostInput::NONE,
        }
    }

    /// For a global module: its one voice and the note it is given, and besides them the
    /// patch's sounding voices and every voice's note, which [`Voices::patch_notes`] gives.
    pub fn of_patch(
        sounding: &'a [usize],
        notes: &'a [Note],
        macros: &'a [f32; MACROS],
        patch_sounding: &'a [usize],
        patch_notes: &'a [Note],
    ) -> Self {
        Self {
            sounding,
            notes,
            macros,
            patch_sounding,
            patch_notes,
            midi: &NO_MIDI,
            pace: 1.0,
            transport: Transport::START,
            now: 0,
            keys_held: &[],
            keys: &[],
            host_input: HostInput::NONE,
        }
    }

    /// The notes of the patch's sounding voices, in the order of their numbers: for a global
    /// module, every key down or ringing; for a per-voice module, its own.
    pub fn patch_notes(&self) -> impl Iterator<Item = &'a Note> + '_ {
        self.patch_sounding.iter().map(|&voice| &self.patch_notes[voice])
    }

    /// The patch's sounding voices by their numbers, rising, each with its note: for a global
    /// module that follows each note on its own, as the object-based kit does.
    pub fn patch_voices(&self) -> impl Iterator<Item = (usize, &'a Note)> + '_ {
        self.patch_sounding.iter().map(|&voice| (voice, &self.patch_notes[voice]))
    }

    /// What the host has most lately set a macro to, from 0 to 1.
    pub fn macro_value(&self, index: usize) -> f32 {
        self.macros[index]
    }

    /// The numbers of the voices to advance, rising.
    pub fn sounding(&self) -> &'a [usize] {
        self.sounding
    }

    pub fn note(&self, voice: usize) -> &'a Note {
        &self.notes[voice]
    }
}

/// Where the buffers of a module's ports are: for each port in turn, for each of its channels
/// in turn, one for each voice.
#[derive(Clone, Copy)]
pub struct Layout<'a> {
    /// For each port, the place of its first buffer among the module's.
    firsts: &'a [usize],
    voices: usize,
}

impl<'a> Layout<'a> {
    pub fn new(firsts: &'a [usize], voices: usize) -> Self {
        Self { firsts, voices }
    }

    /// The places of the first buffer of each of so many ports, for [`Layout::new`].
    pub fn firsts(channels: impl IntoIterator<Item = usize>, voices: usize) -> Vec<usize> {
        let mut next = 0;
        let firsts = channels.into_iter().map(|channels| {
            let first = next;
            next += channels * voices;
            first
        });
        firsts.collect()
    }

    fn buffer(&self, port: usize, channel: usize, voice: usize) -> usize {
        self.firsts[port] + channel * self.voices + voice
    }
}

/// One input's buffers given in another's place ([`Inputs::replacing`]): for each of its
/// channels in turn, one for each voice.
#[derive(Clone, Copy)]
struct Replaced<'a> {
    port: usize,
    buffers: &'a [Buffer],
    voices: usize,
}

/// The buffer of one channel of one voice of an input: the layout's, or the one given in its
/// place.
#[inline(always)]
fn input_buffer<'a>(
    buffers: &'a [Buffer],
    layout: &Layout<'a>,
    replaced: &Option<Replaced<'a>>,
    (port, channel, voice): (usize, usize, usize),
) -> &'a Buffer {
    match replaced {
        Some(replaced) if replaced.port == port => &replaced.buffers[channel * replaced.voices + voice],
        _ => &buffers[layout.buffer(port, channel, voice)],
    }
}

/// The input ports of a module for one span. Every buffer is as long as the span.
pub struct Inputs<'a> {
    buffers: &'a [Buffer],
    layout: Layout<'a>,
    from: usize,
    to: usize,
    replaced: Option<Replaced<'a>>,
}

impl<'a> Inputs<'a> {
    /// The span `from..to` of `buffers`.
    pub fn new(buffers: &'a [Buffer], layout: Layout<'a>, from: usize, to: usize) -> Self {
        Self { buffers, layout, from, to, replaced: None }
    }

    /// The same inputs, but that input `port` hears `buffers` in place of its own: for each of
    /// its channels in turn, one for each of `voices` voices, read over the same span. For a
    /// module built around another to change what one input of it hears and copy nothing else
    /// (engine/src/tuned.rs). The span is read where it is in every buffer, from
    /// [`Inputs::begins`], which is not their first sample where the span is one within a chunk.
    /// One input at a time: another replaces the first.
    pub fn replacing<'b>(self, port: usize, buffers: &'b [Buffer], voices: usize) -> Inputs<'b>
    where
        'a: 'b,
    {
        Inputs {
            buffers: self.buffers,
            layout: self.layout,
            from: self.from,
            to: self.to,
            replaced: Some(Replaced { port, buffers, voices }),
        }
    }

    /// Where in its buffers the span begins.
    pub fn begins(&self) -> usize {
        self.from
    }

    fn at(&self, port: usize, channel: usize, voice: usize) -> &'a [f32] {
        &input_buffer(self.buffers, &self.layout, &self.replaced, (port, channel, voice))[self.from..self.to]
    }

    /// The number of samples in the span.
    pub fn span(&self) -> usize {
        self.to - self.from
    }

    /// How many ports the body has, as [`VoiceInputs::ports`].
    pub fn ports(&self) -> usize {
        self.layout.firsts.len()
    }

    /// What a mono input hears.
    pub fn mono(&self, port: usize, voice: usize) -> &'a [f32] {
        self.at(port, 0, voice)
    }

    /// What a stereo input hears, left and right.
    pub fn stereo(&self, port: usize, voice: usize) -> [&'a [f32]; 2] {
        [0, 1].map(|channel| self.at(port, channel, voice))
    }

    /// What one channel of an input hears, of however many it has.
    pub fn channel(&self, port: usize, channel: usize, voice: usize) -> &'a [f32] {
        self.at(port, channel, voice)
    }

    /// The ports of one voice.
    pub fn voice(&self, voice: usize) -> VoiceInputs<'a> {
        VoiceInputs {
            buffers: self.buffers,
            layout: self.layout,
            voice,
            from: self.from,
            to: self.to,
            replaced: self.replaced,
        }
    }

    /// The samples `from..to` of the span, as a span of their own.
    pub fn within(&self, from: usize, to: usize) -> Inputs<'a> {
        Inputs {
            buffers: self.buffers,
            layout: self.layout,
            from: self.from + from,
            to: self.from + to,
            replaced: self.replaced,
        }
    }
}

/// The input ports of one voice of a module for one span.
pub struct VoiceInputs<'a> {
    buffers: &'a [Buffer],
    layout: Layout<'a>,
    voice: usize,
    from: usize,
    to: usize,
    replaced: Option<Replaced<'a>>,
}

impl<'a> VoiceInputs<'a> {
    /// The number of samples in the span.
    pub fn span(&self) -> usize {
        self.to - self.from
    }

    /// How many ports the body has: a module's own, and any hidden ones its minimixer adds.
    pub fn ports(&self) -> usize {
        self.layout.firsts.len()
    }

    /// What a mono input hears.
    pub fn mono(&self, port: usize) -> &'a [f32] {
        self.channel(port, 0)
    }

    /// What a stereo input hears, left and right.
    pub fn stereo(&self, port: usize) -> [&'a [f32]; 2] {
        [0, 1].map(|channel| self.channel(port, channel))
    }

    /// What one channel of a stereo input hears.
    pub fn channel(&self, port: usize, channel: usize) -> &'a [f32] {
        &input_buffer(self.buffers, &self.layout, &self.replaced, (port, channel, self.voice))[self.from..self.to]
    }

    /// What a mono input hears where it hears the same for the whole span, which a parameter
    /// nobody is moving does: the value, or nothing where it moves within the span. Exact, by
    /// [`steady`], so a module may work out once a span what it would otherwise work out for
    /// every sample, and give the same bits.
    pub fn steady(&self, port: usize) -> Option<f32> {
        steady(self.mono(port))
    }
}

/// The one value a run of samples holds, or nothing where they differ: every sample compared to
/// the first, bit for bit, which for a span of 32 is a few nanoseconds.
pub fn steady(samples: &[f32]) -> Option<f32> {
    let first = *samples.first()?;
    samples.iter().all(|sample| sample.to_bits() == first.to_bits()).then_some(first)
}

/// How many voices a cycle's program runs side by side ([`Module::tick_lanes`]).
pub const LANES: usize = 8;

/// The output ports of a module for one span, laid out as its inputs are.
pub struct Outputs<'a> {
    buffers: &'a mut [Buffer],
    layout: Layout<'a>,
    from: usize,
    to: usize,
    /// For each port, whether anything hears it; every port, where not given.
    heard: Option<&'a [bool]>,
}

impl<'a> Outputs<'a> {
    /// The span `from..to` of `buffers`.
    pub fn new(buffers: &'a mut [Buffer], layout: Layout<'a>, from: usize, to: usize) -> Self {
        Self { buffers, layout, from, to, heard: None }
    }

    /// The same, told which ports anything hears, one flag a port.
    pub fn hearing(self, heard: &'a [bool]) -> Self {
        Self { heard: Some(heard), ..self }
    }

    /// Whether anything hears `port`: a connection, or a tap. A module need not write a port
    /// nothing hears, whose buffers then hold what they held; one that does gives the same bits
    /// at every port it writes as when every port is heard.
    pub fn heard(&self, port: usize) -> bool {
        self.heard.is_none_or(|heard| heard[port])
    }

    /// The number of samples in the span.
    pub fn span(&self) -> usize {
        self.to - self.from
    }

    /// How many ports the body has, as [`VoiceInputs::ports`].
    pub fn ports(&self) -> usize {
        self.layout.firsts.len()
    }

    /// Where a mono output is written.
    pub fn mono(&mut self, port: usize, voice: usize) -> &mut [f32] {
        &mut self.buffers[self.layout.buffer(port, 0, voice)][self.from..self.to]
    }

    /// Where a stereo output is written, left and right.
    pub fn stereo(&mut self, port: usize, voice: usize) -> [&mut [f32]; 2] {
        let places = [0, 1].map(|channel| self.layout.buffer(port, channel, voice));
        let (from, to) = (self.from, self.to);
        self.buffers
            .get_disjoint_mut(places)
            .expect("the two channels of a port are two buffers")
            .map(|buffer| &mut buffer[from..to])
    }

    /// The ports of one voice.
    pub fn voice(&mut self, voice: usize) -> VoiceOutputs<'_> {
        VoiceOutputs {
            buffers: self.buffers,
            layout: self.layout,
            voice,
            from: self.from,
            to: self.to,
            heard: self.heard,
        }
    }

    /// The samples `from..to` of the span, as a span of their own.
    pub fn within(&mut self, from: usize, to: usize) -> Outputs<'_> {
        Outputs {
            buffers: self.buffers,
            layout: self.layout,
            from: self.from + from,
            to: self.from + to,
            heard: self.heard,
        }
    }
}

/// The output ports of one voice of a module for one span.
pub struct VoiceOutputs<'a> {
    buffers: &'a mut [Buffer],
    layout: Layout<'a>,
    voice: usize,
    from: usize,
    to: usize,
    heard: Option<&'a [bool]>,
}

impl VoiceOutputs<'_> {
    /// The number of samples in the span.
    pub fn span(&self) -> usize {
        self.to - self.from
    }

    /// How many ports the body has, as [`VoiceInputs::ports`].
    pub fn ports(&self) -> usize {
        self.layout.firsts.len()
    }

    /// Whether anything hears `port`, as [`Outputs::heard`].
    pub fn heard(&self, port: usize) -> bool {
        self.heard.is_none_or(|heard| heard[port])
    }

    /// Where a mono output is written.
    pub fn mono(&mut self, port: usize) -> &mut [f32] {
        &mut self.buffers[self.layout.buffer(port, 0, self.voice)][self.from..self.to]
    }

    /// Where one channel of an output is written, of however many it has.
    pub fn channel(&mut self, port: usize, channel: usize) -> &mut [f32] {
        &mut self.buffers[self.layout.buffer(port, channel, self.voice)][self.from..self.to]
    }

    /// Where three mono outputs are written, at once.
    pub fn mono_three(&mut self, first: usize, second: usize, third: usize) -> [&mut [f32]; 3] {
        let places = [first, second, third].map(|port| self.layout.buffer(port, 0, self.voice));
        let (from, to) = (self.from, self.to);
        self.buffers
            .get_disjoint_mut(places)
            .expect("three ports are three buffers")
            .map(|buffer| &mut buffer[from..to])
    }

    /// Where two mono outputs are written, at once.
    pub fn mono_pair(&mut self, first: usize, second: usize) -> [&mut [f32]; 2] {
        let places = [first, second].map(|port| self.layout.buffer(port, 0, self.voice));
        let (from, to) = (self.from, self.to);
        self.buffers.get_disjoint_mut(places).expect("two ports are two buffers").map(|buffer| &mut buffer[from..to])
    }

    /// Where a stereo output is written, left and right.
    pub fn stereo(&mut self, port: usize) -> [&mut [f32]; 2] {
        let places = [0, 1].map(|channel| self.layout.buffer(port, channel, self.voice));
        let (from, to) = (self.from, self.to);
        self.buffers
            .get_disjoint_mut(places)
            .expect("the two channels of a port are two buffers")
            .map(|buffer| &mut buffer[from..to])
    }

    /// Where the three channels of an output of three are written, at once: a module of two
    /// halves' link of three channels (Signal::Many).
    pub fn channel_three(&mut self, port: usize) -> [&mut [f32]; 3] {
        let places = [0, 1, 2].map(|channel| self.layout.buffer(port, channel, self.voice));
        let (from, to) = (self.from, self.to);
        self.buffers
            .get_disjoint_mut(places)
            .expect("the three channels of a port are three buffers")
            .map(|buffer| &mut buffer[from..to])
    }

    /// Where one channel of each of two stereo outputs is written, at once.
    pub fn channel_pair(&mut self, first: usize, second: usize, channel: usize) -> [&mut [f32]; 2] {
        let places = [first, second].map(|port| self.layout.buffer(port, channel, self.voice));
        let (from, to) = (self.from, self.to);
        self.buffers.get_disjoint_mut(places).expect("two ports are two buffers").map(|buffer| &mut buffer[from..to])
    }

    /// Where any channels of any ports are written, at once: each place a port and a channel.
    pub fn channels<const N: usize>(&mut self, places: [(usize, usize); N]) -> [&mut [f32]; N] {
        let places = places.map(|(port, channel)| self.layout.buffer(port, channel, self.voice));
        let (from, to) = (self.from, self.to);
        self.buffers
            .get_disjoint_mut(places)
            .expect("so many channels are so many buffers")
            .map(|buffer| &mut buffer[from..to])
    }

    /// Both channels of two stereo ports at once, each port's left and right.
    pub fn stereo_pair(&mut self, first: usize, second: usize) -> [[&mut [f32]; 2]; 2] {
        let places = [
            self.layout.buffer(first, 0, self.voice),
            self.layout.buffer(first, 1, self.voice),
            self.layout.buffer(second, 0, self.voice),
            self.layout.buffer(second, 1, self.voice),
        ];
        let (from, to) = (self.from, self.to);
        let [a, b, c, d] = self
            .buffers
            .get_disjoint_mut(places)
            .expect("two stereo ports are four buffers")
            .map(|buffer| &mut buffer[from..to]);
        [[a, b], [c, d]]
    }
}

/// A running module: its state for every voice it has, and the code that advances them.
///
/// A module is handed all its sounding voices at once so that it may compute several together.
/// One that has no use for that is written as a [`Voice`] and wrapped in [`Each`].
pub trait Module: Send {
    /// Advances the sounding voices by one span of between 1 and [`CHUNK`] samples.
    ///
    /// Four rules, each of which the test suite holds every module to:
    ///
    /// * The samples produced must not depend on how the stream is cut into spans. A span of 32
    ///   and 32 spans of 1 give the same bits.
    /// * Nor on which voices are advanced together. All of them at once and each by itself give
    ///   the same bits.
    /// * Every sample of every channel of every output port of every sounding voice is written.
    ///   What the ports hold beforehand is leftover from an earlier span.
    /// * Nothing is allocated, freed, locked, or waited for.
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, outputs: Outputs<'_>);

    /// Advances the voices `voices` by one sample, side by side, for a module whose spec says it
    /// ticks ([`ModuleSpec::ticks`]): `voices` are the lanes, at most [`LANES`], `notes` every
    /// voice's by its number, `inputs` what each input hears, a value for each lane of each
    /// channel of each port in the module's order, and `outputs` to be given likewise. The same
    /// bits as [`Module::process`] over a span of that one sample. Only a cycle's program calls
    /// it (docs/engine/planning.md, section 6.1), and the planner makes one only of modules that
    /// tick.
    fn tick_lanes(&mut self, voices: &[usize], notes: &[Note], inputs: &[[f32; LANES]], outputs: &mut [[f32; LANES]]) {
        let _ = (voices, notes, inputs);
        outputs.iter_mut().for_each(|output| output.fill(0.0));
    }

    /// A key has been pressed, and this voice is to play it. For a global module the voice is
    /// always 0 and every key pressed is reported. `first` is true where no key was held
    /// beforehand. What the module makes of it is its own affair: an oscillator may go back to
    /// the start of its wave, an envelope may begin again, and most modules do nothing.
    fn note_on(&mut self, voice: usize, first: bool) {
        let _ = (voice, first);
    }

    /// As [`Module::note_on`], with `now`, the sample the key went down at, counted from when
    /// the engine began: the same whatever the host's blocks; and `time_seed`, the number the
    /// engine was given to draw what is random by time from ([`crate::Engine::set_time_seed`]),
    /// 0 where none was. Most modules have no use for them, and are told the note alone; a
    /// wavetable oscillator may draw its copies' phases from them.
    fn note_on_at(&mut self, voice: usize, first: bool, now: u64, time_seed: u64) {
        let _ = (now, time_seed);
        self.note_on(voice, first);
    }

    /// The voice's note has moved to another key without a new note beginning: a glide, legato.
    /// For a global module the voice is always 0. Most modules do nothing; an envelope told to
    /// may begin again.
    fn note_moved(&mut self, voice: usize) {
        let _ = voice;
    }

    /// The voice's trigger has opened, for a module retriggered by its trigger ([`Triggered`]):
    /// it begins again as a note that restarts it would begin it, before the sample at which the
    /// trigger opened.
    fn restart(&mut self, voice: usize) {
        let _ = voice;
    }

    /// Whether the voice has more to say after its key is released. A voice is kept sounding
    /// while its key is held or any of its modules holds it, and an envelope holds it until its
    /// release has run out. A global module is never asked.
    fn holds(&self, voice: usize) -> bool {
        let _ = voice;
        false
    }

    /// Whether it holds the voice of its own accord, which tells a chain of partials that what
    /// comes in after the key still belongs to the voice (`Note::held`): as `holds`, but for a
    /// chain, whose delays hold the voice by what they hear and would else hear for ever.
    fn holds_of_itself(&self, voice: usize) -> bool {
        self.holds(voice)
    }

    /// The voice has been let go: its key is up and nothing holds it, or it was taken and has
    /// faded out. It is not advanced again until a note is given to it, and whatever still rings
    /// in it is to be stilled now, or the voice's next note would begin with the last one's
    /// ringing at the new note's pitch: a string and a resonator forget what they hold. Most
    /// modules do nothing. A global module is never told.
    fn voice_ended(&mut self, voice: usize) {
        let _ = voice;
    }

    /// Hands over, and forgets, what the module has to tell the player since it was last asked.
    /// Asked after every span, of a module whose spec says it reports; nothing is allocated.
    fn report(&mut self, out: &mut dyn FnMut(Report)) {
        let _ = out;
    }

    /// Where one of the module's inputs rests has been set, or is as a plan begins: `port` is the
    /// input by the module's own number for it, whichever of its bodies hears it. Told to a body
    /// that plays for all voices, so that the whole half of a module of two halves knows where
    /// the inputs of its voice half rest, which it does not hear: an instrument kit's
    /// sympathetic strings are tuned by its strings' decays. It is the rest that is told, where
    /// it is going and not on its way there, and never what is connected. Nothing is allocated.
    fn rest_moved(&mut self, port: usize, value: f32) {
        let _ = (port, value);
    }

    /// A chunk of the stream begins: told, before anything played then, to a module whose spec
    /// asks ([`ModuleSpec::chunked`]), where every chunk begins. A choice's levels turn towards
    /// the option chosen only here, so that whether an option is silent is known for the whole
    /// chunk before it is run (docs/engine/planning.md, section 9).
    fn chunk_begins(&mut self) {}

    /// The value output `port` gives exactly, for every voice, throughout the chunk now
    /// beginning, where it holds one; asked once the module has been told it begins. Nothing is
    /// allocated.
    fn held(&self, port: usize) -> Option<f32> {
        let _ = port;
        None
    }

    /// The module stood still while nothing heard it, and is heard again (docs/engine/planning.md,
    /// section 9): whatever still rings in it is to be forgotten, as a voice ended forgets, so that
    /// what it held before it stood still is not heard again. Nothing is allocated.
    /// Takes a sample in place of the one it is playing, as it plays (Rory, 11 December 2026):
    /// a sampler's audio changed with no new plan, so that no note is cut and each voice reads
    /// on from where it was, in a sample that may be longer or shorter. The audio thread calls
    /// it, so it neither allocates nor frees: every reference to the sample it had is handed
    /// to `was`, to be dropped on the editing side. A module that plays no sample does nothing,
    /// and one that wraps another passes it on.
    fn take_sample(
        &mut self,
        sample: &std::sync::Arc<calmsynth_dsp::sample::Prepared>,
        was: &mut dyn FnMut(std::sync::Arc<calmsynth_dsp::sample::Prepared>),
    ) {
        let _ = (sample, was);
    }

    fn forget(&mut self) {}
}

/// One voice of a module, for modules that compute their voices one at a time.
pub trait Voice: Send {
    /// As [`Module::process`], for the one voice.
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, outputs: VoiceOutputs<'_>);

    /// As [`Module::tick_lanes`], for the one voice, in lane `lane` of the inputs and outputs.
    fn tick(&mut self, note: &Note, inputs: &[[f32; LANES]], lane: usize, outputs: &mut [[f32; LANES]]) {
        let _ = (note, inputs, lane, outputs);
    }

    /// As [`Module::note_on`].
    fn note_on(&mut self, first: bool) {
        let _ = first;
    }

    /// As [`Module::note_moved`].
    fn note_moved(&mut self) {}

    /// As [`Module::restart`].
    fn restart(&mut self) {}

    /// As [`Module::holds`].
    fn holds(&self) -> bool {
        false
    }

    /// As [`Module::holds_of_itself`].
    fn holds_of_itself(&self) -> bool {
        self.holds()
    }

    /// As [`Module::voice_ended`].
    fn ended(&mut self) {}

    /// As [`Module::report`].
    fn report(&mut self, out: &mut dyn FnMut(Report)) {
        let _ = out;
    }

    /// As [`Module::chunk_begins`].
    fn chunk_begins(&mut self) {}

    /// As [`Module::held`], for the one voice.
    fn held(&self, port: usize) -> Option<f32> {
        let _ = port;
        None
    }

    /// As [`Module::forget`]: what a voice ended forgets, unless the voice says otherwise.
    fn forget(&mut self) {
        self.ended();
    }

    /// As [`Module::take_sample`].
    fn take_sample(
        &mut self,
        sample: &std::sync::Arc<calmsynth_dsp::sample::Prepared>,
        was: &mut dyn FnMut(std::sync::Arc<calmsynth_dsp::sample::Prepared>),
    ) {
        let _ = (sample, was);
    }
}

/// A module made of so many voices, each advanced by itself.
pub struct Each<V> {
    voices: Vec<V>,
}

impl<V: Voice + 'static> Each<V> {
    /// How many bytes [`Each::build`] allocates, beyond what `make` does.
    pub const fn memory(voices: usize) -> usize {
        size_of::<Self>() + voices * size_of::<V>()
    }

    pub fn build(voices: usize, make: impl FnMut() -> V) -> Box<dyn Module> {
        let mut each = Vec::with_capacity(voices);
        each.extend(std::iter::repeat_with(make).take(voices));
        Box::new(Self { voices: each })
    }
}

impl<V: Voice> Module for Each<V> {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        for &voice in voices.sounding() {
            self.voices[voice].process(voices.note(voice), inputs.voice(voice), outputs.voice(voice));
        }
    }

    fn tick_lanes(&mut self, voices: &[usize], notes: &[Note], inputs: &[[f32; LANES]], outputs: &mut [[f32; LANES]]) {
        for (lane, &voice) in voices.iter().enumerate() {
            self.voices[voice].tick(&notes[voice], inputs, lane, outputs);
        }
    }

    fn note_on(&mut self, voice: usize, first: bool) {
        self.voices[voice].note_on(first);
    }

    fn note_moved(&mut self, voice: usize) {
        self.voices[voice].note_moved();
    }

    fn restart(&mut self, voice: usize) {
        self.voices[voice].restart();
    }

    fn holds(&self, voice: usize) -> bool {
        self.voices[voice].holds()
    }

    fn holds_of_itself(&self, voice: usize) -> bool {
        self.voices[voice].holds_of_itself()
    }

    fn voice_ended(&mut self, voice: usize) {
        self.voices[voice].ended();
    }

    fn report(&mut self, out: &mut dyn FnMut(Report)) {
        for voice in &mut self.voices {
            voice.report(out);
        }
    }

    fn chunk_begins(&mut self) {
        for voice in &mut self.voices {
            voice.chunk_begins();
        }
    }

    fn held(&self, port: usize) -> Option<f32> {
        let (first, rest) = self.voices.split_first()?;
        let value = first.held(port)?;
        rest.iter()
            .all(|voice| voice.held(port).is_some_and(|other| other.to_bits() == value.to_bits()))
            .then_some(value)
    }

    fn take_sample(
        &mut self,
        sample: &std::sync::Arc<calmsynth_dsp::sample::Prepared>,
        was: &mut dyn FnMut(std::sync::Arc<calmsynth_dsp::sample::Prepared>),
    ) {
        for voice in &mut self.voices {
            voice.take_sample(sample, was);
        }
    }

    fn forget(&mut self) {
        for voice in &mut self.voices {
            voice.forget();
        }
    }
}

/// A module begun again by a trigger, a gate input of its own, in place of by notes: at each
/// sample at which a voice's trigger opens, the module is told to restart that voice before it
/// plays the sample. Its span is cut at each opening and played piece by piece, which gives the
/// same samples as a sample at a time, as a module gives the same whatever its spans.
pub struct Triggered {
    inner: Box<dyn Module>,
    /// The trigger's input, by the module's own number.
    port: usize,
    /// Each voice's trigger, as heard, and the note number it last heard where it hears them.
    /// The numbers are there whether it hears them or not: whether it does is a matter of what
    /// is connected, which a spec declaring its memory does not know.
    heard: Box<[Gate]>,
    numbers: Box<[f32]>,
    numbered: bool,
}

impl Triggered {
    /// How many bytes [`Triggered::wrap`] allocates, beyond what the module it wraps does.
    pub const fn memory(voices: usize) -> usize {
        size_of::<Self>() + voices * (size_of::<Gate>() + size_of::<f32>())
    }

    /// `inner`, of `voices` voices, begun again by its input `port`, which hears note numbers
    /// where `numbered` says, a change from one to another beginning it again as an opening does.
    pub fn wrap(inner: Box<dyn Module>, port: usize, voices: usize, numbered: bool) -> Box<dyn Module> {
        Box::new(Self {
            inner,
            port,
            heard: vec![Gate::default(); voices].into_boxed_slice(),
            numbers: vec![0.0; voices].into_boxed_slice(),
            numbered,
        })
    }

    /// Hears a voice's next sample, and says whether it begins the voice again.
    fn hear(gate: &mut Gate, number: Option<&mut f32>, sample: f32) -> bool {
        let opened = gate.hear(sample);
        match number {
            Some(number) => {
                let changed = sample != *number && sample != 0.0 && *number != 0.0;
                *number = sample;
                opened || changed
            }
            None => opened,
        }
    }

    /// Whether no voice's trigger can open within the span: each holds one value, on the side of
    /// its gate that its gate is on.
    fn still(&self, voices: &Voices<'_>, inputs: &Inputs<'_>) -> bool {
        voices.sounding().iter().all(|&voice| {
            let gate = self.heard[voice];
            steady(inputs.mono(self.port, voice)).is_some_and(|value| {
                let number = self.numbers[voice];
                let same = !self.numbered || number == value || value == 0.0 || number == 0.0;
                same && if gate.open { value >= GATE_CLOSES } else { value < GATE_OPENS }
            })
        })
    }
}

impl Module for Triggered {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        let span = inputs.span();
        if self.still(voices, &inputs) {
            self.inner.process(voices, inputs, outputs);
            return;
        }
        // `played`, the first sample not yet played; `listened`, the first not yet heard.
        let (mut played, mut listened) = (0, 0);
        loop {
            // The first sample at or after `listened` at which any voice's trigger opens.
            let mut cut = span;
            for &voice in voices.sounding() {
                let (mut gate, trigger) = (self.heard[voice], inputs.mono(self.port, voice));
                let mut number = self.numbered.then(|| self.numbers[voice]);
                if let Some(at) = (listened..cut).find(|&n| Self::hear(&mut gate, number.as_mut(), trigger[n])) {
                    cut = at;
                }
            }
            for &voice in voices.sounding() {
                let trigger = inputs.mono(self.port, voice);
                for &sample in &trigger[listened..cut] {
                    let number = self.numbered.then(|| &mut self.numbers[voice]);
                    Self::hear(&mut self.heard[voice], number, sample);
                }
            }
            if cut > played {
                self.inner.process(voices, inputs.within(played, cut), outputs.within(played, cut));
                played = cut;
            }
            if cut == span {
                return;
            }
            for &voice in voices.sounding() {
                let number = self.numbered.then(|| &mut self.numbers[voice]);
                if Self::hear(&mut self.heard[voice], number, inputs.mono(self.port, voice)[cut]) {
                    self.inner.restart(voice);
                }
            }
            listened = cut + 1;
        }
    }

    fn note_on(&mut self, voice: usize, first: bool) {
        self.inner.note_on(voice, first);
    }

    fn note_on_at(&mut self, voice: usize, first: bool, now: u64, time_seed: u64) {
        self.inner.note_on_at(voice, first, now, time_seed);
    }

    fn note_moved(&mut self, voice: usize) {
        self.inner.note_moved(voice);
    }

    fn restart(&mut self, voice: usize) {
        self.inner.restart(voice);
    }

    fn holds(&self, voice: usize) -> bool {
        self.inner.holds(voice)
    }

    fn holds_of_itself(&self, voice: usize) -> bool {
        self.inner.holds_of_itself(voice)
    }

    /// The voice's trigger is forgotten with it, so that its next note hears the trigger afresh.
    fn voice_ended(&mut self, voice: usize) {
        self.heard[voice] = Gate::default();
        self.numbers[voice] = 0.0;
        self.inner.voice_ended(voice);
    }

    fn report(&mut self, out: &mut dyn FnMut(Report)) {
        self.inner.report(out);
    }

    fn rest_moved(&mut self, port: usize, value: f32) {
        self.inner.rest_moved(port, value);
    }

    fn chunk_begins(&mut self) {
        self.inner.chunk_begins();
    }

    fn held(&self, port: usize) -> Option<f32> {
        self.inner.held(port)
    }

    fn take_sample(
        &mut self,
        sample: &std::sync::Arc<calmsynth_dsp::sample::Prepared>,
        was: &mut dyn FnMut(std::sync::Arc<calmsynth_dsp::sample::Prepared>),
    ) {
        self.inner.take_sample(sample, was);
    }

    fn forget(&mut self) {
        self.heard.fill(Gate::default());
        self.inner.forget();
    }
}

/// What a document holds for each module: what it costs, known before it is built, and the means
/// to build it.
pub trait ModuleSpec: Debug + Send + Sync {
    fn name(&self) -> &'static str;

    /// Whether every patch has one of this kind and only one: the output, the voice sum, and
    /// the note. The controller's gestures neither remove nor add one, and it is named without a
    /// number.
    fn is_core(&self) -> bool {
        false
    }

    /// Whether this is a modulation, which the controller's gestures make and remove along
    /// with the connections through it.
    fn is_modulation(&self) -> bool {
        false
    }

    /// What a module of this kind is called when it is added, before its number: "waves", of
    /// "waves1". The number follows with no space (Rory, 2 October 2026), so it does not end in a
    /// digit, which would be heard as part of the number. Unless a kind says otherwise, its title
    /// in lower case: "korg 35" of "Korg 35 (Surge XT)".
    fn short_name(&self) -> &'static str {
        crate::kinds::stem(self.name())
    }

    /// Its settings, as they stand.
    fn settings(&self) -> Vec<crate::settings::Setting> {
        Vec::new()
    }

    /// The semitones the pitch wheel bends every note at its ends, where this is the note,
    /// which says it; nothing for every other kind.
    fn bend_range(&self) -> Option<f32> {
        None
    }

    /// Where the mod wheel is until it is moved, where this is the note, which says it; nothing
    /// for every other kind.
    fn wheel_start(&self) -> Option<f32> {
        None
    }

    /// Where the notes' random values begin, where this is the note, which says it; nothing for
    /// every other kind.
    fn note_seed(&self) -> Option<NoteSeed> {
        None
    }

    /// How many channels of notes it gives, where it is a source of notes (docs/ideas.md, section
    /// 2.3), each module after it copied once for each; nothing for every other kind.
    fn note_channels(&self) -> Option<usize> {
        None
    }

    /// Whether, as a source of notes, it gives the keys the host plays, a channel each, as MIDI
    /// notes does; a source that does not plays every channel always, each hearing the keys'
    /// latest note as its root (docs/engine/voices.md, section 2.4).
    fn plays_keys(&self) -> bool {
        false
    }

    /// How many sources of notes it joins, where it is a stack (engine/src/modules/notes/stack.rs):
    /// source k's block of inputs is its pitch, gate, velocity, and pressure, 4k to 4k + 3, and
    /// each of its channels carries one note of one source, given out as notes begin.
    fn stacked_sources(&self) -> usize {
        0
    }

    /// Whether every voice of it hears what comes from its own voices as one, as from another
    /// group's voices: summed, or a modulation's newest, the same for every voice. For a module
    /// whose voices are worked out together, each from what its first hears, as the arpeggiator's
    /// channels are: what one voice hears from its own would otherwise differ from what another
    /// does, and a shard holding other voices than the first would play otherwise than the whole
    /// (docs/engine/planning.md, section 5.1).
    fn hears_its_voices_as_one(&self) -> bool {
        false
    }

    /// How its group's notes become voices, where this is the note, which holds it; nothing for
    /// every other kind.
    fn voice_settings(&self) -> Option<crate::polyphony::VoiceSettings> {
        None
    }

    /// The same note with other voice settings; nothing for every other kind.
    fn with_voice_settings(&self, voices: crate::polyphony::VoiceSettings) -> Option<std::sync::Arc<dyn ModuleSpec>> {
        let _ = voices;
        None
    }

    /// The settings the module keeps but does not use as the others stand, by name, which the
    /// controller and the command line pass over.
    fn unused_settings(&self) -> Vec<&'static str> {
        Vec::new()
    }

    /// As [`ModuleSpec::unused_settings`], with those passed over as its inputs rest in the
    /// patch, `rests` in the order of its inputs: a granular module's custom octaves its pitch
    /// spread does not reach.
    fn unused_settings_resting(&self, rests: &[f32]) -> Vec<&'static str> {
        let _ = rests;
        self.unused_settings()
    }

    /// How far Ctrl+Up and Ctrl+Down move a number setting, by its name; none for one they do
    /// not move.
    fn setting_nudge(&self, name: &str) -> Option<f64> {
        let _ = name;
        None
    }

    /// Whether a module of this kind has things to tell the player, which the engine asks for
    /// after every span; see [`Module::report`].
    fn reports(&self) -> bool {
        false
    }

    /// The control it is, where it is a flow's control (engine/src/modules/flows/control.rs), for the
    /// editing side to read whole.
    fn as_control(&self) -> Option<&crate::modules::Control> {
        None
    }

    /// Whether it is an oscillator, whose voicing a new one inserted beside it takes.
    fn is_oscillator(&self) -> bool {
        false
    }

    /// As it is made when inserted free of anything, where that differs: an oscillator with no
    /// key tracking, at 2 Hz, running free, ready to modulate, and so for all voices.
    fn freed(&self) -> Option<std::sync::Arc<dyn ModuleSpec>> {
        None
    }

    /// As it is made when inserted into a path of sound, between or before, where that differs: a
    /// sample and hold holds the sound it is put in.
    fn threaded(&self) -> Option<std::sync::Arc<dyn ModuleSpec>> {
        None
    }

    /// The input whose signal it makes another signal of, though the input is not for sound: a
    /// formula's x. Inserted into a path, between, before, or before an output, it takes up what
    /// went there by this input, as another module does by its input for sound, and deleted, its
    /// path is joined again. What it declares its output reaches is worked out from the shape and
    /// not only a sound's -1 to 1, so a modulation it is put before takes its ends.
    fn shapes(&self) -> Option<usize> {
        None
    }

    /// As it is made when inserted where it hears signals from `lowest` to `highest`, where that
    /// differs: a formula's range is -1 to 1 before anything that goes below 0.
    fn hearing(&self, lowest: f32, highest: f32) -> Option<std::sync::Arc<dyn ModuleSpec>> {
        let _ = (lowest, highest);
        None
    }

    /// Whether its outputs of sound are one sound in parts, which add up to it: the band
    /// splitter's bands. Inserted into a path of sound, between or before, such a module gives
    /// the sound on from every one of them and not its first alone (Rory, 2 December 2026), so
    /// that what is heard is the sound as it was until a band is taken elsewhere. Not for a
    /// module whose other outputs are the same sound again, a supertap's taps beside its mix:
    /// they would be heard twice over.
    fn gives_parts(&self) -> bool {
        false
    }

    /// The wavetables it plays, each with the name of the setting that chooses it, for a saved
    /// patch to carry.
    fn tables(&self) -> Vec<(&'static str, std::sync::Arc<calmsynth_dsp::wavetable::Wavetable>)> {
        Vec::new()
    }

    /// The samples it plays, for a saved patch to carry.
    fn samples(&self) -> Vec<crate::samples::CarriedSample> {
        Vec::new()
    }

    /// The same module with one setting changed.
    fn with_setting(
        &self,
        name: &str,
        change: &crate::settings::SettingChange,
    ) -> Result<std::sync::Arc<dyn ModuleSpec>, crate::document::EditError> {
        let _ = (name, change);
        Err(crate::document::EditError::NoSuchSetting)
    }

    /// The same module with one of its points split in two or taken out, for a kind that has
    /// points: an MSEG. `rests` is where each of its inputs rests in the patch, which the new
    /// module takes for its own; with it comes where each of the old inputs is among the new
    /// one's, or nothing for one that is gone.
    fn reshaped(
        &self,
        change: crate::settings::Reshape,
        rests: &[f32],
    ) -> Result<(std::sync::Arc<dyn ModuleSpec>, Vec<Option<usize>>), crate::document::EditError> {
        let _ = (change, rests);
        Err(crate::document::EditError::NoPoints)
    }

    /// The same module with its sample's audio replaced while it plays: the spec the document
    /// then holds, and the sample prepared, for [`Module::take_sample`]. None, as most specs
    /// have it, and for a change that is to build the module anew: a sample newly chosen, whose
    /// points start again, or a first sample.
    fn with_sample_playing(
        &self,
        change: &crate::samples::SampleChange,
    ) -> Option<(std::sync::Arc<dyn ModuleSpec>, std::sync::Arc<calmsynth_dsp::sample::Prepared>)> {
        let _ = change;
        None
    }

    /// The same module with one setting changed, where the change moves its inputs to other
    /// places: a superfilter's count of snapshots, whose ports are its filters' snapshots in
    /// turn. As [`ModuleSpec::reshaped`], `rests` is where each input rests in the patch, which
    /// the new module takes for its own, and with it comes where each old input is among the
    /// new ones. None, as most specs have it, for a change [`ModuleSpec::with_setting`] makes.
    #[allow(clippy::type_complexity)]
    fn with_setting_moving(
        &self,
        name: &str,
        change: &crate::settings::SettingChange,
        rests: &[f32],
    ) -> Option<Result<(std::sync::Arc<dyn ModuleSpec>, Vec<Option<usize>>), crate::document::EditError>> {
        let _ = (name, change, rests);
        None
    }

    /// How the wavetable editor reads the module's table (`TableReads`): as waves, unless the
    /// module reads it as filter responses or curves.
    fn table_reads(&self) -> crate::settings::TableReads {
        crate::settings::TableReads::Wave
    }

    /// The options of a choice Randomize draws from, by their number from 0, an option given
    /// more than once drawn as often more: a superfilter's types, mostly bells. None, as most
    /// specs have it, for every option but the formula, alike (rolling::drawn_options).
    fn drawn_options(&self, setting: &str) -> Option<Vec<usize>> {
        let _ = setting;
        None
    }

    /// The inputs whose rests a patch forgets when this setting is changed so, for the rests
    /// the changed module gives them to be heard: a sampler's points, from a newly chosen sample.
    fn forgets_rests(&self, name: &str, change: &crate::settings::SettingChange) -> Vec<usize> {
        let _ = (name, change);
        Vec::new()
    }

    /// Code to be compiled for it, where it is the code module: its text and its variables as
    /// they stand, for the editing side to compile after every change to it and hand back by
    /// [`SettingChange::Code`](crate::settings::SettingChange::Code) on its setting "code".
    fn code_source(&self) -> Option<crate::modules::CodeSource> {
        None
    }

    /// Where each of `before`'s outputs is among this one's, or nothing for one that is gone,
    /// where a setting moved them, as a code module's variables made outputs or not do; none, as
    /// most specs have it, where its outputs are as they were.
    fn outputs_moved(&self, _before: &dyn ModuleSpec) -> Option<Vec<Option<usize>>> {
        None
    }

    /// The module's own inputs, which every kind says.
    fn own_inputs(&self) -> Vec<Input>;

    /// Every input: the module's own, then its minimixer's where its kind has one
    /// (engine/src/minimixer.rs). Not to be said otherwise by a kind.
    fn inputs(&self) -> Vec<Input> {
        let mut inputs = self.own_inputs();
        if crate::minimixer::mixed_kind(self.name())
            && let Some(shape) = crate::minimixer::Shape::of(self.name(), &inputs, &self.outputs())
        {
            inputs.extend(shape.inputs());
        }
        inputs
    }

    /// The module's minimixer, where its kind has one, whether or not it is in use.
    fn minimixer(&self) -> Option<crate::minimixer::Shape> {
        crate::minimixer::Shape::of(self.name(), &self.own_inputs(), &self.outputs())
    }

    /// The spec as it is with the patch's rests, one for each input in order, where what it
    /// builds depends on them: the instrument kit evens its keys by measuring itself, and
    /// measures itself as the patch has it. None, as most specs have it, is the spec as it is.
    /// Called by the planner as it builds, so a rest moved while a module plays is taken up
    /// when the module is next built.
    fn at_rests(&self, rests: &[f32]) -> Option<std::sync::Arc<dyn ModuleSpec>> {
        let _ = rests;
        None
    }

    fn outputs(&self) -> Vec<Output>;

    /// Whether a modulation made from this module keeps its line as the module's outputs change
    /// their range: where a setting changes what an output's signal means, as a macro's range
    /// does, every modulation from it is given the new ends and the minimum and maximum its line
    /// reaches at them, so that each value of the signal is heard as it was before
    /// ([`Document::replace`](crate::Document::replace)).
    fn modulations_follow_range(&self) -> bool {
        false
    }

    /// Whether the modulations made from this module keep their ends when it replaces `before`,
    /// though its outputs' ranges move: where the change is to what the signal is, not to what it
    /// means, as a DSP code module's code is, so that the change is heard through them rather than
    /// mapped back onto the same minimum and maximum
    /// ([`Document::replace`](crate::Document::replace)).
    fn keeps_modulation_ends(&self, before: &dyn ModuleSpec) -> bool {
        let _ = before;
        false
    }

    /// The lowest and highest an output reaches, given where each of the module's inputs rests
    /// in the patch, in the order of [`ModuleSpec::inputs`]: what the output declares, unless
    /// the range depends on the rests, as a map's does on its entries' outs. A modulation made
    /// from the output takes its ends from this, and the patch message says it.
    fn output_range(&self, port: usize, rests: &[f32]) -> (f32, f32) {
        let _ = rests;
        self.outputs().get(port).map_or((0.0, 0.0), |output| (output.lowest, output.highest))
    }

    /// What a module of this kind is when it is added to a patch.
    fn voicing(&self) -> Voicing;

    /// Whether the patch may say otherwise. The output is global and that is that.
    fn voicing_is_fixed(&self) -> bool {
        false
    }

    /// Whether a module of this kind is told where every chunk begins ([`Module::chunk_begins`]).
    fn chunked(&self) -> bool {
        false
    }

    /// Pairs of inputs, a level and a sound, each by the module's own number: while the level
    /// hears exactly 0, every output is 0 whatever the sound, as a gain's amplitude silences its
    /// audio. What feeds only such a sound may stand still while its level is 0
    /// (docs/engine/planning.md, section 9).
    fn silences(&self) -> Vec<(usize, usize)> {
        Vec::new()
    }

    /// Whether every output, at every sample, is worked out from the inputs at that sample and
    /// the note alone, whatever came before and whenever it is: a modulation, a gain. Where every
    /// input of such a module stands still through a span, the engine runs it for the span's
    /// first sample alone and takes that sample for the span (docs/engine/planning.md, section
    /// 5.4).
    fn pure(&self) -> bool {
        false
    }

    /// Whether a module of this kind may be advanced a sample at a time by [`Module::tick`],
    /// which a loop it is on then does, without the general step (docs/engine/planning.md,
    /// section 6.1).
    fn ticks(&self) -> bool {
        false
    }

    /// The modulation it is, where it is one, for the planner to read its lowest.
    fn as_modulation(&self) -> Option<&crate::modules::Modulation> {
        None
    }

    /// The autostack metamodule it is, where it is one, for what it says of its copies.
    fn as_stacker(&self) -> Option<&crate::modules::Stacker> {
        None
    }

    /// What it governs, where it is a metamodule (docs/engine/metamodules.md): a module that
    /// changes how the modules its meta output is connected to are played, and gives no signal a
    /// player connects. Nothing for every other kind.
    fn governs(&self) -> Option<Governs> {
        None
    }

    /// Whether this is a flow that plays everything within it for all voices, whatever each
    /// module's own voicing says (docs/engine/flows.md, section 1).
    fn plays_within_for_all_voices(&self) -> bool {
        false
    }

    /// Whether this is a flow with voices of its own, a group (docs/ideas.md, section 2): its
    /// notes become voices as the note within it says.
    fn owns_voices(&self) -> bool {
        false
    }

    /// Where this is a flow that says how many times the host's rate everything within it runs
    /// at (docs/engine/flows.md, section 9), that oversampling; nothing for one that leaves it to
    /// the flow around it, and for every other kind.
    fn oversamples_within(&self) -> Option<calmsynth_dsp::oversample::Factor> {
        None
    }

    /// Whether this is where the voices are summed: a module that is per voice within, and
    /// whose outputs give the sum of its sounding voices, added in the order of their numbers.
    fn sums_voices(&self) -> bool {
        false
    }

    /// For a module of two halves ([`Half`]): how many channels the hidden link from its voice
    /// half to its whole half carries, one or two. 0 for a module of one half, which every module
    /// is unless it says otherwise. A module of two halves is per voice in the patch and its
    /// voicing is fixed; the planner makes two bodies of it, and [`half_ports`] says how each is
    /// laid out.
    fn link_channels(&self) -> usize {
        0
    }

    /// How many samples late the whole half's outputs are, beyond the voice half's, for a module
    /// of two halves.
    fn whole_latency(&self, config: &EngineConfig) -> usize {
        let _ = config;
        0
    }

    /// How many bytes [`ModuleSpec::build_whole`] allocates, for a module of two halves;
    /// [`ModuleSpec::memory`] is then the voice half's.
    fn whole_memory(&self, config: &EngineConfig) -> usize {
        let _ = config;
        0
    }

    /// Builds the whole half of a module of two halves, one voice, as it is before its first
    /// note. Never called for a module of one half.
    fn build_whole(&self, config: &EngineConfig) -> Box<dyn Module> {
        let _ = config;
        unreachable!("a module of one half has no whole half to build")
    }

    /// How many samples late the module's output is, for the life of the module.
    /// For a module of partials (docs/engine/partials.md), one voice of what it does within a
    /// chain; nothing for any other.
    /// It is given the capacity of its chain's lists, which any state it keeps for each slot
    /// is made to hold.
    fn partial_unit(&self, config: &EngineConfig, capacity: usize) -> Option<Box<dyn crate::partials::Unit>> {
        let _ = (config, capacity);
        None
    }

    /// Bytes [`ModuleSpec::partial_unit`] allocates for a chain of `capacity` slots.
    fn partial_unit_memory(&self, config: &EngineConfig, capacity: usize) -> usize {
        let _ = (config, capacity);
        0
    }

    /// For a module of partials that makes them of sound coming in: the input, by the module's
    /// own number, that its unit hears every sample, both sides ([`crate::partials::Unit::listen`]),
    /// where every other input of a chain's member is taken once a frame. Nothing for any other.
    fn partial_listens(&self) -> Option<usize> {
        None
    }

    /// For a render of partials, how many slots it asks its chain's lists to hold
    /// (docs/engine/partials.md, section 10.1); nothing for any other module.
    fn partials_capacity(&self) -> Option<usize> {
        None
    }

    fn latency(&self, config: &EngineConfig) -> usize;

    /// How many bytes [`ModuleSpec::build`] allocates. Anything sized by a parameter is sized by
    /// the most that parameter can reach.
    fn memory(&self, config: &EngineConfig, voices: usize) -> usize;

    /// Builds the module with the voices `voices` numbers, each as it is before its first note.
    /// What the spec says of where a voice starts from, such as the phase of an oscillator, is
    /// taken up here and nowhere else.
    fn build(&self, config: &EngineConfig, voices: Numbering) -> Box<dyn Module>;
}
