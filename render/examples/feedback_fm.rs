//! Renders three seconds of an oscillator modulating its own phase, the smallest patch with a
//! cycle in it, to feedback_fm.wav in the current directory.
//!
//! cargo run --release -p calmsynth-render --example feedback_fm

use std::path::Path;

use calmsynth_engine::modules::{Gain, Oscillator};
use calmsynth_engine::{Document, EngineConfig};
use calmsynth_render::{render, wav};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    const SAMPLE_RATE: u32 = 48_000;

    let mut patch = Document::new();
    let oscillator = patch.add(Oscillator::hertz(110.0));
    let half = patch.add(Gain { amplitude: 0.5 });
    let output = patch.output();
    let phase = oscillator.port(Oscillator::PHASE);
    let feedback = patch.modulate(oscillator.port(0), phase, -0.18, 0.18)?;
    assert!(feedback.to.delayed);
    patch.connect(oscillator.port(0), half.port(Gain::AUDIO))?;
    patch.connect(half.port(0), output.port(0))?;

    let config = EngineConfig {
        sample_rate: f64::from(SAMPLE_RATE),
    };
    let rendered = render(&patch, config, &[3 * SAMPLE_RATE as usize], &[]);
    let path = Path::new("feedback_fm.wav");
    wav::write(path, SAMPLE_RATE, &rendered.left, &rendered.right)?;
    println!("Wrote feedback_fm.wav.");
    Ok(())
}
