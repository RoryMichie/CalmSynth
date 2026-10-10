//! Resting values set while the patch plays: a straight line to the new value over 5 ms, with no
//! new plan, carried through the plans that follow.

use calmsynth_engine::modules::{Gain, NoteSignals, Oscillator, Shape};
use calmsynth_engine::{
    Document, Engine, EngineConfig, Event, ModuleId, Planner, Played, rest_glide_samples,
};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;
use calmsynth_testing::reference::render_one_sample_at_a_time;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

fn pressed(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Pressed { key, velocity: 1.0 },
    }
}

/// The note's gate, 1 while the key is held, through a gain, to the output: what is heard is
/// the gain's rest. The gain's parameter hears nothing else, so its buffers are filled only when
/// its rest moves.
fn gated_gain() -> (Document, ModuleId) {
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let gain = patch.add(Gain { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(note.port(NoteSignals::GATE), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(0), output.port(0)).unwrap();
    (patch, gain)
}

fn rest(at: usize, module: ModuleId, port: usize, value: f32) -> Event {
    Event {
        at,
        played: Played::Rest {
            input: module.port(port),
            value,
        },
    }
}

#[test]
fn a_rest_set_while_playing_goes_there_in_a_straight_line() {
    let (patch, gain) = gated_gain();
    let played = [pressed(0, 60), rest(100, gain, Gain::AMPLITUDE, 0.5)];
    let left = render(&patch, CONFIG, &[1000], &played).left;
    let length = rest_glide_samples(CONFIG.sample_rate) as usize;
    assert_eq!(length, 240);
    assert_eq!(left[99], 1.0);
    // The sample it is set at hears the first step of the line, and the 240th arrives.
    for k in 1..length {
        let expected = 1.0 + (0.5 - 1.0) * (k as f32 / length as f32);
        assert_eq!(left[99 + k], expected, "sample {k} of the line");
    }
    assert!(left[99 + length..].iter().all(|&sample| sample == 0.5));
}

#[test]
fn a_rest_set_again_on_its_way_sets_off_from_where_it_is() {
    let (patch, gain) = gated_gain();
    let played = [
        pressed(0, 60),
        rest(100, gain, Gain::AMPLITUDE, 0.0),
        rest(160, gain, Gain::AMPLITUDE, 1.0),
    ];
    let left = render(&patch, CONFIG, &[1000], &played).left;
    // 60 samples down a line to nothing: a quarter of the way, 0.75, then back from there.
    assert_eq!(left[159], 0.75);
    assert!(left[160] > 0.75 && left[160] < 0.76);
    assert!(left[160..400].windows(2).all(|pair| pair[1] >= pair[0]));
    assert_eq!(left[399], 1.0);
}

#[test]
fn the_same_in_blocks_of_any_size_and_as_the_reference_hears_it() {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::ratio(1.0).shaped(Shape::Sine));
    let gain = patch.add(Gain { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(sine.port(0), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(0), output.port(0)).unwrap();
    // A pitch, which is mapped, and a gain, which is not, moved while two notes sound.
    let played = [
        pressed(0, 60),
        pressed(50, 67),
        rest(90, sine, 0, 7.0),
        rest(300, gain, Gain::AMPLITUDE, 0.25),
        rest(333, sine, 0, -3.0),
        rest(900, ModuleId::from_number(99), 0, 1.0),
    ];
    let whole = render(&patch, CONFIG, &[1500], &played).both();
    let cut = render(&patch, CONFIG, &[1, 31, 64, 7, 97, 300, 1000], &played).both();
    assert_same_bits(&cut, &whole);
    let [left, right] = render_one_sample_at_a_time(&patch, CONFIG, 1500, &played);
    assert_same_bits(&[left, right].concat(), &whole);
}

/// A gain's dB are heard on top of its gain: a half at -20 dB is a twentieth.
#[test]
fn a_gains_db_are_heard_on_top_of_its_gain() {
    let (mut patch, gain) = gated_gain();
    patch.set_rest(gain.port(Gain::AMPLITUDE), 0.5).unwrap();
    patch.set_rest(gain.port(Gain::DB), -20.0).unwrap();
    let left = render(&patch, CONFIG, &[200], &[pressed(0, 60)]).left;
    assert!(left[99..].iter().all(|&sample| (sample - 0.05).abs() < 1e-7), "{}", left[99]);
}

/// The dB set while playing move in a straight line of dB, so halfway there the sound is at
/// half the dB and not halfway between the two gains; moving or at rest, the same in blocks of
/// any size and as the reference hears it.
#[test]
fn a_gains_db_move_evenly_in_db() {
    let (patch, gain) = gated_gain();
    let played = [pressed(0, 60), rest(100, gain, Gain::DB, -20.0)];
    let whole = render(&patch, CONFIG, &[1000], &played);
    // Halfway down the line, -10 dB.
    let halfway = libm::powf(10.0, -10.0 / 20.0);
    assert!((whole.left[99 + 120] - halfway).abs() < 1e-7, "{}", whole.left[99 + 120]);
    assert!((whole.left[999] - 0.1).abs() < 1e-7, "{}", whole.left[999]);
    let cut = render(&patch, CONFIG, &[1, 31, 64, 7, 97, 300, 500], &played).both();
    assert_same_bits(&cut, &whole.both());
    let [left, right] = render_one_sample_at_a_time(&patch, CONFIG, 1000, &played);
    assert_same_bits(&[left, right].concat(), &whole.both());
}

#[test]
fn a_rest_on_its_way_goes_on_through_a_new_plan() {
    let (mut patch, gain) = gated_gain();
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    engine.install(planner.plan(&patch));
    let (mut left, mut right) = (vec![0.0; 1000], vec![0.0; 1000]);
    engine.process(&[pressed(0, 60)], &mut left[..100], &mut right[..100]);
    assert!(engine.set_rest(gain.port(Gain::AMPLITUDE), 0.0));
    patch.set_rest(gain.port(Gain::AMPLITUDE), 0.0).unwrap();
    engine.process(&[], &mut left[100..200], &mut right[100..200]);
    // An edit elsewhere, halfway down the line.
    patch.add(Oscillator::hertz(3.0));
    engine.install(planner.plan(&patch));
    engine.process(&[], &mut left[200..1000], &mut right[200..1000]);
    let (straight, _) = gated_gain();
    let played = [pressed(0, 60), rest(100, gain, Gain::AMPLITUDE, 0.0)];
    assert_same_bits(&left, &render(&straight, CONFIG, &[1000], &played).left);
}

#[test]
fn an_edit_that_sets_a_rest_itself_is_heard_at_once() {
    let (mut patch, gain) = gated_gain();
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    engine.install(planner.plan(&patch));
    let (mut left, mut right) = (vec![0.0; 400], vec![0.0; 400]);
    engine.process(&[pressed(0, 60)], &mut left[..100], &mut right[..100]);
    engine.set_rest(gain.port(Gain::AMPLITUDE), 0.0);
    patch.set_rest(gain.port(Gain::AMPLITUDE), 0.0).unwrap();
    engine.process(&[], &mut left[100..150], &mut right[100..150]);
    // The edit puts the rest back at 1 in the document, as a gesture may: the plan's value wins.
    patch.set_rest(gain.port(Gain::AMPLITUDE), 1.0).unwrap();
    engine.install(planner.plan(&patch));
    engine.process(&[], &mut left[150..400], &mut right[150..400]);
    assert!(left[149] < 1.0);
    assert!(left[150..].iter().all(|&sample| sample == 1.0));
}

#[test]
fn an_input_the_patch_does_not_have_is_left_alone() {
    let (patch, gain) = gated_gain();
    let mut engine = Engine::new();
    engine.install(Planner::new(CONFIG).plan(&patch));
    assert!(!engine.set_rest(ModuleId::from_number(99).port(0), 1.0));
    assert!(!engine.set_rest(gain.port(7), 1.0));
    assert!(engine.set_rest(gain.port(Gain::AMPLITUDE), 1.0));
}
