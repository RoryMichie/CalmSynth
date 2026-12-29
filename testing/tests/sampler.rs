//! The sampler: it plays its sample at the pitch the keys ask for, once or looping, from its
//! start point; its points move as it plays; it tells the seconds left; it is the same whatever
//! the host's blocks; and a saved patch finds its sample again, embedded, at its path, or
//! through the controller, and one saved before its points were inputs plays as it did.

use std::sync::Arc;

use calmsynth_engine::modules::Sampler;
use calmsynth_engine::samples::{SampleAudio, SampleReference};
use calmsynth_engine::settings::{SettingChange, SettingValue};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, Played};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

fn sine(hz: f64, frames: usize) -> Vec<f32> {
    (0..frames).map(|n| libm::sin(2.0 * core::f64::consts::PI * hz * n as f64 / 48_000.0) as f32).collect()
}

fn audio(channel: Vec<f32>) -> Arc<SampleAudio> {
    Arc::new(SampleAudio::new(vec![channel], 48_000.0, Some(69), None))
}

fn reference() -> SampleReference {
    SampleReference { name: "sine.wav".into(), ..SampleReference::default() }
}

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

/// A patch of one sampler into the output, and the sampler.
fn patch_of(sampler: Sampler) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let module = patch.add(sampler);
    let output = patch.output();
    patch.connect(module.port(Sampler::AUDIO), output.port(0)).unwrap();
    (patch, module)
}

fn set(patch: &mut Document, module: ModuleId, name: &str, change: SettingChange) {
    let changed = patch.module(module).unwrap().with_setting(name, &change).unwrap();
    patch.replace(module, changed).unwrap();
}

fn heard(patch: &Document, played: &[Event], samples: usize) -> Vec<f32> {
    render(patch, CONFIG, &[samples], played).left
}

/// The frequency of a sine, by its rising crossings of nothing, in hertz.
fn frequency(samples: &[f32]) -> f64 {
    let crossings: Vec<f64> = samples
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| pair[0] < 0.0 && pair[1] >= 0.0)
        .map(|(at, pair)| at as f64 + f64::from(pair[0] / (pair[0] - pair[1])))
        .collect();
    (crossings.len() - 1) as f64 / (crossings[crossings.len() - 1] - crossings[0]) * 48_000.0
}

#[test]
fn at_its_root_key_it_plays_the_sample_as_it_is() {
    let source = sine(1000.0, 24_000);
    let (patch, _) = patch_of(Sampler::playing(audio(source.clone()), reference()));
    let level = heard(&patch, &[pressed(0, 69)], 20_000);
    for at in 100..19_000 {
        assert!((level[at] - source[at]).abs() < 2e-3, "{} at {at}", level[at]);
    }
}

#[test]
fn a_key_an_octave_up_plays_it_twice_as_fast() {
    let (patch, _) = patch_of(Sampler::playing(audio(sine(1000.0, 48_000)), reference()));
    let level = heard(&patch, &[pressed(0, 81)], 20_000);
    let hz = frequency(&level[200..19_000]);
    assert!((hz / 2000.0 - 1.0).abs() < 1e-4, "{hz}");
}

#[test]
fn without_key_tracking_every_key_plays_it_as_it_is() {
    let (mut patch, module) = patch_of(Sampler::playing(audio(sine(1000.0, 48_000)), reference()));
    set(&mut patch, module, "key tracking", SettingChange::Number(0.0));
    let level = heard(&patch, &[pressed(0, 40)], 20_000);
    let hz = frequency(&level[200..19_000]);
    assert!((hz / 1000.0 - 1.0).abs() < 1e-4, "{hz}");
}

#[test]
fn a_one_shot_is_silent_once_it_runs_out_though_the_key_is_held() {
    let (patch, _) = patch_of(Sampler::playing(audio(sine(1000.0, 4800)), reference()));
    let level = heard(&patch, &[pressed(0, 69)], 9600);
    assert!(level[4000].abs() > 0.0);
    assert!(level[4900..].iter().all(|&l| l == 0.0));
}

