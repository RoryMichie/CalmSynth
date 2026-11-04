//! The classic FM kit: one operator is a sine, two make the sidebands the index says, fixed
//! operators ignore the note, feedback bends the wave, a phase input in cycles is an index of
//! two pi, the operators setting grows and shrinks the ports, and the kit gives the same bits
//! in any blocks and as the reference has it.

use std::sync::Arc;

use calmsynth_engine::modules::{Destination, FmKit, FmWave, Operator, Oscillator, Shape};
use calmsynth_engine::settings::{SettingChange, SettingValue};
use calmsynth_engine::{Document, EditError, EngineConfig, Event, ModuleSpec, Played};
use calmsynth_patchfile::{from_text, load, save, to_text};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const CONFIG: EngineConfig = EngineConfig { sample_rate: 48_000.0 };

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

/// A kit alone into the output, played at `key` for `samples`, the left channel.
fn play(kit: FmKit, key: u8, samples: usize) -> Vec<f32> {
    let mut patch = Document::new();
    let kit = patch.add(kit);
    let output = patch.output();
    patch.connect(kit.port(FmKit::AUDIO), output.port(0)).unwrap();
    render(&patch, CONFIG, &[samples], &[pressed(0, key)]).left
}

/// The amplitude of a sine at `hertz` in `samples`, which hold a whole number of its cycles.
fn amplitude(samples: &[f32], hertz: f64) -> f64 {
    let n = samples.len() as f64;
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (i, &s) in samples.iter().enumerate() {
        let angle = 2.0 * std::f64::consts::PI * hertz * i as f64 / CONFIG.sample_rate;
        re += f64::from(s) * angle.cos();
        im -= f64::from(s) * angle.sin();
    }
    2.0 * (re * re + im * im).sqrt() / n
}

fn worst(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max)
}

/// A pitch in semitones from 440 Hz that plays `hertz` on the A above middle C.
fn pitch_for(hertz: f64) -> f32 {
    (12.0 * (hertz / 440.0).log2()) as f32
}

#[test]
fn one_operator_at_full_index_is_the_sine_oscillator() {
    let kit = play(FmKit::stack(1), 69, 4800);
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::ratio(1.0).shaped(Shape::Sine));
    let output = patch.output();
    patch.connect(sine.port(0), output.port(0)).unwrap();
    let sine = render(&patch, CONFIG, &[4800], &[pressed(0, 69)]).left;
    assert!(worst(&kit, &sine) < 1e-6, "{}", worst(&kit, &sine));
}

#[test]
fn two_operators_make_the_sidebands_the_index_says() {
    // A carrier at 480 Hz under a modulator at three times it, 1440 Hz, at an index of 1: the
    // carrier is left at J0(1), the first sidebands at J1(1), the second at J2(1). The sideband
    // below at -960 Hz folds to 960, where nothing else lies, and the one at -2400 to 2400.
    let mut kit = FmKit::stack(2);
    kit.pitch = pitch_for(480.0);
    kit.operators[1].ratio = 3.0;
    kit.operators[1].index = 1.0;
    let out = play(kit, 69, 4800);
    let (j0, j1, j2) = (0.7652, 0.4401, 0.1149);
    for (hertz, expected) in [(480.0, j0), (1920.0, j1), (960.0, j1), (3360.0, j2), (2400.0, j2)] {
        let got = amplitude(&out, hertz);
        assert!((got - expected).abs() < 0.01, "{hertz} Hz: {got} for {expected}");
    }
}

#[test]
fn a_fixed_operator_plays_its_frequency_whatever_the_note() {
    let mut kit = FmKit::stack(1);
    kit.operators[0].fixed = true;
    kit.operators[0].frequency = 1000.0;
    let low = play(kit.clone(), 40, 4800);
    let high = play(kit, 80, 4800);
    assert_same_bits(&low, &high);
    assert!((amplitude(&low, 1000.0) - 1.0).abs() < 0.01, "{}", amplitude(&low, 1000.0));
}

#[test]
fn feedback_bends_a_sine_towards_a_saw_and_stays_finite() {
    let mut kit = FmKit::stack(1);
    kit.pitch = pitch_for(480.0);
    kit.operators[0].feedback = 1.0;
    let out = play(kit, 69, 4800);
    assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    // The second harmonic, which a sine has none of, is within 10 dB of the fundamental.
    let ratio = amplitude(&out, 960.0) / amplitude(&out, 480.0);
    assert!(ratio > 0.3, "{ratio}");
}

#[test]
fn feedback_from_another_operator_loops_through_the_stack() {
    // Algorithm 4: a chain of three with the carrier's output fed back into the top. Finite,
    // and not what the chain gives without it.
    let mut kit = FmKit::stack(3);
    kit.operators[2].feedback_from = 0;
    kit.operators[2].feedback = 0.5;
    let looped = play(kit.clone(), 57, 4800);
    kit.operators[2].feedback = 0.0;
    let plain = play(kit, 57, 4800);
    assert!(looped.iter().all(|s| s.is_finite()));
    assert!(worst(&looped, &plain) > 0.01);
}

