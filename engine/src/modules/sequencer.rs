//! Sequencers (docs/modules/notes/): sources of notes of their own, played while a key is held,
//! from the key or from a fixed root, by the host's tempo.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, ModuleSpec, Note, Numbering, Output, Voicing, lasting};
use crate::settings::{Reshape, Setting, SettingChange, SettingValue};

/// What a step does: begins a note, rests, or glides, the note before held on into it at the
/// step's pitch, the same note, as a tie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepKind {
    Note,
    Rest,
    Glide,
}

const STEP_KINDS: [StepKind; 3] = [StepKind::Note, StepKind::Rest, StepKind::Glide];
const STEP_KIND_NAMES: &[&str] = &["note", "rest", "glide"];

/// Where a sequencer's pitches are counted from: the key held most lately, or a key of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Root {
    HeldKey,
    Fixed(u8),
}

const ROOTS: &[&str] = &["held key", "fixed"];

/// When a sequencer plays: from the first key, begun again whenever a key goes down with none
/// held; or with the host, its steps or its loop laid on the host's song from its start, so that
/// they fall on the host's beats and bars, while the song plays.
const TIMINGS: &[&str] = &["from the first key", "with the host"];

/// One step: what it does, its pitch in semitones from the root, and its velocity, which the
/// held key's multiplies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub kind: StepKind,
    pub semitones: i32,
    pub velocity: f32,
}

impl Step {
    pub const fn note(semitones: i32) -> Self {
        Self {
            kind: StepKind::Note,
            semitones,
            velocity: 1.0,
        }
    }
}

/// The fewest and most steps a step sequencer has.
pub const FEWEST_STEPS: usize = 1;
pub const MOST_STEPS: usize = 64;
/// The widest a step's pitch goes either way from the root, in semitones.
pub const MOST_SEMITONES: i32 = 48;

/// A monophonic step sequencer: a loop of steps, each a note, a rest, or a glide, one channel of
/// notes, played while a key is held and begun again from its first step when one goes down with
/// none held (docs/modules/notes/step-sequencer.md). Each note's gate carries its number,
/// counted from 1, as MIDI notes' does; a glide keeps the number and moves the pitch.
#[derive(Clone, Debug, PartialEq)]
pub struct StepSequencer {
    pub steps: Arc<[Step]>,
    pub root: Root,
    /// Whether it keeps time with the host's song.
    pub with_host: bool,
}

impl Default for StepSequencer {
    fn default() -> Self {
        Self {
            steps: Arc::from(vec![Step::note(0), Step::note(3), Step::note(7), Step::note(12)]),
            root: Root::HeldKey,
            with_host: false,
        }
    }
}

impl StepSequencer {
    /// How long a step is, in beats of the host's tempo.
    pub const STEP_LENGTH: usize = 0;
    /// How much of a step its note's gate is open, from 0 to 1, held on into a glide after it.
    pub const GATE_LENGTH: usize = 1;
    /// The pitch, in semitones from the A at 440 Hz.
    pub const PITCH: usize = 0;
    /// The gate: the note's number while it plays, and 0 between.
    pub const GATE: usize = 1;
    /// The velocity, 0 to 1.
    pub const VELOCITY: usize = 2;

    fn category(k: usize) -> &'static str {
        lasting(&format!("step {}", k + 1))
    }

    fn part(k: usize, part: &str) -> &'static str {
        lasting(&format!("step {} {part}", k + 1))
    }

    /// The step and part a step's setting names: "step 3 kind" is 2 and "kind".
    fn parse(name: &str) -> Option<(usize, &str)> {
        let (number, part) = name.strip_prefix("step ")?.split_once(' ')?;
        Some((number.parse::<usize>().ok()?.checked_sub(1)?, part))
    }
}

