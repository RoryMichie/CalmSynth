//! Plays a fixed phrase on a patch file and writes it to a WAV file, for comparing one build's
//! samples with another's, bit for bit, after a change that should not change the sound: a run
//! of single notes up the keyboard under the pedal, a chord, and the lowest and a high key
//! together.
//!
//! cargo run --release -p calmsynth-render --example render_patch -- <patch> <out.wav>

use std::path::Path;

use calmsynth_engine::Played;
use calmsynth_render::notes::{Tail, Timed, render};
use calmsynth_render::wav;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let patch = args.next().ok_or("the path of a .calmsynth file")?;
    let out = args.next().ok_or("the path of the WAV file to write")?;
    let text = std::fs::read_to_string(patch)?;
    let saved = calmsynth_patchfile::from_text(&text)?;
    let patch = calmsynth_patchfile::load(&saved)?;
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
    wav::write(Path::new(&out), rendered.rate, &rendered.left, &rendered.right)?;
    println!("{} samples", rendered.left.len());
    Ok(())
}
