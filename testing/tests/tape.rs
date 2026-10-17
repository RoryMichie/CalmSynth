//! The tape: a quiet sound through at its level, saturation rising with drive and falling with
//! bias, the head's losses and bump where its response puts them, wow and flutter within their
//! depths, its latency, the same in any blocks, and loud noise kept finite.

use calmsynth_dsp::oversample::Factor;
use calmsynth_engine::modules::{Gain, Noise, NoiseColour, Oscillator, TapeMachine};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleSpec, Played};
use calmsynth_patchfile::{from_text, load, save, to_text};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const CONFIG: EngineConfig = EngineConfig { sample_rate: 48_000.0 };

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

/// A sine of `hertz` at `amplitude` through `tape`, for so many samples.
fn through(tape: TapeMachine, hertz: f64, amplitude: f32, samples: usize) -> Vec<f32> {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(hertz));
    let gain = patch.add(Gain { amplitude });
    let tape = patch.add(tape);
    let output = patch.output();
    patch.connect(sine.port(0), gain.port(0)).unwrap();
    patch.connect(gain.port(0), tape.port(0)).unwrap();
    patch.connect(tape.port(0), output.port(0)).unwrap();
    render(&patch, CONFIG, &[samples], &[pressed(0, 69)]).left
}

/// The amplitude of `hertz` in the last `seconds` of `heard`, over whole cycles.
fn amplitude(heard: &[f32], hertz: f64, seconds: f64) -> f64 {
    let rate = CONFIG.sample_rate;
    let cycles = (seconds * hertz).floor().max(1.0);
    let n = (cycles * rate / hertz).round() as usize;
    let tail = &heard[heard.len() - n..];
    let (mut re, mut im) = (0.0, 0.0);
    for (k, &x) in tail.iter().enumerate() {
        let phase = std::f64::consts::TAU * hertz * k as f64 / rate;
        re += f64::from(x) * phase.cos();
        im += f64::from(x) * phase.sin();
    }
    2.0 * (re * re + im * im).sqrt() / n as f64
}

fn db(x: f64) -> f64 {
    20.0 * x.log10()
}

/// Clean: no wow, flutter, spacing, or bump.
fn clean() -> TapeMachine {
    TapeMachine { wow: 0.0, flutter: 0.0, spacing: 0.0, bump: 0.0, ..TapeMachine::default() }
}

/// The frequency of each cycle of `heard`, from one rising crossing of nothing to the next.
fn cycles(heard: &[f32]) -> Vec<f64> {
    let rate = CONFIG.sample_rate;
    let mut crossings = Vec::new();
    for n in 1..heard.len() {
        let (a, b) = (f64::from(heard[n - 1]), f64::from(heard[n]));
        if a < 0.0 && b >= 0.0 {
            crossings.push((n - 1) as f64 + a / (a - b));
        }
    }
    crossings.windows(2).map(|w| rate / (w[1] - w[0])).collect()
}

#[test]
fn a_quiet_sine_comes_through_at_its_own_level_at_the_middle_bias() {
    // Only the reversible part of the magnetisation follows a small field, and the makeup puts
    // it back to the level it came in at; measured 0.02 dB.
    let heard = through(clean(), 1000.0, 0.01, 24_000);
    assert!(db(amplitude(&heard, 1000.0, 0.2) / 0.01).abs() < 0.1);
}

#[test]
fn driven_harder_or_biased_lower_the_third_harmonic_rises_and_a_saturated_tape_has_a_ceiling() {
    let third = |tape: TapeMachine, level: f32| {
        let heard = through(tape, 1000.0, level, 24_000);
        db(amplitude(&heard, 3000.0, 0.2) / amplitude(&heard, 1000.0, 0.2))
    };
    // Measured -50.0 dB at a tenth, -20.7 at full level; -27.8 at a tenth with no bias.
    assert!(third(clean(), 0.1) < -45.0);
    assert!(third(clean(), 1.0) > -24.0);
    assert!(third(TapeMachine { drive: 12.0, ..clean() }, 0.1) > third(clean(), 0.1) + 10.0);
    assert!(third(TapeMachine { bias: 0.0, ..clean() }, 0.1) > third(clean(), 0.1) + 15.0);
    // Saturated, the magnetisation is 1, raised by the makeup to 1.32, and the halfbands and
    // the head loss ring at the corners of what is nearly a square: measured 1.47.
    let heard = through(TapeMachine { drive: 24.0, ..clean() }, 1000.0, 1.0, 24_000);
    let peak = heard.iter().fold(0f32, |m, s| m.max(s.abs()));
    assert!((1.3..1.5).contains(&peak), "{peak}");
}

#[test]
fn the_head_loses_what_its_spacing_says_more_at_a_slower_speed() {
    // Against the same tape with the head on it, so that the gap and the saturation cancel:
    // 54.6 dB for each wavelength of spacing, 10 kHz being 19.05 micrometres at 7.5 inches a
    // second and 38.1 at 15.
    let lost = |speed: f32, spacing: f32| {
        let level = |spacing| {
            amplitude(&through(TapeMachine { speed, spacing, ..clean() }, 10_000.0, 0.01, 24_000), 10_000.0, 0.2)
        };
        db(level(spacing) / level(0.0))
    };
    assert!((lost(7.5, 5.0) + 54.6 * 5.0 / 19.05).abs() < 1.0);
    assert!((lost(15.0, 5.0) + 54.6 * 5.0 / 38.1).abs() < 1.0);
    assert!((lost(7.5, 1.0) + 54.6 / 19.05).abs() < 0.5);
}

