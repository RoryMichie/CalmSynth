//! Renders nine seconds of four chords to chords.wav in the current directory.
//!
//! The voice is two sine oscillators an octave apart, the upper one turned down 12 dB, both
//! into the gain that ends the voice, which an envelope modifies. One slow oscillator for the
//! whole patch bends the phase of every voice's oscillators.
//!
//! cargo run --release -p calmsynth-render --example chords

use std::path::Path;

use calmsynth_engine::modules::{Envelope, EnvelopeCurves, EnvelopeMode, Gain, Oscillator, Retrigger, SummedVoices};
use calmsynth_engine::{Document, EngineConfig, Event, Played};
use calmsynth_render::{render, wav};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    const SAMPLE_RATE: usize = 48_000;

    let mut patch = Document::new();
    let output = patch.output();
    let wobble = patch.add(Oscillator::hertz(5.0));
    let oscillator = patch.add(Oscillator::ratio(1.0));
    let octave = patch.add(Oscillator::ratio(2.0));
    let quieter = patch.add(Gain { amplitude: 0.25 });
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
    let end_of_voice = patch.add(SummedVoices { amplitude: 0.15 });
    for bent in [oscillator, octave] {
        patch.modulate(wobble.port(0), bent.port(Oscillator::PHASE), -0.03, 0.03)?;
    }
    patch.connect(octave.port(0), quieter.port(Gain::AUDIO))?;
    patch.connect(oscillator.port(0), end_of_voice.port(SummedVoices::AUDIO))?;
    patch.connect(quieter.port(0), end_of_voice.port(SummedVoices::AUDIO))?;
    patch.connect(envelope.port(0), end_of_voice.port(SummedVoices::AMPLITUDE))?;
    patch.connect(end_of_voice.port(0), output.port(0))?;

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
    let path = Path::new("chords.wav");
    wav::write(path, SAMPLE_RATE as u32, &rendered.left, &rendered.right)?;
    println!("Wrote chords.wav.");
    Ok(())
}
