//! Parts of instruments: the resonator, a part that rings as a bar, a skin, a plate, a string,
//! or a tube does (docs/modules/filters/resonator.md); the mallet that strikes it
//! (docs/modules/oscillators/mallet.md); and the pickup that hears an electric piano's tine
//! (docs/modules/distortion/pickup.md).

use std::sync::Arc;

use calmsynth_dsp::decibels;
use calmsynth_dsp::mallet::{self, Blow, BlowShape};
use calmsynth_dsp::modal::{self, Body, LANES, Lane, Loss, MOST_MODES, Modes, Tuned};
use calmsynth_dsp::oversample::{Factor, Oversampler};
use calmsynth_dsp::pitch::exp2;
use calmsynth_dsp::shaper::{Shape, Shaper};
use calmsynth_dsp::string::TOP_HERTZ;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Gate, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::modules::random::{draw, seed};
use crate::settings::{FormulaAbout, Setting, SettingChange, SettingValue, options};

// ── The resonator ──

/// What a resonator is, which says where its modes are and how each is shaped
/// (calmsynth_dsp::modal::Body); or a formula, by which the player says where they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResonatorKind {
    Bar,
    Tine,
    Membrane,
    Plate,
    String,
    ClosedTube,
    Formula,
}

/// The kinds, in the order the kind setting lists them.
const KINDS: [ResonatorKind; 7] = [
    ResonatorKind::Bar,
    ResonatorKind::Tine,
    ResonatorKind::Membrane,
    ResonatorKind::Plate,
    ResonatorKind::String,
    ResonatorKind::ClosedTube,
    ResonatorKind::Formula,
];

/// A formula as it was typed, and the table made of it: its value for each mode's number.
pub type ModeFormula = (Arc<str>, Arc<[f32]>);

/// A part of an instrument, as its modes: a bar, a tine, a skin, a plate, a string, or a tube,
/// or modes a formula places, rung by the sound put into it. A mallet strikes it, a burst of
/// noise scrapes it, and any sound at all is heard through it as through a body.
///
/// Its lowest mode is at its pitch, in semitones from the note, or with no key tracking at its
/// frequency, in hertz, which is how a body that every note shares is tuned. It falls 60 dB in
/// its decay, in seconds, at its lowest mode, and in its top decay at 4 kHz, or twice the lowest
/// mode where that is higher, as the string does, and sooner still above. The strike point is
/// where along it the sound goes in, and the pickup point where it is heard, each from 0 to 1:
/// a mode is driven by how far it moves at the one and heard by how far it moves at the other,
/// so that a string struck a seventh of the way along has no seventh partial. A damper, where it
/// has one, comes down when the key is let go: the modes then fall in the damped decay, each by
/// how far it moves at the damper point, so that one still there rings on.
///
/// The modes are retuned every 16 samples where an input has moved, counted from when the
/// voice was built, and at once where a note begins or its key is let go; between, they turn as
/// they were. A pitch moved at the rate of sound is therefore heard in steps of 16 samples.
#[derive(Clone)]
pub struct Resonator {
    pub kind: ResonatorKind,
    /// How many modes it has, from 1 to [`MOST_MODES`].
    pub modes: usize,
    /// Whether its pitch follows the keyboard; if not, its frequency is played.
    pub tracking: bool,
    pub damper: bool,
    /// A plate's length over its width, from 1.
    pub aspect: f32,
    /// For the formula kind, where each mode is, as a multiple of the pitch; with none typed,
    /// the whole multiples, which is the formula `n`.
    pub ratios: Option<ModeFormula>,
    /// How strongly each mode sounds; with none typed, as it is, which is the formula `1`.
    pub levels: Option<ModeFormula>,
    pub pitch: f32,
    pub frequency: f32,
    pub decay: f32,
    pub top_decay: f32,
    pub strike: f32,
    pub pickup: f32,
    pub inharmonicity: f32,
    pub damped_decay: f32,
    pub damper_point: f32,
    /// The part's modes, made whenever a setting that says what they are is set.
    shapes: Arc<Modes>,
}

impl std::fmt::Debug for Resonator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Resonator")
            .field("kind", &self.kind)
            .field("modes", &self.modes)
            .field("tracking", &self.tracking)
            .field("damper", &self.damper)
            .field("aspect", &self.aspect)
            .field("ratios", &self.ratios.as_ref().map(|formula| &formula.0))
            .field("levels", &self.levels.as_ref().map(|formula| &formula.0))
            .finish_non_exhaustive()
    }
}

impl PartialEq for Resonator {
    fn eq(&self, other: &Self) -> bool {
        let text = |formula: &Option<ModeFormula>| formula.as_ref().map(|formula| formula.0.clone());
        self.kind == other.kind
            && self.modes == other.modes
            && self.tracking == other.tracking
            && self.damper == other.damper
            && self.aspect == other.aspect
            && text(&self.ratios) == text(&other.ratios)
            && text(&self.levels) == text(&other.levels)
            && self.rests() == other.rests()
    }
}

