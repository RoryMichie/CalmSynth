//! Every kind of module the synthesizer has, in one list: what a request names it by, what it is
//! called, whether the player may insert one, and how a new one is made. The plugin's catalogue,
//! the patch file's blanks, and the tests every kind is held to all read it, so that a new kind is
//! added here once and nowhere else.

use std::sync::{Arc, OnceLock};

use calmsynth_dsp::wavetable::Wavetable;

use crate::module::ModuleSpec;
use crate::modules::{
    Alternator, AlternatorOrder, Envelope, Filter, FlipFlop, Gain, Ladder, Macro, Modulation, Noise, NoiseColour, NoteSignals, Oscillator, Pan, Retrigger,
    SampleAndHold, SummedVoices, WavetableOscillator,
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
    /// What it is, for a player who asks: a sentence or two, in the words the player hears.
    pub description: &'static str,
    /// A new one, as it is when inserted.
    pub make: fn() -> Arc<dyn ModuleSpec>,
}

const OSCILLATORS: &str = "oscillators";
const FILTERS: &str = "filters";
const MIXING: &str = "mixing";
const MODULATORS: &str = "modulators";
const LOGIC: &str = "logic";
/// The modules every patch has, and modulations: never in the player's list.
const CORE: &str = "core";

/// The categories of the player's list of kinds, in its order.
pub const CATEGORIES: &[&str] = &[OSCILLATORS, FILTERS, MIXING, MODULATORS, LOGIC];

/// What a module the engine calls `name` is, for a player who asks: its kind's description, or
/// the output's, which is not a kind.
pub fn description_of(name: &str) -> &'static str {
    match by_name(name) {
        Some(kind) => kind.description,
        None if name == "output" => "What the host hears.",
        None => "",
    }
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
            description: "A virtual analogue oscillator: a sine, triangle, saw, or square, the saw and square smoothed at their jumps so that they do not fold back. With no key tracking it plays its frequency, and is an LFO.",
            make: || Arc::new(Oscillator::ratio(1.0)),
        },
        Kind {
            key: "wavetable",
            name: "wavetable oscillator",
            title: "wavetable oscillator",
            insertable: true,
            category: OSCILLATORS,
            description: "Plays a table of single cycles, after Vital's: the frame chooses where in the table it plays. Up to 16 copies in unison, phase warps, and spectral warps; tables load from Serum's and Surge's files.",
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
            description: "Attack, decay, sustain, and release, from 0 to 1. It is open while the key is held and its gate is open; with nothing connected to the gate, while the key is held.",
            make: || {
                Arc::new(Envelope {
                    attack: 0.005,
                    decay: 0.3,
                    sustain: 0.7,
                    release: 0.3,
                    retrigger: Retrigger::EveryNote,
                })
            },
        },
        Kind {
            key: "gain",
            name: "gain",
            title: "gain",
            insertable: true,
            category: MIXING,
            description: "Multiplies sound by its gain: at 1 the sound is as it was, at 0 silence.",
            make: || Arc::new(Gain { gain: 1.0 }),
        },
        Kind {
            key: "pan",
            name: "pan",
            title: "pan",
            insertable: true,
            category: MIXING,
            description: "Moves sound between the left, at -1, and the right, at 1.",
            make: || Arc::new(Pan { pan: 0.0 }),
        },
        Kind {
            key: "filter",
            name: "filter",
            title: "filter",
            insertable: true,
            category: FILTERS,
            description: "A state-variable filter of two poles: low pass, band pass, high pass, notch, or peak. Its cutoff and Q may move at audio rate.",
            make: || Arc::new(Filter::low_pass(1000.0)),
        },
        Kind {
            key: "ladder",
            name: "ladder filter",
            title: "ladder filter",
            insertable: true,
            category: FILTERS,
            description: "Four one-pole stages in a loop, as Moog's ladder, driven through one tanh: low pass of 24 or 12 dB an octave, band pass, or high pass.",
            make: || Arc::new(Ladder::low_pass(1000.0)),
        },
        Kind {
            key: "noise",
            name: "noise",
            title: "noise",
            insertable: true,
            category: OSCILLATORS,
            description: "White, pink, or brown noise, each as loud as white.",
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
            description: "An oscillator that holds a value until it takes the next, frequency times a second: drawn at random, or what its sound input hears, which brings the sound's rate down. Put into a path of sound, it holds that sound, 8000 times a second.",
            make: || {
                Arc::new(SampleAndHold::hertz(2.0))
            },
        },
        Kind {
            key: "macro",
            name: "macro",
            title: "macro",
            insertable: true,
            category: MODULATORS,
            description: "One of the eight macros the host automates, from 0 to 1.",
            make: || Arc::new(Macro { index: 0 }),
        },
        Kind {
            key: "alternator",
            name: "alternator",
            title: "alternator",
            insertable: true,
            category: MODULATORS,
            description: "Counts the notes played on the whole instrument, and gives each note its step, from 0 at the first to 1 at the last. With two steps in turn, one note is 0 and the next 1: a flip-flop of notes.",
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
            description: "Goes from -1 to 1, or 1 to -1, each time its trigger rises through 0.5, one sample late. From a square wave it makes one an octave down, a sub-oscillator; into a gate, it opens it every other time.",
            make: || {
                Arc::new(FlipFlop {
                    retrigger: Retrigger::EveryNote,
                })
            },
        },
        Kind {
            key: "note",
            name: "note",
            title: "note",
            insertable: false,
            category: CORE,
            description: "The note being played, as signals: its velocity, from 0 to 1; its gate, 1 while the key is held; and its key, in semitones from the A at 440 Hz.",
            make: || Arc::new(NoteSignals),
        },
        Kind {
            key: "voice sum",
            name: "summed voices",
            title: "voice sum",
            insertable: false,
            category: CORE,
            description: "Where each voice ends and the voices are added together. What comes after it is heard once, for all of them.",
            make: || Arc::new(SummedVoices { gain: 1.0 }),
        },
        Kind {
            key: "modulation",
            name: "modulation",
            title: "modulation",
            insertable: false,
            category: CORE,
            description: "Puts a modulator onto an input in a straight line: its minimum where the modulator is at its lowest, and its maximum where it is at its highest.",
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
