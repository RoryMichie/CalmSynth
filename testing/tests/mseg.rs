//! The MSEG in a patch: it plays its drawing in seconds, and with key tracking a second of the
//! drawing is a cycle of the note, so that what it draws is the VA oscillator's wave of the same
//! shape; a oneshot stays at its last point; its points are split and removed with what is
//! connected to them; a segment's curve may be a formula; and a release section plays points of its
//! own once the key is let go.

use std::sync::Arc;

use calmsynth_engine::gestures;
use calmsynth_engine::modules::{
    Mseg, MsegCurve, MsegMode, MsegPoint, MsegRelease, Oscillator, Retrigger, Shape, Smoothing,
};
use calmsynth_engine::settings::{FormulaAbout, Reshape, SettingChange, SettingValue};
use calmsynth_engine::{Document, EditError, EngineConfig, Event, ModuleId, ModuleSpec, Played, Voicing};
use calmsynth_patchfile::{from_text, load, save, to_text};
use calmsynth_protocol as protocol;
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const CONFIG: EngineConfig = EngineConfig { sample_rate: 48_000.0 };

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

/// A module straight into the output, and what it plays for so many samples with the A at 440
/// Hz held from the start.
fn alone(spec: impl ModuleSpec + 'static) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let module = patch.add(spec);
    let output = patch.output();
    patch.connect(module.port(0), output.port(0)).unwrap();
    (patch, module)
}

fn played(patch: &Document, samples: usize) -> Vec<f32> {
    render(patch, CONFIG, &[samples], &[pressed(0, 69)]).left
}

/// An MSEG that plays its seconds as they are written, whatever is played.
fn free(points: Vec<MsegPoint>) -> Mseg {
    Mseg { tracking: false, ..Mseg::triangle().with_points(points) }
}

fn square(start: f32, length: f32) -> MsegPoint {
    MsegPoint::new(start, length).curved(MsegCurve::Square)
}

fn close(left: &[f32], right: &[f32], within: f32) {
    assert_eq!(left.len(), right.len());
    for (n, (a, b)) in left.iter().zip(right).enumerate() {
        assert!((a - b).abs() <= within, "sample {n}: {a} and {b}");
    }
}

#[test]
fn free_of_the_keyboard_it_plays_its_seconds_as_they_are_written() {
    // From -1 up to 1 in half a second and back in half a second, at 48 kHz.
    let (patch, _) = alone(free(vec![MsegPoint::new(-1.0, 0.5), MsegPoint::new(1.0, 0.5)]));
    let heard = played(&patch, 72_000);
    for (n, &sample) in heard.iter().enumerate() {
        let t = (n % 48_000) as f32 / 48_000.0;
        let drawn = if t < 0.5 { 4.0 * t - 1.0 } else { 3.0 - 4.0 * t };
        assert!((sample - drawn).abs() < 1e-4, "sample {n}: {sample} is not {drawn}");
    }
}

#[test]
fn with_no_smoothing_it_is_its_drawing_at_every_sample() {
    // Two square points, a quarter second each: a square wave at 2 Hz. Smoothed, the sample
    // nearest each jump is pulled between the levels, as a sound wants; plain, every sample is
    // on one level or the other, as a modulator wants.
    let points = || vec![square(1.0, 0.25), square(-1.0, 0.25)];
    let (plain, _) = alone(Mseg { smoothing: Smoothing::None, ..free(points()) });
    let heard = played(&plain, 48_000);
    for (n, &sample) in heard.iter().enumerate() {
        assert!(sample == 1.0 || sample == -1.0, "sample {n}: {sample}");
    }
    let (smoothed, _) = alone(free(points()));
    let heard = played(&smoothed, 48_000);
    assert!(heard.iter().any(|&sample| sample.abs() < 1.0), "no sample between the levels");
}

#[test]
fn its_speed_multiplies_the_seconds() {
    let (mut patch, module) = alone(free(vec![MsegPoint::new(-1.0, 0.5), MsegPoint::new(1.0, 0.5)]));
    patch.set_rest(module.port(Mseg::SPEED), 2.0).unwrap();
    let heard = played(&patch, 24_000);
    // Twice as fast: at its top after a quarter of a second, and back after half.
    assert!((heard[6_000] - 0.0).abs() < 1e-4);
    assert!((heard[12_000] - 1.0).abs() < 1e-3);
    assert!((heard[23_999] + 1.0).abs() < 1e-3);
}

