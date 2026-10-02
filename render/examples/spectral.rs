//! Renders the ten spectral warps one after another to spectral.wav in the current directory.
//!
//! Each is three seconds of one held A an octave below middle C's, on a saw of five copies a
//! tenth of a semitone out, with the warp's amount swept by a triangle from its middle up to all,
//! down to nothing, and back: vocode, formant scale, harmonic stretch, inharmonic stretch, smear,
//! random amplitudes, low pass, high pass, phase disperse, and skew, in that order. Skew moves
//! through the table, whose 64 frames run from a saw to a square. Each warp's three seconds are
//! brought to the same peak, and the peaks they had are printed.
//!
//! cargo run --release -p calmsynth-render --example spectral

use std::path::Path;
use std::sync::Arc;

use calmsynth_dsp::spectral::SpectralWarp;
use calmsynth_dsp::wavetable::Wavetable;
use calmsynth_engine::modules::{Oscillator, Shape, SummedVoices, WavetableOscillator};
use calmsynth_engine::{Document, EngineConfig, Event, Played};
use calmsynth_render::{render, wav};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    const SAMPLE_RATE: usize = 48_000;
    const EACH: usize = 3 * SAMPLE_RATE;

    let frames = 64;
    let table = Arc::new(Wavetable::from_harmonics(frames, |frame, harmonic| {
        let saw = 2.0 / (std::f32::consts::PI * harmonic as f32);
        let even_left = 1.0 - frame as f32 / (frames - 1) as f32;
        if harmonic % 2 == 0 {
            saw * even_left
        } else {
            saw
        }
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
        SpectralWarp::Vocode,
        SpectralWarp::FormantScale,
        SpectralWarp::HarmonicStretch,
        SpectralWarp::InharmonicStretch,
        SpectralWarp::Smear,
        SpectralWarp::RandomAmplitudes,
        SpectralWarp::LowPass,
        SpectralWarp::HighPass,
        SpectralWarp::PhaseDisperse,
        SpectralWarp::Skew,
    ] {
        let mut patch = Document::new();
        let output = patch.output();
        let sweep = patch.add(Oscillator::hertz(1.0 / 3.0).shaped(Shape::Triangle));
        let oscillator = patch.add(WavetableOscillator {
            detune: 0.1,
            random_phase: 1.0,
            spectral: warp,
            // The sweep brings the amount from nothing to all, round a rest of nothing.
            spectral_amount: 0.0,
            ..WavetableOscillator::ratio(Arc::clone(&table), 1.0).copies(5)
        });
        let end_of_voice = patch.add(SummedVoices { amplitude: 0.3 });
        patch.modulate(
            sweep.port(0),
            oscillator.port(WavetableOscillator::SPECTRAL),
            0.0,
            1.0,
        )?;
        patch.connect(oscillator.port(0), end_of_voice.port(SummedVoices::AUDIO))?;
        patch.connect(end_of_voice.port(0), output.port(0))?;
        let rendered = render(&patch, config, &[EACH], &held);
        let peak = rendered
            .left
            .iter()
            .chain(&rendered.right)
            .fold(0.0f32, |most, sample| most.max(sample.abs()));
        println!("{warp:?} peaks at {peak:.2}.");
        // Each warp brought to the same peak, as some, inharmonic stretch most, pile harmonics
        // onto one another and come out far louder than others.
        let scale = 0.7 / peak.max(1e-6);
        left.extend(rendered.left.iter().map(|sample| sample * scale));
        right.extend(rendered.right.iter().map(|sample| sample * scale));
    }
    let loudest = left
        .iter()
        .chain(&right)
        .fold(0.0f32, |most, sample| most.max(sample.abs()));
    wav::write(Path::new("spectral.wav"), SAMPLE_RATE as u32, &left, &right)?;
    println!("Wrote spectral.wav. The loudest sample is {loudest:.2}.");
    Ok(())
}