/// The fewest seconds and the most a decay is held to.
const DECAYS: (f32, f32) = (0.001, 1000.0);

/// How often the modes are retuned, in samples.
const RETUNED_EVERY: u32 = 16;

/// How many retunings pass between looks at whether the modes have come to rest.
const RESTS_LOOKED_FOR_EVERY: u32 = 16;

/// Below this, as the square of an amplitude, a resonator no longer holds its voice: 90 dB
/// under full scale.
const HELD_ABOVE: f32 = 1e-9;

impl Resonator {
    pub const AUDIO: usize = 0;
    pub const PITCH: usize = 1;
    pub const FREQUENCY: usize = 2;
    pub const DECAY: usize = 3;
    pub const TOP_DECAY: usize = 4;
    pub const STRIKE_POINT: usize = 5;
    pub const PICKUP_POINT: usize = 6;
    pub const INHARMONICITY: usize = 7;
    pub const DAMPED_DECAY: usize = 8;
    pub const DAMPER_POINT: usize = 9;

    /// A resonator of a kind with so many modes, following the keyboard, with no damper.
    pub fn new(kind: ResonatorKind, modes: usize) -> Self {
        let modes = modes.clamp(1, MOST_MODES);
        let aspect = 1.5;
        Self {
            kind,
            modes,
            tracking: true,
            damper: false,
            aspect,
            ratios: None,
            levels: None,
            pitch: 0.0,
            frequency: 440.0,
            decay: 2.0,
            top_decay: 0.5,
            strike: 0.3,
            pickup: 0.75,
            inharmonicity: 0.0,
            damped_decay: 0.2,
            damper_point: 0.5,
            shapes: Arc::new(Modes::new(Self::body(kind, aspect), modes)),
        }
    }

    /// The same, as a part of a kind with so many modes: its modes are found again.
    fn shaped(self, kind: ResonatorKind, modes: usize, aspect: f32) -> Self {
        Self {
            kind,
            modes,
            aspect,
            shapes: Arc::new(Modes::new(Self::body(kind, aspect), modes)),
            ..self
        }
    }

    /// The same, played at a frequency and not from the keyboard: a body.
    pub fn fixed(self, hertz: f32) -> Self {
        Self {
            tracking: false,
            frequency: hertz,
            ..self
        }
    }

    /// The same, with a damper that falls when the key is let go.
    pub fn damped(self, seconds: f32, point: f32) -> Self {
        Self {
            damper: true,
            damped_decay: seconds,
            damper_point: point,
            ..self
        }
    }

    /// The same, with its modes placed by a formula's table, or their levels set by one.
    pub fn with_formula(self, about: FormulaAbout, text: &str, table: Arc<[f32]>) -> Self {
        let formula = Some((Arc::from(text), table));
        match about {
            FormulaAbout::ModeLevel => Self { levels: formula, ..self },
            _ => Self { ratios: formula, ..self },
        }
    }

    fn body(kind: ResonatorKind, aspect: f32) -> Body {
        match kind {
            ResonatorKind::Bar => Body::Bar,
            ResonatorKind::Tine => Body::Tine,
            ResonatorKind::Membrane => Body::Membrane,
            ResonatorKind::Plate => Body::Plate { aspect },
            ResonatorKind::String => Body::String,
            ResonatorKind::ClosedTube => Body::ClosedTube,
            ResonatorKind::Formula => Body::Free,
        }
    }

    fn rests(&self) -> [f32; 9] {
        [
            self.pitch,
            self.frequency,
            self.decay,
            self.top_decay,
            self.strike,
            self.pickup,
            self.inharmonicity,
            self.damped_decay,
            self.damper_point,
        ]
    }

    /// Whether the kind has places along it: a formula's modes have none.
    fn has_places(&self) -> bool {
        self.kind != ResonatorKind::Formula
    }
}

