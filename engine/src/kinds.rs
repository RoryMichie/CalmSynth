//! Every kind of module the synthesizer has, in one list: what a request names it by, what it is
//! called, whether the player may insert one, and how a new one is made. The plugin's catalogue,
//! the patch file's blanks, and the tests every kind is held to all read it, so that a new kind is
//! added here once and nowhere else.

use std::sync::{Arc, OnceLock};

use calmsynth_dsp::wavetable::Wavetable;

use crate::module::ModuleSpec;
use crate::settings::{SettingChange, SettingValue};
use crate::modules::{
    Alternator, AlternatorOrder, Comparator, Counter, Envelope, EnvelopeMode, Filter, FlipFlop,
    Gain, Ladder, Logic, LogicOperator, Lorenz, Macro, Math, MathOperator, Modulation, Noise,
    NoiseColour, NoteSignals, Oscillator, Pan, ProbabilityGate, Probe, Retrigger, SampleAndHold, Splitter, Delay, Echo, Chorus, Flanger, Reverb, Crusher, Distortion, DistortionShape, Oversampling, Phaser, StringResonator, Width, EqBand, EqResponse, Formant, FrequencyShifter, Compressor, Follower, DiodeLadder, Korg35, Comb, PitchShifter, Vocoder,
    SummedVoices, WavetableOscillator,
};

/// A kind of module.
pub struct Kind {
    /// What a request names it by: "va".
    pub key: &'static str,
    /// What the engine calls it, [`ModuleSpec::name`], as a saved patch has it.
    pub name: &'static str,
    /// What the player hears it called in a list: "VA oscillator".
    pub title: &'static str,
    /// Whether the player may insert one. The core modules and modulations are made otherwise.
    pub insertable: bool,
    /// Which of [`CATEGORIES`] the player's list of kinds puts it under.
    pub category: &'static str,
    /// A new one, as it is when inserted.
    pub make: fn() -> Arc<dyn ModuleSpec>,
}

const OSCILLATORS: &str = "oscillators";
const FILTERS: &str = "filters";
const DISTORTION: &str = "distortion";
const EFFECTS: &str = "effects";
const MIXING: &str = "mixing";
const MODULATORS: &str = "modulators";
const LOGIC: &str = "logic";
const DEBUGGING: &str = "debugging";
/// The modules every patch has, and modulations: never in the player's list.
const CORE: &str = "core";

/// The categories of the player's list of kinds, in its order.
pub const CATEGORIES: &[&str] =
    &[OSCILLATORS, FILTERS, DISTORTION, EFFECTS, MIXING, MODULATORS, LOGIC, DEBUGGING];

/// What a module the engine calls `name` is, for a player who asks, as [`about`](crate::about)
/// has it; the output is there too, though it is not a kind.
pub fn description_of(name: &str) -> &'static str {
    crate::about::of(name).map_or("", |about| about.text)
}

