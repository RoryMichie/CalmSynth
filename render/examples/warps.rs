//! Renders the six phase warps one after another to warps.wav in the current directory.
//!
//! Each is three seconds of one held A an octave below middle C's, on a saw of five copies a
//! tenth of a semitone out, with the warp's amount swept by a triangle from nothing to all and
//! back: sync, formant, quantize, bend, squeeze, and pulse width, in that order.
//!
//! cargo run --release -p calmsynth-render --example warps

use std::path::Path;
use std::sync::Arc;

use calmsynth_dsp::warp::PhaseWarp;
use calmsynth_dsp::wavetable::Wavetable;
use calmsynth_engine::modules::{Oscillator, Shape, SummedVoices, WavetableOscillator};
use calmsynth_engine::{Document, EngineConfig, Event, Played};
use calmsynth_render::{render, wav};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    const SAMPLE_RATE: usize = 48_000;
    const EACH: usize = 3 * SAMPLE_RATE;

    let saw = Arc::new(Wavetable::from_harmonics(1, |_, harmonic| {
        2.0 / (std::f32::consts::PI * harmonic as f32)
    }));
    let config = EngineConfig {
        sample_rate: SAMPLE_RATE as f64,
    };
    let held = [Event {
        at: 0,
        played: Played::Pressed {
            key: 57,
            velocity: 0.8,
        },
    }];
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for warp in [
        PhaseWarp::Sync,
        PhaseWarp::Formant,
        PhaseWarp::Quantize,
        PhaseWarp::Bend,
        PhaseWarp::Squeeze,
        PhaseWarp::PulseWidth,
    ] {
        let mut patch = Document::new();
        let output = patch.output();
        // A triangle starting at its middle, a third of a cycle a second: from the middle up to
        // all, down to nothing, and back to the middle in three seconds.
        let sweep = patch.add(Oscillator::hertz(1.0 / 3.0).shaped(Shape::Triangle));
        let oscillator = patch.add(WavetableOscillator {
            detune: 0.1,
            random_phase: 1.0,
            ..WavetableOscillator::ratio(Arc::clone(&saw), 1.0)
                .copies(5)
                .warped(warp)
        });
        let end_of_voice = patch.add(SummedVoices { amplitude: 0.35 });
        patch.modulate(
            sweep.port(0),
            oscillator.port(WavetableOscillator::WARP),
            0.0,
            1.0,
        )?;
        patch.connect(oscillator.port(0), end_of_voice.port(SummedVoices::AUDIO))?;
        patch.connect(end_of_voice.port(0), output.port(0))?;
        let rendered = render(&patch, config, &[EACH], &held);
        left.extend(rendered.left);
        right.extend(rendered.right);
    }
    let loudest = left
        .iter()
        .chain(&right)
        .fold(0.0f32, |most, sample| most.max(sample.abs()));
    wav::write(Path::new("warps.wav"), SAMPLE_RATE as u32, &left, &right)?;
    println!("Wrote warps.wav. The loudest sample is {loudest:.2}.");
    Ok(())
}