impl ModuleSpec for Resonator {
    fn name(&self) -> &'static str {
        "resonator"
    }

    fn settings(&self) -> Vec<Setting> {
        let text = |formula: &Option<ModeFormula>, otherwise: &str| {
            formula
                .as_ref()
                .map_or_else(|| otherwise.to_string(), |(text, _)| text.to_string())
        };
        let mut settings = vec![
            Setting {
                category: "",
                name: "kind",
                value: SettingValue::Choice {
                    chosen: KINDS.iter().position(|&kind| kind == self.kind).unwrap_or(0),
                    options: options::RESONATOR_KINDS,
                },
            },
            Setting {
                category: "",
                name: "modes",
                value: SettingValue::Whole {
                    value: self.modes as i64,
                    least: 1,
                    most: MOST_MODES as i64,
                },
            },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Switch(self.tracking),
            },
            Setting {
                category: "",
                name: "damper",
                value: SettingValue::Switch(self.damper),
            },
        ];
        // The aspect is a plate's alone and the ratio formula a formula's, and each is offered
        // only then; both are kept, and may be set, whatever the kind, so that a saved patch
        // loads in any order.
        if self.kind == ResonatorKind::Plate {
            settings.push(Setting {
                category: "",
                name: "aspect",
                value: SettingValue::Number {
                    value: f64::from(self.aspect),
                    unit: "",
                },
            });
        }
        if self.kind == ResonatorKind::Formula {
            settings.push(Setting {
                category: "",
                name: "ratio formula",
                value: SettingValue::Formula {
                    text: text(&self.ratios, "n"),
                    about: FormulaAbout::ModeRatio,
                },
            });
        }
        settings.push(Setting {
            category: "",
            name: "level formula",
            value: SettingValue::Formula {
                text: text(&self.levels, "1"),
                about: FormulaAbout::ModeLevel,
            },
        });
        settings
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let formula = |about: FormulaAbout| match change {
            SettingChange::Formula(table, text) if table.len() == about.places() => {
                Ok(Some((Arc::from(text.as_str()), Arc::clone(table))))
            }
            SettingChange::Formula(..) => Err(EditError::OutOfRange),
            _ => Err(EditError::WrongKindOfValue),
        };
        let changed = self.clone();
        Ok(Arc::new(match name {
            "kind" => {
                let kind = KINDS[change.choice(options::RESONATOR_KINDS)?];
                changed.shaped(kind, self.modes, self.aspect)
            }
            "modes" => {
                let modes = change.whole(1, MOST_MODES as i64)? as usize;
                changed.shaped(self.kind, modes, self.aspect)
            }
            "aspect" => match change.number()? {
                aspect if (1.0..=16.0).contains(&aspect) => {
                    changed.shaped(self.kind, self.modes, aspect as f32)
                }
                _ => return Err(EditError::OutOfRange),
            },
            "key tracking" => Self {
                tracking: change.switch()?,
                ..changed
            },
            "damper" => Self {
                damper: change.switch()?,
                ..changed
            },
            "ratio formula" => Self {
                ratios: formula(FormulaAbout::ModeRatio)?,
                ..changed
            },
            "level formula" => Self {
                levels: formula(FormulaAbout::ModeLevel)?,
                ..changed
            },
            _ => return Err(EditError::NoSuchSetting),
        }))
    }

    fn inputs(&self) -> Vec<Input> {
        let seconds = |name: &'static str, rest: f32, depth: f32, nudge: f32| {
            Input::parameter(name, rest, Combines::Adds)
                .unit("seconds")
                .depth(0.0, depth)
                .nudged_by(nudge)
        };
        let place = |name: &'static str, rest: f32| {
            Input::parameter(name, rest, Combines::Adds)
                .depth(0.0, 0.1)
                .nudged_by(0.01)
        };
        vec![
            Input::audio("audio"),
            Input::pitch("pitch", self.pitch, 1.0).used(self.tracking),
            Input::frequency("frequency", self.frequency).used(!self.tracking),
            seconds("decay", self.decay, 1.0, 0.1),
            seconds("top decay", self.top_decay, 0.5, 0.05),
            place("strike point", self.strike).used(self.has_places()),
            place("pickup point", self.pickup).used(self.has_places()),
            Input::parameter("inharmonicity", self.inharmonicity, Combines::Adds)
                .range(0.0, 0.1)
                .depth(0.0, 0.001)
                .nudged_by(0.0001)
                .used(self.kind == ResonatorKind::String),
            seconds("damped decay", self.damped_decay, 0.1, 0.01).used(self.damper),
            place("damper point", self.damper_point).used(self.damper && self.has_places()),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    /// Following the keyboard it is a part of each note; at a frequency of its own it is a
    /// body, and takes after what feeds it.
    fn voicing(&self) -> Voicing {
        if self.tracking {
            Voicing::PerVoice
        } else {
            Voicing::Follow
        }
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        let lanes = self.modes.div_ceil(LANES);
        let each = 2 * lanes * size_of::<Lane>()
            + 2 * lanes * size_of::<Tuned>()
            + 5 * lanes * size_of::<[f32; LANES]>();
        Each::<ResonatorVoice>::memory(voices) + voices * each
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let lanes = self.modes.div_ceil(LANES);
        let gains = || vec![[0.0f32; LANES]; lanes].into_boxed_slice();
        Each::build(numbering.count, || ResonatorVoice {
            shapes: Arc::clone(&self.shapes),
            ratios: self
                .ratios
                .as_ref()
                .filter(|_| self.kind == ResonatorKind::Formula)
                .map(|(_, table)| Arc::clone(table)),
            levels: self.levels.as_ref().map(|(_, table)| Arc::clone(table)),
            modes: self.modes,
            tracking: self.tracking,
            damper: self.damper,
            rate: config.sample_rate,
            state: [0, 1].map(|_| vec![Lane::default(); lanes].into_boxed_slice()),
            tuned: [0, 1].map(|_| vec![Tuned::default(); lanes].into_boxed_slice()),
            heard: [gains(), gains()],
            picked: gains(),
            drive: gains(),
            damping: gains(),
            last: [u32::MAX; 11],
            due: 0,
            looks: 0,
            alike: true,
            still: true,
            gate: false,
            released: 0,
            rings: 0.0,
        })
    }
}

