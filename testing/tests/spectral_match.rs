//! The spectral match (engine/src/modules/effects/spectral_match.rs): the sound as it came at no
//! mix, as late as the host is told; white noise brought to a darker reference's tilt, in both
//! modes; a band of noise mixed in where it is set; the follower carrying the reference's level;
//! and the same in any blocks and split.

use calmsynth_engine::modules::{HostInputSignals, SpectralMatch};
use calmsynth_engine::{Document, EngineConfig, ModuleSpec, Serial};
use calmsynth_render::{render_split_with_input, render_with_input};
use calmsynth_testing::{Threads, assert_same_bits};

const RATE: f64 = 48_000.0;
const CONFIG: EngineConfig = EngineConfig::at(RATE);
const LENGTH: usize = 48_000;

fn noise(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    (*seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5
}

fn white(seed: u32) -> Vec<f32> {
    let mut seed = seed;
    (0..LENGTH).map(|_| noise(&mut seed)).collect()
}

/// White noise through a one-pole low pass at 500 Hz.
fn dark(seed: u32) -> Vec<f32> {
    let mut seed = seed;
    let pole = (-std::f32::consts::TAU * 500.0 / RATE as f32).exp();
    let mut low = 0.0;
    (0..LENGTH)
        .map(|_| {
            low = pole * low + (1.0 - pole) * noise(&mut seed);
            4.0 * low
        })
        .collect()
}

/// A match of b, sent on the main input, to a, sent on sidechain 1, into the output; with the
/// rests given.
fn matching(spec: SpectralMatch, rests: &[(usize, f32)]) -> Document {
    let mut patch = Document::new();
    let b = patch.add(HostInputSignals::default());
    let a = patch.add(HostInputSignals { port: 1, ..HostInputSignals::default() });
    let matched = patch.add(spec);
    let output = patch.output();
    patch.connect(b.port(0), matched.port(SpectralMatch::AUDIO)).unwrap();
    patch.connect(a.port(0), matched.port(SpectralMatch::REFERENCE)).unwrap();
    patch.connect(matched.port(0), output.port(0)).unwrap();
    for &(port, rest) in rests {
        patch.set_rest(matched.port(port), rest).unwrap();
    }
    patch
}

fn heard(patch: &Document, b: &[f32], a: &[f32]) -> Vec<f32> {
    render_with_input(patch, CONFIG, &[LENGTH], &[], &[b.to_vec(), b.to_vec(), a.to_vec(), a.to_vec()]).left
}

/// The mean power of the bins of `sound`'s last 4096 samples between two frequencies, in dB.
fn band(sound: &[f32], from: f64, to: f64) -> f64 {
    let tail = &sound[sound.len() - 4096..];
    let (k0, k1) = ((from / RATE * 4096.0) as usize, (to / RATE * 4096.0) as usize);
    let mut power = 0.0;
    for k in k0..=k1 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (j, &x) in tail.iter().enumerate() {
            let angle = std::f64::consts::TAU * (k * j) as f64 / 4096.0;
            re += f64::from(x) * angle.cos();
            im -= f64::from(x) * angle.sin();
        }
        power += re * re + im * im;
    }
    10.0 * (power / (k1 + 1 - k0) as f64).max(1e-30).log10()
}

#[test]
fn at_no_mix_the_sound_comes_out_as_it_went_in_as_late_as_the_host_is_told() {
    let spec = SpectralMatch::default();
    let latency = spec.latency(&CONFIG);
    assert_eq!(latency, 2047);
    let b = white(1);
    let out = heard(&matching(spec, &[(SpectralMatch::MIX, 0.0)]), &b, &dark(2));
    assert_same_bits(&out[latency..], &b[..LENGTH - latency]);
}

#[test]
fn white_noise_takes_on_a_darker_reference_s_tilt_in_both_modes() {
    let tilt = |s: &[f32]| band(s, 200.0, 400.0) - band(s, 6000.0, 8000.0);
    let a = dark(2);
    let wanted = tilt(&a[..LENGTH - 2047]);
    assert!(wanted > 20.0, "{wanted}");
    for cepstral in [false, true] {
        let out = heard(&matching(SpectralMatch { cepstral, ..SpectralMatch::default() }, &[]), &white(1), &a);
        let got = tilt(&out);
        assert!((got - wanted).abs() < 3.0, "cepstral {cepstral}: {got} for {wanted}");
    }
}

#[test]
fn a_band_of_noise_is_mixed_in_where_it_is_set() {
    // At no amount, the match is the sound as it came, here silence, and the noise band.
    let [frequency, width, gain] = SpectralMatch::noise(1);
    let rests = [(SpectralMatch::AMOUNT, 0.0), (frequency, 6000.0), (width, 0.5), (gain, -6.0)];
    let out = heard(&matching(SpectralMatch::default(), &rests), &vec![0.0; LENGTH], &white(3));
    let (inside, below) = (band(&out, 5500.0, 6500.0), band(&out, 1000.0, 2000.0));
    assert!(inside - below > 20.0, "{inside} against {below}");
    // Unless set, silent.
    let quiet =
        heard(&matching(SpectralMatch::default(), &[(SpectralMatch::AMOUNT, 0.0)]), &vec![0.0; LENGTH], &white(3));
    assert!(quiet.iter().all(|s| s.abs() < 1e-6));
}

#[test]
fn following_the_level_of_the_reference_is_heard_on_the_sound() {
    // a sounds for the first half and is silent for the second; b is steady.
    let mut a = white(5);
    a[LENGTH / 2..].fill(0.0);
    let b = white(6);
    let rms = |s: &[f32]| 10.0 * (s.iter().map(|x| f64::from(x * x)).sum::<f64>() / s.len() as f64).log10();
    let late = 2047;
    let window = |s: &[f32], from: usize| s[from + late..from + late + 4800].to_vec();
    let followed = SpectralMatch { follow: true, ..SpectralMatch::default() };
    let out = heard(&matching(followed, &[(SpectralMatch::AMOUNT, 0.0), (SpectralMatch::RELEASE, 0.01)]), &b, &a);
    let (loud, quiet) = (rms(&window(&out, 12_000)), rms(&window(&out, 36_000)));
    assert!(loud - quiet > 40.0, "{loud} against {quiet}");
    // Without follow, at no amount, the sound is as steady as it came.
    let out = heard(&matching(SpectralMatch::default(), &[(SpectralMatch::AMOUNT, 0.0)]), &b, &a);
    let (loud, quiet) = (rms(&window(&out, 12_000)), rms(&window(&out, 36_000)));
    assert!((loud - quiet).abs() < 1.0, "{loud} against {quiet}");
}

#[test]
fn it_is_the_same_in_any_blocks_and_split() {
    let spec = SpectralMatch { cepstral: true, follow: true };
    let [frequency, _, gain] = SpectralMatch::noise(0);
    let patch = matching(spec, &[(frequency, 4000.0), (gain, -20.0)]);
    let input = [white(1), white(1), dark(2), dark(2)];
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
