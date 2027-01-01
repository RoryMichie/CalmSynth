//! calmsynth: building CalmSynth patches from the command line, for a player or for Claude Code
//! working with one. Every gesture of the controller, on a patch file, named in words; playing a
//! patch offline to a WAV file; and measuring what it plays. As a library, the plugin imports Serum
//! presets through it.

#![forbid(unsafe_code)]

mod analysis;
mod cmaes;
mod compare;
mod decode;
mod fit;
mod fitjob;
mod imitate;
mod knob;
use calmsynth_render::loudness;
mod app;
mod movement;
mod partials;
mod picture;
mod play;
mod regions;
mod said;
mod separate;
mod session;
mod show;
mod sweep;
mod table;
mod tablefit;
mod tap;
mod tutorial;

pub(crate) use app::{absolute, fit_choice};
pub use app::{
    import_dx7_quietly, import_electra_quietly, import_serum_quietly, import_surge_quietly, is_electra_preset, is_surge_preset,
    main as run,
};
/// The DX7 crate, for the plugin's tests to make sysex.
pub use calmsynth_dx7 as dx7;
