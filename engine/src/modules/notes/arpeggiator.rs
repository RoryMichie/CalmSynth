//! The arpeggiator: the keys held, played one at a time, a step each, by the host's tempo.
//!
//! It is a source of notes (docs/engine/voices.md, section 2.4): each note it plays is on a
//! channel of its own for its note length, so notes may overlap, and a group whose note's inputs
//! are cabled from it plays its notes in place of the keys (section 2.2). Its voicing is per
//! input note, and fixed.
//!
//! Its octaves, pattern, and the pattern's steps are inputs rather than settings, so that a
//! flow's controls can drive them and anything can move them. Each of its modules, one in each
//! shard, works out every channel from what its first channel hears, so every channel hears the
//! same: what comes from its own channels is heard as from another group's, summed, or a
//! modulation's first channel (`ModuleSpec::hears_its_voices_as_one`). Its walk through the keys
//! follows RMPx's arpeggiator, which CalmSynth-Factory's RMPx CL needs note for note.
//!
//! Tested in testing/tests/sequencers.rs: every mode's order at two octaves, keys pressed out of
//! order, a pattern's off step, and a group playing its notes as the same keys played, to the bit,
//! in any blocks, as the reference, and split among shards, fed by its own channels too
//! (`an_arpeggiator_fed_by_its_own_channels_plays_the_same_split`).
//!
//! Open: orders by pitch (up, down, random) beside the order pressed, but for the pedal, chord,
//! and lowest modes; notes held by the pedal are not held keys to it.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Combines, EngineConfig, Input, Inputs, Module, ModuleSpec, Numbering, Output, Outputs, Voices, Voicing, lasting,
};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::{TIMINGS, following};

/// The order the arpeggiator walks the keys held, every key at each octave before the next
/// octave up, the keys in the order they were pressed: forward, back, or there and back, turning
/// at the ends without playing them twice, or playing them twice; or off, the keys played as
/// they are held. Or by pitch, at one octave: the lowest key between each of the others going up
/// (pedal up) or down (pedal down), every key at once (chord), or the lowest alone (lowest), as
/// Tone2 Electra X's Pop, Pop2, Chordgate, and Chord root play them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArpMode {
    Off,
    Forward,
    Back,
    ForwardAndBack,
    BackAndForward,
    ForwardAndBackEndsTwice,
    BackAndForwardEndsTwice,
    PedalUp,
    PedalDown,
    Chord,
    Lowest,
}

const MODES: [ArpMode; 11] = [
    ArpMode::Off,
    ArpMode::Forward,
    ArpMode::Back,
    ArpMode::ForwardAndBack,
    ArpMode::BackAndForward,
    ArpMode::ForwardAndBackEndsTwice,
    ArpMode::BackAndForwardEndsTwice,
    ArpMode::PedalUp,
    ArpMode::PedalDown,
    ArpMode::Chord,
    ArpMode::Lowest,
];
const MODE_NAMES: &[&str] = &[
    "off",
    "forward",
    "back",
    "forward and back",
    "back and forward",
    "forward and back, ends twice",
    "back and forward, ends twice",
    "pedal up",
    "pedal down",
    "chord",
    "lowest",
];

/// How a chord's numbers count: in semitones; in steps of the major scale of C, a key off the
/// scale taken as the one above it on it for its chord's shape; or in steps of Tone2 Electra X's
/// triads, as the major scale's but for each key its own third and the fifth always perfect
/// ([`ELECTRA_THIRDS`]).
const CHORD_COUNTS: &[&str] = &["semitones", "steps of the major scale", "steps of Electra's triads"];

/// Electra X's chords' third above each key, C to B, in semitones, measured: the major scale's on
/// the white keys, minor on C sharp, D sharp, F sharp, and G sharp, and major on B flat.
pub const ELECTRA_THIRDS: [i32; 12] = [4, 3, 3, 3, 3, 4, 3, 4, 3, 3, 4, 3];
/// The most notes in a chord.
pub const CHORD_NOTES: usize = 8;

/// A chord: up to eight numbers, as written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Chord {
    pub notes: [i8; CHORD_NOTES],
    pub count: usize,
}