#[test]
fn with_key_tracking_a_second_is_a_cycle_and_the_drawing_is_the_oscillators_wave() {
    // Each drawn as a loop a second long, and the VA oscillator's wave started where the
    // drawing starts.
    let triangle = vec![MsegPoint::new(-1.0, 0.5), MsegPoint::new(1.0, 0.5)];
    let squared = vec![square(1.0, 0.5), square(-1.0, 0.5)];
    // The saw's way back down is a point with no length: a jump, corrected as one.
    let saw = vec![MsegPoint::new(-1.0, 1.0), MsegPoint::new(1.0, 0.0)];
    for (points, shape, phase) in
        [(triangle, Shape::Triangle, 0.75), (squared, Shape::Square, 0.0), (saw, Shape::Saw, 0.0)]
    {
        let (drawn, _) = alone(Mseg::triangle().with_points(points));
        let (mut wave, oscillator) = alone(Oscillator::ratio(1.0).shaped(shape));
        wave.set_rest(oscillator.port(Oscillator::PHASE), phase).unwrap();
        close(&played(&drawn, 4_800), &played(&wave, 4_800), 2e-4);
    }
}

#[test]
fn a_loop_half_a_second_long_is_an_octave_above_the_key() {
    let (drawn, _) = alone(Mseg::triangle().with_points(vec![square(1.0, 0.25), square(-1.0, 0.25)]));
    let (wave, _) = alone(Oscillator::ratio(2.0).shaped(Shape::Square));
    close(&played(&drawn, 4_800), &played(&wave, 4_800), 2e-4);
}

#[test]
fn a_oneshot_stays_at_its_last_point_whose_length_and_curve_do_nothing() {
    let points =
        vec![MsegPoint::new(0.0, 0.01), MsegPoint::new(1.0, 0.02), MsegPoint::new(0.5, 3.0).curved(MsegCurve::Square)];
    let (patch, _) = alone(Mseg { mode: MsegMode::Oneshot, ..free(points) });
    let heard = played(&patch, 9_600);
    // Up in 10 ms, down to a half in 20, and there it stays.
    assert!((heard[240] - 0.5).abs() < 1e-4);
    assert!((heard[480] - 1.0).abs() < 1e-2);
    assert!((heard[960] - 0.75).abs() < 1e-4);
    for (n, &sample) in heard.iter().enumerate().skip(1_442) {
        assert_eq!(sample, 0.5, "sample {n}");
    }
}

#[test]
fn ended_opens_once_a_oneshot_has_played_through_and_never_while_it_loops() {
    let points = || vec![MsegPoint::new(0.0, 0.01), MsegPoint::new(1.0, 0.02), MsegPoint::new(0.5, 3.0)];
    let ended = |mode: MsegMode| {
        let mut patch = Document::new();
        let mseg = patch.add(Mseg { mode, ..free(points()) });
        let output = patch.output();
        patch.connect(mseg.port(Mseg::ENDED), output.port(0)).unwrap();
        played(&patch, 9_600)
    };
    // Up in 10 ms and down in 20: at its last point from 30 ms, sample 1,440.
    let heard = ended(MsegMode::Oneshot);
    assert!(heard[..1_439].iter().all(|&g| g == 0.0));
    assert!(heard[1_441..].iter().all(|&g| g == 1.0));
    assert!(ended(MsegMode::Loop).iter().all(|&g| g == 0.0));
}

#[test]
fn a_note_sends_it_back_to_its_first_point_as_its_retrigger_says() {
    // For all voices, rising for a second: a second key starts it again, where its retrigger is
    // every note, and does nothing to one that runs free.
    let rising = || Mseg { mode: MsegMode::Oneshot, ..free(vec![MsegPoint::new(0.0, 1.0), MsegPoint::new(1.0, 1.0)]) };
    let events = [pressed(0, 69), pressed(4_800, 72)];
    let (patch, _) = alone(rising());
    let heard = render(&patch, CONFIG, &[9_600], &events).left;
    assert!((heard[4_799] - 0.1).abs() < 1e-3);
    assert_eq!(heard[4_800], 0.0);
    let (patch, _) = alone(Mseg { retrigger: Retrigger::Never, ..rising() });
    let heard = render(&patch, CONFIG, &[9_600], &events).left;
    assert!((heard[4_800] - 0.1).abs() < 1e-3);
}