/// Every kind, in the order the player's list has them. The output is not here: every document
/// makes its own.
pub fn kinds() -> &'static [Kind] {
    static KINDS: &[Kind] = &[
        Kind {
            key: "va",
            name: "VA oscillator",
            title: "VA oscillator",
            insertable: true,
            category: OSCILLATORS,
            make: || Arc::new(Oscillator::ratio(1.0)),
        },
        Kind {
            key: "wavetable",
            name: "wavetable oscillator",
            title: "wavetable oscillator",
            insertable: true,
            category: OSCILLATORS,
            make: || {
                Arc::new(WavetableOscillator {
                    table_name: "sine to square".into(),
                    ..WavetableOscillator::ratio(default_table(), 1.0)
                })
            },
        },
        Kind {
            key: "envelope",
            name: "envelope",
            title: "envelope",
            insertable: true,
            category: MODULATORS,
            make: || {
                Arc::new(Envelope {
                    attack: 0.005,
                    decay: 0.3,
                    sustain: 0.7,
                    release: 0.3,
                    retrigger: Retrigger::EveryNote,
                    mode: EnvelopeMode::Gated,
                    retrigger_on_glide: false,
                })
            },
        },
        Kind {
            key: "gain",
            name: "gain",
            title: "gain",
            insertable: true,
            category: MIXING,
            make: || Arc::new(Gain { gain: 1.0 }),
        },
        Kind {
            key: "pan",
            name: "pan",
            title: "pan",
            insertable: true,
            category: MIXING,
            make: || Arc::new(Pan { pan: 0.0 }),
        },
        Kind {
            key: "filter",
            name: "filter",
            title: "filter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(Filter::low_pass(1000.0)),
        },
        Kind {
            key: "ladder",
            name: "ladder filter",
            title: "ladder filter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(Ladder::low_pass(1000.0)),
        },
        Kind {
            key: "splitter",
            name: "band splitter",
            title: "band splitter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(Splitter::new(3)),
        },
        Kind {
            key: "delay",
            name: "delay",
            title: "delay",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Delay { time: 0.25, longest: 1.0 }),
        },
        Kind {
            key: "echo",
            name: "echo",
            title: "echo",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Echo::default()),
        },
        Kind {
            key: "chorus",
            name: "chorus",
            title: "chorus",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Chorus::default()),
        },
        Kind {
            key: "flanger",
            name: "flanger",
            title: "flanger",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Flanger::default()),
        },
        Kind {
            key: "reverb",
            name: "reverb",
            title: "reverb",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Reverb::default()),
        },
        Kind {
            key: "string",
            name: "string",
            title: "string",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(StringResonator::default()),
        },
        Kind {
            key: "phaser",
            name: "phaser",
            title: "phaser",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Phaser::default()),
        },
        Kind {
            key: "width",
            name: "width",
            title: "width",
            insertable: true,
            category: MIXING,
            make: || Arc::new(Width { width: 1.0, mono_below: 0.0 }),
        },
        Kind {
            key: "distortion",
            name: "distortion",
            title: "distortion",
            insertable: true,
            category: DISTORTION,
            make: || Arc::new(Distortion { shape: DistortionShape::Soft, drive: 2.0, bias: 0.2, mix: 1.0, oversampling: Oversampling::Four }),
        },
        Kind {
            key: "bit crusher",
            name: "bit crusher",
            title: "bit crusher",
            insertable: true,
            category: DISTORTION,
            make: || Arc::new(Crusher { bits: 8.0, mix: 1.0 }),
        },
        Kind {
            key: "eq",
            name: "EQ band",
            title: "EQ band",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(EqBand { band: EqResponse::Bell, frequency: 1000.0, gain: 0.0, q: 1.0 }),
        },
        Kind {
            key: "formant",
            name: "formant filter",
            title: "formant filter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(Formant { vowel: 0.0, shift: 0.0 }),
        },
        Kind {
            key: "frequency shifter",
            name: "frequency shifter",
            title: "frequency shifter",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(FrequencyShifter { shift: 5.0, mix: 0.5 }),
        },
        Kind {
            key: "compressor",
            name: "compressor",
            title: "compressor",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Compressor::default()),
        },
        Kind {
            key: "level follower",
            name: "level follower",
            title: "level follower",
            insertable: true,
            category: MODULATORS,
            make: || Arc::new(Follower { attack: 0.005, release: 0.05 }),
        },
        Kind {
            key: "korg 35",
            name: "Korg 35",
            title: "Korg 35",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(Korg35 { high_pass: false, cutoff: 1000.0, resonance: 0.3, saturation: 1.0, tracking: 0.0 }),
        },
        Kind {
            key: "diode ladder",
            name: "diode ladder",
            title: "diode ladder",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(DiodeLadder { poles: 4, cutoff: 1000.0, resonance: 0.3, tracking: 0.0 }),
        },
        Kind {
            key: "comb",
            name: "comb",
            title: "comb",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(Comb::default()),
        },
        Kind {
            key: "pitch shifter",
            name: "pitch shifter",
            title: "pitch shifter",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(PitchShifter { shift: 12.0, window: 40.0, mix: 0.5 }),
        },
        Kind {
            key: "vocoder",
            name: "vocoder",
            title: "vocoder",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Vocoder::default()),
        },
        Kind {
            key: "noise",
            name: "noise",
            title: "noise",
            insertable: true,
            category: OSCILLATORS,
            make: || {
                Arc::new(Noise {
                    colour: NoiseColour::White,
                    stereo: true,
                })
            },
        },
        Kind {
            key: "sample and hold",
            name: "sample and hold",
            title: "sample and hold",
            insertable: true,
            category: OSCILLATORS,
            make: || Arc::new(SampleAndHold::hertz(2.0)),
        },
        Kind {
            key: "macro",
            name: "macro",
            title: "macro",
            insertable: true,
            category: MODULATORS,
            make: || Arc::new(Macro { index: 0 }),
        },
        Kind {
            key: "alternator",
            name: "alternator",
            title: "alternator",
            insertable: true,
            category: MODULATORS,
            make: || {
                Arc::new(Alternator {
                    steps: 2,
                    order: AlternatorOrder::InTurn,
                })
            },
        },
        Kind {
            key: "flip-flop",
            name: "flip-flop",
            title: "flip-flop",
            insertable: true,
            category: LOGIC,
            make: || {
                Arc::new(FlipFlop {
                    retrigger: Retrigger::EveryNote,
                })
            },
        },
        Kind {
            key: "lorenz",
            name: "Lorenz",
            title: "Lorenz",
            insertable: true,
            category: MODULATORS,
            make: || Arc::new(Lorenz { speed: 1.0 }),
        },
        Kind {
            key: "comparator",
            name: "comparator",
            title: "comparator",
            insertable: true,
            category: LOGIC,
            make: || Arc::new(Comparator { hysteresis: 0.05 }),
        },
        Kind {
            key: "logic",
            name: "logic",
            title: "logic",
            insertable: true,
            category: LOGIC,
            make: || {
                Arc::new(Logic {
                    operator: LogicOperator::And,
                    invert: false,
                })
            },
        },
        Kind {
            key: "math",
            name: "math",
            title: "math",
            insertable: true,
            category: LOGIC,
            make: || {
                Arc::new(Math {
                    operator: MathOperator::Min,
                })
            },
        },
        Kind {
            key: "counter",
            name: "counter",
            title: "counter",
            insertable: true,
            category: LOGIC,
            make: || Arc::new(Counter { count: 2 }),
        },
        Kind {
            key: "probability gate",
            name: "probability gate",
            title: "probability gate",
            insertable: true,
            category: LOGIC,
            make: || Arc::new(ProbabilityGate { probability: 0.5 }),
        },
        Kind {
            key: "probe",
            name: "probe",
            title: "probe",
            insertable: true,
            category: DEBUGGING,
            make: || Arc::new(Probe::default()),
        },
        Kind {
            key: "note",
            name: "note",
            title: "note",
            insertable: false,
            category: CORE,
            make: || Arc::new(NoteSignals),
        },
        Kind {
            key: "voice sum",
            name: "summed voices",
            title: "voice sum",
            insertable: false,
            category: CORE,
            make: || Arc::new(SummedVoices { gain: 1.0 }),
        },
        Kind {
            key: "modulation",
            name: "modulation",
            title: "modulation",
            insertable: false,
            category: CORE,
            make: || {
                Arc::new(Modulation {
                    lowest: -1.0,
                    highest: 1.0,
                    minimum: 0.0,
                    maximum: 1.0,
                })
            },
        },
    ];
    KINDS
}