impl Chord {
    /// Numbers from -48 to 48, separated by spaces or commas, up to eight; nothing for none.
    pub fn parse(text: &str) -> Option<Self> {
        let mut chord = Self::default();
        for word in text.split(|c: char| c == ',' || c.is_whitespace()).filter(|w| !w.is_empty()) {
            let n: i8 = word.parse().ok()?;
            if !(-48..=48).contains(&n) || chord.count == CHORD_NOTES {
                return None;
            }
            chord.notes[chord.count] = n;
            chord.count += 1;
        }
        Some(chord)
    }

    pub fn text(&self) -> String {
        self.notes[..self.count].iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ")
    }

    /// The key `n` of the chord's numbers away from `key`, counting as [`CHORD_COUNTS`] has it
    /// by `counts`: semitones, steps of the major scale, or of Electra's triads.
    pub fn key(key: u8, n: i8, counts: usize) -> i32 {
        if counts == 0 {
            return i32::from(key) + i32::from(n);
        }
        if counts == 2 {
            // The root, the key's own third, and the perfect fifth, each octave seven steps; the
            // steps between as the major scale has them above the root.
            let (octave, step) = (i32::from(n).div_euclid(7), i32::from(n).rem_euclid(7));
            let within = match step {
                2 => ELECTRA_THIRDS[usize::from(key % 12)],
                4 => 7,
                _ => [0, 2, 4, 5, 7, 9, 11][step as usize],
            };
            return i32::from(key) + 12 * octave + within;
        }
        const MAJOR: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
        let class = i32::from(key % 12);
        let degree = MAJOR.iter().position(|&m| m >= class).unwrap_or(7) as i32;
        let pitch = |d: i32| 12 * d.div_euclid(7) + MAJOR[d.rem_euclid(7) as usize];
        i32::from(key) + pitch(degree + i32::from(n)) - pitch(degree)
    }
}

/// The steps of its pattern, and the most notes it carries at once.
pub const PATTERN_STEPS: usize = 16;
pub const MOST_ARPEGGIATED: usize = 32;

/// Plays the keys held one at a time, a step each, by the host's tempo (docs/ideas.md, section
/// 2.5): a source of notes, each note on a channel of its own for its note length, a step that
/// comes to a note still sounding holding it on. The keys are those held from the lowest key to
/// the highest; with a pattern, a step whose place in the pattern is off plays nothing. Its
/// octaves, its pattern, and the pattern's places are inputs, so that a flow's controls drive
/// them and anything may move them.
#[derive(Clone, Debug, PartialEq)]
pub struct Arpeggiator {
    pub mode: ArpMode,
    pub with_host: bool,
    /// Whether a key pressed sounds, as itself, from its press until the arpeggiator first plays
    /// it at its own octave, as RMPx's arpeggiator lets it.
    pub until_played: bool,
    /// How many notes it carries at once: its channels.
    pub channels: usize,
    /// A chord played from the newest key held in place of the keys held, if it has notes,
    /// counting as `chord_counts` says ([`CHORD_COUNTS`]).
    pub chord: Chord,
    pub chord_counts: usize,
    /// Whether its pattern begins again after its last step, or, off, is played once each time
    /// it starts, as Electra X's arpeggiator plays up to its End mark.
    pub repeats: bool,
}

impl Default for Arpeggiator {
    fn default() -> Self {
        Self {
            mode: ArpMode::Forward,
            with_host: false,
            until_played: false,
            channels: 8,
            chord: Chord::default(),
            chord_counts: 0,
            repeats: true,
        }
    }
}

