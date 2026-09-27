//! What an input hears: its resting value, what is connected to it and how much, whether each
//! connection adds or multiplies, and what becomes of the channels.

use calmsynth_engine::modules::{Envelope, Gain, Pan, Retrigger, Sine};
use calmsynth_engine::{Combines, Document, EngineConfig, Event, ModuleId, Played, Voicing};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

const SAMPLES: usize = 2000;

const PLAYED: [Event; 1] = [Event {
    at: 0,
    played: Played::Pressed {
        key: 69,
        velocity: 0.8,
    },
}];

/// An oscillator, a slower one, and an envelope, all global, and a gain that rests at a half
/// and goes to the output. Nothing is connected to the gain.
struct Bench {
    patch: Document,
    oscillator: ModuleId,
    slower: ModuleId,
    envelope: ModuleId,
    gain: ModuleId,
}

fn bench() -> Bench {
    let mut patch = Document::new();
    let oscillator = patch.add(Sine::hertz(440.0));
    let slower = patch.add(Sine::hertz(7.0));
    let envelope = patch.add(Envelope {
        attack: 0.01,
        decay: 0.02,
        sustain: 0.3,
        release: 0.1,
        retrigger: Retrigger::EveryNote,
    });
    let gain = patch.add(Gain { gain: 0.5 });
    let output = patch.output();
    patch.set_voicing(envelope, Voicing::Global).unwrap();
    patch.connect(gain.port(0), output.port(0)).unwrap();
    Bench {
        patch,
        oscillator,
        slower,
        envelope,
        gain,
    }
}

/// What a module gives out by itself, heard at the output.
fn alone(module: ModuleId) -> Vec<f32> {
    let mut patch = bench().patch;
    let output = patch.output();
    patch.connect(module.port(0), output.port(0)).unwrap();
    // The gain is connected to the output already, and with nothing to hear gives silence.
    render(&patch, CONFIG, &[SAMPLES], &PLAYED).left
}

fn heard(patch: &Document) -> Vec<f32> {
    let rendered = render(patch, CONFIG, &[SAMPLES], &PLAYED);
    assert_same_bits(&rendered.left, &rendered.right);
    rendered.left
}

fn expect(heard: &[f32], expected: impl Fn(usize) -> f32) {
    // The output is an input like any other: it rests at nothing and adds what it is given,
    // and nothing added to a zero that has a minus sign is a zero that has none.
    let expected: Vec<f32> = (0..SAMPLES).map(|at| 0.0 + expected(at)).collect();
    assert!(expected.iter().any(|&sample| sample.abs() > 0.05));
    assert_same_bits(heard, &expected);
}

#[test]
fn a_parameter_with_nothing_connected_to_it_is_at_rest() {
    let Bench {
        mut patch,
        oscillator,
        gain,
        ..
    } = bench();
    patch
        .connect(oscillator.port(0), gain.port(Gain::AUDIO))
        .unwrap();
    let sound = alone(oscillator);
    expect(&heard(&patch), |at| sound[at] * 0.5);
}

#[test]
fn an_envelope_connected_to_a_gain_multiplies_it() {
    let Bench {
        mut patch,
        oscillator,
        envelope,
        gain,
        ..
    } = bench();
    patch
        .connect(oscillator.port(0), gain.port(Gain::AUDIO))
        .unwrap();
    patch
        .connect(envelope.port(0), gain.port(Gain::GAIN))
        .unwrap();
    let (sound, level) = (alone(oscillator), alone(envelope));
    expect(&heard(&patch), |at| sound[at] * (0.5 * level[at]));
}

#[test]
fn the_same_connection_can_be_told_to_add() {
    let Bench {
        mut patch,
        oscillator,
        envelope,
        gain,
        ..
    } = bench();
    patch
        .connect(oscillator.port(0), gain.port(Gain::AUDIO))
        .unwrap();
    let modifying = patch
        .connect(envelope.port(0), gain.port(Gain::GAIN))
        .unwrap();
    patch.set_combines(modifying.id, Combines::Adds).unwrap();
    let (sound, level) = (alone(oscillator), alone(envelope));
    expect(&heard(&patch), |at| sound[at] * (0.5 + level[at]));
}

#[test]
fn a_connection_brings_as_much_of_its_signal_as_its_amount() {
    let Bench {
        mut patch,
        oscillator,
        envelope,
        gain,
        ..
    } = bench();
    let sounding = patch
        .connect(oscillator.port(0), gain.port(Gain::AUDIO))
        .unwrap();
    let modifying = patch
        .connect(envelope.port(0), gain.port(Gain::GAIN))
        .unwrap();
    patch.set_amount(sounding.id, 0.8).unwrap();
    patch.set_amount(modifying.id, 0.25).unwrap();
    let (sound, level) = (alone(oscillator), alone(envelope));
    // A multiplying connection at a quarter leaves three quarters of the gain alone.
    expect(&heard(&patch), |at| {
        (0.8 * sound[at]) * (0.5 * (0.75 + 0.25 * level[at]))
    });
}