struct ResonatorVoice {
    shapes: Arc<Modes>,
    /// Where a formula puts each mode, as a multiple of the pitch.
    ratios: Option<Arc<[f32]>>,
    levels: Option<Arc<[f32]>>,
    modes: usize,
    tracking: bool,
    damper: bool,
    rate: f64,
    /// For each channel, the modes as they ring, their turns, and how much of each is heard.
    state: [Box<[Lane]>; 2],
    tuned: [Box<[Tuned]>; 2],
    heard: [Box<[[f32; LANES]]>; 2],
    /// For each mode, how far it moves at the pickup point, how hard the sound drives it at the
    /// strike point, and how far it moves at the damper point, squared.
    picked: Box<[[f32; LANES]]>,
    drive: Box<[[f32; LANES]]>,
    damping: Box<[[f32; LANES]]>,
    /// What the inputs and the key were heard as when the modes were last tuned, to the bit.
    last: [u32; 11],
    /// Samples until the inputs are next looked at.
    due: u32,
    /// Retunings since the modes were last looked at for having come to rest.
    looks: u32,
    /// Whether the right channel is the left, having heard the same in every bit since it was
    /// last still; while it is, only the left is run, and its sound copied.
    alike: bool,
    /// Whether every mode is at rest, exactly: nothing is worked out until sound arrives.
    still: bool,
    gate: bool,
    /// Samples since the key was let go.
    released: u32,
    /// The decay the lowest mode has as it is tuned now, in seconds.
    rings: f32,
}

impl ResonatorVoice {
    /// Tunes the modes to the inputs as they are at sample `at`, where anything has moved since
    /// they were last tuned.
    fn tune(&mut self, at: usize, inputs: &VoiceInputs<'_>, gate: bool) {
        let port = if self.tracking { Resonator::PITCH } else { Resonator::FREQUENCY };
        let hertz = inputs.stereo(port).map(|channel| channel[at]);
        let mono = |port: usize| inputs.mono(port)[at];
        let (decay, top) = (mono(Resonator::DECAY), mono(Resonator::TOP_DECAY));
        let places = [Resonator::STRIKE_POINT, Resonator::PICKUP_POINT, Resonator::DAMPER_POINT].map(mono);
        let inharmonicity = mono(Resonator::INHARMONICITY);
        let damped = mono(Resonator::DAMPED_DECAY);
        let now = [
            hertz[0].to_bits(),
            hertz[1].to_bits(),
            decay.to_bits(),
            top.to_bits(),
            inharmonicity.to_bits(),
            damped.to_bits(),
            u32::from(gate),
            places[0].to_bits(),
            places[1].to_bits(),
            places[2].to_bits(),
            0,
        ];
        if now == self.last {
            return;
        }
        let (modes, lanes) = (self.modes, self.modes.div_ceil(LANES));
        if now[7..] != self.last[7..] {
            let per_sample = (modal::DRIVE / self.rate) as f32;
            for k in 0..lanes * LANES {
                let (lane, l) = (k / LANES, k % LANES);
                if k >= modes {
                    (self.picked[lane][l], self.drive[lane][l], self.damping[lane][l]) = (0.0, 0.0, 0.0);
                    continue;
                }
                let level = self.levels.as_ref().map_or(1.0, |levels| levels[k]);
                let level = if level.is_finite() { level.clamp(-1000.0, 1000.0) } else { 0.0 };
                let weight = self.shapes.weight(k);
                let [struck, picked, damper] = places.map(|place| self.shapes.shape(k, place));
                self.picked[lane][l] = picked;
                self.drive[lane][l] = struck * weight * level * per_sample;
                self.damping[lane][l] = (damper * damper * weight).min(1.0);
            }
        }
        self.last = now;
        let finite = |x: f32, otherwise: f32| if x.is_finite() { x } else { otherwise };
        let decay = finite(decay, DECAYS.1).clamp(DECAYS.0, DECAYS.1);
        let damped = finite(damped, DECAYS.1).clamp(DECAYS.0, decay);
        let down = self.damper && !gate;
        // What the damper adds where a mode moves all the way under it. A mode still at the
        // damper rings on in the decay, so the decay is how long the part may hold its voice.
        let pressed = if down { f64::from(1.0 / damped - 1.0 / decay) } else { 0.0 };
        self.rings = decay;
        let stiffness = f64::from(finite(inharmonicity, 0.0).clamp(0.0, 0.1));
        let sides = if now[0] == now[1] { 1 } else { 2 };
        let per_rate = 1.0 / self.rate;
        for channel in 0..sides {
            let lowest = f64::from(finite(hertz[channel], 440.0)).clamp(0.0, self.rate);
            let top_hertz = TOP_HERTZ.max(2.0 * lowest).min(0.45 * self.rate);
            let loss = Loss::new(f64::from(decay), f64::from(top), lowest, top_hertz);
            for lane in 0..lanes {
                let mut cycles = [1.0f64; LANES];
                let mut falls = [0.0f64; LANES];
                let mut heard = [0.0f32; LANES];
                for l in 0..LANES {
                    let k = lane * LANES + l;
                    if k >= modes {
                        continue;
                    }
                    let ratio = match &self.ratios {
                        Some(ratios) if ratios[k].is_finite() && ratios[k] > 0.0 => f64::from(ratios[k]),
                        Some(_) => continue,
                        None => self.shapes.ratio(k, stiffness),
                    };
                    let at_hertz = lowest * ratio;
                    cycles[l] = at_hertz * per_rate;
                    falls[l] = (loss.at(at_hertz) + pressed * f64::from(self.damping[lane][l])) * per_rate;
                    heard[l] = self.picked[lane][l] * modal::below_half_the_rate(cycles[l]);
                }
                self.tuned[channel][lane].set(&cycles, &falls, &self.drive[lane]);
                self.heard[channel][lane] = heard;
            }
        }
        if sides == 1 {
            let [left, right] = &mut self.tuned;
            right.copy_from_slice(left);
            let [left, right] = &mut self.heard;
            right.copy_from_slice(left);
        }
    }

