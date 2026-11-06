//! The host input: what the host sends into the plugin, as sound. The plugin has five stereo
//! ports, the main, three sidechains, and the track's channels 1 and 2 (plugin/src/lib.rs); a host
//! input gives one of them, its two channels, either alone, or their mid or side. With it CalmSynth is an effect, a vocoder's
//! modulator, or anything else that works on sound from outside (docs/engine/host-input.md).
//!
//! Its voicing is global, and fixed: the host sends one signal, whatever the keys. Into the voice
//! sum or after it, it sounds whether or not a key is held; into a module per voice, every voice
//! hears it, and it sounds through the voices while they sound.
//!
//! The port and the channels are settings, not inputs: which wire comes in is a choice, and an
//! input would want a crossfade between wires. Mid is (left + right) / 2 and side
//! (left - right) / 2, as the mid side split has them, each heard on both sides.
//!
//! Where the host sends nothing on the port, or the patch runs where the host is not (rendered
//! without an input, or within an oversampled flow, whose samples are not the host's), it gives
//! silence.
//!
//! Tested in testing/tests/host_input.rs.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{EngineConfig, Input, Inputs, Module, ModuleSpec, Numbering, Output, Outputs, Voices, Voicing};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The plugin's input ports, in the order of their channels (`HOST_INPUT_CHANNELS`). Channels 1
/// and 2 come last so that a patch saved before keeps its port: the instrument shows them to the
/// host first, ahead of the main input on channels 3 and 4, as REAPER plays what is on a track's
/// channels through an instrument as well as into it, and cannot be told not to (Rory, 7 November
/// 2026); in the effect they are the main input's.
pub const HOST_INPUT_PORTS: &[&str] = &["main", "sidechain 1", "sidechain 2", "sidechain 3", "channels 1 and 2"];

/// What a host input makes of its port's two channels.
pub const HOST_INPUT_CHANNELS_TAKEN: &[&str] = &["stereo", "left", "right", "mid", "side"];

/// A host input.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HostInputSignals {
    /// Which port, by its place in [`HOST_INPUT_PORTS`].
    pub port: usize,
    /// What of its channels, by its place in [`HOST_INPUT_CHANNELS_TAKEN`].
    pub channels: usize,
}

impl ModuleSpec for HostInputSignals {
    fn name(&self) -> &'static str {
        "mixing/host input"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "port",
                value: SettingValue::Choice { chosen: self.port, options: HOST_INPUT_PORTS },
            },
            Setting {
                category: "",
                name: "channels",
                value: SettingValue::Choice { chosen: self.channels, options: HOST_INPUT_CHANNELS_TAKEN },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "port" => Ok(Arc::new(Self { port: change.choice(HOST_INPUT_PORTS)?, ..*self })),
            "channels" => Ok(Arc::new(Self { channels: change.choice(HOST_INPUT_CHANNELS_TAKEN)?, ..*self })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, _: usize) -> usize {
        size_of::<HostInputModule>()
    }

    fn build(&self, _: &EngineConfig, _: Numbering) -> Box<dyn Module> {
        Box::new(HostInputModule { first: self.port * 2, channels: self.channels })
    }
}

struct HostInputModule {
    /// The host's channel the port's left is.
    first: usize,
    channels: usize,
}

impl Module for HostInputModule {
    fn process(&mut self, voices: &Voices<'_>, _: Inputs<'_>, mut outputs: Outputs<'_>) {
        for &voice in voices.sounding() {
            let [left, right] = outputs.stereo(0, voice);
            let span = left.len();
            let [l, r] = [self.first, self.first + 1].map(|channel| voices.host_input(channel, span));
            for n in 0..span {
                let (a, b) = (l.map_or(0.0, |l| l[n]), r.map_or(0.0, |r| r[n]));
                (left[n], right[n]) = match self.channels {
                    1 => (a, a),
                    2 => (b, b),
                    3 => ((a + b) * 0.5, (a + b) * 0.5),
                    4 => ((a - b) * 0.5, (a - b) * 0.5),
                    _ => (a, b),
                };
            }
        }
    }
}