impl ModuleSpec for StepSequencer {
    fn name(&self) -> &'static str {
        "step sequencer"
    }

    fn short_name(&self) -> &'static str {
        "steps"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![
            Setting {
                category: "",
                name: "steps",
                value: SettingValue::Whole {
                    value: self.steps.len() as i64,
                    least: FEWEST_STEPS as i64,
                    most: MOST_STEPS as i64,
                },
            },
            Setting {
                category: "",
                name: "timing",
                value: SettingValue::Choice {
                    chosen: usize::from(self.with_host),
                    options: TIMINGS,
                },
            },
            Setting {
                category: "",
                name: "root",
                value: SettingValue::Choice {
                    chosen: usize::from(self.root != Root::HeldKey),
                    options: ROOTS,
                },
            },
            Setting {
                category: "",
                name: "root key",
                value: SettingValue::Whole {
                    value: match self.root {
                        Root::Fixed(key) => i64::from(key),
                        Root::HeldKey => 60,
                    },
                    least: 0,
                    most: 127,
                },
            },
        ];
        for (k, step) in self.steps.iter().enumerate() {
            let category = Self::category(k);
            settings.push(Setting {
                category,
                name: Self::part(k, "kind"),
                value: SettingValue::Choice {
                    chosen: STEP_KINDS.iter().position(|&kind| kind == step.kind).unwrap_or(0),
                    options: STEP_KIND_NAMES,
                },
            });
            settings.push(Setting {
                category,
                name: Self::part(k, "semitones"),
                value: SettingValue::Whole {
                    value: i64::from(step.semitones),
                    least: -i64::from(MOST_SEMITONES),
                    most: i64::from(MOST_SEMITONES),
                },
            });
            settings.push(Setting {
                category,
                name: Self::part(k, "velocity"),
                value: SettingValue::Number {
                    value: f64::from(step.velocity),
                    unit: "",
                },
            });
        }
        settings
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        let mut unused = Vec::new();
        if self.root == Root::HeldKey {
            unused.push("root key");
        }
        // A rest has no pitch or velocity.
        for (k, step) in self.steps.iter().enumerate() {
            if step.kind == StepKind::Rest {
                unused.push(Self::part(k, "semitones"));
                unused.push(Self::part(k, "velocity"));
            }
        }
        unused
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        let mut steps = self.steps.to_vec();
        match name {
            "timing" => changed.with_host = change.choice(TIMINGS)? == 1,
            "steps" => {
                let count = change.whole(FEWEST_STEPS as i64, MOST_STEPS as i64)? as usize;
                // A step that is new is the last one again.
                let last = *steps.last().expect("a sequencer has a step");
                steps.resize(count, last);
            }
            "root" => {
                changed.root = match change.choice(ROOTS)? {
                    0 => Root::HeldKey,
                    _ => Root::Fixed(match self.root {
                        Root::Fixed(key) => key,
                        Root::HeldKey => 60,
                    }),
                }
            }
            "root key" => {
                let key = change.whole(0, 127)? as u8;
                if let Root::Fixed(_) = self.root {
                    changed.root = Root::Fixed(key);
                }
            }
            _ => {
                let (k, part) = Self::parse(name).ok_or(EditError::NoSuchSetting)?;
                let step = steps.get_mut(k).ok_or(EditError::NoSuchSetting)?;
                match part {
                    "kind" => step.kind = STEP_KINDS[change.choice(STEP_KIND_NAMES)?],
                    "semitones" => {
                        step.semitones = change.whole(-i64::from(MOST_SEMITONES), i64::from(MOST_SEMITONES))? as i32
                    }
                    "velocity" => {
                        let velocity = change.number()?;
                        if !(0.0..=1.0).contains(&velocity) {
                            return Err(EditError::OutOfRange);
                        }
                        step.velocity = velocity as f32;
                    }
                    _ => return Err(EditError::NoSuchSetting),
                }
            }
        }
        changed.steps = Arc::from(steps);
        Ok(Arc::new(changed))
    }

    fn reshaped(&self, change: Reshape, rests: &[f32]) -> Result<(Arc<dyn ModuleSpec>, Vec<Option<usize>>), EditError> {
        let mut steps = self.steps.to_vec();
        match change {
            // A step split in two: the same step again, after it.
            Reshape::Split(k) if k < steps.len() && steps.len() < MOST_STEPS => steps.insert(k + 1, steps[k]),
            Reshape::Remove(k) if k < steps.len() && steps.len() > FEWEST_STEPS => {
                steps.remove(k);
            }
            _ => return Err(EditError::OutOfRange),
        }
        // The inputs are not the steps', and keep their places.
        let kept = (0..rests.len()).map(Some).collect();
        Ok((Arc::new(Self { steps: Arc::from(steps), ..self.clone() }), kept))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::parameter("step length", 0.25, Combines::Adds).unit("beats").range(1.0 / 64.0, 16.0),
            Input::parameter("gate length", 0.5, Combines::Adds).range(0.0, 1.0),
        ]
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
        Some(1)
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        // The steps are shared, not copied.
        size_of::<StepModule>() + voices * size_of::<StepVoice>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = (0..numbering.count)
            .map(|_| StepVoice {
                steps: Arc::clone(&self.steps),
                root: self.root,
                with_host: self.with_host,
                sample_rate: config.sample_rate,
                playing: Playing::new(),
                whole: 0,
            })
            .collect();
        Box::new(StepModule { voices })
    }
}