#[test]
fn a_loop_plays_on_past_its_end() {
    let (mut patch, module) = patch_of(Sampler::playing(audio(sine(1000.0, 4800)), reference()));
    set(&mut patch, module, "mode", SettingChange::Choice(1));
    patch.set_rest(module.port(Sampler::LOOP_START), 0.05).unwrap();
    patch.set_rest(module.port(Sampler::LOOP_END), 0.1).unwrap();
    let level = heard(&patch, &[pressed(0, 69)], 48_000);
    let hz = frequency(&level[10_000..47_000]);
    assert!((hz / 1000.0 - 1.0).abs() < 1e-3, "{hz}");
}

#[test]
fn an_end_point_moved_as_it_plays_ends_it_there() {
    let (mut patch, module) = patch_of(Sampler::playing(audio(sine(1000.0, 48_000)), reference()));
    patch.set_rest(module.port(Sampler::END), 0.5).unwrap();
    let played =
        [pressed(0, 69), Event { at: 1000, played: Played::Rest { input: module.port(Sampler::END), value: 0.05 } }];
    let level = heard(&patch, &played, 10_000);
    assert!(level[2000].abs() > 0.0);
    let last = level.iter().rposition(|&l| l != 0.0);
    assert!(last <= Some(2400), "{last:?}");
}

#[test]
fn a_loop_moved_as_it_plays_plays_its_new_length() {
    // A loop of 48 frames is 1 kHz; moved to 96, whatever the sample, it is 500 Hz.
    let (mut patch, module) = patch_of(Sampler::playing(audio(sine(700.0, 48_000)), reference()));
    set(&mut patch, module, "mode", SettingChange::Choice(1));
    patch.set_rest(module.port(Sampler::LOOP_START), 0.1).unwrap();
    patch.set_rest(module.port(Sampler::LOOP_END), 0.101).unwrap();
    let played = [
        pressed(0, 69),
        Event { at: 10_000, played: Played::Rest { input: module.port(Sampler::LOOP_END), value: 0.102 } },
    ];
    let level = heard(&patch, &played, 20_000);
    let period = |range: std::ops::Range<usize>| {
        let s = &level[range];
        (1..200).min_by(|&a, &b| {
            let d = |lag: usize| s.iter().zip(&s[lag..]).map(|(x, y)| (x - y).abs()).sum::<f32>();
            d(a).total_cmp(&d(b))
        })
    };
    assert_eq!(period(6000..9000), Some(48));
    assert_eq!(period(14_000..17_000), Some(96));
}

#[test]
fn a_newly_chosen_sample_sets_the_points_and_one_found_again_keeps_them() {
    let (mut patch, module) = patch_of(Sampler::playing(audio(sine(1000.0, 4800)), reference()));
    patch.set_rest(module.port(Sampler::START), 0.03).unwrap();
    patch.set_rest(module.port(Sampler::END), 0.07).unwrap();
    let supply = |patch: &mut Document, fresh: bool| {
        use base64::Engine as _;
        let data = base64::engine::general_purpose::STANDARD
            .encode(sine(500.0, 96_000).iter().flat_map(|s| s.to_le_bytes()).collect::<Vec<u8>>());
        calmsynth_editing::edit(
            patch,
            calmsynth_protocol::Command::SupplySample {
                module: module.number(),
                name: "other.wav".into(),
                absolute: None,
                relative: None,
                fresh,
                rate: 48_000.0,
                channels: 1,
                data,
                root: None,
                looped: Some((24_000, 48_000)),
            },
        )
        .unwrap();
    };
    supply(&mut patch, false);
    assert_eq!(patch.rest(module.port(Sampler::START)), Some(0.03));
    assert_eq!(patch.rest(module.port(Sampler::END)), Some(0.07));
    supply(&mut patch, true);
    assert_eq!(patch.rest(module.port(Sampler::START)), Some(0.0));
    assert_eq!(patch.rest(module.port(Sampler::END)), Some(2.0));
    assert_eq!(patch.rest(module.port(Sampler::LOOP_START)), Some(0.5));
    assert_eq!(patch.rest(module.port(Sampler::LOOP_END)), Some(1.0));
}

