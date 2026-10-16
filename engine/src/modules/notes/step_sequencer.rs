//! The step sequencer: a loop of steps that plays notes of its own while a key is held, by the
//! host's tempo, one channel of notes, each step a note, a rest, or a glide, pitched from the key
//! held most lately or from a fixed root. Its channel hears the keys' latest note as its root and a
//! gate open while any key is held, as every channel of a source other than the keys does
//! (docs/engine/voices.md, section 2.4). Steps are edited as an MSEG's points are, split in two and
//! taken out (`ModuleSpec::reshaped`).
//!
//! Its step length is in beats, and follows the host's tempo always, heard as seconds at 60 over
//! the tempo (`Pace::Beats`), so it offers no tempo sync of its own. The pitch and velocity change
//! only where a step begins, so a key pressed within a step roots the next.
//!
//! Tested in testing/tests/sequencers.rs: each step a note numbered after the last, open for half
//! its step, at its pitch; a glide keeping the number and moving the pitch, a rest closing the gate;
//! begun again by a key after silence, the held key rooting the next step, a fixed root its own; the
//! step length following the tempo; a group cabled from it playing as the same notes from the keys,
//! to the bit, poly and mono; an envelope copied for its notes beginning again at each number; with
//! the host, joining where the song is; each the same in any blocks, as the reference, and split.
//!
//! Open: a step's semitones as inputs, so that they may be modulated.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voicing, lasting};
use crate::settings::{Reshape, Setting, SettingChange, SettingValue};

use super::{ROOTS, Root, TIMINGS, following};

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
/// none held. Each note's gate carries its number, counted from 1, as MIDI notes' does; a glide
/// keeps the number and moves the pitch. A new one has four notes: 0, 3, 7, and 12 semitones.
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
        self.number = following(self.number);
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

    /// Begins step `k`: a note takes a new number, opens the gate, and takes its pitch, the root
    /// and its semitones, and its velocity; a glide where the gate is open keeps the number and
    /// takes the pitch and velocity, a tie, and where it is closed is a note; a rest closes the
    /// gate, the pitch staying where it was.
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