use crate::module::Module;

/// Where a sequencer channel is in what it plays: whether it runs, its step and how far into it,
/// the number of its last note, whether its gate is open, and what it gives out.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Playing {
    running: bool,
    step: usize,
    into: f64,
    number: u32,
    open: bool,
    pitch: f32,
    velocity: f32,
}

impl Playing {
    pub(crate) const fn new() -> Self {
        Self {
            running: false,
            step: 0,
            into: 0.0,
            number: 0,
            open: false,
            pitch: 0.0,
            velocity: 0.0,
        }
    }

    /// The next note's number: counted from 1, back to 1 after the last whole number a float
    /// holds exactly.
    pub(crate) fn next_number(&mut self) -> u32 {
        self.number = if self.number >= (1 << 24) - 1 { 1 } else { self.number + 1 };
        self.number
    }
}

/// A step sequencer's channels, each told where the host's song is.
struct StepModule {
    voices: Vec<StepVoice>,
}

impl Module for StepModule {
    fn process(&mut self, voices: &crate::module::Voices<'_>, inputs: crate::module::Inputs<'_>, mut outputs: crate::module::Outputs<'_>) {
        let (transport, now) = voices.transport();
        let (transport, pace) = (*transport, voices.pace());
        for &voice in voices.sounding() {
            let (lengths, gates) = (inputs.mono(StepSequencer::STEP_LENGTH, voice), inputs.mono(StepSequencer::GATE_LENGTH, voice));
            let span = lengths.len();
            let (mut pitch, mut gate, mut velocity) = ([0.0f32; crate::module::CHUNK], [0.0f32; crate::module::CHUNK], [0.0f32; crate::module::CHUNK]);
            let channel = &mut self.voices[voice];
            for at in 0..span {
                let host = channel.with_host && transport.playing;
                let beats = host.then(|| (transport.beats_at(now + at as u64, channel.sample_rate), pace));
                let (p, g, v) = channel.sample(voices.note(voice), lengths[at], gates[at], beats);
                (pitch[at], gate[at], velocity[at]) = (p, g, v);
            }
            outputs.mono(StepSequencer::PITCH, voice).copy_from_slice(&pitch[..span]);
            outputs.mono(StepSequencer::GATE, voice).copy_from_slice(&gate[..span]);
            outputs.mono(StepSequencer::VELOCITY, voice).copy_from_slice(&velocity[..span]);
        }
    }
}

struct StepVoice {
    steps: Arc<[Step]>,
    root: Root,
    with_host: bool,
    sample_rate: f64,
    playing: Playing,
    /// With the host, the step counted from the song's start that it plays.
    whole: i64,
}