#[test]
fn a_patch_saved_with_the_points_as_settings_plays_as_it_did() {
    let source = sine(1000.0, 48_000);
    let (mut patch, module) = patch_of(Sampler::playing(audio(source.clone()), reference()));
    set(&mut patch, module, "embedded", SettingChange::Switch(true));
    patch.set_rest(module.port(Sampler::START), 0.25).unwrap();
    patch.set_rest(module.port(Sampler::END), 0.5).unwrap();
    // As it was saved before: the points settings, and the start an offset from the start point.
    let mut old: serde_json::Value =
        serde_json::from_str(&calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&patch, None))).unwrap();
    let saved = old["modules"].as_array_mut().unwrap().iter_mut().find(|m| m["kind"] == "sampler").unwrap();
    for name in ["start point", "end point", "loop start", "loop end", "crossfade"] {
        let value = saved["rests"].as_object_mut().unwrap().remove(name).unwrap();
        saved["settings"][name] = value;
    }
    saved["settings"]["start point"] = serde_json::json!(0.2);
    saved["rests"]["start offset"] = serde_json::json!(0.05);
    let loaded = calmsynth_patchfile::load_finding(
        &calmsynth_patchfile::from_text(&old.to_string()).unwrap(),
        calmsynth_patchfile::blank,
        &|_| None,
    )
    .unwrap();
    let played = [pressed(0, 69)];
    assert_eq!(heard(&patch, &played, 30_000), heard(&loaded, &played, 30_000));
}

#[test]
fn the_remaining_output_tells_the_seconds_left_at_its_speed() {
    let mut patch = Document::new();
    let module = patch.add(Sampler::playing(audio(sine(1000.0, 48_000)), reference()));
    let output = patch.output();
    patch.connect(module.port(Sampler::REMAINING), output.port(0)).unwrap();
    // An octave up, the second of sample lasts half a second.
    let left = heard(&patch, &[pressed(0, 81)], 24_100);
    assert!((left[0] - (0.5 - 1.0 / 48_000.0)).abs() < 1e-4, "{}", left[0]);
    assert!((left[12_000] - 0.25).abs() < 1e-3, "{}", left[12_000]);
    assert_eq!(left[24_050], 0.0);
}

#[test]
fn a_note_begins_at_its_start_point() {
    let source = sine(1000.0, 48_000);
    let (mut patch, module) = patch_of(Sampler::playing(audio(source.clone()), reference()));
    patch.set_rest(module.port(Sampler::START), 0.25).unwrap();
    let level = heard(&patch, &[pressed(0, 69)], 1000);
    for at in 0..900 {
        assert!((level[at] - source[12_000 + at]).abs() < 2e-3, "{} at {at}", level[at]);
    }
}

#[test]
fn the_samples_are_the_same_whatever_the_blocks() {
    let (mut patch, module) = patch_of(Sampler::playing(audio(sine(700.0, 30_000)), reference()));
    set(&mut patch, module, "mode", SettingChange::Choice(1));
    patch.set_rest(module.port(Sampler::LOOP_START), 0.1).unwrap();
    patch.set_rest(module.port(Sampler::LOOP_END), 0.3).unwrap();
    patch.set_rest(module.port(Sampler::CROSSFADE), 0.02).unwrap();
    let moved = |at, input, value| Event { at, played: Played::Rest { input: module.port(input), value } };
    let played = [
        pressed(0, 64),
        moved(2000, Sampler::LOOP_END, 0.21),
        pressed(3001, 71),
        moved(5555, Sampler::LOOP_START, 0.15),
        moved(9000, Sampler::CROSSFADE, 0.04),
    ];
    let whole = render(&patch, CONFIG, &[20_000], &played).left;
    let cut = render(&patch, CONFIG, &[1, 7, 31, 32, 100, 19_829], &played).left;
    assert_eq!(whole, cut);
}

