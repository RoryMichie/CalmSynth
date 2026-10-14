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
mod document;
mod engine;
pub mod flows;
pub mod gestures;
pub mod kinds;
mod module;
pub mod modules;
mod plan;
pub mod polyphony;
pub mod rolling;
pub mod samples;
pub mod settings;
pub mod silence;

pub use document::{
    Connected, Connection, ConnectionId, Copies, Document, EditError, End, Modulated, ModuleId, PinPart, Side,
    TEMPO_SYNC, offers_tempo_sync,
};
pub use engine::{Engine, Event, MOST_READINGS, Played, Reading, TapHeard, TapVoice, UNSOUND, pace_of, random_of, random_place, SECOND_RANDOM};
pub use module::{
    rest_glide_samples,
    Buffer, CHUNK, Combines, Each, EngineConfig, Half, HalfPorts, Input, Inputs, Layout, MACROS, lasting, lasting_options, MIDI_CONTROLS, MOST_GROUPS, MOST_NOTE_SOURCES, Transport, MOST_RUNNING_VOICES, MOST_VOICE_GROUPS, MOST_VOICES, Map, SPARE_VOICES, half_ports, midi_place,
    Module, ModuleSpec, Note, NoteSeed, Numbering, Output, Outputs, Pace, RandomRange, REST_GLIDE_SECONDS, Report, Rest, SYNC_TEMPO, Signal, Voice, VoiceInputs, VoiceOutputs,
    Voices, Voicing,
};
pub use plan::{Handover, Parallel, Plan, Planner, Serial, Shard, SpecToBuild, Tapped, VoiceGroup, spec_to_build};
