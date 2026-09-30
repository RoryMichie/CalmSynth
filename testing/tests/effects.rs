//! What the effects do: a delay's time, an echo's repeats in dB, ping pong, a chorus and a flanger
//! at the ends of their mix.

use calmsynth_engine::modules::{
    Chorus, Delay, Echo, Flanger, Math, MathOperator, NoteSignals, Oscillator, Pan, Shape,
};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, Played, Voicing};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

fn pressed(at: usize) -> Event {
    Event {
        at,
        played: Played::Pressed {
            key: 60,
            velocity: 1.0,
        },
    }
}

/// A patch whose `impulse` gives 1 at the sample a key is pressed and nothing else: the note's
/// gate less itself a sample later. Global, so that it is one signal.
fn with_impulse() -> (Document, ModuleId) {
    let mut patch = Document::new();
    let note = patch.add(NoteSignals);
    let later = patch.add(Delay {
        time: 0.0,
        longest: 0.01,
    });
    let difference = patch.add(Math {
        operator: MathOperator::Difference,
    });
    patch.set_voicing(note, Voicing::Global).unwrap();
    patch.connect(note.port(NoteSignals::GATE), difference.port(0)).unwrap();
    patch.connect(note.port(NoteSignals::GATE), later.port(Delay::AUDIO)).unwrap();
    patch.connect(later.port(0), difference.port(1)).unwrap();
    (patch, difference)
}

#[test]
fn the_impulse_is_one_sample() {
    let (mut patch, impulse) = with_impulse();
    let output = patch.output();
    patch.connect(impulse.port(0), output.port(0)).unwrap();
    let left = render(&patch, CONFIG, &[400], &[pressed(100)]).left;
    assert_eq!(left[100], 1.0);
    assert_eq!(left.iter().filter(|&&s| s != 0.0).count(), 1);
}

#[test]
fn a_delay_is_its_time_late() {
    let (mut patch, impulse) = with_impulse();
    // Half a second is 24000 samples exactly; a time that is not a whole number of samples, as
    // 0.001 seconds is not in single precision, is read between them by the cubic.
    let delay = patch.add(Delay {
        time: 0.5,
        longest: 1.0,
    });
    let output = patch.output();
    patch.connect(impulse.port(0), delay.port(Delay::AUDIO)).unwrap();
    patch.connect(delay.port(0), output.port(0)).unwrap();
    let left = render(&patch, CONFIG, &[24_400], &[pressed(100)]).left;
    assert_eq!(left[24_100], 1.0);
    assert_eq!(left.iter().filter(|&&s| s != 0.0).count(), 1);
}

/// The echoes of an impulse, only the echoes, their loop filters out of the way but for the high
/// cut at 20 kHz; the impulse panned by `pan`.
fn echoes_panned(echo: Echo, samples: usize, pan: f32) -> (Vec<f32>, Vec<f32>) {
    let (mut patch, impulse) = with_impulse();
    let panner = patch.add(Pan { pan });
    let echo = patch.add(Echo {
        low_cut: 0.0,
        high_cut: 20_000.0,
        mix: 1.0,
        ..echo
    });
    let output = patch.output();
    patch.connect(impulse.port(0), panner.port(Pan::AUDIO)).unwrap();
    patch.connect(panner.port(0), echo.port(Echo::AUDIO)).unwrap();
    patch.connect(echo.port(0), output.port(0)).unwrap();
    let rendered = render(&patch, CONFIG, &[samples], &[pressed(0)]);
    (rendered.left, rendered.right)
}

fn echoes(echo: Echo, samples: usize) -> (Vec<f32>, Vec<f32>) {
    echoes_panned(echo, samples, 0.0)
}

/// The sum of each repeat's samples, a repeat every `every` samples from the first at `every`.
fn repeats(samples: &[f32], every: usize, count: usize) -> Vec<f32> {
    (1..=count)
        .map(|k| samples[k * every - every / 2..k * every + every / 2].iter().sum())
        .collect()
}

#[test]
fn each_echo_is_the_feedback_quieter_than_the_one_before() {
    let (left, _) = echoes(
        Echo {
            time: 0.01,
            feedback: -6.0,
            ..Echo::default()
        },
        4000,
    );
    // The loop's high cut passes all of a repeat's sum, so each is 6 dB below the last.
    let heard = repeats(&left, 480, 6);
    for pair in heard.windows(2) {
        let decibels = 20.0 * (pair[1] / pair[0]).log10();
        assert!((decibels + 6.0).abs() < 0.01, "{heard:?}");
    }
    assert!((heard[0] - 1.0).abs() < 1e-6, "the first echo is the sound: {}", heard[0]);
}

#[test]
fn crossed_the_echoes_go_from_side_to_side() {
    // The impulse on the left alone: the first echo is on the left, the second on the right,
    // the third on the left again.
    let (left, right) = echoes_panned(
        Echo {
            time: 0.01,
            feedback: 0.0,
            cross: 1.0,
            ..Echo::default()
        },
        2000,
        -1.0,
    );
    let (l, r) = (repeats(&left, 480, 3), repeats(&right, 480, 3));
    let on = |x: f32| (x - 1.0).abs() < 1e-3;
    let off = |x: f32| x.abs() < 1e-3;
    assert!(on(l[0]) && off(r[0]), "{l:?} {r:?}");
    assert!(off(l[1]) && on(r[1]), "{l:?} {r:?}");
    assert!(on(l[2]) && off(r[2]), "{l:?} {r:?}");
}

#[test]
fn without_saturation_the_feedback_goes_no_higher_than_nothing() {
    let (left, _) = echoes(
        Echo {
            time: 0.002,
            feedback: 12.0,
            ..Echo::default()
        },
        48_000,
    );
    assert!(left.iter().all(|s| s.is_finite() && s.abs() <= 1.0 + 1e-3));
    let (saturated, _) = echoes(
        Echo {
            time: 0.002,
            feedback: 6.0,
            saturate: true,
            ..Echo::default()
        },
        48_000,
    );
    assert!(saturated.iter().all(|s| s.is_finite() && s.abs() <= 2.0));
}

/// A saw through `module`, and the saw alone.
fn through(module: impl calmsynth_engine::ModuleSpec + 'static) -> (Vec<f32>, Vec<f32>) {
    let played = [pressed(0)];
    let mut plain = Document::new();
    let saw = plain.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = plain.output();
    plain.connect(saw.port(0), output.port(0)).unwrap();
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let effect = patch.add(module);
    let output = patch.output();
    patch.connect(saw.port(0), effect.port(0)).unwrap();
    patch.connect(effect.port(0), output.port(0)).unwrap();
    (
        render(&patch, CONFIG, &[4800], &played).left,
        render(&plain, CONFIG, &[4800], &played).left,
    )
}

#[test]
fn a_chorus_or_flanger_mixed_to_nothing_is_the_sound() {
    let (chorus, saw) = through(Chorus {
        mix: 0.0,
        ..Chorus::default()
    });
    assert_eq!(chorus, saw);
    let (flanger, saw) = through(Flanger {
        mix: 0.0,
        ..Flanger::default()
    });
    assert_eq!(flanger, saw);
}

#[test]
fn a_chorus_with_no_depth_is_its_delay_late() {
    let (chorus, saw) = through(Chorus {
        mix: 1.0,
        depth: 0.0,
        delay: 1.0,
        copies: 3,
        ..Chorus::default()
    });
    for n in 48..4800 {
        assert!((chorus[n] - saw[n - 48]).abs() < 1e-5, "sample {n}");
    }
}
