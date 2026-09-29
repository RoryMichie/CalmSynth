//! Every kind of module the synthesizer has, in one list: what a request names it by, what it is
//! called, whether the player may insert one, and how a new one is made. The plugin's catalogue,
//! the patch file's blanks, and the tests every kind is held to all read it, so that a new kind is
//! added here once and nowhere else.

use std::sync::{Arc, OnceLock};

use calmsynth_dsp::wavetable::Wavetable;

use crate::module::ModuleSpec;
use crate::modules::{
    Envelope, Filter, Gain, Ladder, Macro, Modulation, Noise, NoiseColour, NoteSignals, Oscillator, Pan, Retrigger,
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
    /// A new one, as it is when inserted.
    pub make: fn() -> Arc<dyn ModuleSpec>,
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
            make: || Arc::new(Oscillator::ratio(1.0)),
        },
        Kind {
            key: "wavetable",
            name: "wavetable oscillator",
            title: "wavetable oscillator",
            insertable: true,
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
            make: || Arc::new(Gain { gain: 1.0 }),
        },
        Kind {
            key: "pan",
            name: "pan",
            title: "pan",
            insertable: true,
            make: || Arc::new(Pan { pan: 0.0 }),
        },
        Kind {
            key: "filter",
            name: "filter",
            title: "filter",
            insertable: true,
            make: || Arc::new(Filter::low_pass(1000.0)),
        },
        Kind {
            key: "ladder",
            name: "ladder filter",
            title: "ladder filter",
            insertable: true,
            make: || Arc::new(Ladder::low_pass(1000.0)),
        },
        Kind {
            key: "noise",
            name: "noise",
            title: "noise",
            insertable: true,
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
            make: || {
                Arc::new(SampleAndHold {
                    frequency: 2.0,
                    retrigger: Retrigger::Never,
                    stereo: false,
                })
            },
        },
        Kind {
            key: "macro",
            name: "macro",
            title: "macro",
            insertable: true,
            make: || Arc::new(Macro { index: 0 }),
        },
        Kind {
            key: "note",
            name: "note",
            title: "note",
            insertable: false,
            make: || Arc::new(NoteSignals),
        },
        Kind {
            key: "voice sum",
            name: "summed voices",
            title: "voice sum",
            insertable: false,
            make: || Arc::new(SummedVoices { gain: 1.0 }),
        },
        Kind {
            key: "modulation",
            name: "modulation",
            title: "modulation",
            insertable: false,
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
