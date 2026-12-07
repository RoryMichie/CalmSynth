//! Plays every blueprint of the sound script kit (engine/src/modules/kits/blueprints.rs) to a
//! WAV file, to be listened to, and says how loud each is, for its trim: `cargo run --release
//! -p calmsynth-testing --example blueprints -- <folder> [name]`, every blueprint or the one
//! named. A script that plays once is played to its length and three seconds on; one that
//! goes round while its key is held is held for six seconds. Each file is two channels of
//! 32-bit floats at 48 kHz, as loud as it came out.
//!
//! What is said of each: its peak; its loudest 400 ms, as the root of its mean square, which
//! is about how loud it is heard to be; and the trim that would put the louder of those two
//! measures at its mark, the peak at -6 dB or the loudest 400 ms at -20 dB. With `trims` for
//! the folder, nothing is written and the trims are printed as the table blueprints.rs keeps.

use calmsynth_dsp::foley::scene::Scene;
use calmsynth_engine::modules::blueprints;

const RATE: f64 = 48_000.0;

/// Where a blueprint's peak is to be, and its loudest 400 ms, in dB: whichever asks for less.
const PEAK: f64 = -6.0;
const LOUDEST: f64 = -20.0;

fn write(path: &std::path::Path, sound: &[[f32; 2]]) {
    let bytes = (sound.len() * 8) as u32;
    let mut file = Vec::with_capacity(44 + sound.len() * 8);
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + bytes).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    file.extend_from_slice(&3u16.to_le_bytes());
    file.extend_from_slice(&2u16.to_le_bytes());
    file.extend_from_slice(&(RATE as u32).to_le_bytes());
    file.extend_from_slice(&(RATE as u32 * 8).to_le_bytes());
    file.extend_from_slice(&8u16.to_le_bytes());
    file.extend_from_slice(&32u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&bytes.to_le_bytes());
    for frame in sound {
        file.extend_from_slice(&frame[0].to_le_bytes());
        file.extend_from_slice(&frame[1].to_le_bytes());
    }
    std::fs::write(path, file).expect("the file could not be written");
}

/// A blueprint played: held six seconds where it goes round, and to its end and three seconds
/// on where it does not.
fn played(chosen: usize) -> Vec<[f32; 2]> {
    let kit = blueprints::make(chosen);
    let mut scene = Scene::new(RATE, &kit.scene());
    let (held, after) = if kit.looping == 0 { (f64::from(kit.length), 3.0) } else { (6.0, 2.0) };
    let release = (held * RATE) as usize;
    (0..release + (after * RATE) as usize)
        .map(|n| {
            if n == release {
                scene.release();
            }
            scene.next()
        })
        .collect()
}

/// Its peak and its loudest 400 ms, in dB.
fn measured(sound: &[[f32; 2]]) -> (f64, f64) {
    let peak = sound.iter().fold(0.0f32, |p, x| p.max(x[0].abs()).max(x[1].abs()));
    let window = (0.4 * RATE) as usize;
    let power: Vec<f64> = sound.iter().map(|x| (f64::from(x[0]).powi(2) + f64::from(x[1]).powi(2)) / 2.0).collect();
    let mut sum: f64 = power.iter().take(window).sum();
    let mut most = sum;
    for n in window..power.len() {
        sum += power[n] - power[n - window];
        most = most.max(sum);
    }
    (20.0 * f64::from(peak).log10(), 10.0 * (most / window as f64).log10())
}

fn main() {
    let mut args = std::env::args().skip(1);
    let folder = args.next().expect("a folder to write to, or `trims`");
    let only = args.next();
    let trims = folder == "trims";
    let mut table = Vec::new();
    for (chosen, name) in blueprints::NAMES.iter().enumerate().skip(1) {
        if only.as_deref().is_some_and(|wanted| wanted != *name) {
            continue;
        }
        let sound = played(chosen);
        let (peak, loudest) = measured(&sound);
        let trim = (PEAK - peak).min(LOUDEST - loudest);
        table.push(trim);
        if !trims {
            write(&std::path::Path::new(&folder).join(format!("{name}.wav")), &sound);
        }
        println!(
            "{name}: {:.1} s, peak {peak:.1} dB, loudest {loudest:.1} dB, trim {trim:+.1} dB",
            sound.len() as f64 / RATE
        );
    }
    if trims {
        let row: Vec<String> = table.iter().map(|trim| format!("{trim:.1}")).collect();
        println!("0.0, {}", row.join(", "));
    }
}
