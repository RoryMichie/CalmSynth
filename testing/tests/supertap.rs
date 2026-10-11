//! The supertap: each tap its time late, its repeats the feedback quieter, its output what it
//! adds to the sum; heads on one tape hearing each other's repeats and never gaining; a reversed
//! tap playing pieces backwards; the same in any blocks; and its taps raised and lowered.

use calmsynth_engine::modules::{
    Delay, Gain, Math, MathOperator, NoteSignals, Oscillator, Shape, Supertap, Tap, Tape,
};
use calmsynth_engine::settings::SettingChange;
use calmsynth_engine::{Document, EditError, EngineConfig, Event, ModuleId, ModuleSpec, Played, Voicing};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;
use calmsynth_testing::reference::render_one_sample_at_a_time;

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

/// A tap with its filters out of the way but for the high cut at 20 kHz, no feedback, at 0 dB,
/// in the middle.
fn open(time: f32) -> Tap {
    Tap {
        time,
        feedback: -120.0,
        low_cut: 0.0,
        high_cut: 20_000.0,
        level: 0.0,
        pan: 0.0,
        ..Tap::default()
    }
}

/// A patch whose `impulse` gives 1 at the sample a key is pressed and nothing else, as in
/// effects.rs.
fn with_impulse() -> (Document, ModuleId) {
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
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

/// An impulse through `supertap`, with no dry sound; what is heard at `port`.
fn heard(supertap: Supertap, port: usize, samples: usize) -> (Vec<f32>, Vec<f32>) {
    let (mut patch, impulse) = with_impulse();
    let taps = patch.add(Supertap {
        dry: -120.0,
        ..supertap
    });
    let output = patch.output();
    patch.connect(impulse.port(0), taps.port(Supertap::AUDIO)).unwrap();
    patch.connect(taps.port(port), output.port(0)).unwrap();
    let rendered = render(&patch, CONFIG, &[samples], &[pressed(0)]);
    (rendered.left, rendered.right)
}

/// The sum of the samples within 40 of `at`: an impulse through the high cut, whole.
fn around(samples: &[f32], at: usize) -> f32 {
    samples[at - 40..at + 40].iter().sum()
}

#[test]
fn each_tap_is_its_time_late_and_on_its_side() {
    // Tap 1 on the left at 10 ms, tap 2 on the right at 15 ms: Serum's two sides.
    let supertap = Supertap {
        taps: vec![Tap { pan: -1.0, ..open(0.01) }, Tap { pan: 1.0, ..open(0.015) }],
        ..Supertap::default()
    };
    let (left, right) = heard(supertap, 0, 2000);
    assert!((around(&left, 480) - 1.0).abs() < 1e-4, "{}", around(&left, 480));
    assert!(around(&left, 720).abs() < 1e-6);
    assert!((around(&right, 720) - 1.0).abs() < 1e-4, "{}", around(&right, 720));
    assert!(around(&right, 480).abs() < 1e-6);
}

#[test]
fn each_repeat_is_the_feedback_quieter_than_the_one_before() {
    let supertap = Supertap {
        taps: vec![Tap { feedback: -6.0, ..open(0.01) }],
        ..Supertap::default()
    };
    let (left, _) = heard(supertap, 0, 4000);
    let repeats: Vec<f32> = (1..=6).map(|k| around(&left, 480 * k)).collect();
    assert!((repeats[0] - 1.0).abs() < 1e-4, "the first echo is the sound: {repeats:?}");
    for pair in repeats.windows(2) {
        let decibels = 20.0 * (pair[1] / pair[0]).log10();
        assert!((decibels + 6.0).abs() < 0.01, "{repeats:?}");
    }
}

#[test]
fn the_filters_shape_the_first_echo_too() {
    // A high cut at 1 kHz smooths the first echo's impulse, where the echo's loop filter leaves
    // it whole: its peak is far under 1 though its sum is 1.
    let supertap = Supertap {
        taps: vec![Tap { high_cut: 1000.0, ..open(0.01) }],
        ..Supertap::default()
    };
    let (left, _) = heard(supertap, 0, 2000);
    let peak = left[440..600].iter().fold(0.0f32, |m, &s| m.max(s.abs()));
    assert!(peak < 0.2, "{peak}");
    assert!((left[440..1400].iter().sum::<f32>() - 1.0).abs() < 1e-3);
}

/// A sine of `hertz` through one band tap between `low` and `high`, with no feedback: its level
/// over the sine's, from the second half of a fifth of a second.
fn band_gain(hertz: f32, low: f32, high: f32) -> f32 {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(hertz as f64));
    let taps = patch.add(Supertap {
        dry: -120.0,
        taps: vec![Tap { band: true, low_cut: low, high_cut: high, ..open(0.01) }],
        ..Supertap::default()
    });
    let output = patch.output();
    patch.connect(sine.port(0), taps.port(Supertap::AUDIO)).unwrap();
    patch.connect(taps.port(0), output.port(0)).unwrap();
    let left = render(&patch, CONFIG, &[9600], &[pressed(0)]).left;
    let rms = |x: &[f32]| (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt();
    rms(&left[4800..]) / std::f32::consts::FRAC_1_SQRT_2
}

#[test]
fn a_band_passes_its_middle_whole_and_its_edges_3_db_down() {
    // Edges at 800 and 1250 Hz: the middle at 1 kHz.
    let middle = band_gain(1000.0, 800.0, 1250.0);
    assert!((middle - 1.0).abs() < 0.01, "{middle}");
    for edge in [800.0, 1250.0] {
        let gain = band_gain(edge, 800.0, 1250.0);
        assert!((gain - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.02, "{edge}: {gain}");
    }
    // The edges in either order are the same band.
    assert_eq!(band_gain(1000.0, 1250.0, 800.0), middle);
}

#[test]
fn a_narrow_band_rings_at_its_middle() {
    // A Q of 50 at 1 kHz: the echo of an impulse rings at 48 samples a cycle.
    let supertap = Supertap {
        taps: vec![Tap { band: true, low_cut: 990.0, high_cut: 1010.0, ..open(0.01) }],
        ..Supertap::default()
    };
    let (left, _) = heard(supertap, 0, 4800);
    let ring = &left[1000..3400];
    let crossings = ring.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
    assert_eq!(crossings, 100);
    assert!(ring.iter().any(|s| s.abs() > 1e-3));
}

#[test]
fn a_tap_s_output_is_what_it_adds_to_the_sum_and_unsummed_it_is_only_there() {
    let taps = vec![
        Tap { level: -3.0, pan: 0.4, ..open(0.01) },
        Tap { summed: false, ..open(0.012) },
    ];
    let supertap = Supertap {
        taps,
        ..Supertap::default()
    };
    let (sum_left, sum_right) = heard(supertap.clone(), 0, 2000);
    let (one_left, one_right) = heard(supertap.clone(), Supertap::output(0), 2000);
    assert_same_bits(&sum_left, &one_left);
    assert_same_bits(&sum_right, &one_right);
    let (two_left, _) = heard(supertap, Supertap::output(1), 2000);
    assert!((around(&two_left, 576) - 1.0).abs() < 1e-4);
}

#[test]
fn heads_on_one_tape_hear_each_other_s_repeats() {
    // Heads at 480 and 720 samples, each feeding back half: the tape holds the sound, then half
    // at 480 and at 720, a quarter at 960, a half at 1200 (both ways round), and so on. Head 1
    // reads it 480 later; separate, its repeats would fall only at multiples of 480.
    let taps = vec![
        Tap { feedback: -6.0206, ..open(0.01) },
        Tap { feedback: -6.0206, summed: false, ..open(0.015) },
    ];
    let supertap = Supertap {
        taps,
        tape: Tape::One,
        ..Supertap::default()
    };
    let (left, _) = heard(supertap.clone(), Supertap::output(0), 3000);
    for (at, expected) in [(480, 1.0), (960, 0.5), (1200, 0.5), (1440, 0.25), (1680, 0.5)] {
        assert!((around(&left, at) - expected).abs() < 1e-3, "at {at}: {}", around(&left, at));
    }
    let separate = Supertap {
        tape: Tape::Separate,
        ..supertap
    };
    let (left, _) = heard(separate, Supertap::output(0), 3000);
    assert!(around(&left, 1200).abs() < 1e-6);
}

#[test]
fn heads_on_one_tape_never_gain_without_saturation() {
    let taps = vec![
        Tap { feedback: 0.0, ..open(0.003) },
        Tap { feedback: 0.0, ..open(0.005) },
        Tap { feedback: 0.0, ..open(0.007) },
    ];
    let supertap = Supertap {
        taps,
        tape: Tape::One,
        ..Supertap::default()
    };
    let (left, _) = heard(supertap.clone(), 0, 48_000);
    let most = left.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
    assert!(most < 3.5, "{most}");
    let saturating = Supertap {
        saturate: true,
        taps: supertap.taps.iter().map(|tap| Tap { feedback: 6.0, ..*tap }).collect(),
        ..supertap
    };
    let (left, _) = heard(saturating, 0, 48_000);
    assert!(left.iter().all(|s| s.is_finite() && s.abs() < 20.0));
}

#[test]
fn a_reversed_tap_plays_each_piece_backwards() {
    // Impulses of 1 and then 0.5, 100 samples later, through a reversed tap of 480 samples: the
    // pieces are 480 long, so the later impulse comes back first, at 380, and the first at 480.
    // Each sample is heard in two pieces whose fades add up to 1: the later one at 380 by
    // cos^2(pi 100 / 480), and again at 860 by sin^2.
    let (mut patch, impulse) = with_impulse();
    let later = patch.add(Delay {
        time: 100.0 / 48_000.0,
        longest: 0.01,
    });
    let half = patch.add(Gain { amplitude: 0.5 });
    let taps = patch.add(Supertap {
        taps: vec![Tap { reverse: true, ..open(0.01) }],
        dry: -120.0,
        ..Supertap::default()
    });
    let output = patch.output();
    patch.connect(impulse.port(0), taps.port(Supertap::AUDIO)).unwrap();
    patch.connect(impulse.port(0), later.port(Delay::AUDIO)).unwrap();
    patch.connect(later.port(0), half.port(Gain::AUDIO)).unwrap();
    patch.connect(half.port(0), taps.port(Supertap::AUDIO)).unwrap();
    patch.connect(taps.port(0), output.port(0)).unwrap();
    let left = render(&patch, CONFIG, &[2000], &[pressed(0)]).left;
    let fade = (std::f32::consts::PI * 100.0 / 480.0).cos().powi(2);
    let near = |at: usize| -> f32 { left[at - 20..at + 20].iter().sum() };
    assert!((near(380) - 0.5 * fade).abs() < 2e-3, "{} {}", near(380), 0.5 * fade);
    assert!((near(480) - 1.0).abs() < 2e-3, "{}", near(480));
    assert!((near(860) - 0.5 * (1.0 - fade)).abs() < 2e-3, "{}", near(860));
}

/// A saw through a supertap of `tape` whose taps' times swing, one tap reversed.
fn swinging(tape: Tape) -> Document {
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let swing = patch.add(Oscillator::hertz(3.0));
    let depth = patch.add(Gain { amplitude: 0.002 });
    let taps = patch.add(Supertap {
        taps: vec![
            Tap { feedback: -3.0, cross: 0.5, ..Tap::default() },
            Tap { time: 0.02, reverse: true, ..Tap::default() },
            Tap { time: 0.031, feedback: -2.0, pan: 0.7, summed: false, band: true, low_cut: 900.0, high_cut: 1100.0, ..Tap::default() },
        ],
        tape,
        longest: 0.1,
        ..Supertap::default()
    });
    let output = patch.output();
    patch.connect(saw.port(0), taps.port(Supertap::AUDIO)).unwrap();
    patch.connect(swing.port(0), depth.port(Gain::AUDIO)).unwrap();
    patch.connect(depth.port(0), taps.port(Supertap::input(0, Supertap::TIME))).unwrap();
    patch.connect(depth.port(0), taps.port(Supertap::input(1, Supertap::TIME))).unwrap();
    patch.connect(taps.port(0), output.port(0)).unwrap();
    patch.connect(taps.port(Supertap::output(2)), output.port(0)).unwrap();
    patch
}

#[test]
fn a_supertap_is_the_same_in_any_blocks_and_as_the_reference_has_it() {
    for tape in [Tape::Separate, Tape::One] {
        let patch = swinging(tape);
        let played = [pressed(0), pressed(1500)];
        let whole = render(&patch, CONFIG, &[4800], &played).both();
        let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 700, 4003], &played).both();
        assert_same_bits(&whole, &cut);
        let reference = render_one_sample_at_a_time(&patch, CONFIG, 4800, &played).concat();
        assert_same_bits(&whole, &reference);
        assert!(whole.iter().any(|&s| s != 0.0));
    }
}

