//! The instrument kit (docs/kits/instrument-kit.md): the same bits as the reference with and
//! without its soundboard; and, as a survey, what it plays beside the piano built from parts.

use calmsynth_engine::modules::InstrumentKit;
use calmsynth_engine::settings::SettingChange;
use calmsynth_engine::{Document, EngineConfig, Event, ModuleSpec, Played};
use calmsynth_render::render;
use calmsynth_testing::reference::render_one_sample_at_a_time;
use calmsynth_testing::assert_same_bits;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

fn pressed(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Pressed { key, velocity: 0.7 },
    }
}

fn released(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Released { key },
    }
}

/// The piano kit straight into the output, with or without its board.
fn kit_patch(body: &str) -> Document {
    let mut patch = Document::new();
    let kit = patch.add(InstrumentKit::piano());
    let output = patch.output();
    patch.connect(kit.port(InstrumentKit::AUDIO), output.port(0)).unwrap();
    let chosen = ["plate", "none"].iter().position(|&b| b == body).unwrap();
    let spec = InstrumentKit::piano().with_setting("body", &SettingChange::Choice(chosen)).unwrap();
    patch.replace(kit, spec).unwrap();
    patch
}

fn played() -> Vec<Event> {
    vec![pressed(0, 48), pressed(300, 67), released(2000, 48), pressed(2500, 96), released(4000, 67)]
}

#[test]
fn the_kit_without_its_board_is_as_the_reference_has_it() {
    let patch = kit_patch("none");
    let engine = render(&patch, CONFIG, &[64; 80], &played());
    let reference = render_one_sample_at_a_time(&patch, CONFIG, 5120, &played());
    assert_same_bits(&engine.left, &reference[0]);
}

#[test]
fn the_kit_with_its_board_is_as_the_reference_has_it() {
    let patch = kit_patch("plate");
    let engine = render(&patch, CONFIG, &[64; 80], &played());
    let reference = render_one_sample_at_a_time(&patch, CONFIG, 5120, &played());
    assert_same_bits(&engine.left, &reference[0]);
}

/// A survey: one note at C4 at 0.7, the kit's strings alone against the piano built from parts.
/// `cargo test -p calmsynth-testing --test kit survey -- --ignored --nocapture`
#[test]
#[ignore]
fn survey_the_kit_beside_the_parts() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../patches/piano.calmsynth")).unwrap();
    let parts = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&text).unwrap()).unwrap();
    let kit = kit_patch("none");
    for key in [36u8, 48, 60, 72, 84] {
        let played = [pressed(0, key), released(24_000, key)];
        let a = render(&parts, CONFIG, &[64; 750], &played).left;
        let b = render(&kit, CONFIG, &[64; 750], &played).left;
        let peak = |x: &[f32]| x.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let rms = |x: &[f32]| 20.0 * (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt().log10();
        println!(
            "key {key}: parts peak {:.3} rms {:.1} dB; kit peak {:.3} rms {:.1} dB",
            peak(&a),
            rms(&a[..24_000]),
            peak(&b),
            rms(&b[..24_000])
        );
    }
}