    /// Every mode at rest, as it was built.
    fn rest(&mut self) {
        for channel in &mut self.state {
            channel.fill(Lane::default());
        }
        self.still = true;
        self.alike = true;
    }
}

impl Voice for ResonatorVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Resonator::AUDIO);
        let span = inputs.span();
        if note.gate != self.gate {
            self.gate = note.gate;
            self.due = 0;
        }
        self.released = if note.gate { 0 } else { self.released.saturating_add(span as u32) };
        // The two sides alike, as a mono blow makes them, the left is run and copied; the first
        // time they differ, the right takes up the left's ringing and goes its own way.
        let port = if self.tracking { Resonator::PITCH } else { Resonator::FREQUENCY };
        let pitch = inputs.stereo(port);
        let alike = crate::modules::same(sound[0], sound[1]) && crate::modules::same(pitch[0], pitch[1]);
        if self.alike && !alike {
            let [left, right] = &mut self.state;
            right.copy_from_slice(left);
            self.alike = false;
        }
        let channels = if self.alike { 1 } else { 2 };
        let [left, right] = outputs.stereo(0);
        let mut out = [left, right];
        let mut at = 0;
        while at < span {
            if self.due == 0 {
                self.tune(at, &inputs, note.gate);
                self.due = RETUNED_EVERY;
                self.looks += 1;
                if self.looks >= RESTS_LOOKED_FOR_EVERY {
                    self.looks = 0;
                    // Modes far below anything heard are put at rest, so that a part left
                    // alone costs nothing and never slows on numbers too small to be whole.
                    let size = modal::size(&self.state[0]) + modal::size(&self.state[1]);
                    if !self.still && size < 1e-30 {
                        self.rest();
                    }
                }
            }
            let run = (self.due as usize).min(span - at);
            let quiet = |channel: &[f32]| channel[at..at + run].iter().all(|&x| x == 0.0);
            let silence = [quiet(sound[0]), quiet(sound[1])];
            if self.still && silence[0] && silence[1] {
                for channel in out.iter_mut().take(channels) {
                    channel[at..at + run].fill(0.0);
                }
            } else {
                self.still = false;
                for (channel, out) in out.iter_mut().enumerate().take(channels) {
                    let (state, tuned) = (&mut self.state[channel], &self.tuned[channel]);
                    let (heard, out) = (&self.heard[channel], &mut out[at..at + run]);
                    // With nothing put in, the modes ring on at two thirds of the work, and
                    // give what they would for silence put in, to the bit.
                    if silence[channel] {
                        modal::ring(state, tuned, heard, out);
                    } else {
                        modal::run(state, tuned, heard, &sound[channel][at..at + run], out);
                    }
                }
            }
            self.due -= run as u32;
            at += run;
        }
        if self.alike {
            let [left, right] = out;
            right.copy_from_slice(left);
        }
    }

    /// A new note is tuned to at its first sample, and not at the next retuning.
    fn note_on(&mut self, _: bool) {
        self.due = 0;
    }

    /// While it rings on after its key is let go: until it is 90 dB under full scale, and for no
    /// longer than one and a half of its decay, in which it falls 90 dB of itself, so that a
    /// sound that never stops going into it does not hold the voice for good.
    fn holds(&self) -> bool {
        if self.still {
            return false;
        }
        let longest = 1.5 * f64::from(self.rings) * self.rate;
        let loudness = modal::loudness(&self.state[0], &self.heard[0])
            .max(modal::loudness(&self.state[1], &self.heard[1]));
        f64::from(self.released) < longest && loudness > HELD_ABOVE
    }

    fn ended(&mut self) {
        self.rest();
        self.due = 0;
    }
}