#[test]
fn a_point_moved_by_a_modulator_is_the_same_bits_however_it_is_played() {
    let (mut patch, module) = alone(Mseg::triangle().with_points(vec![
        MsegPoint::new(-1.0, 0.25).curved(MsegCurve::FastStart),
        MsegPoint::new(1.0, 0.25).curved(MsegCurve::Curved),
        MsegPoint::new(0.0, 0.5).curved(MsegCurve::Steps),
    ]));
    let mover = patch.add(Oscillator::hertz(3.0));
    for port in [Mseg::start(1), Mseg::length(0), Mseg::halfway(1), Mseg::SPEED] {
        patch.modulate(mover.port(0), module.port(port), 0.0, 0.3).unwrap();
    }
    let events = [pressed(0, 45), pressed(1_000, 81)];
    let whole = render(&patch, CONFIG, &[4_096], &events).both();
    assert_same_bits(&whole, &render(&patch, CONFIG, &[8; 512], &events).both());
    assert!(whole.iter().all(|sample| sample.is_finite()));
}

#[test]
fn a_point_is_split_halfway_along_its_segment_and_the_sound_is_as_it_was() {
    let (mut patch, module) = alone(free(vec![MsegPoint::new(-1.0, 0.5), MsegPoint::new(1.0, 0.5)]));
    let before = played(&patch, 48_000);
    gestures::reshape(&mut patch, module, Reshape::Split(0)).unwrap();
    let rests: Vec<f32> = (0..3)
        .flat_map(|k| [Mseg::start(k), Mseg::length(k)])
        .map(|port| patch.rest(module.port(port)).unwrap())
        .collect();
    assert_eq!(rests, [-1.0, 0.25, 0.0, 0.25, 1.0, 0.5]);
    close(&played(&patch, 48_000), &before, 1e-6);
    // Taken out again, the point's length goes back to the segment before it.
    gestures::reshape(&mut patch, module, Reshape::Remove(1)).unwrap();
    assert_same_bits(&played(&patch, 48_000), &before);
}

#[test]
fn a_square_segment_split_holds_its_level_in_both_halves() {
    let (mut patch, module) = alone(free(vec![square(1.0, 0.5), square(-1.0, 0.5)]));
    let before = played(&patch, 48_000);
    gestures::reshape(&mut patch, module, Reshape::Split(1)).unwrap();
    let starts: Vec<f32> = (0..3).map(|k| patch.rest(module.port(Mseg::start(k))).unwrap()).collect();
    assert_eq!(starts, [1.0, -1.0, -1.0]);
    close(&played(&patch, 48_000), &before, 1e-6);
}

#[test]
fn what_is_connected_to_a_point_moves_with_it_and_goes_with_it() {
    let (mut patch, module) =
        alone(free(vec![MsegPoint::new(-1.0, 0.5), MsegPoint::new(1.0, 0.25), MsegPoint::new(0.0, 0.25)]));
    let mover = patch.add(Oscillator::hertz(3.0));
    // The patch sets where the third point starts, and a modulator moves the second.
    patch.set_rest(module.port(Mseg::start(2)), 0.5).unwrap();
    gestures::connect(&mut patch, mover.port(0), module.port(Mseg::start(1))).unwrap();
    let into = |patch: &Document| -> Vec<usize> {
        patch.connections().filter(|(_, c)| c.to.module == module).map(|(_, c)| c.to.port).collect()
    };
    assert_eq!(into(&patch), [Mseg::start(1)]);
    // Split the first: the second point is the third, and what moved it moves it still.
    gestures::reshape(&mut patch, module, Reshape::Split(0)).unwrap();
    assert_eq!(into(&patch), [Mseg::start(2)]);
    assert_eq!(patch.rest(module.port(Mseg::start(3))), Some(0.5));
    // Take that point out: its modulation goes with it, and the patch keeps its rule.
    let modules = patch.modules().count();
    gestures::reshape(&mut patch, module, Reshape::Remove(2)).unwrap();
    assert_eq!(into(&patch), [] as [usize; 0]);
    assert_eq!(patch.modules().count(), modules - 1);
    assert_eq!(patch.rest(module.port(Mseg::start(2))), Some(0.5));
    assert_eq!(patch.rest(module.port(Mseg::length(1))), Some(0.5));
}

