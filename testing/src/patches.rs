//! FOR TESTS ONLY. Random patches, as random runs of edits, and random playing.

use calmsynth_engine::modules::{Envelope, Gain, Multiply, Retrigger, Sine};
use calmsynth_engine::{ConnectionId, Document, Event, ModuleId, Played, Voicing};
use proptest::prelude::*;

use crate::TestOnlyDelay;

/// One edit to a patch. Modules, ports, and connections are picked by position among those the
/// patch has at the time, wrapping round, so that every edit means something on every patch.
#[derive(Clone, Debug)]
pub enum Edit {
    AddFixedSine { frequency: f64 },
    AddPlayedSine { ratio: f64, free: bool },
    AddGain { amount: f32 },
    AddMultiply,
    AddEnvelope { envelope: Envelope },
    AddDelay { samples: usize },
    Remove { module: usize },
    Connect { from: usize, to: usize, port: usize },
    Disconnect { connection: usize },
    SetDelayed { connection: usize, delayed: bool },
    SetVoicing { module: usize, per_voice: bool },
    SetVoices { voices: usize },
}

impl Edit {
    /// Makes the edit. An edit the document refuses leaves the document as it was, which is a
    /// case worth testing like any other.
    pub fn apply(&self, document: &mut Document) {
        let modules: Vec<ModuleId> = document.modules().map(|(id, _)| id).collect();
        let connections: Vec<ConnectionId> = document.connections().map(|(id, _)| id).collect();
        let module = |position: usize| modules[position % modules.len()];
        let connection = |position: usize| {
            (!connections.is_empty()).then(|| connections[position % connections.len()])
        };
        match *self {
            Self::AddFixedSine { frequency } => {
                document.add(Sine::hertz(frequency));
            }
            Self::AddPlayedSine { ratio, free } => {
                document.add(Sine {
                    free,
                    ..Sine::ratio(ratio)
                });
            }
            Self::AddGain { amount } => {
                document.add(Gain { amount });
            }
            Self::AddMultiply => {
                document.add(Multiply);
            }
            Self::AddEnvelope { envelope } => {
                document.add(envelope);
            }
            Self::AddDelay { samples } => {
                document.add(TestOnlyDelay { samples });
            }
            Self::Remove { module: position } => {
                let _ = document.remove(module(position));
            }
            Self::Connect { from, to, port } => {
                let to = module(to);
                let ports = document.module(to).map_or(0, |spec| spec.inputs());
                let _ = document.connect(module(from).port(0), to.port(port % ports.max(1)));
            }
            Self::Disconnect {
                connection: position,
            } => {
                if let Some(connection) = connection(position) {
                    let _ = document.disconnect(connection);
                }
            }
            Self::SetDelayed {
                connection: position,
                delayed,
            } => {
                if let Some(connection) = connection(position) {
                    let _ = document.set_delayed(connection, delayed);
                }
            }
            Self::SetVoicing {
                module: position,
                per_voice,
            } => {
                let voicing = if per_voice {
                    Voicing::PerVoice
                } else {
                    Voicing::Global
                };
                let _ = document.set_voicing(module(position), voicing);
            }
            Self::SetVoices { voices } => {
                let _ = document.set_voices(voices);
            }
        }
    }
}

fn envelope() -> impl Strategy<Value = Envelope> {
    (
        0.0..0.003,
        0.0..0.003,
        0.0f32..1.0,
        0.0..0.003,
        any::<bool>(),
    )
        .prop_map(|(attack, decay, sustain, release, every)| Envelope {
            attack,
            decay,
            sustain,
            release,
            retrigger: if every {
                Retrigger::EveryNote
            } else {
                Retrigger::FirstNote
            },
        })
}

/// Any edit. Adding and connecting are the likeliest, so that patches grow.
pub fn edit() -> impl Strategy<Value = Edit> {
    prop_oneof![
        2 => (20.0..4000.0).prop_map(|frequency| Edit::AddFixedSine { frequency }),
        3 => (0.5..4.0, any::<bool>())
            .prop_map(|(ratio, free)| Edit::AddPlayedSine { ratio, free }),
        2 => (-0.9f32..0.9).prop_map(|amount| Edit::AddGain { amount }),
        2 => Just(Edit::AddMultiply),
        3 => envelope().prop_map(|envelope| Edit::AddEnvelope { envelope }),
        2 => (0usize..80).prop_map(|samples| Edit::AddDelay { samples }),
        1 => any::<usize>().prop_map(|module| Edit::Remove { module }),
        12 => any::<(usize, usize, usize)>()
            .prop_map(|(from, to, port)| Edit::Connect { from, to, port }),
        1 => any::<usize>().prop_map(|connection| Edit::Disconnect { connection }),
        2 => any::<(usize, bool)>()
            .prop_map(|(connection, delayed)| Edit::SetDelayed { connection, delayed }),
        4 => any::<(usize, bool)>()
            .prop_map(|(module, per_voice)| Edit::SetVoicing { module, per_voice }),
        1 => (1usize..6).prop_map(|voices| Edit::SetVoices { voices }),
    ]
}

/// A run of edits.
pub fn edits() -> impl Strategy<Value = Vec<Edit>> {
    prop::collection::vec(edit(), 1..40)
}

/// Any patch: a run of edits made to an empty one, after which some of the modules are connected
/// to the output, so that most patches can be heard.
pub fn patch() -> impl Strategy<Value = Document> {
    (edits(), prop::collection::vec(any::<bool>(), 8)).prop_map(|(edits, heard)| {
        let mut document = Document::new();
        for edit in &edits {
            edit.apply(&mut document);
        }
        let modules: Vec<ModuleId> = document.modules().map(|(id, _)| id).collect();
        for (position, &module) in modules.iter().enumerate() {
            if heard[position % heard.len()] {
                let _ = document.connect(module.port(0), document.output().port(0));
            }
        }
        document
    })
}

/// Any playing over so many samples, in order of time: a few keys, pressed and released with no
/// regard to whether they were held, so that keys are pressed twice, released unpressed, and
/// pressed in greater number than a patch has voices.
pub fn playing(samples: usize) -> impl Strategy<Value = Vec<Event>> {
    let played = prop_oneof![
        3 => (0u8..6, 0.1f32..1.0).prop_map(|(key, velocity)| Played::Pressed {
            key: 57 + 2 * key,
            velocity,
        }),
        2 => (0u8..6).prop_map(|key| Played::Released { key: 57 + 2 * key }),
    ];
    prop::collection::vec((0..samples, played), 0..24).prop_map(|mut events| {
        events.sort_by_key(|&(at, _)| at);
        events
            .into_iter()
            .map(|(at, played)| Event { at, played })
            .collect()
    })
}
