//! Writes patches/piano kit.calmsynth: the piano as the instrument kit has it, with a room, and
//! renders the same phrase as render_patch to piano-kit.wav in the current directory.
//!
//! cargo run --release -p calmsynth-render --example piano_kit

use std::path::Path;

use calmsynth_engine::modules::{InstrumentKit, Reverb};
use calmsynth_engine::{Document, Played, Voicing};
use calmsynth_render::notes::{Tail, Timed, render};
use calmsynth_render::wav;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut patch = Document::new();
    patch.set_voices(24)?;
    let kit = patch.add(InstrumentKit::piano());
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
    let saved = calmsynth_patchfile::save(&patch, Some("Grand piano kit"));
    std::fs::write(folder.join("piano kit.calmsynth"), calmsynth_patchfile::to_text(&saved))?;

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
    let rendered = render(&patch, 48_000, &played, &[], Tail::Seconds(2.0))?;
    wav::write(Path::new("piano-kit.wav"), rendered.rate, &rendered.left, &rendered.right)?;
    let peak = rendered.left.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    println!("piano kit.calmsynth written; piano-kit.wav, peak {peak:.3}");
    Ok(())
}