impl Arpeggiator {
    /// How long a step is, in beats of the host's tempo.
    pub const STEP_LENGTH: usize = 0;
    /// How long a note sounds, in seconds.
    pub const NOTE_LENGTH: usize = 1;
    /// The lowest and highest keys it plays, by MIDI number.
    pub const LOWEST_KEY: usize = 2;
    pub const HIGHEST_KEY: usize = 3;
    /// How many octaves it climbs, 1 to 4, a whole number.
    pub const OCTAVES: usize = 4;
    /// Whether it follows the pattern, open at a half and above.
    pub const PATTERN: usize = 5;
    /// The pattern's sixteen places, each on at a half and above.
    pub const fn step(k: usize) -> usize {
        6 + k
    }
    /// The semitones step `k` of the pattern moves its note by.
    pub const fn step_semitones(k: usize) -> usize {
        6 + PATTERN_STEPS + k
    }
    /// What step `k` of the pattern multiplies its note's velocity by.
    pub const fn step_velocity(k: usize) -> usize {
        6 + 2 * PATTERN_STEPS + k
    }
    /// How many of the pattern's places it walks before beginning it again.
    pub const PATTERN_LENGTH: usize = 6 + 3 * PATTERN_STEPS;
    /// How late every second step comes, as a share of a third of a step: at 1, a triplet
    /// shuffle, two to one.
    pub const SWING: usize = 7 + 3 * PATTERN_STEPS;
    /// How many steps swing together: every second run of this many comes late, each of its
    /// steps as long as the rest, and the runs between stretched to make up for it.
    pub const SWING_STEPS: usize = 8 + 3 * PATTERN_STEPS;
    /// Whether step `k` slides, on at a half and above: its note's pitch moves evenly from the
    /// key's to the step's over the step, as Electra X's slides do.
    pub const fn step_slide(k: usize) -> usize {
        9 + 3 * PATTERN_STEPS + k
    }
    /// How many steps step `k`'s note sounds, where it is above 0; at 0, its note length.
    pub const fn step_steps(k: usize) -> usize {
        9 + 4 * PATTERN_STEPS + k
    }
    pub const PITCH: usize = 0;
    pub const GATE: usize = 1;
    pub const VELOCITY: usize = 2;

    fn step_name(k: usize) -> &'static str {
        lasting(&format!("step {}", k + 1))
    }

    fn step_semitones_name(k: usize) -> &'static str {
        lasting(&format!("step {} semitones", k + 1))
    }

    fn step_velocity_name(k: usize) -> &'static str {
        lasting(&format!("step {} velocity", k + 1))
    }

    fn step_slide_name(k: usize) -> &'static str {
        lasting(&format!("step {} slide", k + 1))
    }

    fn step_steps_name(k: usize) -> &'static str {
        lasting(&format!("step {} steps", k + 1))
    }
}