#[test]
fn an_mseg_keeps_two_points_and_only_an_mseg_has_points() {
    let (mut patch, module) = alone(Mseg::triangle());
    assert_eq!(gestures::reshape(&mut patch, module, Reshape::Remove(0)), Err(EditError::FewestPoints));
    assert_eq!(gestures::reshape(&mut patch, module, Reshape::Split(2)), Err(EditError::NoSuchPoint));
    let (mut patch, oscillator) = alone(Oscillator::ratio(1.0));
    assert_eq!(gestures::reshape(&mut patch, oscillator, Reshape::Split(0)), Err(EditError::NoPoints));
}

#[test]
fn a_request_names_a_point_by_its_number_from_1() {
    let (mut patch, module) = alone(Mseg::triangle());
    let split = |patch: &mut Document, point: u32| {
        calmsynth_editing::edit(patch, protocol::Command::SplitPoint { module: module.number(), point, across: false })
    };
    split(&mut patch, 2).unwrap();
    // The second point's segment, from 1 back down to -1 in a loop, is split at 0.
    assert_eq!(patch.rest(module.port(Mseg::start(2))), Some(0.0));
    assert_eq!(split(&mut patch, 0).unwrap_err(), "the module has no such point");
    assert_eq!(split(&mut patch, 4).unwrap_err(), "the module has no such point");
    let remove = protocol::Command::RemovePoint { module: module.number(), point: 3, across: false };
    calmsynth_editing::edit(&mut patch, remove).unwrap();
    assert_eq!(patch.module(module).unwrap().inputs().len(), 2 + 3 * 2);
}

#[test]
fn the_points_setting_adds_at_the_end_and_drops_only_what_nothing_uses() {
    let (mut patch, module) = alone(Mseg::triangle());
    let set = |patch: &mut Document, points: i64| {
        let changed = patch.module(module).unwrap().with_setting("points", &SettingChange::Whole(points))?;
        patch.replace(module, changed)
    };
    set(&mut patch, 4).unwrap();
    assert_eq!(patch.module(module).unwrap().inputs().len(), 2 + 3 * 4);
    // A new point starts where the last did.
    assert_eq!(patch.rest(module.port(Mseg::start(3))), Some(1.0));
    let mover = patch.add(Oscillator::hertz(3.0));
    patch.connect(mover.port(0), module.port(Mseg::start(3))).unwrap();
    assert_eq!(set(&mut patch, 3), Err(EditError::DifferentPorts));
    assert_eq!(set(&mut patch, 1), Err(EditError::OutOfRange));
}

#[test]
fn a_segments_curve_may_be_a_formula_and_one_that_cannot_be_read_is_refused_in_words() {
    let (mut patch, module) =
        alone(free(vec![MsegPoint::new(0.0, 0.5).curved(MsegCurve::Formula), MsegPoint::new(1.0, 0.5)]));
    // With none typed yet it is `t`, a straight line.
    let untyped = played(&patch, 24_000);
    assert!((untyped[12_000] - 0.5).abs() < 1e-4);
    let set = |patch: &mut Document, text: &str| {
        calmsynth_editing::edit(
            patch,
            protocol::Command::SetSetting {
                module: module.number(),
                setting: "point 1 formula".into(),
                value: protocol::SettingChange::Formula { text: text.into() },
            },
        )
    };
    set(&mut patch, "t^2").unwrap();
    let heard = played(&patch, 24_000);
    for n in (0..24_000).step_by(1_000).skip(1) {
        let t = n as f32 / 24_000.0;
        assert!((heard[n] - t * t).abs() < 1e-4, "sample {n}: {}", heard[n]);
    }
    assert_eq!(set(&mut patch, "t +").unwrap_err(), "the formula ends where a value is wanted");
    assert_eq!(set(&mut patch, "ln(t - 1)").unwrap_err(), "the formula is not a number at t = 0");
    // Refused, the formula is as it was.
    let formula = patch.module(module).unwrap().settings().into_iter().find(|s| s.name == "point 1 formula");
    assert_eq!(formula.unwrap().value, SettingValue::Formula { text: "t^2".into(), about: FormulaAbout::Curve });
    // Saved and loaded, it is the same formula and the same sound.
    let saved = save(&patch, None);
    let loaded = load(&from_text(&to_text(&saved)).unwrap()).unwrap();
    assert_eq!(save(&loaded, None), saved);
    assert_same_bits(&played(&loaded, 24_000), &heard);
}