/// A survey: the kit's strings at C4 beside a mallet and a string module given the very numbers
/// the kit has at C4, so that the two should differ by the kit's evening of the keys alone,
/// -5.2 dB; and each of the kit's inputs moved alone, for which breaks the reference.
/// `cargo test -p calmsynth-testing --test kit bisect -- --ignored --nocapture`
#[test]
#[ignore]
fn survey_bisect() {
    use calmsynth_engine::modules::{Mallet, Oscillator, StringResonator};
    let mut parts = Document::new();
    let hammer = parts.add(
        Mallet {
            hardness: 1038.0,
            dynamics: 14.0,
            stiffening: 1.5,
            noise: 0.03,
            give: 0.845,
            ..Mallet::default()
        }
        .felt(),
    );
    let strings = parts.add(
        StringResonator {
            unison: 3,
            detune: 0.025,
            strike: 0.0866,
            inharmonicity: 0.00088,
            decay: 4.04,
            top_decay: 0.70,
            ..StringResonator::default()
        }
        .damped(0.12, 0.0),
    );
    let output = parts.output();
    parts.connect(hammer.port(0), strings.port(StringResonator::AUDIO)).unwrap();
    parts.connect(strings.port(0), output.port(0)).unwrap();
    parts.connect(strings.port(StringResonator::STRUCK), hammer.port(Mallet::STRING)).unwrap();
    let kit = kit_patch("none");
    let one_note = [pressed(0, 60), released(24_000, 60)];
    let a = render(&parts, CONFIG, &[64; 750], &one_note).left;
    let b = render(&kit, CONFIG, &[64; 750], &one_note).left;
    let peak = |x: &[f32]| x.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    println!("C4: parts peak {:.4}; kit peak {:.4}; ratio {:.3} (evened would be 0.550)", peak(&a), peak(&b), peak(&b) / peak(&a));
    let first = |x: &[f32]| x.iter().position(|s| s.abs() > 1e-4);
    println!("first sound: parts {:?}, kit {:?}", first(&a), first(&b));

    // Each input moved alone.
    let spec = InstrumentKit::piano();
    for port in 0..spec.inputs().len() {
        let mut patch = Document::new();
        let kit = patch.add(InstrumentKit::piano());
        let mover = patch.add(Oscillator::hertz(3.0));
        patch.connect(mover.port(0), kit.port(port)).unwrap();
        let output = patch.output();
        patch.connect(kit.port(InstrumentKit::AUDIO), output.port(0)).unwrap();
        patch.connect(kit.port(InstrumentKit::STRINGS), output.port(0)).unwrap();
        let played = played();
        let engine = render(&patch, CONFIG, &[64; 64], &played).left;
        let reference = render_one_sample_at_a_time(&patch, CONFIG, 4096, &played);
        let differs = engine.iter().zip(&reference[0]).position(|(a, b)| a.to_bits() != b.to_bits());
        println!("input {port} {}: {}", spec.inputs()[port].name, match differs { Some(at) => format!("differs at {at}"), None => "same".into() });
    }
}

/// A survey: the kit's level at one blow over the keys the piano's map had, as the blend of peak
/// and RMS, half each, and the evening table that would bring them alike, as Rust to paste.
/// `cargo test -p calmsynth-testing --test kit evening -- --ignored --nocapture`
#[test]
#[ignore]
fn survey_evening() {
    let kit = kit_patch("none");
    let keys: [i32; 16] = [-48, -45, -40, -33, -28, -21, -16, -9, -4, 3, 8, 15, 20, 27, 32, 39];
    let old: [f32; 16] = [5.0, 5.2, 2.5, 0.8, -0.8, -3.0, -3.9, -5.2, -6.6, -10.1, -11.1, -13.2, -18.4, -15.1, -17.3, -14.8];
    let mut blends = Vec::new();
    for &key in &keys {
        let midi = (key + 69) as u8;
        let played = [
            Event { at: 0, played: Played::Pressed { key: midi, velocity: 0.8 } },
            Event { at: 48_000, played: Played::Released { key: midi } },
        ];
        let out = render(&kit, CONFIG, &[64; 750], &played).left;
        let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let rms = (out.iter().map(|s| s * s).sum::<f32>() / out.len() as f32).sqrt();
        let blend = 0.5 * (20.0 * peak.log10() + 20.0 * rms.log10());
        println!("key {key:4}: peak {:.1} dB, rms {:.1} dB, blend {blend:.1}", 20.0 * peak.log10(), 20.0 * rms.log10());
        blends.push(blend);
    }
    let target = blends.iter().sum::<f32>() / blends.len() as f32;
    println!("target {target:.1} dB; the table:");
    for ((key, old), blend) in keys.iter().zip(&old).zip(&blends) {
        println!("    ({key:.1}, {:.1}),", old + (target - blend));
    }
}
