//! The hologram kit: a note the same each time and in any blocks, keys and seeds apart, a pitch
//! asked for heard there, key tracking moving the speed, and as loud at another engine rate.

use calmsynth_dsp::hologram::Form;
use calmsynth_engine::modules::HologramKit;
use calmsynth_engine::{Document, EngineConfig, Event, Played};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const CONFIG: EngineConfig = EngineConfig::at(44_100.0);

/// A kit with some of its inputs' rests set, its output the patch's.
fn patch(kit: HologramKit, rests: &[(usize, f32)]) -> Document {
    let mut patch = Document::new();
    let kit = patch.add(kit);
    let output = patch.output();
    patch.connect(kit.port(HologramKit::AUDIO), output.port(0)).unwrap();
    for &(input, rest) in rests {
        patch.set_rest(kit.port(input), rest).unwrap();
    }
    patch
}

/// A kit of a key tracking, with every key at the same place in the piece.
fn kit(tracking: f64) -> HologramKit {
    let mut kit = HologramKit::default();
    (kit.tracking, kit.per_key) = (tracking, 0.0);
    kit
}

fn pressed(key: u8, at: usize) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

/// The left of a key held from the start.
fn held(kit: HologramKit, rests: &[(usize, f32)], key: u8, config: EngineConfig, samples: usize) -> Vec<f32> {
    render(&patch(kit, rests), config, &[samples], &[pressed(key, 0)]).left
}

fn rms(sound: &[f32]) -> f64 {
    (sound.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>() / sound.len() as f64).sqrt()
}

/// How much of a sound is at a frequency, by Goertzel's sum, as an amplitude.
fn at(sound: &[f32], hertz: f64, rate: f64) -> f64 {
    let w = std::f64::consts::TAU * hertz / rate;
    let (mut re, mut im) = (0.0, 0.0);
    for (n, &s) in sound.iter().enumerate() {
        re += f64::from(s) * (w * n as f64).cos();
        im += f64::from(s) * (w * n as f64).sin();
    }
    2.0 * re.hypot(im) / sound.len() as f64
}

#[test]
fn a_note_is_the_same_each_time_and_in_any_blocks() {
    let played = [pressed(60, 0), Event { at: 3000, played: Played::Released { key: 60 } }, pressed(60, 8000)];
    let whole = render(&patch(HologramKit::default(), &[]), CONFIG, &[12_000], &played);
    let blocks: Vec<usize> = (0..12_000 / 48).map(|_| 48).collect();
    let split = render(&patch(HologramKit::default(), &[]), CONFIG, &blocks, &played);
    assert_same_bits(&whole.left, &split.left);
    assert_same_bits(&whole.right, &split.right);
    assert!(rms(&whole.left[..2000]) > 0.01, "it sounds");
    assert_same_bits(&whole.left[..2000], &whole.left[8000..10_000]);
    assert_ne!(whole.left[..2000], whole.right[..2000], "it is in stereo");
}

#[test]
fn keys_and_seeds_are_apart() {
    let of = |seed, key| held(HologramKit::of(seed), &[], key, CONFIG, 4000);
    assert_ne!(of(0, 60), of(0, 61));
    assert_ne!(of(0, 60), of(1, 60));
    // With no seconds for each key, every key is at the same place.
    let together = |key| held(kit(0.0), &[], key, CONFIG, 4000);
    assert_same_bits(&together(60), &together(61));
}

#[test]
fn a_pitch_asked_for_is_heard_there() {
    let level = [(HologramKit::BED, 0.0), (HologramKit::DYNAMICS, 0.0)];
    let plain = held(HologramKit::of(1), &level, 60, CONFIG, 44_100);
    let asked = [level[0], level[1], (HologramKit::PITCH, 110.0)];
    let pitched = held(HologramKit::of(1), &asked, 60, CONFIG, 44_100);
    let (without, with) = (at(&plain, 110.0, 44_100.0), at(&pitched, 110.0, 44_100.0));
    assert!(with > 0.01 && with > 20.0 * without, "{with} at 110 Hz asked for, {without} not");
    // Its harmonics fold to the pitch's own.
    let harmonics = |sound: &[f32]| [2.0, 3.0, 4.0].map(|h| at(sound, 110.0 * h, 44_100.0));
    let (without, with) = (harmonics(&plain), harmonics(&pitched));
    assert!((0..3).any(|h| with[h] > 4.0 * without[h] && with[h] > 0.003), "{with:?} asked for, {without:?} not");
}