// ── The mallet ──

/// A mallet: one blow for each note, a pulse as long as the mallet is in touch with what it
/// strikes (calmsynth_dsp::mallet), to be put into a resonator or a string.
///
/// Its hardness is in hertz: the blow is in touch for one over it, and drives what it strikes
/// fully up to about half of it, by half at it, and not at all from twice it. A blow carries
/// the same push however hard, so hardening it brightens what it strikes and leaves the low
/// partials as they were. The note's velocity is in the blow of itself: the softest note is
/// softer than the hardest by the dynamics, in dB, and less hard by the stiffening, in octaves,
/// as felt is that is not pressed far. A share of the blow may be noise. A mallet let fall
/// bounces: the first bounce comes the bounce time after the blow of the hardest note, and
/// sooner after a softer one, and each bounce is weaker and sooner than the last by the
/// bounciness, as a ball's are. A gate opening at its trigger strikes too, at the velocity of
/// the note being played.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mallet {
    pub amplitude: f32,
    /// In hertz.
    pub hardness: f32,
    /// How the blow is given: the round hump, or the felt's law, which feels the string.
    pub blow: BlowShape,
    /// How far the string, where it is struck, moves the felt: 0 for not at all.
    pub give: f32,
    /// In dB.
    pub dynamics: f32,
    /// In octaves.
    pub stiffening: f32,
    pub noise: f32,
    /// In seconds; nothing for a mallet that does not bounce.
    pub bounce_time: f32,
    pub bounciness: f32,
}

impl Mallet {
    pub const AMPLITUDE: usize = 0;
    pub const HARDNESS: usize = 1;
    pub const DYNAMICS: usize = 2;
    pub const STIFFENING: usize = 3;
    pub const NOISE: usize = 4;
    pub const BOUNCE_TIME: usize = 5;
    pub const BOUNCINESS: usize = 6;
    pub const TRIGGER: usize = 7;
    pub const STRING: usize = 8;
    pub const GIVE: usize = 9;

    /// The same, striking by the felt's law.
    pub fn felt(self) -> Self {
        Self {
            blow: BlowShape::Felt,
            ..self
        }
    }
}

const BLOWS: [BlowShape; 2] = [BlowShape::Round, BlowShape::Felt];

impl Default for Mallet {
    fn default() -> Self {
        Self {
            amplitude: 1.0,
            hardness: mallet::REFERENCE,
            blow: BlowShape::Round,
            give: 1.0,
            dynamics: 12.0,
            stiffening: 1.0,
            noise: 0.0,
            bounce_time: 0.0,
            bounciness: 0.5,
        }
    }
}

/// The most a bounce keeps of the blow before it.
const MOST_BOUNCINESS: f32 = 0.95;

/// A bounce weaker than this share of its note's blow is not played, nor any after it.
const FAINTEST_BOUNCE: f32 = 0.001;

/// The bounces still to come.
#[derive(Clone, Copy)]
struct Bounces {
    /// Samples until the next.
    countdown: u32,
    /// How long after the last blow the next comes, in samples, and what share of the note's
    /// blow it is.
    gap: f64,
    share: f32,
    /// What each keeps of the one before.
    keeps: f32,
}

struct MalletVoice {
    blow: Blow,
    /// Whether the blow is the felt's, which feels the string.
    felt: bool,
    bounces: Option<Bounces>,
    /// Whether a note has begun and its blow is still to be struck, at the next sample.
    pending: bool,
    trigger: Gate,
    random: u64,
    rate: f32,
}

