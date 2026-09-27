//! Renders eight seconds of four chords to chords.wav in the current directory: an oscillator
//! and its octave for every voice, shaped by an envelope for every voice, with one slow
//! oscillator for the whole patch bending the phase of them all.
//!
//! cargo run --release -p calmsynth-render --example chords

use std::path::Path;

use calmsynth_engine::modules::{Envelope, Gain, Multiply, Retrigger, Sine};
use calmsynth_engine::{Document, EngineConfig, Event, Played, Voicing};
use calmsynth_render::{render, wav};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    const SAMPLE_RATE: usize = 48_000;

    let mut patch = Document::new();
    let output = patch.output();
    let wobble = patch.add(Sine::hertz(5.0));
    let depth = patch.add(Gain { amount: 0.03 });
    let oscillator = patch.add(Sine::ratio(1.0));
    let octave = patch.add(Sine::ratio(2.0));
    let quieter = patch.add(Gain { amount: 0.4 });
    // A gain is global unless the patch says otherwise, and a global module between two per-voice
    // ones hears every voice and is heard by every voice: each note's envelope would let through
    // the octaves of all the notes sounding, those of the chord before among them.
    patch.set_voicing(quieter, Voicing::PerVoice)?;
    let envelope = patch.add(Envelope {
        attack: 0.02,
        decay: 0.4,
        sustain: 0.5,
        release: 0.25,
        retrigger: Retrigger::EveryNote,
    });
    let shaped = patch.add(Multiply);
    let level = patch.add(Gain { amount: 0.15 });
    patch.connect(wobble.port(0), depth.port(0))?;
    patch.connect(depth.port(0), oscillator.port(0))?;
    patch.connect(depth.port(0), octave.port(0))?;
    patch.connect(octave.port(0), quieter.port(0))?;
    patch.connect(oscillator.port(0), shaped.port(0))?;
    patch.connect(quieter.port(0), shaped.port(0))?;
    patch.connect(envelope.port(0), shaped.port(1))?;
    patch.connect(shaped.port(0), level.port(0))?;
    patch.connect(level.port(0), output.port(0))?;

    // A minor, F, C, and G, a chord every two seconds, each note a little after the one below.
    let chords: [[u8; 4]; 4] = [
        [57, 60, 64, 69],
        [53, 57, 60, 65],
        [48, 55, 60, 64],
        [55, 59, 62, 67],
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
    let rendered = render(&patch, config, &[9 * SAMPLE_RATE], &played);
    wav::write_mono(
        Path::new("chords.wav"),
        SAMPLE_RATE as u32,
        &rendered.samples,
    )?;
    println!("Wrote chords.wav.");
    Ok(())
}