#[test]
fn two_copies_undetuned_are_one_copy_to_the_bit() {
    let (one, _) = patch_of(Sampler::playing(audio(sine(700.0, 20_000)), reference()));
    let (mut two, module) = patch_of(Sampler::playing(audio(sine(700.0, 20_000)), reference()));
    set(&mut two, module, "unison", SettingChange::Whole(2));
    two.set_rest(module.port(Sampler::DETUNE), 0.0).unwrap();
    let played = [pressed(0, 69)];
    let (a, b) = (render(&one, CONFIG, &[10_000], &played), render(&two, CONFIG, &[10_000], &played));
    assert_eq!((a.left, a.right), (b.left, b.right));
}

#[test]
fn two_copies_an_octave_apart_are_an_octave_below_and_above_on_their_sides() {
    let (mut patch, module) = patch_of(Sampler::playing(audio(sine(1000.0, 48_000)), reference()));
    set(&mut patch, module, "unison", SettingChange::Whole(2));
    patch.set_rest(module.port(Sampler::DETUNE), 12.0).unwrap();
    let heard = render(&patch, CONFIG, &[20_000], &[pressed(0, 69)]);
    let (left, right) = (frequency(&heard.left[200..19_000]), frequency(&heard.right[200..19_000]));
    assert!((left / 500.0 - 1.0).abs() < 1e-4, "{left}");
    assert!((right / 2000.0 - 1.0).abs() < 1e-4, "{right}");
}

/// The level of the component at `frequency` in so many samples at 48 kHz.
fn level_at(samples: &[f32], frequency: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (n, &sample) in samples.iter().enumerate() {
        let angle = 2.0 * core::f64::consts::PI * frequency * n as f64 / 48_000.0;
        re += f64::from(sample) * libm::cos(angle);
        im += f64::from(sample) * libm::sin(angle);
    }
    2.0 * libm::sqrt(re * re + im * im) / samples.len() as f64
}

#[test]
fn spaced_copies_sound_at_their_places() {
    // Four copies of a 1 kHz sine, the detune of 12 semitones not curved: the first pair 4
    // semitones out at a third of the field, its left flat, and the second an octave out at the
    // whole of it, its left sharp (Rory, 5 October 2026).
    let (mut patch, module) = patch_of(Sampler::playing(audio(sine(1000.0, 192_000)), reference()));
    set(&mut patch, module, "unison", SettingChange::Whole(4));
    set(&mut patch, module, "detune curve", SettingChange::Number(0.0));
    set(&mut patch, module, "spread mode", SettingChange::Choice(1));
    patch.set_rest(module.port(Sampler::DETUNE), 12.0).unwrap();
    let heard = render(&patch, CONFIG, &[24_000], &[pressed(0, 69)]);
    let blend = 0.8f64;
    let (middle, rest) = (1.0 - 0.6 * blend, 0.6 * (1.0 - (1.0 - blend) * (1.0 - blend)));
    let gain = 1.0 / (middle * middle + rest * rest).sqrt();
    let (middle, rest) = (gain * middle, gain * rest);
    let panned = |width: f64| {
        let angle = core::f64::consts::PI * (1.0 + width) / 4.0;
        (libm::sin(angle), libm::cos(angle))
    };
    let (inner, outer) = (panned(1.0 / 3.0), panned(1.0));
    let semitones = |s: f64| 1000.0 * 2f64.powf(s / 12.0);
    let expected = [
        (semitones(-4.0), middle * inner.0, middle * inner.1),
        (semitones(4.0), middle * inner.1, middle * inner.0),
        (semitones(12.0), rest * outer.0, rest * outer.1),
        (semitones(-12.0), rest * outer.1, rest * outer.0),
    ];
    for (frequency, on_left, on_right) in expected {
        let (l, r) = (level_at(&heard.left, frequency), level_at(&heard.right, frequency));
        assert!(
            (l - on_left).abs() < 0.02 && (r - on_right).abs() < 0.02,
            "{frequency} Hz: {l} and {r}, not {on_left} and {on_right}"
        );
    }
}