impl MalletVoice {
    /// Strikes, at sample `at`: a blow of `share` of what the note's velocity makes.
    fn strike(&mut self, at: usize, inputs: &VoiceInputs<'_>, velocity: f32, share: f32) {
        let heard = |port: usize| {
            let value = inputs.mono(port)[at];
            if value.is_finite() { value } else { 0.0 }
        };
        let velocity = if velocity.is_finite() { velocity.clamp(0.0, 1.0) } else { 0.0 };
        let softer = decibels::gain(-heard(Mallet::DYNAMICS).max(0.0) * (1.0 - velocity));
        let duller = heard(Mallet::STIFFENING).max(0.0) * (1.0 - velocity * share);
        let hardness = heard(Mallet::HARDNESS).max(0.0) * exp2(f64::from(-duller)) as f32;
        let length = mallet::contact(hardness, self.rate);
        let peak = heard(Mallet::AMPLITUDE) * softer * share * mallet::height(hardness, self.rate);
        self.blow.begin(length, peak, heard(Mallet::NOISE));
    }

    /// Sets the bounces that follow a note's blow struck at sample `at`.
    fn let_fall(&mut self, at: usize, inputs: &VoiceInputs<'_>, velocity: f32) {
        let time = inputs.mono(Mallet::BOUNCE_TIME)[at];
        let keeps = inputs.mono(Mallet::BOUNCINESS)[at];
        self.bounces = None;
        if !(time > 0.0 && keeps > 0.0 && time.is_finite()) {
            return;
        }
        let keeps = keeps.min(MOST_BOUNCINESS);
        let gap = f64::from(time.min(10.0)) * f64::from(velocity.clamp(0.0, 1.0)) * f64::from(self.rate);
        if gap > f64::from(self.blow.length()) {
            self.bounces = Some(Bounces {
                countdown: gap.round() as u32,
                gap,
                share: keeps,
                keeps,
            });
        }
    }
}