#[test]
fn every_part_of_a_point_is_saved_and_loaded() {
    let (mut patch, module) = alone(Mseg {
        mode: MsegMode::Oneshot,
        ..free(vec![
            MsegPoint::new(0.0, 0.01).curved(MsegCurve::Steps),
            MsegPoint::new(1.0, 0.25).curved(MsegCurve::Curved),
            MsegPoint::new(0.25, 0.5).curved(MsegCurve::SlowStartEnd),
        ])
    });
    let spec: Arc<dyn ModuleSpec> =
        patch.module(module).unwrap().with_setting("point 1 steps", &SettingChange::Whole(7)).unwrap();
    patch.replace(module, spec).unwrap();
    patch.set_rest(module.port(Mseg::halfway(1)), 0.8).unwrap();
    let saved = save(&patch, None);
    let loaded = load(&from_text(&to_text(&saved)).unwrap()).unwrap();
    assert_eq!(save(&loaded, None), saved);
    assert_same_bits(&played(&loaded, 24_000), &played(&patch, 24_000));
}

#[test]
fn a_points_halfway_is_used_only_while_its_curve_is_curved() {
    // Not used, it is kept and saved and not shown (Rory, 2 October 2026).
    let spec = Mseg::triangle()
        .with_points(vec![MsegPoint::new(-1.0, 0.5).curved(MsegCurve::Curved), MsegPoint::new(1.0, 0.5)]);
    let used = |spec: &dyn ModuleSpec, point: usize| spec.inputs()[Mseg::halfway(point)].used;
    assert!(used(&spec, 0) && !used(&spec, 1));
    let straightened = spec.with_setting("point 1 curve", &SettingChange::Choice(0)).unwrap();
    assert!(!used(&*straightened, 0));
    for curve in 0..8 {
        let changed = spec.with_setting("point 2 curve", &SettingChange::Choice(curve)).unwrap();
        assert_eq!(used(&*changed, 1), curve == 5, "curve {curve}");
    }
}

#[test]
fn its_range_says_where_a_modulation_made_from_it_has_its_minimum() {
    let spec = Mseg::triangle();
    assert_eq!(spec.outputs()[0].lowest, -1.0);
    let envelope = spec.with_setting("range", &SettingChange::Choice(1)).unwrap();
    assert_eq!((envelope.outputs()[0].lowest, envelope.outputs()[0].highest), (0.0, 1.0));
}

fn released(at: usize, key: u8) -> Event {
    Event { at, played: Played::Released { key } }
}

/// An envelope drawn with a release section, plain, for all voices: up to 1 in 10 ms and down to
/// a half in 10 more, waiting there while the key is held; let go, to nothing in 20 ms by the
/// transition, point 4, whose own start of 7 is never heard.
fn released_envelope(mode: MsegMode) -> Mseg {
    Mseg {
        mode: MsegMode::Oneshot,
        smoothing: Smoothing::None,
        release: Some(MsegRelease { transition: 3, mode }),
        ..free(vec![
            MsegPoint::new(0.0, 0.01),
            MsegPoint::new(1.0, 0.01),
            MsegPoint::new(0.5, 9.0),
            MsegPoint::new(7.0, 0.02),
            MsegPoint::new(0.0, 1.0),
        ])
    }
}

#[test]
fn let_go_the_transition_goes_from_wherever_the_wave_was_by_its_own_length_and_curve() {
    let (patch, _) = alone(released_envelope(MsegMode::Oneshot));
    // Held past its decay, it waits at a half until the key comes up at 100 ms, then falls to
    // nothing in 20 ms.
    let heard = render(&patch, CONFIG, &[9_600], &[pressed(0, 69), released(4_800, 69)]).left;
    assert!(heard[960..4_800].iter().all(|&s| s == 0.5));
    assert_eq!(heard[4_800], 0.5);
    assert!((heard[5_280] - 0.25).abs() < 1e-6);
    assert!(heard[5_760..].iter().all(|&s| s == 0.0));
    // Let go halfway down the decay, at three quarters, it falls from there, with no jump.
    let heard = render(&patch, CONFIG, &[9_600], &[pressed(0, 69), released(720, 69)]).left;
    assert!((heard[719] - 0.751).abs() < 1e-3);
    assert!((heard[720] - 0.75).abs() < 1e-6);
    assert!((heard[1_200] - 0.375).abs() < 1e-6);
    assert!(heard[1_680..].iter().all(|&s| s == 0.0));
}