#[test]
fn a_phase_input_in_cycles_is_an_index_of_two_pi() {
    // Inside: a modulator at three times the pitch at an index of 2 pi. Outside: a sine
    // oscillator at the same ratio, swinging one cycle either way, into the carrier's phase.
    let mut inside = FmKit::stack(2);
    inside.operators[1].ratio = 3.0;
    inside.operators[1].index = std::f32::consts::TAU;
    let inside = play(inside, 69, 4800);
    let mut patch = Document::new();
    let kit = patch.add(FmKit::stack(1));
    let modulator = patch.add(Oscillator::ratio(3.0).shaped(Shape::Sine));
    let output = patch.output();
    patch.connect(modulator.port(0), kit.port(FmKit::phase(0))).unwrap();
    patch.connect(kit.port(FmKit::AUDIO), output.port(0)).unwrap();
    let outside = render(&patch, CONFIG, &[4800], &[pressed(0, 69)]).left;
    assert!(worst(&inside, &outside) < 1e-3, "{}", worst(&inside, &outside));
}

#[test]
fn the_operators_setting_grows_and_shrinks_the_kit() {
    let mut patch = Document::new();
    let kit = patch.add(FmKit::stack(2));
    let output = patch.output();
    let spec = patch.module(kit).unwrap();
    assert_eq!(spec.own_inputs().len(), 2 + 2 * FmKit::PORTS);
    assert_eq!(spec.outputs().len(), 3);
    // Three: the new one feeds operator 2, and may feed only the output or an operator below.
    let three = spec.with_setting("operators", &SettingChange::Whole(3)).unwrap();
    assert_eq!(three.own_inputs().len(), 2 + 3 * FmKit::PORTS);
    assert_eq!(three.outputs()[3].name, "operator 3");
    assert_eq!(three.outputs()[3].category, "operator 3");
    assert_eq!(three.inputs()[FmKit::index(2)].name, "operator 3 index");
    assert_eq!(three.inputs()[FmKit::index(2)].category, "operator 3");
    let destination = three.settings().into_iter().find(|s| s.name == "operator 3 destination").unwrap();
    assert_eq!(destination.category, "operator 3");
    assert!(
        matches!(destination.value, SettingValue::Choice { chosen: 2, options } if options == ["output", "operator 1", "operator 2"])
    );
    assert_eq!(
        three.with_setting("operator 3 destination", &SettingChange::Choice(3)).err(),
        Some(EditError::OutOfRange)
    );
    // Operator 1 fed back from operator 3; then two operators again, and it is fed back from
    // itself, as operator 3 is gone.
    let fed = three.with_setting("operator 1 feedback from", &SettingChange::Choice(2)).unwrap();
    let from = fed.settings().into_iter().find(|s| s.name == "operator 1 feedback from").unwrap();
    assert!(
        matches!(from.value, SettingValue::Choice { chosen: 2, options } if options == ["itself", "operator 2", "operator 3"])
    );
    let two = fed.with_setting("operators", &SettingChange::Whole(2)).unwrap();
    let from = two.settings().into_iter().find(|s| s.name == "operator 1 feedback from").unwrap();
    assert!(matches!(from.value, SettingValue::Choice { chosen: 0, .. }));
    // With operator 3's output connected, the kit may not shrink.
    patch.replace(kit, three.clone()).unwrap();
    patch.connect(kit.port(FmKit::out(2)), output.port(0)).unwrap();
    let fewer = patch.module(kit).unwrap().with_setting("operators", &SettingChange::Whole(2)).unwrap();
    assert_eq!(patch.replace(kit, fewer), Err(EditError::DifferentPorts));
    let _: Arc<dyn ModuleSpec> = three;
}

#[test]
fn a_kit_fed_back_from_an_operator_the_file_adds_later_saves_and_loads_the_same() {
    // The file's settings are alphabetical: "operator 1 feedback from" naming operator 3 comes
    // before "operators" makes three, and must wait for it.
    let mut patch = Document::new();
    let mut spec = FmKit::stack(3);
    spec.operators[0].feedback_from = 2;
    spec.operators[0].feedback = 0.4;
    spec.operators[2].destination = Destination::Operator(0);
    spec.operators[1].fixed = true;
    let kit = patch.add(spec);
    let output = patch.output();
    patch.connect(kit.port(FmKit::AUDIO), output.port(0)).unwrap();
    let saved = save(&patch, None);
    let loaded = load(&from_text(&to_text(&saved)).unwrap()).unwrap();
    assert_eq!(save(&loaded, None), saved);
    let played = [pressed(0, 57)];
    assert_same_bits(
        &render(&loaded, CONFIG, &[4800], &played).both(),
        &render(&patch, CONFIG, &[4800], &played).both(),
    );
}