#[test]
fn spaced_with_no_spread_is_sides_with_none() {
    let with = |mode| {
        let (mut patch, module) = patch_of(Sampler::playing(audio(sine(700.0, 30_000)), reference()));
        set(&mut patch, module, "unison", SettingChange::Whole(7));
        set(&mut patch, module, "spread mode", SettingChange::Choice(mode));
        patch.set_rest(module.port(Sampler::SPREAD), 0.0).unwrap();
        render(&patch, CONFIG, &[10_000], &[pressed(0, 64)])
    };
    let (sides, spaced) = (with(0), with(1));
    assert!(sides.left.iter().any(|sample| sample.abs() > 0.1));
    for (a, b) in sides.left.iter().chain(&sides.right).zip(spaced.left.iter().chain(&spaced.right)) {
        assert!((a - b).abs() < 1e-5, "{a} and {b}");
    }
}

#[test]
fn unison_is_the_same_whatever_the_blocks() {
    for mode in [0, 1] {
        unison_in_mode_is_the_same_whatever_the_blocks(mode);
    }
}

fn unison_in_mode_is_the_same_whatever_the_blocks(spread_mode: usize) {
    let (mut patch, module) = patch_of(Sampler::playing(audio(sine(700.0, 30_000)), reference()));
    set(&mut patch, module, "unison", SettingChange::Whole(5));
    set(&mut patch, module, "spread mode", SettingChange::Choice(spread_mode));
    patch.set_rest(module.port(Sampler::SPREAD), 0.6).unwrap();
    let played = [
        pressed(0, 64),
        Event { at: 1234, played: Played::Rest { input: module.port(Sampler::DETUNE), value: 0.7 } },
        pressed(3001, 71),
    ];
    let whole = render(&patch, CONFIG, &[20_000], &played);
    let cut = render(&patch, CONFIG, &[1, 7, 31, 32, 100, 19_829], &played);
    assert_eq!((whole.left, whole.right), (cut.left, cut.right));
}

#[test]
fn a_random_start_moves_each_copy_on_and_is_the_same_whatever_the_blocks() {
    let source = sine(700.0, 30_000);
    let (still, _) = patch_of(Sampler::playing(audio(source.clone()), reference()));
    let (mut patch, module) = patch_of(Sampler::playing(audio(source.clone()), reference()));
    set(&mut patch, module, "unison", SettingChange::Whole(3));
    set(&mut patch, module, "random start", SettingChange::Number(0.01));
    let played = [pressed(0, 69), pressed(2500, 69)];
    let whole = render(&patch, CONFIG, &[8000], &played);
    let cut = render(&patch, CONFIG, &[1, 7, 31, 32, 100, 7829], &played);
    assert_eq!((&whole.left, &whole.right), (&cut.left, &cut.right));
    // Each copy starts within 480 frames later, so the sound differs from starting in step.
    let at_start = render(&still, CONFIG, &[8000], &played);
    assert_ne!(whole.left, at_start.left);
    assert_ne!(whole.left, whole.right);
    // With no random start, one copy is the sample from its start.
    let (mut one, module) = patch_of(Sampler::playing(audio(source.clone()), reference()));
    set(&mut one, module, "random start", SettingChange::Number(0.0));
    assert_eq!(render(&one, CONFIG, &[8000], &played).left, at_start.left);
}

#[test]
fn a_sampler_with_no_sample_is_silent() {
    let (patch, _) = patch_of(Sampler::empty());
    let level = heard(&patch, &[pressed(0, 69)], 1000);
    assert!(level.iter().all(|&l| l == 0.0));
}

fn sample_setting(patch: &Document, module: ModuleId) -> SettingValue {
    patch.module(module).unwrap().settings().into_iter().find(|s| s.name == "sample").unwrap().value
}

#[test]
fn an_embedded_sample_is_saved_and_loaded_whole() {
    let source = sine(1000.0, 24_000);
    let (mut patch, module) = patch_of(Sampler::playing(audio(source), reference()));
    set(&mut patch, module, "embedded", SettingChange::Switch(true));
    patch.set_rest(module.port(Sampler::START), 0.1).unwrap();
    let text = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&patch, None));
    let loaded = calmsynth_patchfile::load_finding(
        &calmsynth_patchfile::from_text(&text).unwrap(),
        calmsynth_patchfile::blank,
        &|_| None,
    )
    .unwrap();
    let played = [pressed(0, 69)];
    assert_eq!(heard(&patch, &played, 5000), heard(&loaded, &played, 5000));
}

