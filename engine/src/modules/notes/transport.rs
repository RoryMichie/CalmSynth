//! The transport (docs/modules/notes/transport.md): where the host's song is, as signals.

use crate::module::{EngineConfig, Inputs, Input, Module, ModuleSpec, Numbering, Output, Outputs, Voices, Voicing};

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
        "transport"
    }

    fn inputs(&self) -> Vec<Input> {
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
