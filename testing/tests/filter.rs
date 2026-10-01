//! The core filter in a patch: its cutoff moved by what is connected, and by the keyboard.

use calmsynth_engine::modules::{Filter, Ladder, Noise, NoiseColour, Oscillator, Response};
use calmsynth_engine::{Document, EngineConfig, Event, Played};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

/// White noise through a filter, the key given played.
fn filtered(filter: Filter, key: u8) -> Vec<f32> {
    let mut patch = Document::new();
    let noise = patch.add(Noise {
        colour: NoiseColour::White,
        stereo: false,
    });
    let filter = patch.add(filter);
    let output = patch.output();
    patch.connect(noise.port(0), filter.port(Filter::AUDIO)).unwrap();
    patch.connect(filter.port(0), output.port(0)).unwrap();
    let played = [Event {
        at: 0,
        played: Played::Pressed { key, velocity: 1.0 },
    }];
    render(&patch, CONFIG, &[4800], &played).left
}

#[test]
fn with_full_key_tracking_an_octave_up_is_the_cutoff_doubled() {
    let tracked = Filter {
        tracking: 1.0,
        ..Filter::low_pass(1000.0)
    };
    // The A an octave above 440 Hz with the cutoff at 1000 is the A itself with it at 2000.
    assert_same_bits(&filtered(tracked, 81), &filtered(Filter::low_pass(2000.0), 81));
    // And at the A itself, the cutoff is as set.
    assert_same_bits(&filtered(tracked, 69), &filtered(Filter::low_pass(1000.0), 69));
}

#[test]
fn a_low_pass_darkens_and_a_high_pass_brightens() {
    let rms = |s: &[f32]| (s.iter().map(|&x| x * x).sum::<f32>() / s.len() as f32).sqrt();
    let white = rms(&filtered(
        Filter {
            response: Response::Notch,
            q: 25.0,
            ..Filter::low_pass(1000.0)
        },
        69,
    ));
    let low = rms(&filtered(Filter::low_pass(1000.0), 69));
    let high = rms(&filtered(
        Filter {
            response: Response::HighPass,
            ..Filter::low_pass(1000.0)
        },
        69,
    ));
    // White noise at 48 kHz has 1/24 of its power below 1 kHz, and 23/24 above.
    assert!(low < 0.3 * white && high > 0.9 * white, "{white} {low} {high}");
}

/// A 220 Hz sine at `level` through a ladder driven by `drive` dB, well below its cutoff.
fn laddered(level: f32, drive: f32) -> Vec<f32> {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(220.0));
    let ladder = patch.add(Ladder {
        drive,
        ..Ladder::low_pass(5000.0)
    });
    let output = patch.output();
    patch.modulate(sine.port(0), ladder.port(Ladder::AUDIO), -level, level).unwrap();
    patch.connect(ladder.port(0), output.port(0)).unwrap();
    let played = [Event {
        at: 0,
        played: Played::Pressed { key: 69, velocity: 1.0 },
    }];
    render(&patch, CONFIG, &[9600], &played).left[4800..].to_vec()
}

#[test]
fn drive_changes_how_a_ladder_saturates_and_not_how_loud_a_quiet_signal_is() {
    let peak = |s: &[f32]| s.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
    // Quiet: the same level, driven or not, to a hundredth of a decibel.
    let (plain, driven) = (peak(&laddered(0.001, 0.0)), peak(&laddered(0.001, 12.0)));
    assert!((20.0 * (driven / plain).log10()).abs() < 0.01, "{plain} {driven}");
    // Loud: driven 12 dB harder, four times, the tanh presses the peak down by 3 dB and more.
    let (plain, driven) = (peak(&laddered(0.8, 0.0)), peak(&laddered(0.8, 12.0)));
    assert!(20.0 * (driven / plain).log10() < -3.0, "{plain} {driven}");
}