#[test]
fn taps_are_raised_from_the_last_and_lowered() {
    let supertap = Supertap::default();
    let more = supertap.with_setting("taps", &SettingChange::Whole(4)).unwrap();
    let names: Vec<_> = more.inputs().iter().map(|input| input.name).collect();
    assert!(names.contains(&"tap 4 pan"));
    assert_eq!(more.outputs().len(), 5);
    // The third is the second an eighth of a second later, on the other side.
    let rests: Vec<_> = more.inputs().iter().map(|input| (input.name, input.rest)).collect();
    let rest = |name| rests.iter().find(|(n, _)| *n == name).unwrap().1;
    assert_eq!(rest("tap 3 time"), 0.5);
    assert_eq!(rest("tap 3 pan"), -0.5);
    let fewer = more.with_setting("taps", &SettingChange::Whole(1)).unwrap();
    assert_eq!(fewer.outputs().len(), 2);
    assert_eq!(
        supertap.with_setting("taps", &SettingChange::Whole(65)).err(),
        Some(EditError::OutOfRange)
    );
    assert!(supertap.with_setting("tap 2 reverse", &SettingChange::Switch(true)).is_ok());
    assert!(supertap.with_setting("tap 2 filter", &SettingChange::Choice(1)).is_ok());
    assert_eq!(
        supertap.with_setting("tap 3 reverse", &SettingChange::Switch(true)).err(),
        Some(EditError::NoSuchSetting)
    );
}