#[test]
fn a_sample_not_embedded_is_found_at_its_path_or_left_missing() {
    let source = sine(1000.0, 24_000);
    let (patch, module) = patch_of(Sampler::playing(
        audio(source.clone()),
        SampleReference {
            name: "sine.wav".into(),
            absolute: Some("C:\\nowhere\\sine.wav".into()),
            relative: Some("drums\\sine.wav".into()),
            hash: None,
        },
    ));
    let saved = calmsynth_patchfile::save(&patch, None);
    assert!(saved.samples[0].audio.is_none());
    // Found by whatever looks for it.
    let found = calmsynth_patchfile::load_finding(&saved, calmsynth_patchfile::blank, &|r| {
        assert_eq!(r.relative.as_deref(), Some("drums\\sine.wav"));
        Some(audio(source.clone()))
    })
    .unwrap();
    let played = [pressed(0, 69)];
    assert_eq!(heard(&patch, &played, 5000), heard(&found, &played, 5000));
    // Found nowhere: silent, and missing, with its paths kept for the controller.
    let lost = calmsynth_patchfile::load_finding(&saved, calmsynth_patchfile::blank, &|_| None).unwrap();
    assert!(heard(&lost, &played, 5000).iter().all(|&l| l == 0.0));
    let (lost_module, _) = lost.modules().find(|(_, s)| s.name() == "sampler").unwrap();
    assert_eq!(
        sample_setting(&lost, lost_module),
        SettingValue::Sample {
            name: "sine.wav".into(),
            missing: true,
            changed: false,
            absolute: Some("C:\\nowhere\\sine.wav".into()),
            relative: Some("drums\\sine.wav".into()),
        }
    );
    let _ = module;
}

fn changed(patch: &Document, module: ModuleId) -> bool {
    matches!(sample_setting(patch, module), SettingValue::Sample { changed: true, .. })
}

#[test]
fn a_sample_found_again_but_different_is_marked_changed() {
    let (patch, _) = patch_of(Sampler::playing(audio(sine(1000.0, 4800)), reference()));
    let saved = calmsynth_patchfile::save(&patch, None);
    let same =
        calmsynth_patchfile::load_finding(&saved, calmsynth_patchfile::blank, &|_| Some(audio(sine(1000.0, 4800))))
            .unwrap();
    let (id, _) = same.modules().find(|(_, s)| s.name() == "sampler").unwrap();
    assert!(!changed(&same, id));
    let other =
        calmsynth_patchfile::load_finding(&saved, calmsynth_patchfile::blank, &|_| Some(audio(sine(900.0, 4800))))
            .unwrap();
    let (id, _) = other.modules().find(|(_, s)| s.name() == "sampler").unwrap();
    assert!(changed(&other, id));
    // Saved again, the patch is made with what it found, and is not changed when loaded.
    let resaved = calmsynth_patchfile::save(&other, None);
    let again =
        calmsynth_patchfile::load_finding(&resaved, calmsynth_patchfile::blank, &|_| Some(audio(sine(900.0, 4800))))
            .unwrap();
    let (id, _) = again.modules().find(|(_, s)| s.name() == "sampler").unwrap();
    assert!(!changed(&again, id));
}

#[test]
fn a_missing_sample_supplied_by_the_controller_keeps_its_settings() {
    let source = sine(1000.0, 24_000);
    let (mut patch, module) = patch_of(Sampler::playing(audio(source.clone()), reference()));
    patch.set_rest(module.port(Sampler::START), 0.1).unwrap();
    let saved = calmsynth_patchfile::save(&patch, None);
    let mut lost = calmsynth_patchfile::load_finding(&saved, calmsynth_patchfile::blank, &|_| None).unwrap();
    let (id, _) = lost.modules().find(|(_, s)| s.name() == "sampler").unwrap();
    use base64::Engine as _;
    let data = base64::engine::general_purpose::STANDARD
        .encode(source.iter().flat_map(|s| s.to_le_bytes()).collect::<Vec<u8>>());
    calmsynth_editing::edit(
        &mut lost,
        calmsynth_protocol::Command::SupplySample {
            module: id.number(),
            name: "sine.wav".into(),
            absolute: None,
            relative: None,
            fresh: false,
            rate: 48_000.0,
            channels: 1,
            data,
            root: None,
            looped: None,
        },
    )
    .unwrap();
    let played = [pressed(0, 69)];
    assert_eq!(heard(&patch, &played, 5000), heard(&lost, &played, 5000));
}

