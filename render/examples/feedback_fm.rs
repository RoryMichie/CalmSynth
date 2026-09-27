//! Renders three seconds of an oscillator modulating its own phase, the smallest patch with a
//! cycle in it, to feedback_fm.wav in the current directory.
//!
//! cargo run --release -p calmsynth-render --example feedback_fm

use std::path::Path;

use calmsynth_engine::modules::{Gain, Sine};
use calmsynth_engine::{Document, EngineConfig};
use calmsynth_render::{render, wav};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    const SAMPLE_RATE: u32 = 48_000;

    let mut patch = Document::new();
    let oscillator = patch.add(Sine { frequency: 110.0 });
    let feedback = patch.add(Gain { amount: 0.18 });
    let level = patch.add(Gain { amount: 0.5 });
    patch.connect(oscillator.port(0), feedback.port(0))?;
    let closing = patch.connect(feedback.port(0), oscillator.port(0))?;
    patch.connect(oscillator.port(0), level.port(0))?;
    patch.connect(level.port(0), patch.output().port(0))?;
    assert!(closing.delayed);

    let config = EngineConfig {
        sample_rate: f64::from(SAMPLE_RATE),
    };
    let rendered = render(&patch, config, &[3 * SAMPLE_RATE as usize]);
    wav::write_mono(Path::new("feedback_fm.wav"), SAMPLE_RATE, &rendered.samples)?;
    println!("Wrote feedback_fm.wav.");
    Ok(())
}