/// The kind a request names.
pub fn by_key(key: &str) -> Option<&'static Kind> {
    kinds().iter().find(|kind| kind.key == key)
}

/// The kind the engine calls `name`.
pub fn by_name(name: &str) -> Option<&'static Kind> {
    kinds().iter().find(|kind| kind.name == name)
}

/// A shortcut in the player's list: a kind with one of its choices already made, so that typing
/// "saw" finds a VA oscillator playing a saw. It is only a way into the list; what it makes is
/// the kind itself, saved and shown as that kind, with the choice as any other setting.
pub struct Shortcut {
    /// What a request names it by, among the kinds' keys: "saw".
    pub key: &'static str,
    /// What the player hears it called in a list.
    pub title: &'static str,
    /// Which of [`CATEGORIES`] the player's list puts it under.
    pub category: &'static str,
    /// The key of the kind it makes.
    pub of: &'static str,
    /// The choice it makes, as the setting and its option are named.
    pub setting: &'static str,
    pub option: &'static str,
}

impl Shortcut {
    /// The kind it makes.
    pub fn kind(&self) -> &'static Kind {
        by_key(self.of).expect("a shortcut is to a kind in the list")
    }

    /// A new one, as it is when inserted: its kind as that is first made, with the choice made.
    pub fn make(&self) -> Arc<dyn ModuleSpec> {
        let made = (self.kind().make)();
        let chosen = made
            .settings()
            .into_iter()
            .find(|setting| setting.name == self.setting)
            .and_then(|setting| match setting.value {
                SettingValue::Choice { options, .. } => options.iter().position(|&o| o == self.option),
                _ => None,
            })
            .expect("a shortcut chooses one of its kind's options");
        made.with_setting(self.setting, &SettingChange::Choice(chosen))
            .expect("a shortcut's choice is one its kind takes")
    }

    /// What it is, for a player who asks: that it is a shortcut, and to what, then what its kind
    /// is.
    pub fn description(&self) -> String {
        let kind = self.kind();
        let article = if kind.title.starts_with(['a', 'e', 'i', 'o', 'u', 'A', 'E', 'I', 'O', 'U']) {
            "an"
        } else {
            "a"
        };
        format!(
            "A shortcut to {article} {} with its {} set to {}. {}",
            kind.title,
            self.setting,
            self.option,
            description_of(kind.name)
        )
    }
}