#[test]
fn held_points_loop_while_the_key_is_held_and_released_points_loop_round_themselves_alone() {
    // A square of 1 at 50 Hz while held; let go, a transition of no length jumps straight to a
    // square of a half at 100 Hz, which goes round its own two points and never back through
    // the transition or the held points.
    let (patch, _) = alone(Mseg {
        smoothing: Smoothing::None,
        release: Some(MsegRelease { transition: 2, mode: MsegMode::Loop }),
        ..free(vec![
            square(1.0, 0.01),
            square(-1.0, 0.01),
            MsegPoint::new(0.0, 0.0),
            square(0.5, 0.005),
            square(-0.5, 0.005),
        ])
    });
    let heard = render(&patch, CONFIG, &[24_000], &[pressed(0, 69), released(4_800, 69)]).left;
    for (n, &sample) in heard.iter().enumerate().take(4_800) {
        let drawn = if n % 960 < 480 { 1.0 } else { -1.0 };
        assert_eq!(sample, drawn, "sample {n}");
    }
    for (n, &sample) in heard.iter().enumerate().skip(4_800) {
        let drawn = if (n - 4_800) % 480 < 240 { 0.5 } else { -0.5 };
        assert_eq!(sample, drawn, "sample {n}");
    }
}

#[test]
fn released_points_played_once_hold_the_voice_and_looping_ones_leave_that_to_others() {
    // Per voice, the voice is kept sounding through a transition played once, and the key alone
    // keeps it where the released points loop.
    let heard = |mode: MsegMode| {
        let (mut patch, module) = alone(released_envelope(mode));
        patch.set_voicing(module, Voicing::PerVoice).unwrap();
        render(&patch, CONFIG, &[9_600], &[pressed(0, 69), released(4_800, 69)]).left
    };
    let once = heard(MsegMode::Oneshot);
    assert!((once[5_280] - 0.25).abs() < 1e-6);
    let looping = heard(MsegMode::Loop);
    assert_eq!(looping[4_799], 0.5);
    assert!(looping[5_280..].iter().all(|&s| s == 0.0));
}

#[test]
fn ended_opens_when_released_points_played_once_end_and_never_while_held_points_wait() {
    let mut patch = Document::new();
    let mseg = patch.add(released_envelope(MsegMode::Oneshot));
    let output = patch.output();
    patch.connect(mseg.port(Mseg::ENDED), output.port(0)).unwrap();
    // The held points reach their last at 20 ms and wait there; the released points end 20 ms
    // after the key is let go at 100 ms.
    let heard = render(&patch, CONFIG, &[9_600], &[pressed(0, 69), released(4_800, 69)]).left;
    assert!(heard[..5_759].iter().all(|&g| g == 0.0));
    assert!(heard[5_761..].iter().all(|&g| g == 1.0));
}

#[test]
fn a_release_moved_by_modulators_is_the_same_bits_however_it_is_played() {
    // In tune and smoothed, as a sound: a triangle held, a square let go, by a curved
    // transition, with a modulator on the transition's length and the released points.
    let (mut patch, module) = alone(Mseg {
        release: Some(MsegRelease { transition: 2, mode: MsegMode::Loop }),
        ..Mseg::triangle().with_points(vec![
            MsegPoint::new(-1.0, 0.5),
            MsegPoint::new(1.0, 0.5),
            MsegPoint::new(0.0, 2.0).curved(MsegCurve::Curved),
            square(0.5, 0.5),
            square(-0.5, 0.5),
        ])
    });
    let mover = patch.add(Oscillator::hertz(3.0));
    for port in [Mseg::length(2), Mseg::halfway(2), Mseg::start(3), Mseg::SPEED] {
        patch.modulate(mover.port(0), module.port(port), 0.0, 0.3).unwrap();
    }
    let events = [pressed(0, 45), pressed(500, 81), released(1_001, 45), released(2_003, 81), pressed(3_000, 45)];
    let whole = render(&patch, CONFIG, &[4_096], &events).both();
    assert_same_bits(&whole, &render(&patch, CONFIG, &[8; 512], &events).both());
    let sevens: Vec<usize> = std::iter::repeat_n(7, 585).chain([1]).collect();
    assert_same_bits(&whole, &render(&patch, CONFIG, &sevens, &events).both());
    assert!(whole.iter().all(|sample| sample.is_finite()));
}

