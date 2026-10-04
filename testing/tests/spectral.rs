//! The spectral compressor: with nothing compressed it is the sound, late by what it says; it
//! turns a loud sound down and a quiet one up; a sidechain's spectrum is matched; and it is the
//! same whatever the host's blocks.

use calmsynth_engine::modules::{
    Gain, Noise, NoiseColour, Oscillator, Shape, SpectralCompressor, SpectralMode,
};
use calmsynth_engine::settings::SettingChange;
use calmsynth_engine::{Document, EngineConfig, ModuleSpec, Voicing};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

/// A compressor with its ratios at 1, which compresses nothing, and its curve flat.
fn untouched() -> SpectralCompressor {
    let mut compressor = SpectralCompressor::default();
    compressor.slope = 0.0;
    compressor.downward.ratio = 1.0;
    compressor.upward.ratio = 1.0;
    compressor
}

fn rms(samples: &[f32]) -> f64 {
    (samples.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
}

#[test]
fn compressing_nothing_it_is_the_sound_held_back_as_late_as_it_says() {
    for (window, overlap) in [(0, 0), (5, 2), (9, 3)] {
        // A saw, through it and turned upside down, and straight: they cancel.
        let mut patch = Document::new();
        let saw = patch.add(Oscillator::hertz(219.0).shaped(Shape::Saw));
        let effect = patch.add(untouched());
        let upside_down = patch.add(Gain { amplitude: -1.0 });
        let output = patch.output();
        patch.connect(saw.port(0), effect.port(SpectralCompressor::AUDIO)).unwrap();
        patch.connect(effect.port(0), upside_down.port(0)).unwrap();
        patch.connect(upside_down.port(0), output.port(0)).unwrap();
        patch.connect(saw.port(0), output.port(0)).unwrap();
        for (name, chosen) in [("window", window), ("overlap", overlap)] {
            let changed = patch.module(effect).unwrap().with_setting(name, &SettingChange::Choice(chosen)).unwrap();
            patch.replace(effect, changed).unwrap();
        }
        let spec = patch.module(effect).unwrap();
        let late = spec.latency(&CONFIG);
        let heard = render(&patch, CONFIG, &[late + 20_000], &[]);
        assert_eq!(heard.latency, late);
        let worst = heard.left[late..].iter().fold(0.0f32, |w, s| w.max(s.abs()));
        assert!(worst < 1e-4, "window {window}, overlap {overlap}: {worst}");
    }
}

#[test]
fn a_loud_sine_is_turned_down_and_a_quiet_one_up() {
    let level_through = |amplitude: f32, compressor: SpectralCompressor| {
        let mut patch = Document::new();
        let sine = patch.add(Oscillator::hertz(1000.0));
        let gain = patch.add(Gain { amplitude });
        let effect = patch.add(compressor);
        let output = patch.output();
        patch.connect(sine.port(0), gain.port(0)).unwrap();
        patch.connect(gain.port(0), effect.port(SpectralCompressor::AUDIO)).unwrap();
        patch.connect(effect.port(0), output.port(0)).unwrap();
        let heard = render(&patch, CONFIG, &[96_000], &[]);
        rms(&heard.left[48_000..]) / (f64::from(amplitude) / 2f64.sqrt())
    };
    // A full-scale sine reads 25 dB in its bin at a window of 2048; at a ratio of 10 down from
    // 0 dB, about 22 dB down.
    let mut down = untouched();
    down.downward.ratio = 10.0;
    down.downward.knee = 0.0;
    let turned = 20.0 * level_through(1.0, down).log10();
    assert!((-26.0..-16.0).contains(&turned), "{turned} dB");
    // At -60 dB it reads -35 dB; at an upward ratio of 4 from 0 dB, about 26 dB up.
    let mut up = untouched();
    up.upward.ratio = 4.0;
    up.upward.rolloff = 0.0;
    up.upward.knee = 0.0;
    let raised = 20.0 * level_through(0.001, up).log10();
    assert!((20.0..30.0).contains(&raised), "{raised} dB");
}

#[test]
fn matching_a_sidechain_brings_noise_to_its_spectrum() {
    let mut matching = untouched();
    matching.mode = SpectralMode::SidechainMatch;
    matching.downward.ratio = 20.0;
    matching.upward.ratio = 20.0;
    matching.upward.rolloff = 0.0;
    matching.attack = 0.05;
    matching.release = 0.05;
    let mut patch = Document::new();
    let noise = patch.add(Noise {
        colour: NoiseColour::White,
        stereo: false,
    });
    patch.set_voicing(noise, Voicing::Global).unwrap();
    let sine = patch.add(Oscillator::hertz(1000.0));
    let effect = patch.add(matching);
    let output = patch.output();
    patch.connect(noise.port(0), effect.port(SpectralCompressor::AUDIO)).unwrap();
    patch.connect(sine.port(0), effect.port(SpectralCompressor::SIDECHAIN)).unwrap();
    patch.connect(effect.port(0), output.port(0)).unwrap();
    let heard = render(&patch, CONFIG, &[96_000], &[]).left;
    // How much of the sound is near 1 kHz: what is left of it, 10 ms at a time, when the sine
    // and cosine at 1 kHz that fit it best are taken away.
    let near = |sound: &[f32]| {
        let (mut all, mut left) = (0.0f64, 0.0f64);
        for piece in sound.chunks_exact(480) {
            let w = std::f64::consts::TAU * 1000.0 / 48_000.0;
            let (mut s, mut c) = (0.0, 0.0);
            for (n, &x) in piece.iter().enumerate() {
                s += f64::from(x) * (w * n as f64).sin();
                c += f64::from(x) * (w * n as f64).cos();
            }
            let (s, c) = (2.0 * s / 480.0, 2.0 * c / 480.0);
            for (n, &x) in piece.iter().enumerate() {
                let fit = s * (w * n as f64).sin() + c * (w * n as f64).cos();
                all += f64::from(x).powi(2);
                left += (f64::from(x) - fit).powi(2);
            }
        }
        1.0 - left / all
    };
    let share = near(&heard[48_000..]);
    assert!(share > 0.8, "{share} of it near 1 kHz");
}

#[test]
fn it_is_the_same_whatever_the_blocks_in_every_mode() {
    for (mode, window) in [(0, 9), (1, 5), (2, 3)] {
        let mut patch = Document::new();
        let saw = patch.add(Oscillator::hertz(110.0).shaped(Shape::Saw));
        let sine = patch.add(Oscillator::hertz(3.0));
        let effect = patch.add(SpectralCompressor::default());
        let output = patch.output();
        for (name, chosen) in [("mode", mode), ("window", window)] {
            let changed = patch.module(effect).unwrap().with_setting(name, &SettingChange::Choice(chosen)).unwrap();
            patch.replace(effect, changed).unwrap();
        }
        patch.connect(saw.port(0), effect.port(SpectralCompressor::AUDIO)).unwrap();
        patch.connect(sine.port(0), effect.port(SpectralCompressor::SIDECHAIN)).unwrap();
        patch.connect(sine.port(0), effect.port(SpectralCompressor::THRESHOLD)).unwrap();
        patch.connect(effect.port(0), output.port(0)).unwrap();
        let whole = render(&patch, CONFIG, &[100_000], &[]);
        let cut = render(&patch, CONFIG, &[1, 7, 31, 32, 100, 1023, 1025, 97_781], &[]);
        assert_eq!(whole.left, cut.left, "mode {mode}");
        assert_eq!(whole.right, cut.right, "mode {mode}");
        assert!(rms(&whole.left[80_000..]) > 0.01, "mode {mode}");
    }
}

#[test]
fn a_slope_at_rest_follows_the_mode_and_one_moved_stays() {
    let made = SpectralCompressor::default();
    assert_eq!(made.slope, -3.0);
    let matching = made.with_setting("mode", &SettingChange::Choice(1)).unwrap();
    assert_eq!(matching.inputs()[SpectralCompressor::SLOPE].rest, 0.0);
    assert!(matching.inputs()[SpectralCompressor::SIDECHAIN].used);
    let mut moved = made;
    moved.slope = -4.5;
    let matching = moved.with_setting("mode", &SettingChange::Choice(1)).unwrap();
    assert_eq!(matching.inputs()[SpectralCompressor::SLOPE].rest, -4.5);
    assert!(!made.inputs()[SpectralCompressor::SIDECHAIN].used);
}

#[test]
fn a_mix_of_minus_one_takes_the_compressed_away_and_leaves_what_compressing_changed() {
    let level = |compressor: SpectralCompressor| {
        let mut patch = Document::new();
        let saw = patch.add(Oscillator::hertz(219.0).shaped(Shape::Saw));
        let effect = patch.add(compressor);
        let output = patch.output();
        patch.connect(saw.port(0), effect.port(SpectralCompressor::AUDIO)).unwrap();
        patch.connect(effect.port(0), output.port(0)).unwrap();
        patch.set_rest(effect.port(SpectralCompressor::MIX), -1.0).unwrap();
        let heard = render(&patch, CONFIG, &[30_000], &[]);
        rms(&heard.left[heard.latency..])
    };
    // Compressing nothing, nothing is left.
    assert!(level(untouched()) < 1e-6, "{}", level(untouched()));
    // Compressing, what was taken off is left.
    let mut down = untouched();
    down.downward.ratio = 10.0;
    down.threshold = -20.0;
    assert!(level(down) > 0.1, "{}", level(down));
}
