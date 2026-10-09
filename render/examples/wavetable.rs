//! Renders nine seconds of four chords on a wavetable to wavetable.wav in the current directory.
//!
//! The table has 64 frames, from a sine through a saw to a square: the saw's harmonics fade in
//! over the first half, and the even ones fade out over the second. The voice is one wavetable
//! oscillator of seven copies, the outermost 15 cents out, each starting its note at a random
//! phase, into the gain that ends the voice, which an envelope modifies; one slow sine for the
//! whole patch sweeps every voice's frame from end to end and back every four seconds.
//!
//! cargo run --release -p calmsynth-render --example wavetable
//!
//! Given the path of a wavetable, a WAV as Serum or Surge writes it or a Surge .wt, it plays that
//! instead, and brings the whole to a peak of 0.8, as a table from a file may be of any loudness:
//!
//! cargo run --release -p calmsynth-render --example wavetable -- "C:\path\to\table.wav"

use std::path::Path;
use std::sync::Arc;

use calmsynth_dsp::wavetable::Wavetable;
use calmsynth_engine::modules::{
    Envelope, EnvelopeCurves, EnvelopeMode, Oscillator, Retrigger, SummedVoices, WavetableOscillator,
};
use calmsynth_engine::{Document, EngineConfig, Event, Played};
use calmsynth_render::{render, wav};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    const SAMPLE_RATE: usize = 48_000;

    let from_file = std::env::args().nth(1);
    let frames = 64;
    let built_in = || {
        Wavetable::from_harmonics(frames, |frame, harmonic| {
            let along = frame as f32 / (frames - 1) as f32;
            let h = harmonic as f32;
            let saw = 2.0 / (std::f32::consts::PI * h);
            if harmonic == 1 {
                // The sine's fundamental meets the saw's.
                1.0 + (saw - 1.0) * (2.0 * along).min(1.0)
            } else if along <= 0.5 {
                saw * 2.0 * along
            } else if harmonic % 2 == 0 {
                saw * (2.0 - 2.0 * along)
            } else {
                // The odd harmonics grow from a saw's to a square's, which are twice as loud.
                saw * (1.0 + (2.0 * along - 1.0))
            }
        })
    };
    let table = Arc::new(match &from_file {
        Some(path) => {
            let table = Wavetable::from_file_bytes(&std::fs::read(path)?, None)?;
            println!("Read {} frames from {path}.", table.frames());
            table
        }
        None => built_in(),
    });

    let mut patch = Document::new();
    let output = patch.output();
    let sweep = patch.add(Oscillator::hertz(0.25));
    let oscillator = patch.add(WavetableOscillator {
        detune: 0.15,
        random_phase: 1.0,
        ..WavetableOscillator::ratio(table, 1.0).copies(7)
    });
    let envelope = patch.add(Envelope {
        attack: 0.02,
        decay: 0.4,
        sustain: 0.5,
        release: 0.25,
        retrigger: Retrigger::EveryNote,
        mode: EnvelopeMode::Gated,
        hold: 0.0,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::EXPONENTIAL,
    });
    let end_of_voice = patch.add(SummedVoices { amplitude: 0.32 });
    patch.modulate(
        sweep.port(0),
        oscillator.port(WavetableOscillator::FRAME),
        0.0,
        1.0,
    )?;
    patch.connect(oscillator.port(0), end_of_voice.port(SummedVoices::AUDIO))?;
    patch.connect(envelope.port(0), end_of_voice.port(SummedVoices::AMPLITUDE))?;
    patch.connect(end_of_voice.port(0), output.port(0))?;

    // A minor, F, C, and G, a chord every two seconds, each note a little after the one below.
    let chords: [[u8; 4]; 4] = [
        [45, 57, 60, 64],
        [41, 57, 60, 65],
        [36, 55, 60, 64],
        [43, 59, 62, 67],
    ];
    let mut played = Vec::new();
    for (bar, chord) in chords.iter().enumerate() {
        for (finger, &key) in chord.iter().enumerate() {
            let at = bar * 2 * SAMPLE_RATE + finger * SAMPLE_RATE / 20;
            let velocity = 0.8;
            played.push(Event {
                at,
                played: Played::Pressed { key, velocity },
            });
            played.push(Event {
                at: at + 3 * SAMPLE_RATE / 2,
                played: Played::Released { key },
            });
        }
    }
    played.sort_by_key(|event| event.at);

    let config = EngineConfig {
        sample_rate: SAMPLE_RATE as f64,
    };
    let mut rendered = render(&patch, config, &[9 * SAMPLE_RATE], &played);
    if from_file.is_some() {
        let peak = rendered
            .left
            .iter()
            .chain(&rendered.right)
            .fold(0.0f32, |most, sample| most.max(sample.abs()));
        println!("The table's rendering peaked at {peak:.2}, brought to 0.8.");
        let scale = 0.8 / peak.max(1e-6);
        for sample in rendered.left.iter_mut().chain(rendered.right.iter_mut()) {
            *sample *= scale;
        }
    }
    let loudest = rendered
        .left
        .iter()
        .chain(&rendered.right)
        .fold(0.0f32, |most, sample| most.max(sample.abs()));
    let path = Path::new("wavetable.wav");
    wav::write(path, SAMPLE_RATE as u32, &rendered.left, &rendered.right)?;
    println!("Wrote wavetable.wav. The loudest sample is {loudest:.2}.");
    Ok(())
}