impl StepVoice {
    /// The root in semitones from the A at 440 Hz.
    fn root(&self, note: &Note) -> f32 {
        let key = match self.root {
            Root::HeldKey => note.key,
            Root::Fixed(key) => key,
        };
        f32::from(key) - 69.0
    }

    /// Begins step `k`: a note takes a new number, a glide the number of the note it ties on
    /// from where that note is still sounding, and a rest closes the gate.
    fn begin(&mut self, k: usize, note: &Note) {
        let step = self.steps[k];
        let pitch = self.root(note) + step.semitones as f32;
        self.playing.step = k;
        match step.kind {
            StepKind::Rest => self.playing.open = false,
            StepKind::Glide if self.playing.open => {
                self.playing.pitch = pitch;
                self.playing.velocity = note.velocity * step.velocity;
            }
            StepKind::Note | StepKind::Glide => {
                self.playing.next_number();
                self.playing.open = true;
                self.playing.pitch = pitch;
                self.playing.velocity = note.velocity * step.velocity;
            }
        }
    }
}

impl StepVoice {
    /// One sample: its pitch, gate, and velocity, with the step length heard there, in seconds,
    /// and the gate length; and, keeping time with the host's playing song, the beat it is at
    /// and the pace.
    fn sample(&mut self, note: &Note, length: f32, share: f32, host: Option<(f64, f32)>) -> (f32, f32, f32) {
        let count = self.steps.len();
        // The step length is heard in seconds, the host's tempo having made it so.
        let length = (f64::from(length).max(1e-4) * self.sample_rate).max(1.0);
        let share = f64::from(share).clamp(0.0, 1.0);
        if !note.gate {
            self.playing.running = false;
            self.playing.open = false;
        } else if let Some((beats, pace)) = host {
            // Laid on the song from its start: the step is the song's beats over the step's.
            let step_beats = length / self.sample_rate * 2.0 * f64::from(pace);
            let steps = beats / step_beats;
            let whole = libm::floor(steps) as i64;
            if !self.playing.running || whole != self.whole {
                self.playing.running = true;
                self.whole = whole;
                self.begin(whole.rem_euclid(count as i64) as usize, note);
            }
            let tied = self.steps[(self.playing.step + 1) % count].kind == StepKind::Glide;
            if self.playing.open && !tied && steps - libm::floor(steps) >= share {
                self.playing.open = false;
            }
        } else {
            if !self.playing.running {
                // Begun from its first step when a key goes down with none held.
                self.playing.running = true;
                self.playing.into = 0.0;
                self.begin(0, note);
            }
            while self.playing.into >= length {
                self.playing.into -= length;
                let next = (self.playing.step + 1) % count;
                self.begin(next, note);
            }
            // Past its gate length the gate closes, unless the next step glides on from it.
            let tied = self.steps[(self.playing.step + 1) % count].kind == StepKind::Glide;
            if self.playing.open && !tied && self.playing.into >= share * length {
                self.playing.open = false;
            }
            self.playing.into += 1.0;
        }
        let gate = if self.playing.open { self.playing.number as f32 } else { 0.0 };
        (self.playing.pitch, gate, self.playing.velocity)
    }
}

/// One note of a polyphonic sequencer: where it starts in the loop and how long it is, in beats;
/// its pitch, in semitones from the root; and its velocity, which the held key's multiplies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SequencedNote {
    pub start: f64,
    pub length: f64,
    pub semitones: i32,
    pub velocity: f32,
}

impl SequencedNote {
    pub const fn new(start: f64, length: f64, semitones: i32) -> Self {
        Self {
            start,
            length,
            semitones,
            velocity: 1.0,
        }
    }
}

/// The most notes a polyphonic sequencer holds, and the most channels it plays them on.
pub const MOST_NOTES: usize = 1024;
pub const MOST_CHANNELS: usize = 64;
/// The shortest and longest a loop is, in beats; and the shortest a note.
pub const SHORTEST_LOOP: f64 = 0.25;
pub const LONGEST_LOOP: f64 = 1024.0;
pub const SHORTEST_NOTE: f64 = 1.0 / 64.0;
/// The widest a polyphonic sequencer's pitch goes either way from its root: a MIDI clip's every
/// key from a fixed root anywhere.
pub const MOST_NOTE_SEMITONES: i32 = 127;

