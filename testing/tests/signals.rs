//! What an input hears: its resting value, what is connected to it, whether each connection adds
//! or multiplies, what a modulation makes of a modulator, what a pitch makes of semitones, and
//! what becomes of the channels.

use calmsynth_engine::modules::{Envelope, EnvelopeCurves, EnvelopeMode, Gain, Oscillator, Pan, Retrigger};
use calmsynth_engine::modules::{Macro, Modulation};
use calmsynth_engine::{
    Combines, Document, EditError, EngineConfig, Event, ModuleId, Played, Side, Voicing,
};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;
use calmsynth_testing::reference::render_one_sample_at_a_time;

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
    let oscillator = patch.add(Oscillator::hertz(440.0));
    let slower = patch.add(Oscillator::hertz(7.0));
    let envelope = patch.add(Envelope {
        attack: 0.01,
        decay: 0.02,
        sustain: 0.3,
        release: 0.1,
        retrigger: Retrigger::EveryNote,
        mode: EnvelopeMode::Gated,
        hold: 0.0,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::EXPONENTIAL,
    });
    let gain = patch.add(Gain { amplitude: 0.5 });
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
        .connect(envelope.port(0), gain.port(Gain::AMPLITUDE))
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
        .connect(envelope.port(0), gain.port(Gain::AMPLITUDE))
        .unwrap();
    patch.set_combines(modifying.id, Combines::Adds).unwrap();
    let (sound, level) = (alone(oscillator), alone(envelope));
    expect(&heard(&patch), |at| sound[at] * (0.5 + level[at]));
}

#[test]
fn a_modulation_runs_from_its_minimum_to_its_maximum() {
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
    // An envelope runs from 0 to 1, and multiplies the gain from 0.75 to 1.
    patch
        .modulate(envelope.port(0), gain.port(Gain::AMPLITUDE), 0.75, 1.0)
        .unwrap();
    // A sine swings from -1 to 1, and adds from -0.2 to 0.2.
    let adding = patch
        .modulate(slower.port(0), gain.port(Gain::AMPLITUDE), -0.2, 0.2)
        .unwrap();
    patch.set_combines(adding.to.id, Combines::Adds).unwrap();
    let (sound, wave, level) = (alone(oscillator), alone(slower), alone(envelope));
    expect(&heard(&patch), |at| {
        let added = -0.2 + (0.2 - -0.2) * ((wave[at] - -1.0) * 0.5);
        let multiplied = 0.75 + (1.0 - 0.75) * ((level[at] - 0.0) * 1.0);
        sound[at] * ((0.5 + added) * multiplied)
    });
}

/// A gain's dB are added to in dB and heard as the gain they are, on top of the gain itself,
/// which an envelope still multiplies down to silence (Rory, 2 October 2026).
#[test]
fn a_gains_db_are_added_to_in_db_and_its_gain_is_multiplied() {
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
    patch
        .connect(envelope.port(0), gain.port(Gain::AMPLITUDE))
        .unwrap();
    // A sine swings from -1 to 1, and adds from -6 to 6 dB.
    patch
        .modulate(slower.port(0), gain.port(Gain::DB), -6.0, 6.0)
        .unwrap();
    let (sound, wave, level) = (alone(oscillator), alone(slower), alone(envelope));
    expect(&heard(&patch), |at| {
        let db = -6.0 + (6.0 - -6.0) * ((wave[at] - -1.0) * 0.5);
        sound[at] * (0.5 * level[at]) * calmsynth_dsp::decibels::gain(0.0 + db)
    });
}

/// What multiplies an input in dB scales the gain the dB are, as what multiplies a pitch scales
/// its hertz: an envelope multiplying a gain's dB takes it down to silence, which no dB do.
#[test]
fn what_multiplies_db_scales_the_gain_they_are() {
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
    patch.set_rest(gain.port(Gain::DB), -6.0).unwrap();
    let closing = patch
        .connect(envelope.port(0), gain.port(Gain::DB))
        .unwrap();
    patch.set_combines(closing.id, Combines::Multiplies).unwrap();
    let (sound, level) = (alone(oscillator), alone(envelope));
    let trim = calmsynth_dsp::decibels::gain(-6.0);
    expect(&heard(&patch), |at| sound[at] * 0.5 * (trim * level[at]));
}