#[test]
fn the_kit_is_the_same_in_any_blocks() {
    let mut patch = Document::new();
    let mut spec = FmKit::stack(3);
    spec.operators[2].feedback = 0.7;
    spec.operators[2].feedback_from = 1;
    spec.operators[1].ratio = 1.5;
    let carrier = Operator { destination: Destination::Output, ..spec.operators[0] };
    spec = spec.with_operator(0, carrier);
    let kit = patch.add(spec);
    let lfo = patch.add(Oscillator::hertz(3.0));
    let modulator = patch.add(Oscillator::ratio(2.0).shaped(Shape::Triangle));
    let output = patch.output();
    patch.connect(lfo.port(0), kit.port(FmKit::index(1))).unwrap();
    patch.connect(modulator.port(0), kit.port(FmKit::phase(0))).unwrap();
    patch.connect(kit.port(FmKit::AUDIO), output.port(0)).unwrap();
    patch.connect(kit.port(FmKit::out(2)), output.port(0)).unwrap();
    let played = [pressed(0, 45), pressed(1000, 67), pressed(2500, 52)];
    let whole = render(&patch, CONFIG, &[4800], &played).both();
    let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 700, 4003], &played).both();
    assert_same_bits(&whole, &cut);
}

/// One operator reading `wave` at `hertz`, a tenth of a second.
fn wave_at(wave: FmWave, hertz: f64) -> Vec<f32> {
    let mut kit = FmKit::stack(1);
    kit.pitch = pitch_for(hertz);
    kit.operators[0].wave = wave;
    play(kit, 69, 4800)
}

#[test]
fn the_saw_and_pulses_have_their_harmonics_and_no_offset() {
    // A jump of h at a pulse of width w gives harmonic n at 2 h sin(pi n w) / (pi n); a saw's
    // jump of 2, 2 / (pi n). Their averages are 0, and they keep within -1 and 1.
    use std::f64::consts::PI;
    let pulse = |w: f64| move |n: f64| 2.0 / (1.0 - w) * (PI * n * w).sin().abs() / (PI * n);
    let waves: [(FmWave, Box<dyn Fn(f64) -> f64>); 4] = [
        (FmWave::Saw, Box::new(|n: f64| 2.0 / (PI * n))),
        (FmWave::Square, Box::new(pulse(0.5))),
        (FmWave::QuarterPulse, Box::new(pulse(0.25))),
        (FmWave::TenthPulse, Box::new(pulse(0.1))),
    ];
    for (wave, expected) in waves {
        let out = wave_at(wave, 100.0);
        let mean = out.iter().map(|&s| f64::from(s)).sum::<f64>() / out.len() as f64;
        assert!(mean.abs() < 1e-3, "{wave:?}: an average of {mean}");
        assert!(out.iter().all(|s| s.abs() <= 1.0 + 1e-6), "{wave:?} goes past 1");
        for n in 1..=5 {
            let got = amplitude(&out, 100.0 * n as f64);
            let want = expected(n as f64);
            assert!((got - want).abs() < 0.01, "{wave:?} harmonic {n}: {got} for {want}");
        }
    }
}

#[test]
fn the_saw_aliases_far_less_than_a_plain_one() {
    // At 4500 Hz the tenth harmonic, 45 kHz, folds to 3 kHz, where a plain saw has 2 / (10 pi),
    // about 0.064, and nothing else lies.
    let out = wave_at(FmWave::Saw, 4500.0);
    let folded = amplitude(&out, 3000.0);
    assert!(folded < 0.01, "{folded}");
}

#[test]
fn the_organs_and_shepard_tone_have_their_harmonics_and_none_past_half_the_rate() {
    let organ = wave_at(FmWave::Organ, 200.0);
    let fundamental = amplitude(&organ, 200.0);
    for n in 2..=4 {
        let got = amplitude(&organ, 200.0 * n as f64);
        assert!((got - fundamental).abs() < 1e-3, "harmonic {n}: {got} for {fundamental}");
    }
    assert!(amplitude(&organ, 1000.0) < 1e-3);
    for wave in [FmWave::Organ, FmWave::FullOrgan, FmWave::Shepard] {
        let out = wave_at(wave, 200.0);
        let peak = out.iter().fold(0.0f32, |a, s| a.max(s.abs()));
        assert!(peak > 0.98 && peak <= 1.0 + 1e-5, "{wave:?} peaks at {peak}");
    }
    let shepard = wave_at(FmWave::Shepard, 200.0);
    let (lowest, middle) = (amplitude(&shepard, 200.0), amplitude(&shepard, 1600.0));
    assert!(middle > 4.0 * lowest, "{middle} and {lowest}");
    assert!(amplitude(&shepard, 600.0) < 1e-3);
    // At 7 kHz the organ's fourth harmonic, 28 kHz, is left out, so nothing folds to 20 kHz.
    let high = wave_at(FmWave::Organ, 7000.0);
    assert!(amplitude(&high, 20_000.0) < 1e-3, "{}", amplitude(&high, 20_000.0));
}
