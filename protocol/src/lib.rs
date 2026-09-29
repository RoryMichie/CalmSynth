//! What passes between a CalmSynth plugin and its controller, and how it is framed.
//!
//! PROTOCOL.md, beside this crate, is the specification; this crate is its Rust side, and the
//! controller's C# mirrors it. The fixtures directory holds one sample of every message, which
//! the tests of both sides read and write, so that neither can drift from the other unseen.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

/// The protocol's version. A controller and a plugin that differ in it say so and go no further.
pub const PROTOCOL: u32 = 1;

/// The longest message either side sends, in bytes; a frame that says it is longer ends the
/// connection.
pub const MOST_FRAME: usize = 16 * 1024 * 1024;

/// Where the controller listens: `%LOCALAPPDATA%\CalmSynth\controller.sock`, or nothing where
/// there is no local application data to put it in.
pub fn socket_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(
        std::path::Path::new(&base)
            .join("CalmSynth")
            .join("controller.sock"),
    )
}

/// Everything a plugin sends.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FromPlugin {
    Hello(Hello),
    Patch(PatchMessage),
    Reply(Reply),
}

/// The first message a plugin sends.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hello {
    pub protocol: u32,
    /// Which synthesizer, so that a controller can one day hold others: "CalmSynth".
    pub synth: String,
    pub version: String,
    /// This plugin instance, for as long as it lives.
    pub instance: String,
    /// What the host calls it, such as its track's name, where the host says.
    pub name: Option<String>,
}

/// The whole patch, sent after the hello and again after every change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PatchMessage {
    /// Counts the changes, from 0 when the plugin was made.
    pub revision: u64,
    pub patch: Patch,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    pub voices: u32,
    pub modules: Vec<Module>,
    pub connections: Vec<Connection>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Module {
    pub id: u32,
    /// What kind of module, as "wavetable oscillator".
    pub name: String,
    pub voicing: Voicing,
    pub inputs: Vec<Input>,
    pub outputs: Vec<Output>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Voicing {
    PerVoice,
    Global,
    Follow,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Input {
    pub name: String,
    /// Two channels, or one.
    pub stereo: bool,
    /// What it hears with nothing connected, in its own units.
    pub rest: f32,
    /// What a new connection to it does.
    pub usually: Combines,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Output {
    pub name: String,
    pub stereo: bool,
    /// Where its signal usually lies.
    pub lowest: f32,
    pub highest: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Combines {
    Adds,
    Multiplies,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct End {
    pub module: u32,
    pub port: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Connection {
    pub id: u32,
    pub from: End,
    pub to: End,
    pub delayed: bool,
    pub combines: Combines,
}

/// What became of a request.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    /// The request's.
    pub id: u64,
    /// The patch's revision after it; the same as before where it was refused.
    pub revision: u64,
    /// Why it was refused, in words to be spoken, or nothing where it was done.
    pub error: Option<String>,
}

/// Everything a controller sends.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FromController {
    Request(Request),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    /// Chosen by the controller; the reply carries it back.
    pub id: u64,
    pub command: Command,
}

/// A change to the patch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Command {
    Connect {
        from: End,
        to: End,
    },
    Disconnect {
        connection: u32,
    },
    /// A modulation between an output and an input, by way of a new modulation module.
    Modulate {
        from: End,
        to: End,
        minimum: f32,
        maximum: f32,
    },
    Remove {
        module: u32,
    },
    SetCombines {
        connection: u32,
        combines: Combines,
    },
    SetDelayed {
        connection: u32,
        delayed: bool,
    },
    SetVoices {
        voices: u32,
    },
}

/// Why a frame could not be read.
#[derive(Debug)]
pub enum FrameError {
    /// It says it is longer than [`MOST_FRAME`].
    TooLong(usize),
    /// Its JSON is not a message.
    Json(serde_json::Error),
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLong(length) => write!(f, "a frame of {length} bytes is too long"),
            Self::Json(error) => write!(f, "a frame is not a message: {error}"),
        }
    }
}

impl std::error::Error for FrameError {}

/// A message as a frame: four bytes of its length, little-endian, then its JSON.
pub fn frame(message: &impl Serialize) -> Vec<u8> {
    let json = serde_json::to_vec(message).expect("a message always serialises");
    let mut framed = Vec::with_capacity(4 + json.len());
    framed.extend_from_slice(&(json.len() as u32).to_le_bytes());
    framed.extend_from_slice(&json);
    framed
}

/// Takes bytes as they arrive, in pieces of any size, and gives back whole messages.
#[derive(Debug, Default)]
pub struct Frames {
    buffer: Vec<u8>,
}

impl Frames {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds bytes as they came.
    pub fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    /// The next whole message, if one has arrived.
    pub fn next<T: for<'a> Deserialize<'a>>(&mut self) -> Option<Result<T, FrameError>> {
        let header: [u8; 4] = self.buffer.get(..4)?.try_into().ok()?;
        let length = u32::from_le_bytes(header) as usize;
        if length > MOST_FRAME {
            return Some(Err(FrameError::TooLong(length)));
        }
        let body = self.buffer.get(4..4 + length)?;
        let message = serde_json::from_slice(body).map_err(FrameError::Json);
        self.buffer.drain(..4 + length);
        Some(message)
    }
}

#[cfg(test)]
mod tests;