impl ModuleSpec for Arpeggiator {
    fn name(&self) -> &'static str {
        "arpeggiator"
    }

    fn short_name(&self) -> &'static str {
        "arp"
    }

    fn settings(&self) -> Vec<Setting> {
        let settings = vec![
            Setting {
                category: "",
                name: "mode",
                value: SettingValue::Choice {
                    chosen: MODES.iter().position(|&mode| mode == self.mode).unwrap_or(0),
                    options: MODE_NAMES,
                },
            },
            Setting {
                category: "",
                name: "timing",
                value: SettingValue::Choice { chosen: usize::from(self.with_host), options: TIMINGS },
            },
            Setting { category: "", name: "keys sound until played", value: SettingValue::Switch(self.until_played) },
            Setting {
                category: "",
                name: "notes at once",
                value: SettingValue::Whole { value: self.channels as i64, least: 1, most: MOST_ARPEGGIATED as i64 },
            },
            Setting { category: "", name: "chord", value: SettingValue::Text { text: self.chord.text() } },
            Setting {
                category: "",
                name: "chord counts",
                value: SettingValue::Choice { chosen: self.chord_counts, options: CHORD_COUNTS },
            },
            Setting { category: "", name: "pattern repeats", value: SettingValue::Switch(self.repeats) },
        ];
        settings
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "mode" => changed.mode = MODES[change.choice(MODE_NAMES)?],
            "timing" => changed.with_host = change.choice(TIMINGS)? == 1,
            "keys sound until played" => changed.until_played = change.switch()?,
            "notes at once" => changed.channels = change.whole(1, MOST_ARPEGGIATED as i64)? as usize,
            "chord" => changed.chord = Chord::parse(change.text()?).ok_or(EditError::OutOfRange)?,
            "chord counts" => changed.chord_counts = change.choice(CHORD_COUNTS)?,
            "pattern repeats" => changed.repeats = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        let mut unused = Vec::new();
        if self.mode == ArpMode::Off {
            unused.extend(["keys sound until played", "chord", "chord counts"]);
        } else if self.chord.count == 0 {
            unused.push("chord counts");
        }
        unused
    }

    fn own_inputs(&self) -> Vec<Input> {
        // Off, the keys in range play as they are held, and nothing but the range is heard.
        let playing = self.mode != ArpMode::Off;
        vec![
            Input::parameter("step length", 0.25, Combines::Adds).unit("beats").range(1.0 / 64.0, 16.0).used(playing),
            Input::parameter("note length", 0.5, Combines::Adds).unit("seconds").range(0.001, 30.0).used(playing),
            Input::parameter("lowest key", 0.0, Combines::Adds).range(0.0, 127.0),
            Input::parameter("highest key", 127.0, Combines::Adds).range(0.0, 127.0),
            Input { steps: true, ..Input::parameter("octaves", 1.0, Combines::Adds).range(1.0, 4.0) }.used(playing),
            Input::gate("pattern", 0.0, Combines::Adds).in_category("pattern").used(playing),
        ]
        .into_iter()
        .chain(
            (0..PATTERN_STEPS)
                .map(|k| Input::gate(Self::step_name(k), 1.0, Combines::Adds).in_category("pattern").used(playing)),
        )
        .chain((0..PATTERN_STEPS).map(|k| {
            Input::parameter(Self::step_semitones_name(k), 0.0, Combines::Adds)
                .unit("semitones")
                .range(-48.0, 48.0)
                .depth(-12.0, 12.0)
                .nudged_by(1.0)
                .in_category("pattern")
                .used(playing)
        }))
        .chain((0..PATTERN_STEPS).map(|k| {
            Input::parameter(Self::step_velocity_name(k), 1.0, Combines::Multiplies)
                .nudged_by(0.05)
                .in_category("pattern")
                .used(playing)
        }))
        .chain(std::iter::once(
            Input { steps: true, ..Input::parameter("pattern length", PATTERN_STEPS as f32, Combines::Adds) }
                .range(1.0, PATTERN_STEPS as f32)
                .in_category("pattern")
                .used(playing),
        ))
        .chain(std::iter::once(Input::parameter("swing", 0.0, Combines::Adds).range(0.0, 1.0).used(playing)))
        .chain(std::iter::once(
            Input { steps: true, ..Input::parameter("swing steps", 1.0, Combines::Adds).range(1.0, 8.0) }.used(playing),
        ))
        .chain(
            (0..PATTERN_STEPS)
                .map(|k| Input::gate(Self::step_slide_name(k), 0.0, Combines::Adds).in_category("pattern").used(playing)),
        )
        .chain((0..PATTERN_STEPS).map(|k| {
            Input::parameter(Self::step_steps_name(k), 0.0, Combines::Adds)
                .range(0.0, PATTERN_STEPS as f32)
                .nudged_by(1.0)
                .in_category("pattern")
                .used(playing)
        }))
        .collect()
    }

    fn outputs(&self) -> Vec<Output> {
        vec![
            Output::mono("pitch", -69.0, 58.0).sound(),
            Output::mono("gate", 0.0, 1.0).sound().giving_numbers(),
            Output::mono("velocity", 0.0, 1.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerInputNote
    }

    fn note_channels(&self) -> Option<usize> {
        Some(self.channels)
    }

    /// Every channel works out every channel, from what its first hears, so all must hear the same.
    fn hears_its_voices_as_one(&self) -> bool {
        true
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        size_of::<ArpModule>()
            + self.channels * (size_of::<Carried>() + size_of::<Made>())
            + voices * size_of::<usize>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Box::new(ArpModule {
            spec: self.clone(),
            sample_rate: config.sample_rate,
            carried: vec![Carried::NONE; self.channels],
            made: vec![[[0.0; crate::module::CHUNK]; 3]; self.channels],
            made_for: None,
            channel_of: (0..numbering.count).map(|voice| numbering.number(voice)).collect(),
            running: false,
            beats: 0.0,
            samples: 0,
            beat: 0.0,
            tick: None,
            place: None,
            up: true,
            step: 0,
            finished: false,
            turn: 0,
            number: 0,
            newest: 0,
        })
    }
}

/// A note one of the arpeggiator's channels carries: the key by its MIDI number and its
/// octave, its number, the sample it ends at, whether it sounds, and its pitch and velocity.
#[derive(Clone, Copy, Debug)]
struct Carried {
    key: u8,
    /// The number of the key's own note, where the keys are played as they are held.
    source: u32,
    octave: u8,
    number: u32,
    ends: u64,
    sounds: bool,
    pitch: f32,
    velocity: f32,
    /// A slide: the pitch it sets out from, the sample it sets out at, and the samples it
    /// takes to reach `pitch`; none where they are 0.
    slide_from: f32,
    slide_at: u64,
    slide_samples: u64,
}

impl Carried {
    /// A key sounding as itself, at its own octave, until let go.
    fn held(key: u8, source: u32, number: u32, velocity: f32) -> Self {
        Self { pitch: f32::from(key) - 69.0, velocity, ..Self::NONE }.sounding(key, source, number)
    }

    fn sounding(self, key: u8, source: u32, number: u32) -> Self {
        Self { key, source, number, ends: u64::MAX, sounds: true, ..self }
    }

    /// Its pitch at `sample`: where its slide has got to, or its own.
    fn pitch_at(&self, sample: u64) -> f32 {
        if self.slide_samples > 0 && sample < self.slide_at + self.slide_samples {
            let share = sample.saturating_sub(self.slide_at) as f32 / self.slide_samples as f32;
            self.slide_from + (self.pitch - self.slide_from) * share
        } else {
            self.pitch
        }
    }

    const NONE: Self = Self {
        key: 0,
        source: 0,
        octave: 0,
        number: 0,
        ends: 0,
        sounds: false,
        pitch: 0.0,
        velocity: 0.0,
        slide_from: 0.0,
        slide_at: 0,
        slide_samples: 0,
    };
}

/// What a channel gives out over a span: its pitch, gate, and velocity.
type Made = [[f32; crate::module::CHUNK]; 3];

/// Every module of an arpeggiator works out all of what it plays, the same in every shard, and
/// gives out its own channels. A span is worked out once, for every channel, however many times
/// its voices are asked for, one by one as the reference scheduler asks or all at once.
struct ArpModule {
    spec: Arpeggiator,
    sample_rate: f64,
    carried: Vec<Carried>,
    made: Vec<Made>,
    made_for: Option<(u64, usize)>,
    /// Each of its voices' channel.
    channel_of: Vec<usize>,
    /// Whether it runs; the beats played when the tempo last changed, the samples since, and
    /// the samples a beat then; the step it is at, counted from when it began or the song's
    /// start; the key and octave it last played, by their places; which way it goes; where it is
    /// in the pattern; and the number of its last note.
    running: bool,
    beats: f64,
    samples: u64,
    beat: f64,
    tick: Option<i64>,
    place: Option<(usize, usize)>,
    up: bool,
    step: usize,
    /// Whether a pattern that does not repeat has been played through.
    finished: bool,
    /// How many steps the pedal modes have played since they began.
    turn: usize,
    number: u32,
    /// The number of the newest key's note it has seen, by which a key is known to be new.
    newest: u32,
}

impl ArpModule {
    /// Stopped, to begin again from its start: the first step, place, and beat.
    fn stop(&mut self) {
        self.running = false;
        self.place = None;
        self.tick = None;
        self.step = 0;
        self.finished = false;
        self.turn = 0;
    }

    /// The place among `keys` of the key the pedal and lowest modes play next, by pitch.
    fn by_pitch(&mut self, keys: &[(u8, f32, u32)]) -> usize {
        let mut order: [usize; 128] = core::array::from_fn(|i| i);
        let order = &mut order[..keys.len()];
        order.sort_unstable_by_key(|&i| (keys[i].0, keys[i].2));
        let count = keys.len();
        let turn = self.turn;
        self.turn += 1;
        if count == 1 || self.spec.mode == ArpMode::Lowest {
            return order[0];
        }
        let at = turn % (2 * (count - 1));
        match self.spec.mode {
            ArpMode::PedalUp if at % 2 == 0 => order[0],
            ArpMode::PedalUp => order[1 + at / 2],
            _ if at % 2 == 1 => order[0],
            _ => order[count - 1 - at / 2],
        }
    }

    /// The place of the next key and octave, from the last, of `count` keys at `octaves`
    /// octaves, as RMPx's arpeggiator walks them: going on from the key it last played, by its
    /// place among however many are held now, so a key pressed or let go between steps changes
    /// the walk where it is.
    ///
    /// There are `count * octaves` places, the first octave's keys first: a place's key is the
    /// place modulo `count`, its octave the place over `count`. Forward goes up and round; back
    /// down and round; there and back turns at the ends, playing each end once or, "ends twice",
    /// twice.
    fn next(&mut self, count: usize, octaves: usize) -> (usize, usize) {
        let all = count * octaves;
        let (place, up) = match self.place {
            None => match self.spec.mode {
                ArpMode::Off | ArpMode::Forward | ArpMode::ForwardAndBack | ArpMode::ForwardAndBackEndsTwice => {
                    (0, true)
                }
                ArpMode::PedalUp | ArpMode::PedalDown | ArpMode::Chord | ArpMode::Lowest => (0, true),
                ArpMode::Back | ArpMode::BackAndForward | ArpMode::BackAndForwardEndsTwice => (all - 1, false),
            },
            Some((key, octave)) => {
                // The place after the last, its key held to the keys there are now.
                let after = (octave * count + key.min(count - 1) + 1).min(all);
                let twice =
                    matches!(self.spec.mode, ArpMode::ForwardAndBackEndsTwice | ArpMode::BackAndForwardEndsTwice);
                match self.spec.mode {
                    ArpMode::Off | ArpMode::Forward => (after % all, true),
                    ArpMode::Back => (if after <= 1 { all - 1 } else { after - 2 }, false),
                    _ if self.up => {
                        if after < all {
                            (after, true)
                        } else if twice {
                            (all - 1, false)
                        } else {
                            (all.saturating_sub(2), false)
                        }
                    }
                    _ => {
                        if after > 1 {
                            (after - 2, false)
                        } else if twice {
                            (0, true)
                        } else {
                            (1.min(all - 1), true)
                        }
                    }
                }
            }
        };
        self.up = up;
        let found = (place % count, place / count);
        self.place = Some(found);
        found
    }
}

impl Module for ArpModule {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        let (transport, now) = voices.transport();
        let transport = *transport;
        let pace = voices.pace();
        // The keys held, in the order they were pressed: by their notes' numbers.
        let mut held = [(0u32, 0u8, 0.0f32); 128];
        let mut count_held = 0;
        for note in voices.keys_held() {
            if count_held < held.len() {
                held[count_held] = (note.number, note.key, note.velocity);
                count_held += 1;
            }
        }
        held[..count_held].sort_unstable_by_key(|&(number, ..)| number);
        // Every channel of an arpeggiator always sounds, so a module with none sounding is one
        // whose shard holds none of its channels, which never gives anything out.
        let Some(&first) = voices.sounding().first() else { return };
        let span = inputs.mono(Arpeggiator::STEP_LENGTH, first).len();
        if self.made_for != Some((now, span)) {
            self.made_for = Some((now, span));
            self.work_out(&held[..count_held], first, &inputs, transport, now, pace, span);
        }
        for &voice in voices.sounding() {
            if let Some(made) = self.made.get(self.channel_of[voice]) {
                outputs.mono(Arpeggiator::PITCH, voice).copy_from_slice(&made[0][..span]);
                outputs.mono(Arpeggiator::GATE, voice).copy_from_slice(&made[1][..span]);
                outputs.mono(Arpeggiator::VELOCITY, voice).copy_from_slice(&made[2][..span]);
            }
        }
    }
}