#[test]
fn a_modulation_from_nothing_to_nothing_changes_nothing() {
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
    patch
        .modulate(envelope.port(0), gain.port(Gain::AMPLITUDE), 1.0, 1.0)
        .unwrap();
    let adding = patch
        .modulate(slower.port(0), gain.port(Gain::AMPLITUDE), 0.0, 0.0)
        .unwrap();
    patch.set_combines(adding.to.id, Combines::Adds).unwrap();
    let sound = alone(oscillator);
    expect(&heard(&patch), |at| sound[at] * 0.5);
}

#[test]
fn a_modulation_may_itself_be_modulated() {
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
    let depth = patch
        .modulate(slower.port(0), gain.port(Gain::AMPLITUDE), 0.0, 0.0)
        .unwrap();
    patch.set_combines(depth.to.id, Combines::Adds).unwrap();
    // The envelope opens the maximum from 0 to 0.4.
    patch
        .modulate(
            envelope.port(0),
            depth.modulation.port(Modulation::MAXIMUM),
            0.0,
            0.4,
        )
        .unwrap();
    let (sound, wave, level) = (alone(oscillator), alone(slower), alone(envelope));
    expect(&heard(&patch), |at| {
        let maximum = 0.0 + (0.0 + (0.4 - 0.0) * ((level[at] - 0.0) * 1.0));
        let added = 0.0 + (maximum - 0.0) * ((wave[at] - -1.0) * 0.5);
        sound[at] * (0.5 + added)
    });
}