impl ModuleSpec for Mallet {
    fn name(&self) -> &'static str {
        "mallet"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "blow",
            value: SettingValue::Choice {
                chosen: BLOWS.iter().position(|&b| b == self.blow).unwrap_or(0),
                options: options::BLOWS,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "blow" => Ok(Arc::new(Self {
                blow: BLOWS[change.choice(options::BLOWS)?],
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        let felt = self.blow == BlowShape::Felt;
        vec![
            Input::parameter("amplitude", self.amplitude, Combines::Multiplies),
            Input::parameter("hardness", self.hardness, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(100.0),
            Input::parameter("dynamics", self.dynamics, Combines::Adds)
                .unit("dB")
                .range(0.0, 60.0)
                .depth(0.0, 6.0)
                .nudged_by(1.0),
            Input::parameter("stiffening", self.stiffening, Combines::Adds)
                .unit("octaves")
                .range(0.0, 4.0)
                .depth(0.0, 1.0)
                .nudged_by(0.1),
            Input::parameter("noise", self.noise, Combines::Adds)
                .depth(0.0, 0.25)
                .nudged_by(0.05),
            Input::parameter("bounce time", self.bounce_time, Combines::Adds)
                .unit("seconds")
                .range(0.0, 1.0)
                .depth(0.0, 0.1)
                .nudged_by(0.01),
            Input::parameter("bounciness", self.bounciness, Combines::Adds)
                .depth(0.0, 0.1)
                .nudged_by(0.05),
            Input::gate("trigger", 0.0, Combines::Adds),
            Input::audio("string").used(felt),
            Input::parameter("give", self.give, Combines::Adds)
                .range(0.0, 4.0)
                .depth(0.0, 1.0)
                .nudged_by(0.1)
                .used(felt),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<MalletVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let mut voice = 0;
        Each::build(numbering.count, || {
            let number = numbering.number(voice) + 1;
            voice += 1;
            MalletVoice {
                blow: Blow::shaped(self.blow),
                felt: self.blow == BlowShape::Felt,
                bounces: None,
                pending: false,
                trigger: Gate::default(),
                random: seed(number),
                rate: config.sample_rate as f32,
            }
        })
    }
}

impl Voice for MalletVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let trigger = inputs.mono(Mallet::TRIGGER);
        let string = inputs.stereo(Mallet::STRING)[0];
        let give = inputs.mono(Mallet::GIVE);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let opened = self.trigger.hear(trigger[at]);
            if self.pending || opened {
                self.pending = false;
                self.strike(at, &inputs, note.velocity, 1.0);
                self.let_fall(at, &inputs, note.velocity);
            } else if let Some(mut bounces) = self.bounces {
                bounces.countdown = bounces.countdown.saturating_sub(1);
                if bounces.countdown == 0 {
                    self.strike(at, &inputs, note.velocity, bounces.share);
                    bounces.gap *= f64::from(bounces.keeps);
                    bounces.share *= bounces.keeps;
                    bounces.countdown = bounces.gap.round() as u32;
                    // The bounces end where one would be too faint to hear, or would come
                    // before the one before it was over.
                    let over = bounces.share < FAINTEST_BOUNCE || bounces.gap <= f64::from(self.blow.length());
                    self.bounces = (!over).then_some(bounces);
                } else {
                    self.bounces = Some(bounces);
                }
            }
            // A draw for each sample of a blow, whether it has noise in it or not, so that the
            // noise input does not move where in its stream the voice is.
            let noise = if self.blow.going() { draw(&mut self.random) as f32 } else { 0.0 };
            left[at] = if self.felt {
                self.blow.next_felt(noise, string[at], give[at])
            } else {
                self.blow.next(noise)
            };
        }
        right.copy_from_slice(left);
    }

    fn note_on(&mut self, _: bool) {
        self.pending = true;
    }

    /// While a blow is being given or a bounce is still to come.
    fn holds(&self) -> bool {
        self.pending || self.blow.going() || self.bounces.is_some()
    }

    fn ended(&mut self) {
        self.blow.reset();
        self.bounces = None;
        self.pending = false;
    }
}

// ── The pickup ──

/// An electric piano's pickup (Rory, 3 October 2026: a module of its own): what a magnet and
/// coil make of a tine swinging past them, the flux through the coil for where the tine is,
///
/// ```text
/// flux(x) = 1 / (1 + ((x + offset) / distance)^2)
/// ```
///
/// which is greatest with the tine right before the pickup and falls away either side. The
/// distance is how far off the pickup is, and the offset how far to one side of it the tine
/// rests, both in the measure the sound is in, where a sound of full scale swings 1. What is
/// given out is the flux less what it is at rest, times the distance and the number that makes
/// its steepest slope 1 (calmsynth_dsp::shaper::Shape::Pickup): a quiet sound resting where the
/// slope is steepest, the distance over the square root of 3 to the side, comes out as it went
/// in, whatever the distance, so that the distance sets how much the sound is bent and not how
/// loud it is. At an offset of 0 the tine swings across the middle, each way alike, and the
/// note comes out an octave up.
///
/// It is antialiased and oversampled as the distortion is, whose shaper it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pickup {
    pub distance: f32,
    pub offset: f32,
    pub oversampling: Factor,
}

/// The nearest a pickup is brought, so that nothing is divided by nothing.
const NEAREST: f32 = 0.001;

/// The oversampling factors, in the order the setting lists them, which is the distortion's.
const FACTORS: [Factor; 4] = [Factor::One, Factor::Two, Factor::Four, Factor::Eight];

impl Pickup {
    pub const AUDIO: usize = 0;
    pub const DISTANCE: usize = 1;
    pub const OFFSET: usize = 2;
}

impl Default for Pickup {
    fn default() -> Self {
        Self {
            distance: 0.25,
            offset: 0.1,
            oversampling: Factor::Four,
        }
    }
}

struct PickupVoice {
    factor: Factor,
    channels: [Shaper; 2],
    oversamplers: [Oversampler; 2],
}

impl ModuleSpec for Pickup {
    fn name(&self) -> &'static str {
        "pickup"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "oversampling",
            value: SettingValue::Choice {
                chosen: FACTORS.iter().position(|&f| f == self.oversampling).unwrap_or(0),
                options: options::OVERSAMPLING,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "oversampling" => Ok(Arc::new(Self {
                oversampling: FACTORS[change.choice(options::OVERSAMPLING)?],
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("distance", self.distance, Combines::Adds)
                .range(0.01, 2.0)
                .depth(0.0, 0.1)
                .nudged_by(0.01),
            Input::parameter("offset", self.offset, Combines::Adds)
                .range(-1.0, 1.0)
                .depth(0.0, 0.1)
                .nudged_by(0.01),
        ]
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<PickupVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || PickupVoice {
            factor: self.oversampling,
            channels: [Shaper::new(); 2],
            oversamplers: [Oversampler::new(); 2],
        })
    }
}

impl Voice for PickupVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Pickup::AUDIO);
        let (distance, offset) = (inputs.mono(Pickup::DISTANCE), inputs.mono(Pickup::OFFSET));
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let shaper = &mut self.channels[channel];
            let oversampler = &mut self.oversamplers[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                // The shape takes the sound and the offset each as a share of the distance.
                let far = if distance[at].is_finite() { distance[at].max(NEAREST) } else { 1.0 };
                let near = 1.0 / far;
                let bias = if offset[at].is_finite() { offset[at] * near } else { 0.0 };
                *out = oversampler.run(self.factor, sound[channel][at], |x| {
                    far * shaper.next(Shape::Pickup, x * near, bias)
                });
            }
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.channels = [Shaper::new(); 2];
        self.oversamplers = [Oversampler::new(); 2];
    }
}