/// An impulse through `supertap`, with the dry as it is; the whole rendering.
fn rendered(supertap: Supertap, played: &[Event]) -> calmsynth_render::Rendered {
    let (mut patch, impulse) = with_impulse();
    let taps = patch.add(supertap);
    let output = patch.output();
    patch.connect(impulse.port(0), taps.port(Supertap::AUDIO)).unwrap();
    patch.connect(taps.port(0), output.port(0)).unwrap();
    render(&patch, CONFIG, &[3000], played)
}

/// Whether `late` is `early` `by` samples later, within `within`, and silent before.
fn later_by(early: &[f32], late: &[f32], by: usize, within: f32) {
    assert!(late[..by].iter().all(|&s| s == 0.0));
    for (at, (&e, &l)) in early.iter().zip(&late[by..]).enumerate() {
        assert!((e - l).abs() < within, "at {at}: {e} and {l}");
    }
}

#[test]
fn the_latency_is_a_setting_in_seconds_and_refuses_what_is_out_of_range() {
    let supertap = Supertap::default();
    assert_eq!(supertap.latency(&CONFIG), 0);
    let late = supertap.with_setting("latency", &SettingChange::Number(0.01)).unwrap();
    assert_eq!(late.latency(&CONFIG), 480);
    assert!(late.with_setting("latency", &SettingChange::Number(0.0)).is_ok());
    for wrong in [0.0005, -1.0, 31.0] {
        assert_eq!(
            supertap.with_setting("latency", &SettingChange::Number(wrong)).err(),
            Some(EditError::OutOfRange)
        );
    }
}