/// A polyphonic sequencer: notes placed in a loop of beats, each with its own start and length,
/// as many sounding at once as overlap, each on a channel of its own, played while a key is held
/// and begun again from the loop's start when one goes down with none held
/// (docs/modules/notes/polyphonic-sequencer.md). A note takes the lowest channel free for the
/// whole of it, the loop taken as a circle, so that its channel is the same every time round.
/// Notes are numbered in the order they start, counted over every channel.
#[derive(Clone, Debug, PartialEq)]
pub struct PolySequencer {
    pub notes: Arc<[SequencedNote]>,
    /// How long the loop is, in beats.
    pub loop_length: f64,
    pub root: Root,
    /// Whether it keeps time with the host's song.
    pub with_host: bool,
}

impl Default for PolySequencer {
    fn default() -> Self {
        Self {
            notes: Arc::from(vec![
                SequencedNote::new(0.0, 1.5, 0),
                SequencedNote::new(1.0, 1.5, 4),
                SequencedNote::new(2.0, 1.5, 7),
                SequencedNote::new(3.0, 1.0, 12),
            ]),
            loop_length: 4.0,
            root: Root::HeldKey,
            with_host: false,
        }
    }
}

/// A polyphonic sequencer's notes as its channels play them: every note, with its channel and
/// its place in the order the notes start, grouped by channel and in the order they start within
/// each; where each channel's begin; and how many channels there are. Made in one allocation of
/// each, sorted in place, so that a module built from it allocates what it declares and frees
/// nothing.
#[derive(Debug)]
struct Schedule {
    notes: Vec<(u8, usize, SequencedNote)>,
    firsts: Vec<usize>,
    channels: usize,
    count: usize,
    loop_length: f64,
}

/// A channel past the most, whose notes are not played.
const UNPLAYED: u8 = u8::MAX;

impl Schedule {
    fn of(sequencer: &PolySequencer) -> Self {
        let length = sequencer.loop_length;
        let mut notes: Vec<(u8, usize, SequencedNote)> = Vec::with_capacity(sequencer.notes.len());
        notes.extend(sequencer.notes.iter().map(|note| {
            let note = SequencedNote {
                start: note.start.rem_euclid(length),
                length: note.length.clamp(SHORTEST_NOTE, length),
                ..*note
            };
            (0, 0, note)
        }));
        let by_start = |a: &SequencedNote, b: &SequencedNote| a.start.total_cmp(&b.start).then(a.semitones.cmp(&b.semitones));
        notes.sort_unstable_by(|a, b| by_start(&a.2, &b.2));
        // Whether two notes sound at once anywhere round the loop.
        let overlap = |a: &SequencedNote, b: &SequencedNote| {
            (b.start - a.start).rem_euclid(length) < a.length || (a.start - b.start).rem_euclid(length) < b.length
        };
        let mut channels = 0;
        for place in 0..notes.len() {
            let note = notes[place].2;
            let mut channel = 0;
            while channel < MOST_CHANNELS && notes[..place].iter().any(|&(other, _, earlier)| usize::from(other) == channel && overlap(&note, &earlier)) {
                channel += 1;
            }
            notes[place].0 = if channel < MOST_CHANNELS { channel as u8 } else { UNPLAYED };
            notes[place].1 = place;
            if channel < MOST_CHANNELS {
                channels = channels.max(channel + 1);
            }
        }
        notes.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        let channels = channels.max(1);
        let mut firsts = Vec::with_capacity(MOST_CHANNELS + 1);
        firsts.extend((0..=channels).map(|channel| notes.partition_point(|&(other, ..)| usize::from(other) < channel)));
        Self {
            count: notes.len(),
            notes,
            firsts,
            channels,
            loop_length: length,
        }
    }

