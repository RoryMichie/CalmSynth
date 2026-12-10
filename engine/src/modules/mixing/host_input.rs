//! The host input: what the host sends into the plugin, as sound. The plugin has five stereo
//! ports, the main, three sidechains, and the track's channels 1 and 2 (plugin/src/lib.rs); a host
//! input gives every one of them, an output to each (Rory, 10 December 2026: "it should just have
//! all the outputs it can, so you don't have to make a new one for a sidechain"), its two
//! channels, either alone, or their mid or side. With it CalmSynth is an effect, a vocoder's
//! modulator, or anything else that works on sound from outside (docs/engine/host-input.md).
//! Until format 15 it gave one port, chosen by a setting, from an output called "audio".
//!
//! Its voicing is global, and fixed: the host sends one signal, whatever the keys. Into the voice
//! sum or after it, it sounds whether or not a key is held; into a module per voice, every voice
//! hears it, and it sounds through the voices while they sound.
//!
//! The channels are a setting, not an input: which wire comes in is a choice, and an input would
//! want a crossfade between wires; it is one choice for every port. Mid is (left + right) / 2 and side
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
    /// What of each port's channels, by its place in [`HOST_INPUT_CHANNELS_TAKEN`].
    pub channels: usize,
}

impl ModuleSpec for HostInputSignals {
    fn name(&self) -> &'static str {
        "host input"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "channels",
            value: SettingValue::Choice { chosen: self.channels, options: HOST_INPUT_CHANNELS_TAKEN },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "channels" => Ok(Arc::new(Self { channels: change.choice(HOST_INPUT_CHANNELS_TAKEN)? })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn outputs(&self) -> Vec<Output> {
        HOST_INPUT_PORTS.iter().map(|&port| Output::audio(port)).collect()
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
        Box::new(HostInputModule { channels: self.channels })
    }
}

struct HostInputModule {
    channels: usize,
}

impl Module for HostInputModule {
    fn process(&mut self, voices: &Voices<'_>, _: Inputs<'_>, mut outputs: Outputs<'_>) {
        for &voice in voices.sounding() {
            // An output to a port: the host's channels two by two.
            for port in 0..HOST_INPUT_PORTS.len() {
                let [left, right] = outputs.stereo(port, voice);
                let span = left.len();
                let [l, r] = [port * 2, port * 2 + 1].map(|channel| voices.host_input(channel, span));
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
}