#[test]
fn the_ground_is_an_input_and_stays_where_it_is() {
    let quiet = [(HologramKit::BED, 0.0), (HologramKit::DYNAMICS, 0.0), (HologramKit::GROUND, 0.0)];
    let full = [quiet[0], quiet[1], (HologramKit::GROUND, 1.0)];
    // What the ground adds is the same at another speed: it is made as heard.
    let added = |speed: f32| {
        let with =
            held(HologramKit::of(2), &[full[0], full[1], full[2], (HologramKit::SPEED, speed)], 60, CONFIG, 8000);
        let without =
            held(HologramKit::of(2), &[quiet[0], quiet[1], quiet[2], (HologramKit::SPEED, speed)], 60, CONFIG, 8000);
        with.iter().zip(&without).map(|(a, b)| a - b).collect::<Vec<f32>>()
    };
    let (slow, fast) = (added(356.0), added(357.0));
    assert!(rms(&slow) > 0.01, "the ground sounds");
    // But for the tones that call over it, which come and go with the piece's sections.
    let apart = slow.iter().zip(&fast).map(|(a, b)| a - b).collect::<Vec<f32>>();
    assert!(rms(&apart) < 0.5 * rms(&slow), "{} apart of {}", rms(&apart), rms(&slow));
}

#[test]
fn key_tracking_moves_the_speed() {
    // An octave over middle C at a tracking of 1 is twice the speed.
    let tracked = held(kit(1.0), &[], 72, CONFIG, 4000);
    let twice = held(kit(0.0), &[(HologramKit::SPEED, 712.0)], 72, CONFIG, 4000);
    let apart = tracked.iter().zip(&twice).fold(0.0f32, |most, (a, b)| most.max((a - b).abs()));
    assert!(apart < 1e-3, "{apart} apart");
    assert_ne!(tracked, held(kit(0.0), &[], 72, CONFIG, 4000));
    // And middle C is where it is not moved.
    assert_same_bits(&held(kit(1.0), &[], 60, CONFIG, 4000), &held(kit(0.0), &[], 60, CONFIG, 4000));
}

#[test]
fn it_is_as_loud_at_another_engine_rate() {
    let level = [(HologramKit::DYNAMICS, 0.0)];
    let own = rms(&held(HologramKit::default(), &level, 60, CONFIG, 22_050));
    let other = rms(&held(HologramKit::default(), &level, 60, EngineConfig::at(48_000.0), 24_000));
    assert!((other / own - 1.0).abs() < 0.1, "{own} at 44100 Hz, {other} at 48000");
}

#[test]
fn the_composition_settings_compose_the_piece() {
    use calmsynth_engine::ModuleSpec;
    use calmsynth_engine::settings::SettingChange;
    // As they rest, the piece is the seed's as it was.
    assert_same_bits(
        &held(HologramKit::composed(0, Form::default()), &[], 60, CONFIG, 4000),
        &held(HologramKit::of(0), &[], 60, CONFIG, 4000),
    );
    // Each one set is another piece, and the setting is kept.
    for name in ["density", "patterns", "change", "regularity", "motion", "noise", "clicks", "glides", "variety"] {
        let spec = HologramKit::of(0).with_setting(name, &SettingChange::Number(0.9)).unwrap();
        let kept = spec.settings().into_iter().find(|setting| setting.name == name).unwrap();
        assert_eq!(format!("{:?}", kept.value), "Number { value: 0.9, unit: \"\" }", "{name}");
        let mut patch = Document::new();
        let kit = patch.add_named(spec, "hologram".into());
        let output = patch.output();
        patch.connect(kit.port(HologramKit::AUDIO), output.port(0)).unwrap();
        let heard = render(&patch, CONFIG, &[20_000], &[pressed(60, 0)]).left;
        assert_ne!(heard, held(HologramKit::of(0), &[], 60, CONFIG, 20_000), "{name}");
    }
}