    /// What a module made with one allocates for it.
    fn memory(notes: usize) -> usize {
        // The Arc's counts beside it.
        2 * size_of::<usize>()
            + size_of::<Self>()
            + notes * size_of::<(u8, usize, SequencedNote)>()
            + (MOST_CHANNELS + 1) * size_of::<usize>()
    }

    /// A channel's notes, in the order they start, each with its place in the order over all.
    fn of_channel(&self, channel: usize) -> &[(u8, usize, SequencedNote)] {
        if channel < self.channels { &self.notes[self.firsts[channel]..self.firsts[channel + 1]] } else { &[] }
    }
}

impl PolySequencer {
    /// The pitch, in semitones from the A at 440 Hz.
    pub const PITCH: usize = 0;
    /// The gate: the note's number while it plays, and 0 between.
    pub const GATE: usize = 1;
    /// The velocity, 0 to 1.
    pub const VELOCITY: usize = 2;

    fn category(k: usize) -> &'static str {
        lasting(&format!("note {}", k + 1))
    }

    fn part(k: usize, part: &str) -> &'static str {
        lasting(&format!("note {} {part}", k + 1))
    }

    fn parse(name: &str) -> Option<(usize, &str)> {
        let (number, part) = name.strip_prefix("note ")?.split_once(' ')?;
        Some((number.parse::<usize>().ok()?.checked_sub(1)?, part))
    }

    /// How many channels its notes take.
    pub fn channels(&self) -> usize {
        Schedule::of(self).channels
    }
}

