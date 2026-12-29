//! The CalmSynth engine: the patch document, the plan built from it, and the code that runs a
//! plan. It knows nothing about hosts, plugin formats, or the controller.
//!
//! There are two sides. The editing side holds the [`Document`] and a [`Planner`]; it may
//! allocate, and after every structural edit it builds a [`Handover`]: a [`Plan`], which is the
//! schedule and holds no state, together with the state of what the edit added. The audio side
//! holds the [`Engine`]; it installs handovers and runs them, and it never allocates or frees. A
//! handover replaced by a newer one is given back by [`Engine::install`] so that it can be
//! dropped on the editing side.

#![forbid(unsafe_code)]

pub mod about;
pub mod companded;
mod document;
mod engine;
pub mod flows;
pub mod gestures;
pub mod grouped;
pub mod kinds;
pub mod mid_sided;
pub mod minimixer;
mod module;
pub mod modules;
pub mod partials;
mod plan;
pub mod polyphony;
pub mod rolling;
pub mod safety;
pub mod samples;
pub mod settings;
pub mod silence;
pub mod slowed;
pub mod stacked;
pub mod tuned;
pub mod zones;

pub use document::{
    AUTOSTACK, Connected, Connection, ConnectionId, Copies, Document, EditError, End, Governing, Modulated, ModuleId,
    PinPart, Side, TEMPO_SYNC, offers_tempo_sync,
};
pub use engine::{
    Engine, Event, MOST_READINGS, Played, Reading, SECOND_RANDOM, TapHeard, TapVoice, UNSOUND, pace_of, random_of,
    random_place,
};
pub use module::{
    Antialiasing, Buffer, CHUNK, Combines, Each, EngineConfig, Governs, HOST_INPUT_CHANNELS, Half, HalfPorts,
    HostInput, Input, Inputs, Lane, Layout, MACROS, MIDI_CONTROLS, MOST_GROUPS, MOST_NOTE_SOURCES, MOST_RUNNING_VOICES,
    MOST_VOICE_GROUPS, MOST_VOICES, Map, Module, ModuleSpec, Note, NoteSeed, NoteTiming, Numbering, Output, Outputs, Pace,
    REST_GLIDE_SECONDS, RandomRange, Report, Rest, SPARE_VOICES, SYNC_TEMPO, Signal, Transport, Voice, VoiceInputs,
    VoiceOutputs, Voices, Voicing, body_ports, half_ports, lasting, lasting_options, midi_place, rest_glide_samples,
};
pub use plan::{Handover, Parallel, Plan, Planner, Serial, Shard, SpecToBuild, Tapped, VoiceGroup, spec_to_build};
pub use stacked::{MOST_STACKED, stack_ports};