#[test]
fn an_amount_of_nothing_is_no_connection() {
    let Bench {
        mut patch,
        oscillator,
        slower,
        envelope,
        gain,
    } = bench();
    patch
        .connect(oscillator.port(0), gain.port(Gain::AUDIO))
        .unwrap();
    let multiplying = patch
        .connect(envelope.port(0), gain.port(Gain::GAIN))
        .unwrap();
    let adding = patch
        .connect(slower.port(0), gain.port(Gain::GAIN))
        .unwrap();
    patch.set_combines(adding.id, Combines::Adds).unwrap();
    patch.set_amount(multiplying.id, 0.0).unwrap();
    patch.set_amount(adding.id, 0.0).unwrap();
    let sound = alone(oscillator);
    expect(&heard(&patch), |at| sound[at] * 0.5);
}

#[test]
fn what_adds_is_added_before_what_multiplies_whichever_was_connected_first() {
    let expected = |sound: &[f32], wave: &[f32], level: &[f32], at: usize| {
        sound[at] * ((0.5 + 0.2 * wave[at]) * level[at])
    };
    for multiplying_first in [true, false] {
        let Bench {
            mut patch,
            oscillator,
            slower,
            envelope,
            gain,
        } = bench();
        patch
            .connect(oscillator.port(0), gain.port(Gain::AUDIO))
            .unwrap();
        let parameter = gain.port(Gain::GAIN);
        let adding = if multiplying_first {
            patch.connect(envelope.port(0), parameter).unwrap();
            patch.connect(slower.port(0), parameter).unwrap()
        } else {
            let adding = patch.connect(slower.port(0), parameter).unwrap();
            patch.connect(envelope.port(0), parameter).unwrap();
            adding
        };
        patch.set_combines(adding.id, Combines::Adds).unwrap();
        patch.set_amount(adding.id, 0.2).unwrap();
        let (sound, wave, level) = (alone(oscillator), alone(slower), alone(envelope));
        expect(&heard(&patch), |at| expected(&sound, &wave, &level, at));
    }
}

#[test]
fn sound_may_multiply_sound() {
    let Bench {
        mut patch,
        oscillator,
        slower,
        gain,
        ..
    } = bench();
    let audio = gain.port(Gain::AUDIO);
    patch.connect(oscillator.port(0), audio).unwrap();
    let ring = patch.connect(slower.port(0), audio).unwrap();
    patch.set_combines(ring.id, Combines::Multiplies).unwrap();
    let (sound, wave) = (alone(oscillator), alone(slower));
    expect(&heard(&patch), |at| (sound[at] * wave[at]) * 0.5);
}

#[test]
fn a_control_signal_is_heard_alike_on_both_channels_of_an_audio_input() {
    let Bench {
        mut patch,
        envelope,
        gain,
        ..
    } = bench();
    patch
        .connect(envelope.port(0), gain.port(Gain::AUDIO))
        .unwrap();
    let rendered = render(&patch, CONFIG, &[SAMPLES], &PLAYED);
    assert!(rendered.left.iter().any(|&sample| sample > 0.4));
    assert_same_bits(&rendered.left, &rendered.right);
}

#[test]
fn pan_turns_the_other_side_down() {
    let sides = |pan: f32| {
        let Bench {
            mut patch,
            oscillator,
            ..
        } = bench();
        let panned = patch.add(Pan { pan });
        let output = patch.output();
        patch.connect(oscillator.port(0), panned.port(0)).unwrap();
        patch.connect(panned.port(0), output.port(0)).unwrap();
        let rendered = render(&patch, CONFIG, &[SAMPLES], &PLAYED);
        (rendered.left, rendered.right)
    };
    let sound = alone(bench().oscillator);
    let silence = vec![0.0; SAMPLES];
    let quarter: Vec<f32> = sound.iter().map(|sample| sample * 0.25).collect();

    let (left, right) = sides(0.0);
    assert_same_bits(&left, &sound);
    assert_same_bits(&right, &sound);
    let (left, right) = sides(-1.0);
    assert_same_bits(&left, &sound);
    assert!(right == silence);
    let (left, right) = sides(0.75);
    assert_same_bits(&left, &quarter);
    assert_same_bits(&right, &sound);
}

#[test]
fn an_audio_signal_reaches_a_control_input_as_the_mean_of_its_channels() {
    let Bench {
        mut patch,
        oscillator,
        gain,
        ..
    } = bench();
    let right_only = patch.add(Pan { pan: 1.0 });
    patch
        .connect(oscillator.port(0), gain.port(Gain::AUDIO))
        .unwrap();
    patch
        .connect(oscillator.port(0), right_only.port(0))
        .unwrap();
    let modifying = patch
        .connect(right_only.port(0), gain.port(Gain::GAIN))
        .unwrap();
    patch.set_combines(modifying.id, Combines::Adds).unwrap();
    let sound = alone(oscillator);
    // The left channel is silent and the right is the sound, so the mean is half the sound.
    expect(&heard(&patch), |at| sound[at] * (0.5 + sound[at] * 0.5));
}