#[test]
fn the_release_section_is_turned_on_with_a_transition_and_a_released_point_and_off_again() {
    let set = |spec: &dyn ModuleSpec, name: &str, change: SettingChange| spec.with_setting(name, &change);
    let names = |spec: &dyn ModuleSpec| spec.settings().into_iter().map(|s| s.name).collect::<Vec<_>>();
    let triangle = Mseg::triangle();
    assert!(!names(&triangle).contains(&"transition point"));
    // Two points are too few: a third is added, released, and the second is the transition.
    let on = set(&triangle, "release section", SettingChange::Switch(true)).unwrap();
    assert_eq!(on.inputs().len(), 2 + 3 * 3);
    let transition = on.settings().into_iter().find(|s| s.name == "transition point").unwrap();
    assert_eq!(transition.value, SettingValue::Whole { value: 2, least: 2, most: 2 });
    assert!(names(&*on).contains(&"release mode"));
    // The transition's start is not heard, nor the released oneshot's last length and curve.
    assert!(!on.inputs()[Mseg::start(1)].used);
    assert!(!on.inputs()[Mseg::length(2)].used);
    assert!(on.unused_settings().contains(&"point 3 curve"));
    // Neither the first point nor the last can be the transition.
    assert_eq!(set(&*on, "transition point", SettingChange::Whole(1)).err(), Some(EditError::OutOfRange));
    assert_eq!(set(&*on, "transition point", SettingChange::Whole(3)).err(), Some(EditError::OutOfRange));
    assert_eq!(set(&*on, "points", SettingChange::Whole(2)).err(), Some(EditError::ReleaseSection));
    let off = set(&*on, "release section", SettingChange::Switch(false)).unwrap();
    assert!(!names(&*off).contains(&"transition point"));
    assert!(off.inputs()[Mseg::start(1)].used);
}

#[test]
fn points_split_and_removed_before_the_transition_move_it_and_it_keeps_a_point_either_side() {
    let (mut patch, module) = alone(Mseg {
        release: Some(MsegRelease { transition: 2, mode: MsegMode::Loop }),
        ..free(vec![
            MsegPoint::new(0.0, 0.1),
            MsegPoint::new(1.0, 0.1),
            MsegPoint::new(0.0, 0.2),
            MsegPoint::new(0.5, 0.3),
            MsegPoint::new(-0.5, 0.4),
        ])
    });
    let transition = |patch: &Document| {
        let setting = patch.module(module).unwrap().settings().into_iter().find(|s| s.name == "transition point");
        match setting.unwrap().value {
            SettingValue::Whole { value, .. } => value,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(transition(&patch), 3);
    gestures::reshape(&mut patch, module, Reshape::Split(0)).unwrap();
    assert_eq!(transition(&patch), 4);
    gestures::reshape(&mut patch, module, Reshape::Split(4)).unwrap();
    assert_eq!(transition(&patch), 4);
    // The first released point taken out, its length goes to the transition before it, and not
    // to the last released point, whose segment also comes before it.
    gestures::reshape(&mut patch, module, Reshape::Remove(4)).unwrap();
    assert_eq!(transition(&patch), 4);
    assert!((patch.rest(module.port(Mseg::length(3))).unwrap() - 0.35).abs() < 1e-6);
    gestures::reshape(&mut patch, module, Reshape::Remove(0)).unwrap();
    assert_eq!(transition(&patch), 3);
    assert_eq!(gestures::reshape(&mut patch, module, Reshape::Remove(2)), Err(EditError::TransitionPoint));
    gestures::reshape(&mut patch, module, Reshape::Remove(0)).unwrap();
    assert_eq!(gestures::reshape(&mut patch, module, Reshape::Remove(0)), Err(EditError::ReleaseSection));
    gestures::reshape(&mut patch, module, Reshape::Remove(3)).unwrap();
    assert_eq!(gestures::reshape(&mut patch, module, Reshape::Remove(2)), Err(EditError::ReleaseSection));
}

#[test]
fn a_release_section_is_saved_and_loaded() {
    let (mut patch, module) = alone(released_envelope(MsegMode::Loop));
    patch.set_voicing(module, Voicing::PerVoice).unwrap();
    let events = [pressed(0, 69), released(4_800, 69)];
    let saved = save(&patch, None);
    let loaded = load(&from_text(&to_text(&saved)).unwrap()).unwrap();
    assert_eq!(save(&loaded, None), saved);
    assert_same_bits(&render(&loaded, CONFIG, &[9_600], &events).left, &render(&patch, CONFIG, &[9_600], &events).left);
}
