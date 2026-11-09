//! A module told to forget (`Module::forget`, docs/engine/planning.md, section 9) holds nothing
//! of the sound before: given silence, it gives what a module built afresh gives. An LFO within
//! may go on where it was, as that is no sound held. Held to every kind that takes sound in, the
//! filters, distortion, effects, and mixing.

use calmsynth_engine::kinds::kinds;
use calmsynth_engine::{
    Buffer, CHUNK, EngineConfig, Inputs, Layout, MACROS, Module, ModuleSpec, Note, Numbering, Outputs, Voices,
};

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

/// A module of one voice, with buffers for its ports: sound into its sound inputs, a rough
/// noise from a counter so that it is the same every time, and every other input at rest.
struct Running {
    module: Box<dyn Module>,
    spec: std::sync::Arc<dyn ModuleSpec>,
    inputs: Vec<Buffer>,
    outputs: Vec<Buffer>,
    input_firsts: Vec<usize>,
    output_firsts: Vec<usize>,
}

impl Running {
    fn new(spec: std::sync::Arc<dyn ModuleSpec>) -> Self {
        let channels = |signals: Vec<usize>| {
            (Layout::firsts(signals.iter().copied(), 1), vec![[0.0; CHUNK]; signals.iter().sum()])
        };
        let (input_firsts, inputs) = channels(spec.inputs().iter().map(|input| input.signal.channels()).collect());
        let (output_firsts, outputs) = channels(spec.outputs().iter().map(|output| output.signal.channels()).collect());
        let mut module = spec.build(&CONFIG, Numbering::all(1));
        module.note_on(0, true);
        Self { module, spec, inputs, outputs, input_firsts, output_firsts }
    }

    /// A chunk, the sound from `time`, or silence; what it gave out.
    fn chunk(&mut self, time: u64, silent: bool) -> Vec<f32> {
        for (port, input) in self.spec.inputs().iter().enumerate() {
            for channel in 0..input.signal.channels() {
                let buffer = &mut self.inputs[self.input_firsts[port] + channel];
                for (at, sample) in buffer.iter_mut().enumerate() {
                    let n = time * CHUNK as u64 + at as u64 + 7919 * channel as u64;
                    let rough = ((n.wrapping_mul(2_654_435_761) >> 7) % 2001) as f32 / 1000.0 - 1.0;
                    *sample = match (input.audio, silent) {
                        (true, true) => 0.0,
                        (true, false) => 0.5 * rough,
                        (false, _) => input.rest,
                    };
                }
            }
        }
        let note = Note { frequency: 220.0, key: 57, velocity: 0.8, gate: true, ..Note::NONE };
        let notes = [note];
        self.module.process(
            &Voices::new(&[0], &notes, &[0.0; MACROS]),
            Inputs::new(&self.inputs, Layout::new(&self.input_firsts, 1), 0, CHUNK),
            Outputs::new(&mut self.outputs, Layout::new(&self.output_firsts, 1), 0, CHUNK),
        );
        self.outputs.iter().flatten().copied().collect()
    }
}

#[test]
fn a_module_that_forgets_holds_nothing_of_the_sound_before() {
    let mut keeps = Vec::new();
    for kind in kinds()
        .iter()
        // Not Airwindows' effects, which were in categories of their own when this was written.
        .filter(|kind| {
            kind.insertable
                && kind.origin() != "Airwindows"
                && matches!(kind.function(), "filters" | "distortion" | "effects" | "mixing")
        })
    {
        let spec = (kind.make)();
        if spec.link_channels() > 0 || !spec.inputs().iter().any(|input| input.audio) {
            continue;
        }
        let mut used = Running::new(spec.clone());
        for time in 0..400 {
            used.chunk(time, false);
        }
        used.module.forget();
        let mut fresh = Running::new(spec);
        let same = (400..600).all(|time| {
            let (a, b) = (used.chunk(time, true), fresh.chunk(time, true));
            a.iter().zip(&b).all(|(a, b)| a.to_bits() == b.to_bits())
        });
        if !same {
            keeps.push(kind.key);
        }
    }
    assert!(keeps.is_empty(), "these keep what they held: {keeps:?}");
}
