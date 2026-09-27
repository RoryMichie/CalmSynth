//! The CalmSynth engine: the patch document, the plan built from it, and the code that runs a
//! plan. It knows nothing about hosts, plugin formats, or the controller.
//!
//! There are two sides. The editing side holds the [`Document`] and a [`Planner`]; it may
//! allocate, and it builds a [`Plan`] after every structural edit. The audio side holds the
//! [`Engine`]; it installs plans and runs them, and it never allocates or frees. A plan replaced
//! by a newer one is handed back by [`Engine::install`] so that it can be dropped on the editing
//! side.

#![forbid(unsafe_code)]

mod document;
mod engine;
mod module;
pub mod modules;
mod plan;

pub use document::{Connected, Connection, ConnectionId, Document, EditError, End, ModuleId};
pub use engine::Engine;
pub use module::{Buffer, CHUNK, EngineConfig, Inputs, Module, ModuleSpec, Outputs};
pub use plan::{Plan, Planner};