/// Every shortcut, each listed straight after the kind it makes.
pub fn shortcuts() -> &'static [Shortcut] {
    const fn to(
        key: &'static str,
        category: &'static str,
        of: &'static str,
        setting: &'static str,
        option: &'static str,
    ) -> Shortcut {
        Shortcut { key, title: key, category, of, setting, option }
    }
    static SHORTCUTS: &[Shortcut] = &[
        to("sine", OSCILLATORS, "va", "shape", "sine"),
        to("triangle", OSCILLATORS, "va", "shape", "triangle"),
        to("saw", OSCILLATORS, "va", "shape", "saw"),
        to("square", OSCILLATORS, "va", "shape", "square"),
        to("white noise", OSCILLATORS, "noise", "colour", "white"),
        to("pink noise", OSCILLATORS, "noise", "colour", "pink"),
        to("brown noise", OSCILLATORS, "noise", "colour", "brown"),
        to("low pass", FILTERS, "filter", "response", "low pass"),
        to("band pass", FILTERS, "filter", "response", "band pass"),
        to("high pass", FILTERS, "filter", "response", "high pass"),
        to("notch", FILTERS, "filter", "response", "notch"),
        to("peak", FILTERS, "filter", "response", "peak"),
        to("bell", FILTERS, "eq", "band", "bell"),
        to("low shelf", FILTERS, "eq", "band", "low shelf"),
        to("high shelf", FILTERS, "eq", "band", "high shelf"),
        to("soft clipper", DISTORTION, "distortion", "shape", "soft"),
        to("hard clipper", DISTORTION, "distortion", "shape", "hard"),
        to("wavefolder", DISTORTION, "distortion", "shape", "fold"),
        to("lopsided shaper", DISTORTION, "distortion", "shape", "lopsided"),
    ];
    SHORTCUTS
}

/// One line of the player's list of what may be inserted: a kind, or a shortcut to one.
#[derive(Clone, Copy)]
pub enum Entry {
    Kind(&'static Kind),
    Shortcut(&'static Shortcut),
}

impl Entry {
    pub fn key(&self) -> &'static str {
        match self {
            Self::Kind(kind) => kind.key,
            Self::Shortcut(shortcut) => shortcut.key,
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            Self::Kind(kind) => kind.title,
            Self::Shortcut(shortcut) => shortcut.title,
        }
    }

    pub fn category(&self) -> &'static str {
        match self {
            Self::Kind(kind) => kind.category,
            Self::Shortcut(shortcut) => shortcut.category,
        }
    }

    pub fn description(&self) -> String {
        match self {
            Self::Kind(kind) => description_of(kind.name).to_string(),
            Self::Shortcut(shortcut) => shortcut.description(),
        }
    }

    pub fn make(&self) -> Arc<dyn ModuleSpec> {
        match self {
            Self::Kind(kind) => (kind.make)(),
            Self::Shortcut(shortcut) => shortcut.make(),
        }
    }
}

/// What the player may insert, in the order of their list: each category's together, the
/// categories in [`CATEGORIES`]'s order, and each kind followed by its shortcuts.
pub fn catalogue() -> Vec<Entry> {
    let mut entries = Vec::new();
    for kind in kinds().iter().filter(|kind| kind.insertable) {
        entries.push(Entry::Kind(kind));
        entries.extend(shortcuts().iter().filter(|s| s.of == kind.key).map(Entry::Shortcut));
    }
    entries.sort_by_key(|entry| CATEGORIES.iter().position(|&c| c == entry.category()));
    entries
}

/// The kind or shortcut a request names.
pub fn entry(key: &str) -> Option<Entry> {
    catalogue().into_iter().find(|entry| entry.key() == key)
}

/// The table a new wavetable oscillator plays: 64 frames from a sine through a saw to a square,
/// made once and shared.
pub fn default_table() -> Arc<Wavetable> {
    static TABLE: OnceLock<Arc<Wavetable>> = OnceLock::new();
    Arc::clone(TABLE.get_or_init(|| {
        let frames = 64;
        Arc::new(Wavetable::from_harmonics(frames, |frame, harmonic| {
            let along = frame as f32 / (frames - 1) as f32;
            let h = harmonic as f32;
            let saw = 2.0 / (std::f32::consts::PI * h);
            if harmonic == 1 {
                1.0 + (saw - 1.0) * (2.0 * along).min(1.0)
            } else if along <= 0.5 {
                saw * 2.0 * along
            } else if harmonic % 2 == 0 {
                saw * (2.0 - 2.0 * along)
            } else {
                saw * (1.0 + (2.0 * along - 1.0))
            }
        }))
    }))
}
