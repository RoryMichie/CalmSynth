//! The autotune (engine/src/modules/effects/autotune.rs): a flat note moved onto the scale, as late
//! as the host is told, its pitch and shift given out; a target given by the input followed; noise,
//! which has no pitch, passed as it came; and the same in any blocks and split.

use calmsynth_dsp::pitch_tracker::PitchTracker;
use calmsynth_engine::modules::{Autotune, HostInputSignals};
use calmsynth_engine::{Document, EngineConfig, ModuleSpec, Serial};
use calmsynth_render::{render_split_with_input, render_with_input};
use calmsynth_testing::{Threads, assert_same_bits};

const RATE: f64 = 48_000.0;
const CONFIG: EngineConfig = EngineConfig::at(RATE);
const LENGTH: usize = 48_000;

/// A sung vowel's harmonics at a steady frequency.
fn vowel(frequency: f64) -> Vec<f32> {
    (0..LENGTH)
        .map(|n| {
            let phase = frequency * n as f64 / RATE;
            [0.3, 0.5, 0.4, 0.2, 0.1]
                .iter()
                .enumerate()
                .map(|(k, a)| a * (std::f64::consts::TAU * phase * (k + 1) as f64).sin())
                .sum::<f64>() as f32
        })
        .collect()
}

fn tuning(spec: Autotune, port: usize, rests: &[(usize, f32)]) -> Document {
    let mut patch = Document::new();
    let host = patch.add(HostInputSignals::default());
    let tune = patch.add(spec);
    let output = patch.output();
    patch.connect(host.port(0), tune.port(Autotune::AUDIO)).unwrap();
    patch.connect(tune.port(port), output.port(0)).unwrap();
    for &(input, rest) in rests {
        patch.set_rest(tune.port(input), rest).unwrap();
    }
    patch
}

fn heard(patch: &Document, sound: &[f32]) -> Vec<f32> {
    render_with_input(patch, CONFIG, &[sound.len()], &[], &[sound.to_vec(), sound.to_vec()]).left
}

/// The pitch of the second half of `sound`, in hertz.
fn pitch_of(sound: &[f32]) -> f64 {
    let mut tracker = PitchTracker::new(RATE, 60.0, 1000.0);
    for &x in &sound[sound.len() / 2..] {
        tracker.push(x);
    }
    tracker.estimate().frequency
}

fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

#[test]
fn a_flat_note_is_moved_onto_the_scale_and_its_pitch_and_shift_are_given_out() {
    // 40 cents flat of the A at 220, in A minor.
    let spec = Autotune { key: 9, scale: 2, ..Autotune::default() };
    assert_eq!(spec.latency(&CONFIG), 2 * 686 + 2);
    let sound = vowel(220.0 * 2f64.powf(-0.4 / 12.0));
    let out = heard(&tuning(spec, 0, &[]), &sound);
    assert!(cents(pitch_of(&out), 220.0).abs() < 5.0, "{}", pitch_of(&out));
    let pitch = heard(&tuning(spec, Autotune::PITCH, &[]), &sound);
    assert!((pitch[LENGTH - 1] - (-12.4)).abs() < 0.05, "{}", pitch[LENGTH - 1]);
    let shift = heard(&tuning(spec, Autotune::SHIFT, &[]), &sound);
    assert!((shift[LENGTH - 1] - 0.4).abs() < 0.05, "{}", shift[LENGTH - 1]);
}

#[test]
fn a_target_given_by_the_input_is_followed() {
    let spec = Autotune { from_input: true, ..Autotune::default() };
    // The C above the A at 220.
    let out = heard(&tuning(spec, 0, &[(Autotune::TARGET, -9.0)]), &vowel(220.0));
    assert!(cents(pitch_of(&out), 261.63).abs() < 5.0, "{}", pitch_of(&out));
}

#[test]
fn noise_has_no_pitch_and_passes_as_it_came() {
    let spec = Autotune::default();
    let latency = spec.latency(&CONFIG);
    let mut seed = 9u32;
    let noise: Vec<f32> = (0..LENGTH)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5
        })
        .collect();
    let out = heard(&tuning(spec, 0, &[]), &noise);
    for t in latency + 1000..LENGTH {
        assert!((out[t] - noise[t - latency]).abs() < 1e-5, "at {t}");
    }
}

#[test]
fn it_is_the_same_in_any_blocks_and_split() {
    let patch = tuning(Autotune { key: 2, scale: 1, ..Autotune::default() }, 0, &[(Autotune::TRANSPOSE, 3.0)]);
    let sound = vowel(200.0);
    let input = [sound.clone(), sound];
    let whole = render_with_input(&patch, CONFIG, &[LENGTH], &[], &input).both();
    let cut = render_with_input(&patch, CONFIG, &[1, 31, 32, 33, 1000, 1601, LENGTH - 2698], &[], &input).both();
    assert_same_bits(&whole, &cut);
    for tasks in [2, 5] {
        assert_same_bits(
            &render_split_with_input(&patch, CONFIG, &[LENGTH], &[], &input, tasks, &Threads).both(),
            &whole,
        );
        assert_same_bits(
            &render_split_with_input(&patch, CONFIG, &[LENGTH], &[], &input, tasks, &Serial).both(),
            &whole,
        );
    }
}
