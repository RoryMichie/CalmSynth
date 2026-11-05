//! The transport: where the host's song is, as signals. Its position in beats, crotchets as hosts
//! count them, standing still while the song is stopped; how far through its bar it is, by the
//! host's time signature, and through its beat, each from 0 to just below 1; whether it plays; and
//! its tempo, in beats a minute. For locking an LFO or a pattern to the song, or changing a sound as
//! the song plays. Where the song is, and how the engine follows it the same whatever the host's
//! blocks, is `crate::module::Transport`. Its voicing is global, and fixed.
//!
//! Tested in testing/tests/sequencers.rs: its position stopped, then playing, at a new tempo, told
//! again where it is (nothing changes), and moved back; its bar phase, playing, and tempo; each the
//! same in any blocks, as the reference, and split.

use crate::module::{EngineConfig, Input, Inputs, Module, ModuleSpec, Numbering, Output, Outputs, Voices, Voicing};

/// Where the host's song is, as signals: its position in beats, how far into its bar and its
/// beat it is, whether it plays, and its tempo, each worked out at every sample from where the
/// host last said it was, the same whatever its blocks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TransportSignals;

impl TransportSignals {
    pub const POSITION: usize = 0;
    pub const BAR_PHASE: usize = 1;
    pub const BEAT_PHASE: usize = 2;
    pub const PLAYING: usize = 3;
    pub const TEMPO: usize = 4;
}

impl ModuleSpec for TransportSignals {
    fn name(&self) -> &'static str {
        "notes/transport"
    }

    fn own_inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn outputs(&self) -> Vec<Output> {
        vec![
            Output::mono("position", 0.0, 1024.0).sound(),
            Output::mono("bar phase", 0.0, 1.0).sound(),
            Output::mono("beat phase", 0.0, 1.0).sound(),
            Output::mono("playing", 0.0, 1.0).sound(),
            Output::mono("tempo", 20.0, 300.0).sound(),
        ]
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
        size_of::<TransportModule>()
    }

    fn build(&self, config: &EngineConfig, _: Numbering) -> Box<dyn Module> {
        Box::new(TransportModule { sample_rate: config.sample_rate })
    }
}

struct TransportModule {
    sample_rate: f64,
}

impl Module for TransportModule {
    fn process(&mut self, voices: &Voices<'_>, _: Inputs<'_>, mut outputs: Outputs<'_>) {
        let (transport, now) = voices.transport();
        let transport = *transport;
        let tempo = voices.pace() * crate::module::SYNC_TEMPO as f32;
        for &voice in voices.sounding() {
            let span = outputs.mono(TransportSignals::POSITION, voice).len();
            let mut at = [[0.0f32; crate::module::CHUNK]; 4];
            for n in 0..span {
                let beats = transport.beats_at(now + n as u64, self.sample_rate);
                let into_bar = (beats - transport.bar_start).rem_euclid(transport.bar_length);
                at[0][n] = beats as f32;
                at[1][n] = (into_bar / transport.bar_length) as f32;
                at[2][n] = beats.rem_euclid(1.0) as f32;
                at[3][n] = if transport.playing { 1.0 } else { 0.0 };
            }
            for (port, values) in at.iter().enumerate() {
                outputs.mono(port, voice).copy_from_slice(&values[..span]);
            }
            outputs.mono(TransportSignals::TEMPO, voice).fill(tempo);
        }
    }
}