impl ModuleSpec for PolySequencer {
    fn name(&self) -> &'static str {
        "polyphonic sequencer"
    }

    fn short_name(&self) -> &'static str {
        "poly seq"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![
            Setting {
                category: "",
                name: "loop length",
                value: SettingValue::Number {
                    value: self.loop_length,
                    unit: "beats",
                },
            },
            Setting {
                category: "",
                name: "notes",
                value: SettingValue::Whole {
                    value: self.notes.len() as i64,
                    least: 1,
                    most: MOST_NOTES as i64,
                },
            },
            Setting {
                category: "",
                name: "timing",
                value: SettingValue::Choice {
                    chosen: usize::from(self.with_host),
                    options: TIMINGS,
                },
            },
            Setting {
                category: "",
                name: "root",
                value: SettingValue::Choice {
                    chosen: usize::from(self.root != Root::HeldKey),
                    options: ROOTS,
                },
            },
            Setting {
                category: "",
                name: "root key",
                value: SettingValue::Whole {
                    value: match self.root {
                        Root::Fixed(key) => i64::from(key),
                        Root::HeldKey => 60,
                    },
                    least: 0,
                    most: 127,
                },
            },
        ];
        for (k, note) in self.notes.iter().enumerate() {
            let category = Self::category(k);
            let number = |name: &str, value: f64, unit: &'static str| Setting {
                category,
                name: Self::part(k, name),
                value: SettingValue::Number { value, unit },
            };
            settings.push(number("start", note.start, "beats"));
            settings.push(number("length", note.length, "beats"));
            settings.push(Setting {
                category,
                name: Self::part(k, "semitones"),
                value: SettingValue::Whole {
                    value: i64::from(note.semitones),
                    least: -i64::from(MOST_NOTE_SEMITONES),
                    most: i64::from(MOST_NOTE_SEMITONES),
                },
            });
            settings.push(number("velocity", f64::from(note.velocity), ""));
        }
        settings
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        if self.root == Root::HeldKey { vec!["root key"] } else { Vec::new() }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        let mut notes = self.notes.to_vec();
        match name {
            "loop length" => {
                let length = change.number()?;
                if !(SHORTEST_LOOP..=LONGEST_LOOP).contains(&length) {
                    return Err(EditError::OutOfRange);
                }
                changed.loop_length = length;
            }
            "timing" => changed.with_host = change.choice(TIMINGS)? == 1,
            "notes" => {
                let count = change.whole(1, MOST_NOTES as i64)? as usize;
                // A note that is new is the last one again, a beat on, round the loop.
                while notes.len() < count {
                    let last = *notes.last().expect("a sequencer has a note");
                    notes.push(SequencedNote {
                        start: (last.start + 1.0).rem_euclid(self.loop_length),
                        ..last
                    });
                }
                notes.truncate(count);
            }
            "root" => {
                changed.root = match change.choice(ROOTS)? {
                    0 => Root::HeldKey,
                    _ => Root::Fixed(match self.root {
                        Root::Fixed(key) => key,
                        Root::HeldKey => 60,
                    }),
                }
            }
            "root key" => {
                let key = change.whole(0, 127)? as u8;
                if let Root::Fixed(_) = self.root {
                    changed.root = Root::Fixed(key);
                }
            }
            _ => {
                let (k, part) = Self::parse(name).ok_or(EditError::NoSuchSetting)?;
                let note = notes.get_mut(k).ok_or(EditError::NoSuchSetting)?;
                match part {
                    "start" => {
                        let start = change.number()?;
                        if !(0.0..LONGEST_LOOP).contains(&start) {
                            return Err(EditError::OutOfRange);
                        }
                        note.start = start;
                    }
                    "length" => {
                        let length = change.number()?;
                        if !(SHORTEST_NOTE..=LONGEST_LOOP).contains(&length) {
                            return Err(EditError::OutOfRange);
                        }
                        note.length = length;
                    }
                    "semitones" => {
                        note.semitones =
                            change.whole(-i64::from(MOST_NOTE_SEMITONES), i64::from(MOST_NOTE_SEMITONES))? as i32
                    }
                    "velocity" => {
                        let velocity = change.number()?;
                        if !(0.0..=1.0).contains(&velocity) {
                            return Err(EditError::OutOfRange);
                        }
                        note.velocity = velocity as f32;
                    }
                    _ => return Err(EditError::NoSuchSetting),
                }
            }
        }
        changed.notes = Arc::from(notes);
        Ok(Arc::new(changed))
    }

    fn reshaped(&self, change: Reshape, rests: &[f32]) -> Result<(Arc<dyn ModuleSpec>, Vec<Option<usize>>), EditError> {
        let mut notes = self.notes.to_vec();
        match change {
            // A note split in two: each half as long, the second starting where the first ends.
            Reshape::Split(k) if k < notes.len() && notes.len() < MOST_NOTES => {
                let half = (notes[k].length / 2.0).max(SHORTEST_NOTE);
                notes[k].length = half;
                let second = SequencedNote {
                    start: (notes[k].start + half).rem_euclid(self.loop_length),
                    ..notes[k]
                };
                notes.insert(k + 1, second);
            }
            Reshape::Remove(k) if k < notes.len() && notes.len() > 1 => {
                notes.remove(k);
            }
            _ => return Err(EditError::OutOfRange),
        }
        let kept = (0..rests.len()).map(Some).collect();
        Ok((Arc::new(Self { notes: Arc::from(notes), ..self.clone() }), kept))
    }

    fn inputs(&self) -> Vec<Input> {
        Vec::new()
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
        Some(self.channels())
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        size_of::<PolyModule>() + voices * size_of::<PolyChannel>() + Schedule::memory(self.notes.len())
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let schedule = Arc::new(Schedule::of(self));
        let channels = (0..numbering.count)
            .map(|voice| PolyChannel {
                channel: numbering.number(voice),
                running: false,
                beats: 0.0,
                samples: 0,
                beat: 0.0,
                playing: None,
                pitch: 0.0,
                velocity: 0.0,
                number: 0,
            })
            .collect();
        Box::new(PolyModule {
            schedule,
            root: self.root,
            with_host: self.with_host,
            sample_rate: config.sample_rate,
            channels,
        })
    }
}

/// A polyphonic sequencer's channels, each working out its own notes from the one schedule.
struct PolyModule {
    schedule: Arc<Schedule>,
    root: Root,
    with_host: bool,
    sample_rate: f64,
    channels: Vec<PolyChannel>,
}