#[test]
fn a_sample_in_the_users_folder_is_saved_from_a_tilde_and_loaded_from_the_folder() {
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap();
    let within = format!("{home}/samples/sine.wav");
    let (patch, module) = patch_of(Sampler::playing(
        audio(sine(1000.0, 4800)),
        SampleReference { name: "sine.wav".into(), absolute: Some(within.clone()), relative: None, hash: None },
    ));
    let saved = calmsynth_patchfile::save(&patch, None);
    assert_eq!(saved.samples[0].absolute.as_deref(), Some("~/samples/sine.wav"));
    let loaded = calmsynth_patchfile::load_finding(&saved, calmsynth_patchfile::blank, &|r| {
        assert_eq!(r.absolute.as_deref(), Some(within.as_str()));
        None
    })
    .unwrap();
    assert!(matches!(
        sample_setting(&loaded, module),
        SettingValue::Sample { absolute: Some(path), .. } if path == within
    ));
}

#[test]
fn a_sample_supplied_while_one_plays_is_read_on_from_where_the_note_was() {
    // A note held on a second of one sine; a quarter of the way through the render the sampler
    // is given three seconds of another, with no new plan. The note is not cut and does not
    // start again: from there on it is the bits of a patch that had the other sample all along.
    use base64::Engine as _;
    use calmsynth_engine::{Engine, Planner};
    let other = sine(500.0, 144_000);
    let (mut patch, module) = patch_of(Sampler::playing(audio(sine(1000.0, 48_000)), reference()));
    let played = [pressed(0, 69)];
    let first = heard(&patch, &played, 2400);
    let whole = heard(&patch_of(Sampler::playing(audio(other.clone()), reference())).0, &played, 12_000);

    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    engine.install(planner.plan(&patch));
    let (mut left, mut right) = (vec![0.0; 12_000], vec![0.0; 12_000]);
    engine.process(&played, &mut left[..2400], &mut right[..2400]);

    let supply = |fresh: bool| calmsynth_protocol::Command::SupplySample {
        module: module.number(),
        name: "other.wav".into(),
        absolute: None,
        relative: None,
        fresh,
        rate: 48_000.0,
        channels: 1,
        data: base64::engine::general_purpose::STANDARD
            .encode(other.iter().flat_map(|s| s.to_le_bytes()).collect::<Vec<u8>>()),
        root: None,
        looped: None,
    };
    // A sample newly chosen is a setting changed, as it was: its points start again.
    assert!(calmsynth_editing::supply_while_playing(&mut patch, &supply(true)).is_none());
    let generation = patch.generation(module);
    let prepared = calmsynth_editing::supply_while_playing(&mut patch, &supply(false)).unwrap().unwrap();
    assert_eq!(patch.generation(module), generation, "the module is not built anew");
    // Every reference to the sample before comes back, to be dropped off the audio thread.
    let mut was = Vec::new();
    assert!(engine.set_sample(module, &prepared, &mut |before| was.push(before)));
    assert!(!was.is_empty());
    engine.process(&[], &mut left[2400..9600], &mut right[2400..9600]);
    // A plan built after has the sample from the document, and carries the module as it plays.
    engine.install(planner.plan(&patch));
    engine.process(&[], &mut left[9600..], &mut right[9600..]);

    assert_eq!(&left[..2400], &first[..]);
    let furthest = left[2400..].iter().zip(&whole[2400..]).fold(0.0f32, |most, (a, b)| most.max((a - b).abs()));
    assert!(furthest < 1e-6, "{furthest}");
    // A module that plays no sample is told nothing, and one the patch has not is said so.
    assert!(!engine.set_sample(ModuleId::from_number(9999), &prepared, &mut |_| {}));
}