#[test]
fn with_a_latency_the_dry_and_the_forward_taps_are_that_late_and_their_repeats_as_spaced() {
    let supertap = Supertap {
        taps: vec![Tap { feedback: -6.0, ..open(0.01) }, Tap { pan: 0.5, ..open(0.0137) }],
        dry: 0.0,
        ..Supertap::default()
    };
    let early = rendered(supertap.clone(), &[pressed(0)]);
    let late = rendered(Supertap { latency: 0.01, ..supertap }, &[pressed(0)]);
    assert_eq!(late.latency, 480);
    later_by(&early.left, &late.left, 480, 1e-5);
    later_by(&early.right, &late.right, 480, 1e-5);
}

#[test]
fn a_reversed_tap_as_long_as_the_latency_is_unchanged_and_a_shorter_one_is_later_by_the_rest() {
    // Made up by the host, a piece then sounds over the window it came from.
    let reversed = |time: f32, latency: f64| Supertap {
        taps: vec![Tap { reverse: true, feedback: -6.0, ..open(time) }],
        dry: -120.0,
        latency,
        ..Supertap::default()
    };
    let played = [pressed(0), pressed(700)];
    let early = rendered(reversed(0.01, 0.0), &played);
    let late = rendered(reversed(0.01, 0.01), &played);
    later_by(&early.left, &late.left, 0, 1e-4);
    let early = rendered(reversed(0.005, 0.0), &played);
    let late = rendered(reversed(0.005, 0.01), &played);
    // The heard reading is 240 later; what goes back is not, so the repeats keep their place.
    later_by(&early.left, &late.left, 240, 1e-4);
}