/// One channel as it plays: whether it runs; how many beats it had played when the tempo last
/// changed, the samples since, and the samples in a beat then, so that a beat at a steady tempo
/// falls on its exact sample; the note it plays, by its time round the loop and its place in the
/// order; and what it gives out.
struct PolyChannel {
    channel: usize,
    running: bool,
    beats: f64,
    samples: u64,
    beat: f64,
    playing: Option<(i64, usize)>,
    pitch: f32,
    velocity: f32,
    number: u32,
}

impl Module for PolyModule {
    fn process(&mut self, voices: &crate::module::Voices<'_>, _: crate::module::Inputs<'_>, mut outputs: crate::module::Outputs<'_>) {
        // Samples a beat: the sample rate times 60 over the tempo.
        let beat = self.sample_rate / (2.0 * f64::from(voices.pace()));
        let (transport, now) = voices.transport();
        let transport = *transport;
        let schedule = &*self.schedule;
        let length = schedule.loop_length;
        for &voice in voices.sounding() {
            let note = voices.note(voice);
            let channel = &mut self.channels[voice];
            let notes = schedule.of_channel(channel.channel);
            let span = outputs.mono(PolySequencer::GATE, voice).len();
            let mut gate = [0.0f32; crate::module::CHUNK];
            let mut pitch = [0.0f32; crate::module::CHUNK];
            let mut velocity = [0.0f32; crate::module::CHUNK];
            for at in 0..span {
                if !note.gate {
                    channel.running = false;
                    channel.playing = None;
                } else if !channel.running {
                    // Begun from the loop's start when a key goes down with none held.
                    channel.running = true;
                    channel.beats = 0.0;
                    channel.samples = 0;
                    channel.beat = beat;
                }
                let mut sounding = None;
                if channel.running {
                    if beat != channel.beat {
                        channel.beats += channel.samples as f64 / channel.beat;
                        channel.samples = 0;
                        channel.beat = beat;
                    }
                    // With the host's playing song, its loop laid on the song from its start.
                    let beats = if self.with_host && transport.playing {
                        transport.beats_at(now + at as u64, self.sample_rate)
                    } else {
                        channel.beats + channel.samples as f64 / beat
                    };
                    let round = libm::floor(beats / length);
                    let into = beats - round * length;
                    // The note sounding here, begun this time round or, running on past the
                    // loop's end, the last time round, but never before the first.
                    sounding = notes.iter().find_map(|&(_, place, sequenced)| {
                        let since = into - sequenced.start;
                        let (time, since) = if since >= 0.0 { (round, since) } else { (round - 1.0, since + length) };
                        (since < sequenced.length && time >= 0.0).then_some((time as i64, place, sequenced))
                    });
                    channel.samples += 1;
                }
                match sounding {
                    Some((time, place, sequenced)) => {
                        if channel.playing != Some((time, place)) {
                            channel.playing = Some((time, place));
                            let root = match self.root {
                                Root::HeldKey => note.key,
                                Root::Fixed(key) => key,
                            };
                            channel.pitch = f32::from(root) - 69.0 + sequenced.semitones as f32;
                            channel.velocity = note.velocity * sequenced.velocity;
                            // Numbered in the order the notes start, every time round counted.
                            let count = schedule.count.max(1) as i64;
                            channel.number = ((time * count + place as i64) % ((1 << 24) - 1)) as u32 + 1;
                        }
                        gate[at] = channel.number as f32;
                    }
                    None => {
                        channel.playing = None;
                        gate[at] = 0.0;
                    }
                }
                pitch[at] = channel.pitch;
                velocity[at] = channel.velocity;
            }
            outputs.mono(PolySequencer::GATE, voice).copy_from_slice(&gate[..span]);
            outputs.mono(PolySequencer::PITCH, voice).copy_from_slice(&pitch[..span]);
            outputs.mono(PolySequencer::VELOCITY, voice).copy_from_slice(&velocity[..span]);
        }
    }
}