#[test]
fn the_bump_lifts_the_bass_where_the_head_favours_it() {
    // 7 mm on tape at 7.5 inches a second is 27.2 Hz.
    let level = |bump: f32| amplitude(&through(TapeMachine { bump, ..clean() }, 27.2, 0.01, 96_000), 27.2, 1.0);
    assert!((db(level(6.0) / level(0.0)) - 6.0).abs() < 0.5);
}

#[test]
fn wow_and_flutter_bend_the_pitch_within_their_depths() {
    // The most each cycle of a 1 kHz sine is off its pitch in eight seconds: wow's swings each
    // peak at its depth times its wandering rate over its rate, from 0.75 to 1.25 of it,
    // measured 1.22; flutter's three sines add to its depth at most, measured 0.90 of it.
    let most = |tape: TapeMachine| {
        let heard = through(tape, 1000.0, 0.1, 48_000 * 8);
        cycles(&heard[4_800..]).iter().map(|f| (f / 1000.0 - 1.0).abs() * 100.0).fold(0.0, f64::max)
    };
    let wow = most(TapeMachine { wow: 1.0, ..clean() });
    assert!((0.75..1.26).contains(&wow), "{wow}");
    let flutter = most(TapeMachine { flutter: 0.5, ..clean() });
    assert!((0.35..0.51).contains(&flutter), "{flutter}");
    assert!(most(clean()) < 0.01);
}

#[test]
fn not_oversampled_it_is_late_by_its_latency_exactly() {
    // The head loss's half length and the transport's sample: 33 at 48 kHz. Oversampled, the
    // halfbands add a few samples more, as the distortion's do, which are not declared.
    let tape = TapeMachine { oversampling: Factor::One, ..clean() };
    assert_eq!(tape.latency(&CONFIG), 33);
    let heard = through(tape, 1000.0, 0.01, 4_800);
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(1000.0));
    let output = patch.output();
    patch.connect(sine.port(0), output.port(0)).unwrap();
    let direct = render(&patch, CONFIG, &[4_800], &[pressed(0, 69)]).left;
    let error = |lag: usize| -> f64 {
        (2_000..4_000).map(|n| (f64::from(heard[n]) * 100.0 - f64::from(direct[n - lag])).powi(2)).sum()
    };
    let best = (0..64).min_by(|&a, &b| error(a).total_cmp(&error(b))).unwrap();
    assert_eq!(best, 33);
}

#[test]
fn moved_by_modulators_it_is_the_same_bits_however_it_is_played() {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(220.0));
    let tape = patch.add(TapeMachine { wow: 1.0, flutter: 0.3, spacing: 3.0, drive: 6.0, ..TapeMachine::default() });
    let output = patch.output();
    patch.connect(sine.port(0), tape.port(0)).unwrap();
    patch.connect(tape.port(0), output.port(0)).unwrap();
    let mover = patch.add(Oscillator::hertz(3.0));
    for port in [TapeMachine::SPEED, TapeMachine::SPACING, TapeMachine::DRIVE, TapeMachine::WOW_RATE, TapeMachine::BIAS]
    {
        patch.modulate(mover.port(0), tape.port(port), 0.0, 0.5).unwrap();
    }
    let events = [pressed(0, 69)];
    let whole = render(&patch, CONFIG, &[4_096], &events).both();
    assert_same_bits(&whole, &render(&patch, CONFIG, &[8; 512], &events).both());
    let sevens: Vec<usize> = std::iter::repeat_n(7, 585).chain([1]).collect();
    assert_same_bits(&whole, &render(&patch, CONFIG, &sevens, &events).both());
    // Saved and loaded, the same.
    let saved = save(&patch, None);
    let loaded = load(&from_text(&to_text(&saved)).unwrap()).unwrap();
    assert_eq!(save(&loaded, None), saved);
    assert_same_bits(&render(&loaded, CONFIG, &[4_096], &events).both(), &whole);
}

#[test]
fn loud_noise_driven_hard_stays_finite_and_bounded() {
    let mut patch = Document::new();
    let noise = patch.add(Noise { colour: NoiseColour::White, stereo: true });
    let tape = patch.add(TapeMachine { drive: 36.0, bias: 0.0, oversampling: Factor::Eight, ..TapeMachine::default() });
    let output = patch.output();
    patch.connect(noise.port(0), tape.port(0)).unwrap();
    patch.connect(tape.port(0), output.port(0)).unwrap();
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 69)]).both();
    assert!(heard.iter().all(|s| s.is_finite() && s.abs() < 3.0));
}

#[test]
#[ignore]
fn cost() {
    for factor in [Factor::One, Factor::Two, Factor::Four, Factor::Eight] {
        let started = std::time::Instant::now();
        let heard = through(TapeMachine { oversampling: factor, ..TapeMachine::default() }, 220.0, 0.5, 48_000 * 10);
        let seconds = started.elapsed().as_secs_f64();
        println!("{factor:?}: {:.2} percent of real time ({})", seconds / 10.0 * 100.0, heard[1]);
    }
}