#[test]
fn what_adds_is_added_before_what_multiplies_whichever_was_connected_first() {
    let expected = |sound: &[f32], wave: &[f32], level: &[f32], at: usize| {
        let added = -0.2 + (0.2 - -0.2) * ((wave[at] - -1.0) * 0.5);
        sound[at] * ((0.5 + added) * level[at])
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
        let parameter = gain.port(Gain::AMPLITUDE);
        let adding = if multiplying_first {
            patch.connect(envelope.port(0), parameter).unwrap();
            patch
                .modulate(slower.port(0), parameter, -0.2, 0.2)
                .unwrap()
        } else {
            let adding = patch
                .modulate(slower.port(0), parameter, -0.2, 0.2)
                .unwrap();
            patch.connect(envelope.port(0), parameter).unwrap();
            adding
        };
        patch.set_combines(adding.to.id, Combines::Adds).unwrap();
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
fn a_mono_signal_is_heard_alike_on_both_channels_of_a_stereo_input() {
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
fn a_stereo_signal_reaches_a_mono_input_as_the_mean_of_its_channels() {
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
        .connect(right_only.port(0), gain.port(Gain::AMPLITUDE))
        .unwrap();
    patch.set_combines(modifying.id, Combines::Adds).unwrap();
    let sound = alone(oscillator);
    // The left channel is silent and the right is the sound, so the mean is half the sound.
    expect(&heard(&patch), |at| sound[at] * (0.5 + sound[at] * 0.5));
}

/// An oscillator at `frequency`, alone at the output, left and right.
fn oscillator_at(frequency: f64) -> [Vec<f32>; 2] {
    let mut patch = Document::new();
    let oscillator = patch.add(Oscillator::hertz(frequency));
    let output = patch.output();
    patch.connect(oscillator.port(0), output.port(0)).unwrap();
    let rendered = render(&patch, CONFIG, &[SAMPLES], &PLAYED);
    [rendered.left, rendered.right]
}

/// A patch with an oscillator at `frequency` heard at the output, and a constant of `constant`
/// arriving at `port` as `combines` says: a modulation from an envelope whose minimum and
/// maximum are both the constant. For the pitch, the oscillator follows the keyboard, and the A
/// at 440 Hz is played; for the frequency, it does not.
fn moved(frequency: f64, port: usize, constant: f32, combines: Combines) -> Document {
    let mut patch = bench().patch;
    let oscillator = patch.add(if port == Oscillator::PITCH {
        Oscillator::ratio(frequency / 440.0)
    } else {
        Oscillator::hertz(frequency)
    });
    let envelope = patch.add(Envelope {
        attack: 0.01,
        decay: 0.02,
        sustain: 0.3,
        release: 0.1,
        retrigger: Retrigger::EveryNote,
        mode: EnvelopeMode::Gated,
        hold: 0.0,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::EXPONENTIAL,
    });
    let output = patch.output();
    patch.connect(oscillator.port(0), output.port(0)).unwrap();
    let moved = patch
        .modulate(
            envelope.port(0),
            oscillator.port(port),
            constant,
            constant,
        )
        .unwrap();
    patch.set_combines(moved.to.id, combines).unwrap();
    patch
}

fn pitch_moved(frequency: f64, constant: f32, combines: Combines) -> Document {
    moved(frequency, Oscillator::PITCH, constant, combines)
}

fn frequency_moved(frequency: f64, constant: f32, combines: Combines) -> Document {
    moved(frequency, Oscillator::FREQUENCY, constant, combines)
}

#[test]
fn with_no_key_tracking_the_frequency_is_heard_and_the_pitch_is_not() {
    let [left, _] = oscillator_at(440.0);
    assert_same_bits(&heard(&frequency_moved(220.0, 220.0, Combines::Adds)), &left);
    assert_same_bits(&heard(&frequency_moved(220.0, 2.0, Combines::Multiplies)), &left);
    let mut ignored = frequency_moved(440.0, 0.0, Combines::Adds);
    // The one heard, added last; the bench's own are not.
    let oscillator = ignored
        .modules()
        .filter(|(_, spec)| spec.is_oscillator())
        .map(|(id, _)| id)
        .last()
        .unwrap();
    ignored.set_rest(oscillator.port(Oscillator::PITCH), 12.0).unwrap();
    assert_same_bits(&heard(&ignored), &left);
}

#[test]
fn a_frequency_multiplied_below_zero_runs_backwards() {
    let [left, _] = oscillator_at(440.0);
    let backwards = heard(&frequency_moved(440.0, -1.0, Combines::Multiplies));
    for (at, (sample, expected)) in backwards.iter().zip(&left).enumerate() {
        assert!((sample + expected).abs() < 1e-5, "at {at}: {sample} and {expected}");
    }
}

#[test]
fn twelve_semitones_added_to_a_pitch_are_an_octave() {
    let patch = pitch_moved(220.0, 12.0, Combines::Adds);
    let [left, _] = oscillator_at(440.0);
    assert_same_bits(&heard(&patch), &left);
}

#[test]
fn a_pitch_multiplied_by_two_is_an_octave() {
    let patch = pitch_moved(220.0, 2.0, Combines::Multiplies);
    let [left, _] = oscillator_at(440.0);
    assert_same_bits(&heard(&patch), &left);
}

#[test]
fn a_pitch_multiplied_below_zero_runs_backwards() {
    // A sine run backwards from its start is the sine turned upside down.
    let patch = pitch_moved(440.0, -1.0, Combines::Multiplies);
    let [left, _] = oscillator_at(440.0);
    let upside_down: Vec<f32> = left.iter().map(|sample| -sample).collect();
    let backwards = heard(&patch);
    for (at, (sample, expected)) in backwards.iter().zip(&upside_down).enumerate() {
        assert!(
            (sample - expected).abs() < 1e-5,
            "at {at}: {sample} and {expected}"
        );
    }
}

#[test]
fn each_channel_of_an_oscillator_follows_its_own_pitch() {
    // Twelve semitones on the right alone, by way of a pan.
    let mut patch = Document::new();
    let oscillator = patch.add(Oscillator::ratio(1.0));
    let envelope = patch.add(Envelope {
        attack: 0.01,
        decay: 0.02,
        sustain: 0.3,
        release: 0.1,
        retrigger: Retrigger::EveryNote,
        mode: EnvelopeMode::Gated,
        hold: 0.0,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::EXPONENTIAL,
    });
    let right_only = patch.add(Pan { pan: 1.0 });
    let output = patch.output();
    patch.connect(oscillator.port(0), output.port(0)).unwrap();
    patch
        .modulate(envelope.port(0), right_only.port(Pan::AUDIO), 12.0, 12.0)
        .unwrap();
    patch
        .connect(right_only.port(0), oscillator.port(Oscillator::PITCH))
        .unwrap();
    let rendered = render(&patch, CONFIG, &[SAMPLES], &PLAYED);
    let [left, _] = oscillator_at(440.0);
    let [right, _] = oscillator_at(880.0);
    assert_same_bits(&rendered.left, &left);
    assert_same_bits(&rendered.right, &right);
}

#[test]
fn each_side_of_a_pan_follows_its_own_channel_of_the_parameter() {
    // The pan rests in the middle, and is moved to the left alone on the right channel only.
    let Bench {
        mut patch,
        oscillator,
        envelope,
        ..
    } = bench();
    let panned = patch.add(Pan { pan: 0.0 });
    let right_only = patch.add(Pan { pan: 1.0 });
    let output = patch.output();
    patch
        .connect(oscillator.port(0), panned.port(Pan::AUDIO))
        .unwrap();
    patch.connect(panned.port(0), output.port(0)).unwrap();
    patch
        .modulate(envelope.port(0), right_only.port(Pan::AUDIO), -1.0, -1.0)
        .unwrap();
    patch
        .connect(right_only.port(0), panned.port(Pan::PAN))
        .unwrap();
    let rendered = render(&patch, CONFIG, &[SAMPLES], &PLAYED);
    let sound = alone(oscillator);
    assert_same_bits(&rendered.left, &sound);
    assert!(rendered.right == vec![0.0; SAMPLES]);
}

#[test]
fn a_connection_to_one_side_is_heard_by_that_side_alone() {
    // Two oscillators into the output, one to each side: each side is its own oscillator, as if
    // the other were not there.
    let mut patch = Document::new();
    let low = patch.add(Oscillator::hertz(440.0));
    let high = patch.add(Oscillator::hertz(880.0));
    let output = patch.output();
    patch
        .connect_side(low.port(0), output.port(0), Side::Left)
        .unwrap();
    patch
        .connect_side(high.port(0), output.port(0), Side::Right)
        .unwrap();
    let rendered = render(&patch, CONFIG, &[SAMPLES], &PLAYED);
    let [low, _] = oscillator_at(440.0);
    let [high, _] = oscillator_at(880.0);
    assert_same_bits(&rendered.left, &low);
    assert_same_bits(&rendered.right, &high);
    let reference = render_one_sample_at_a_time(&patch, CONFIG, SAMPLES, &PLAYED);
    assert_same_bits(&rendered.left, &reference[0]);
    assert_same_bits(&rendered.right, &reference[1]);
}

#[test]
fn a_parameter_s_sides_are_moved_apart_and_its_rest_is_heard_on_both() {
    // A pan resting in the middle, its left side alone told to go to the right: the left of
    // the sound is turned down to nothing, and the right, which hears the rest alone, is as it
    // was.
    let Bench {
        mut patch,
        oscillator,
        envelope,
        ..
    } = bench();
    let panned = patch.add(Pan { pan: 0.0 });
    let output = patch.output();
    patch
        .connect(oscillator.port(0), panned.port(Pan::AUDIO))
        .unwrap();
    patch.connect(panned.port(0), output.port(0)).unwrap();
    patch
        .modulate_side(envelope.port(0), panned.port(Pan::PAN), Side::Left, 1.0, 1.0)
        .unwrap();
    let rendered = render(&patch, CONFIG, &[SAMPLES], &PLAYED);
    let sound = alone(oscillator);
    assert!(rendered.left == vec![0.0; SAMPLES]);
    assert_same_bits(&rendered.right, &sound);
}

#[test]
fn a_connection_to_both_sides_is_one_to_the_left_and_one_to_the_right() {
    let sided = |sides: &[Side]| {
        let Bench {
            mut patch,
            oscillator,
            slower,
            ..
        } = bench();
        let panned = patch.add(Pan { pan: 0.25 });
        let output = patch.output();
        patch
            .connect(oscillator.port(0), panned.port(Pan::AUDIO))
            .unwrap();
        patch.connect(panned.port(0), output.port(0)).unwrap();
        for &side in sides {
            patch
                .modulate_side(slower.port(0), panned.port(Pan::PAN), side, -0.5, 0.5)
                .unwrap();
        }
        render(&patch, CONFIG, &[SAMPLES], &PLAYED)
    };
    let (both, apart) = (sided(&[Side::Both]), sided(&[Side::Left, Side::Right]));
    assert!(both.left != both.right);
    assert_same_bits(&both.left, &apart.left);
    assert_same_bits(&both.right, &apart.right);
}

#[test]
fn one_side_of_an_input_with_one_channel_is_refused_and_nothing_is_made() {
    let Bench {
        mut patch,
        envelope,
        gain,
        ..
    } = bench();
    let modules = patch.modules().count();
    assert_eq!(
        patch.connect_side(envelope.port(0), gain.port(Gain::AMPLITUDE), Side::Left),
        Err(EditError::OneChannel)
    );
    assert_eq!(
        patch
            .modulate_side(envelope.port(0), gain.port(Gain::AMPLITUDE), Side::Right, 0.0, 1.0)
            .map(drop),
        Err(EditError::OneChannel)
    );
    assert_eq!(patch.modules().count(), modules);
    // The same two ports once to each side and once to both, and no more.
    let output = patch.output();
    for side in [Side::Both, Side::Left, Side::Right] {
        patch.connect_side(envelope.port(0), output.port(0), side).unwrap();
        assert_eq!(
            patch.connect_side(envelope.port(0), output.port(0), side).map(drop),
            Err(EditError::AlreadyConnected)
        );
    }
}

#[test]
fn a_macro_glides_to_what_the_host_sets_it_to() {
    // Set to a half at the start, taken at once; then to 1 at 1000, moving there in a straight
    // line over 5 ms, 240 samples, as a rest does, and not jumped to.
    let mut patch = Document::new();
    let knob = patch.add(Macro::new(3));
    let output = patch.output();
    patch.connect(knob.port(0), output.port(0)).unwrap();
    let set = |at, value| Event {
        at,
        played: Played::Macro { index: 3, value },
    };
    let rendered = render(&patch, CONFIG, &[SAMPLES], &[set(0, 0.5), set(1000, 1.0)]);
    let heard = rendered.left;
    assert!((heard[500] - 0.5).abs() < 1e-6, "{}", heard[500]);
    assert!(heard[1000] < 0.51, "it jumped: {}", heard[1000]);
    assert!((heard[1119] - 0.75).abs() < 1e-6, "halfway: {}", heard[1119]);
    assert!(heard[1238] < 1.0, "arrived early: {}", heard[1238]);
    assert_eq!(heard[1239], 1.0);
    assert_eq!(heard[1999], 1.0);
}

#[test]
fn a_macro_from_minus_1_to_1_gives_out_twice_the_host_s_value_less_1() {
    let mut patch = Document::new();
    let knob = patch.add(Macro {
        index: 3,
        bipolar: true,
    });
    let output = patch.output();
    patch.connect(knob.port(0), output.port(0)).unwrap();
    assert_eq!(patch.output_range(knob.port(0)), Some((-1.0, 1.0)));
    let set = |at, value| Event {
        at,
        played: Played::Macro { index: 3, value },
    };
    let rendered = render(&patch, CONFIG, &[SAMPLES], &[set(0, 0.25), set(1000, 0.5)]);
    assert!((rendered.left[500] + 0.5).abs() < 1e-6, "{}", rendered.left[500]);
    assert!(rendered.left[1999].abs() < 1e-6, "{}", rendered.left[1999]);
}

#[test]
fn a_macro_s_range_changed_keeps_what_each_modulation_from_it_gives_at_each_value() {
    // A macro adding 0 to 0.1875 to the output, turned to -1 to 1, adds -0.1875 to 0.1875: at
    // its middle what it gave at 0, at its top what it gave at its top, and below its middle
    // past where it reached before. Turned back, it is as it was.
    let mut patch = Document::new();
    let knob = patch.add(Macro::new(0));
    let output = patch.output();
    let made = patch.modulate(knob.port(0), output.port(0), 0.0, 0.1875).unwrap();
    let ends = |patch: &Document| {
        let spec = patch.spec(made.modulation).unwrap();
        let kept = |name: &str| {
            spec.settings().into_iter().find_map(|setting| match setting.value {
                calmsynth_engine::settings::SettingValue::Number { value, .. } if setting.name == name => {
                    Some(value as f32)
                }
                _ => None,
            })
        };
        (
            kept("lowest").unwrap(),
            kept("highest").unwrap(),
            patch.rest(made.modulation.port(Modulation::MINIMUM)).unwrap(),
            patch.rest(made.modulation.port(Modulation::MAXIMUM)).unwrap(),
        )
    };
    let range = |patch: &mut Document, chosen| {
        let spec = patch.spec(knob).unwrap();
        let changed = spec
            .with_setting("range", &calmsynth_engine::settings::SettingChange::Choice(chosen))
            .unwrap();
        patch.replace(knob, changed).unwrap();
    };
    let heard = |patch: &Document, host: f32| {
        let set = Event {
            at: 0,
            played: Played::Macro { index: 0, value: host },
        };
        render(patch, CONFIG, &[SAMPLES], &[set]).left[SAMPLES - 1]
    };
    let before = [heard(&patch, 0.0), heard(&patch, 0.5), heard(&patch, 1.0)];
    range(&mut patch, 1);
    assert_eq!(ends(&patch), (-1.0, 1.0, -0.1875, 0.1875));
    // The host's 0.5 is the macro's 0, 0.75 its 0.5, and 1 its 1.
    let after = [heard(&patch, 0.5), heard(&patch, 0.75), heard(&patch, 1.0)];
    for (before, after) in before.iter().zip(after) {
        assert!((before - after).abs() < 1e-6, "{before} became {after}");
    }
    assert!((heard(&patch, 0.0) + 0.1875).abs() < 1e-6);
    range(&mut patch, 0);
    assert_eq!(ends(&patch), (0.0, 1.0, 0.0, 0.1875));
}
