//! FOR TESTS ONLY. Random patches, as random runs of edits.

use calmsynth_engine::modules::{Gain, Sine};
use calmsynth_engine::{ConnectionId, Document, ModuleId};
use proptest::prelude::*;

use crate::TestOnlyDelay;

/// One edit to a patch. Modules and connections are picked by position among those the patch
/// has at the time, wrapping round, so that every edit means something on every patch.
#[derive(Clone, Debug)]
pub enum Edit {
    AddSine { frequency: f64 },
    AddGain { amount: f32 },
    AddDelay { samples: usize },
    Remove { module: usize },
    Connect { from: usize, to: usize },
    Disconnect { connection: usize },
    SetDelayed { connection: usize, delayed: bool },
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
            Self::AddSine { frequency } => {
                document.add(Sine { frequency });
            }
            Self::AddGain { amount } => {
                document.add(Gain { amount });
            }
            Self::AddDelay { samples } => {
                document.add(TestOnlyDelay { samples });
            }
            Self::Remove { module: position } => {
                let _ = document.remove(module(position));
            }
            Self::Connect { from, to } => {
                let _ = document.connect(module(from).port(0), module(to).port(0));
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
        }
    }
}

/// Any edit. Adding and connecting are the likeliest, so that patches grow.
pub fn edit() -> impl Strategy<Value = Edit> {
    prop_oneof![
        3 => (20.0..4000.0).prop_map(|frequency| Edit::AddSine { frequency }),
        2 => (-0.9f32..0.9).prop_map(|amount| Edit::AddGain { amount }),
        2 => (0usize..80).prop_map(|samples| Edit::AddDelay { samples }),
        1 => any::<usize>().prop_map(|module| Edit::Remove { module }),
        8 => any::<(usize, usize)>().prop_map(|(from, to)| Edit::Connect { from, to }),
        1 => any::<usize>().prop_map(|connection| Edit::Disconnect { connection }),
        2 => any::<(usize, bool)>()
            .prop_map(|(connection, delayed)| Edit::SetDelayed { connection, delayed }),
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