impl ArpModule {
    /// Works out a span of every channel, the keys held being `held`, as (number, key,
    /// velocity) in the order pressed, and the inputs heard as voice `first` hears them.
    #[allow(clippy::too_many_arguments)]
    fn work_out(
        &mut self,
        held: &[(u32, u8, f32)],
        first: usize,
        inputs: &Inputs<'_>,
        transport: crate::module::Transport,
        now: u64,
        pace: f32,
        span: usize,
    ) {
        let beat = self.sample_rate / (2.0 * f64::from(pace));
        for at in 0..span {
            let sample = now + at as u64;
            let (lowest, highest) =
                (inputs.mono(Arpeggiator::LOWEST_KEY, first)[at], inputs.mono(Arpeggiator::HIGHEST_KEY, first)[at]);
            let mut keys = [(0u8, 0.0f32, 0u32); 128];
            let mut count = 0;
            for &(number, key, velocity) in held {
                if f32::from(key) >= lowest && f32::from(key) <= highest {
                    keys[count] = (key, velocity, number);
                    count += 1;
                }
            }
            // A chord: its notes from the newest key held, in place of the keys.
            let chord = self.spec.chord;
            if chord.count > 0 && count > 0 && self.spec.mode != ArpMode::Off {
                let newest = *keys[..count].iter().max_by_key(|&&(.., number)| number).expect("a key");
                count = 0;
                for &n in &chord.notes[..chord.count] {
                    let key = Chord::key(newest.0, n, self.spec.chord_counts);
                    if (0..=127).contains(&key) && !keys[..count].iter().any(|k| i32::from(k.0) == key) {
                        keys[count] = (key as u8, newest.1, newest.2);
                        count += 1;
                    }
                }
            }
            // Off, or by a pattern with no place on, the keys are played as they are held.
            let open = |port: usize| inputs.mono(port, first)[at] >= 0.5;
            let patterned = open(Arpeggiator::PATTERN);
            let as_held = self.spec.mode == ArpMode::Off
                || (patterned && !(0..PATTERN_STEPS).any(|k| open(Arpeggiator::step(k))));
            // A note whose key is let go ends with it, or, played as held, pressed again; one
            // whose time is up ends.
            for carried in self.carried.iter_mut().filter(|carried| carried.sounds) {
                let held = keys[..count]
                    .iter()
                    .any(|&(key, _, number)| key == carried.key && (!as_held || number == carried.source));
                if sample >= carried.ends || !held {
                    carried.sounds = false;
                }
            }
            if as_held {
                // Each key held its own note, on the lowest channel free, as long as it is held.
                for &(key, velocity, number) in &keys[..count] {
                    if self.carried.iter().any(|carried| carried.sounds && carried.key == key) {
                        continue;
                    }
                    if let Some(carried) = self.carried.iter_mut().find(|carried| !carried.sounds) {
                        self.number = following(self.number);
                        *carried = Carried::held(key, number, self.number, velocity);
                    }
                }
                self.stop();
            } else if count == 0 {
                // With no key held it stops, and begins again from its start when one goes down.
                self.newest = 0;
                self.stop();
            } else {
                // A key new since the last sample sounds as itself until it is played.
                if self.spec.until_played {
                    for &(key, velocity, number) in &keys[..count] {
                        if number <= self.newest {
                            continue;
                        }
                        if let Some(carried) = self.carried.iter_mut().find(|carried| !carried.sounds) {
                            self.number = following(self.number);
                            *carried = Carried::held(key, number, self.number, velocity);
                        }
                    }
                }
                self.newest = keys[..count].iter().map(|&(.., number)| number).max().unwrap_or(0).max(self.newest);
                if !self.running {
                    self.running = true;
                    self.beats = 0.0;
                    self.samples = 0;
                    self.beat = beat;
                }
                if beat != self.beat {
                    self.beats += self.samples as f64 / self.beat;
                    self.samples = 0;
                    self.beat = beat;
                }
                let beats = if self.spec.with_host && transport.playing {
                    transport.beats_at(sample, self.sample_rate)
                } else {
                    self.beats + self.samples as f64 / beat
                };
                self.samples += 1;
                let step_beats = f64::from(inputs.mono(Arpeggiator::STEP_LENGTH, first)[at]).max(1.0 / 1024.0)
                    * 2.0
                    * f64::from(pace);
                // Swing: of each two runs of steps, counted from the first, the first is
                // stretched and the second comes late, by a third of a step each at full, the
                // steps within a run alike.
                let swing = f64::from(inputs.mono(Arpeggiator::SWING, first)[at].clamp(0.0, 1.0));
                let tick = if swing > 0.0 {
                    let run = f64::from(libm::roundf(inputs.mono(Arpeggiator::SWING_STEPS, first)[at]).clamp(1.0, 8.0));
                    let place = beats / step_beats;
                    let pair = libm::floor(place / (2.0 * run));
                    let within = place - 2.0 * run * pair;
                    let long = 1.0 + swing / 3.0;
                    let unwarped =
                        if within < run * long { within / long } else { run + (within - run * long) / (2.0 - long) };
                    (2.0 * run * pair) as i64 + libm::floor(unwarped) as i64
                } else {
                    libm::floor(beats / step_beats) as i64
                };
                if self.tick != Some(tick) {
                    self.tick = Some(tick);
                    let played = self.step.min(PATTERN_STEPS - 1);
                    let passes = (!patterned || open(Arpeggiator::step(played))) && !self.finished;
                    let length = if patterned {
                        libm::roundf(inputs.mono(Arpeggiator::PATTERN_LENGTH, first)[at]).clamp(1.0, PATTERN_STEPS as f32)
                            as usize
                    } else {
                        PATTERN_STEPS
                    };
                    self.step = (played + 1) % length;
                    if patterned && !self.spec.repeats && self.step == 0 {
                        self.finished = true;
                    }
                    // A pattern's step moves its note and scales its velocity; with no pattern,
                    // nothing does.
                    let (transpose, scaled) = if patterned {
                        (
                            libm::roundf(inputs.mono(Arpeggiator::step_semitones(played), first)[at]),
                            inputs.mono(Arpeggiator::step_velocity(played), first)[at].clamp(0.0, 1.0),
                        )
                    } else {
                        (0.0, 1.0)
                    };
                    // A step may sound for some steps in place of the note length.
                    let steps = if patterned {
                        f64::from(inputs.mono(Arpeggiator::step_steps(played), first)[at].max(0.0))
                    } else {
                        0.0
                    };
                    // A sliding step moves from the key to the step's pitch over the step.
                    let slide_samples = if patterned && open(Arpeggiator::step_slide(played)) && transpose != 0.0 {
                        (step_beats * beat) as u64
                    } else {
                        0
                    };
                    if passes {
                        let length = if steps > 0.0 {
                            (steps * step_beats * beat) as u64
                        } else {
                            (f64::from(inputs.mono(Arpeggiator::NOTE_LENGTH, first)[at]).max(0.0) * self.sample_rate)
                                as u64
                        };
                        let ends = sample + length.max(1);
                        // The places played this step, and at which octave: one, or every key at
                        // once for the chord.
                        let mut places = [(0usize, 0usize); 128];
                        let played = match self.spec.mode {
                            ArpMode::Chord => {
                                for (k, place) in places.iter_mut().enumerate().take(count) {
                                    *place = (k, 0);
                                }
                                count
                            }
                            ArpMode::PedalUp | ArpMode::PedalDown | ArpMode::Lowest => {
                                places[0] = (self.by_pitch(&keys[..count]), 0);
                                1
                            }
                            _ => {
                                let octaves =
                                    libm::roundf(inputs.mono(Arpeggiator::OCTAVES, first)[at]).clamp(1.0, 4.0) as usize;
                                places[0] = self.next(count, octaves);
                                1
                            }
                        };
                        for &(place, octave) in &places[..played] {
                            let (key, velocity, number) = keys[place];
                            let velocity = velocity * scaled;
                            let pitch = f32::from(key) - 69.0 + 12.0 * octave as f32 + transpose;
                            // A note still sounding begins again on its channel, a new number;
                            // otherwise the lowest channel free.
                            if let Some(carried) = self.carried.iter_mut().find(|carried| {
                                carried.sounds
                                    && carried.key == key
                                    && usize::from(carried.octave) == octave
                                    && carried.pitch == pitch
                            }) {
                                self.number = following(self.number);
                                carried.number = self.number;
                                carried.ends = ends;
                                carried.source = number;
                                carried.velocity = velocity;
                                carried.slide_from = pitch - transpose;
                                carried.slide_at = sample;
                                carried.slide_samples = slide_samples;
                            } else if let Some(carried) = self.carried.iter_mut().find(|carried| !carried.sounds) {
                                self.number = following(self.number);
                                *carried = Carried {
                                    key,
                                    source: number,
                                    octave: octave as u8,
                                    number: self.number,
                                    ends,
                                    sounds: true,
                                    pitch,
                                    velocity,
                                    slide_from: pitch - transpose,
                                    slide_at: sample,
                                    slide_samples,
                                };
                            }
                        }
                    }
                }
            }
            for (carried, made) in self.carried.iter().zip(self.made.iter_mut()) {
                made[0][at] = carried.pitch_at(sample);
                made[1][at] = if carried.sounds { carried.number as f32 } else { 0.0 };
                made[2][at] = carried.velocity;
            }
        }
    }
}
