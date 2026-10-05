//! Writes patches/piano kit.calmsynth, the piano as the instrument kit has it with a room, and
//! patches/marimba kit.calmsynth, the marimba, and renders the same phrase as render_patch on
//! each to piano-kit.wav and marimba-kit.wav in the current directory.
//!
//! cargo run --release -p calmsynth-render --example piano_kit

use std::path::Path;

use calmsynth_engine::modules::{Instrument, InstrumentKit, Reverb};
use calmsynth_engine::{Document, Played, Voicing};
use calmsynth_render::notes::{Tail, Timed, render};
use calmsynth_render::wav;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for (instrument, name, wav) in [
        (Instrument::Piano, "Grand piano kit", "piano-kit.wav"),
        (Instrument::Marimba, "Marimba kit", "marimba-kit.wav"),
        (Instrument::Clarinet, "Clarinet kit", "clarinet-kit.wav"),
        (Instrument::Flute, "Flute kit", "flute-kit.wav"),
        (Instrument::PanFlute, "Pan flute kit", "pan-flute-kit.wav"),
        (Instrument::BowedString, "Bowed string kit", "bowed-kit.wav"),
    ] {
        let mut patch = Document::new();
        patch.set_voices(24)?;
        let kit = patch.add(InstrumentKit::of(instrument));
        let room = patch.add(Reverb {
            size: 1.0,
            decay: 1.6,
            mix: 0.12,
            ..Reverb::default()
        });
        patch.set_voicing(room, Voicing::Global)?;
        let output = patch.output();
        patch.connect(kit.port(InstrumentKit::AUDIO), room.port(Reverb::AUDIO))?;
        patch.connect(room.port(0), output.port(0))?;
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the workspace")
            .join("patches");
        let file = match instrument {
            Instrument::Piano => "piano kit.calmsynth",
            Instrument::Marimba => "marimba kit.calmsynth",
            Instrument::Clarinet => "clarinet kit.calmsynth",
            Instrument::Flute => "flute kit.calmsynth",
            Instrument::PanFlute => "pan flute kit.calmsynth",
            Instrument::BowedString => "bowed string kit.calmsynth",
        };
        let saved = calmsynth_patchfile::save(&patch, Some(name));
        std::fs::write(folder.join(file), calmsynth_patchfile::to_text(&saved))?;

        let mut played = Vec::new();
        let mut key = |at: f64, keys: &[u8], held: f64| {
            for &key in keys {
                played.push(Timed {
                    seconds: at,
                    played: Played::Pressed { key, velocity: 0.7 },
                });
                played.push(Timed {
                    seconds: at + held,
                    played: Played::Released { key },
                });
            }
        };
        key(0.0, &[48, 55], 0.4);
        key(0.4, &[64], 0.4);
        key(0.8, &[67], 0.4);
        key(1.2, &[72], 1.5);
        key(3.2, &[48, 52, 55, 72], 3.0);
        key(6.5, &[21, 96], 1.5);
        let rendered = render(&patch, 48_000, &played, &[], Tail::Seconds(2.0), &[])?;
        wav::write(Path::new(wav), rendered.rate, &rendered.left, &rendered.right)?;
        let peak = rendered.left.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        println!("{file} written; {wav}, peak {peak:.3}");
    }
    Ok(())
}