#[test]
fn a_synced_supertap_s_latency_does_not_follow_the_tempo() {
    let (mut patch, impulse) = with_impulse();
    let taps = patch.add(Supertap {
        taps: vec![Tap { reverse: true, ..open(0.005) }],
        latency: 0.01,
        ..Supertap::default()
    });
    patch.set_tempo_synced(taps, true).unwrap();
    let output = patch.output();
    patch.connect(impulse.port(0), taps.port(Supertap::AUDIO)).unwrap();
    patch.connect(taps.port(0), output.port(0)).unwrap();
    let tempo = Event {
        at: 0,
        played: Played::Tempo { bpm: 140.0 },
    };
    let rendered = render(&patch, CONFIG, &[2000], &[tempo, pressed(0)]);
    assert_eq!(rendered.latency, 480);
    // The dry impulse, held back by the latency alone.
    assert!((rendered.left[480] - 1.0).abs() < 1e-6, "{}", rendered.left[480]);
}

#[test]
fn a_supertap_with_a_latency_is_the_same_in_any_blocks_and_as_the_reference_has_it() {
    for tape in [Tape::Separate, Tape::One] {
        let mut patch = swinging(tape);
        let taps = patch.modules().find(|(_, spec)| spec.name() == "supertap").unwrap().0;
        let spec = patch.module(taps).unwrap();
        let late = spec.with_setting("latency", &SettingChange::Number(0.015)).unwrap();
        patch.replace(taps, late).unwrap();
        let played = [pressed(0), pressed(1500)];
        let whole = render(&patch, CONFIG, &[4800], &played).both();
        let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 700, 4003], &played).both();
        assert_same_bits(&whole, &cut);
        let reference = render_one_sample_at_a_time(&patch, CONFIG, 4800, &played).concat();
        assert_same_bits(&whole, &reference);
    }
}
