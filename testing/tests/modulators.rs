//! The envelope's modes and end, modulators giving out sound, and the modules of comparing,
//! arithmetic, logic, counting, chance, and chaos.

use calmsynth_engine::gestures;
use calmsynth_engine::modules::{
    Comparator, Counter, Envelope, EnvelopeCurves, EnvelopeMode, Logic, LogicOperator, Lorenz, Math, MathOperator,
    Oscillator, ProbabilityGate, Retrigger, Shape,
};
use calmsynth_engine::{Document, End, EngineConfig, Event, ModuleId, Played, Voicing};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

fn pressed(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Pressed { key, velocity: 1.0 },
    }
}

fn released(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Released { key },
    }
}

/// Attack in 48 samples, decay for 480 towards `sustain`, release in 480.
fn envelope(mode: EnvelopeMode, sustain: f32) -> Envelope {
    Envelope {
        attack: 0.001,
        decay: 0.01,
        sustain,
        release: 0.01,
        retrigger: Retrigger::EveryNote,
        mode,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::EXPONENTIAL,
    }
}

/// What `port` of the one module a patch is built around gives out, heard at the output.
fn heard(patch: &mut Document, from: End, samples: usize, played: &[Event]) -> Vec<f32> {
    let output = patch.output();
    patch.connect(from, output.port(0)).unwrap();
    render(patch, CONFIG, &[samples], played).left
}

fn envelope_heard(mode: EnvelopeMode, sustain: f32, port: usize, played: &[Event]) -> Vec<f32> {
    let mut patch = Document::new();
    let envelope = patch.add(envelope(mode, sustain));
    heard(&mut patch, envelope.port(port), 4800, played)
}

/// A square of `hertz` swinging from -1 to 1, which a gate hears open for its upper half.
fn square(patch: &mut Document, hertz: f64) -> ModuleId {
    patch.add(Oscillator::hertz(hertz).shaped(Shape::Square))
}

#[test]
fn a_modulator_connected_to_sound_goes_straight_in() {
    let mut patch = Document::new();
    let envelope = patch.add(envelope(EnvelopeMode::Gated, 0.5));
    let output = patch.output();
    gestures::connect(&mut patch, envelope.port(Envelope::LEVEL), output.port(0)).unwrap();
    assert!(patch.modules().all(|(_, spec)| !spec.is_modulation()));
}

#[test]
fn a_one_shot_envelope_plays_attack_decay_and_release_however_short_the_gate() {
    let played = [pressed(0, 60), released(10, 60)];
    let level = envelope_heard(EnvelopeMode::OneShot, 0.5, Envelope::LEVEL, &played);
    // Full at the end of its attack, 48 steps of a 48th, give or take a sample of rounding,
    // though the key was up long before.
    let full = level.iter().position(|&l| l == 1.0).unwrap();
    assert!((47..=48).contains(&full), "{full}");
    // Near the sustain level after its decay, then released to nothing.
    assert!((level[full + 479] - 0.5).abs() < 0.01, "{}", level[full + 479]);
    let rest = level.iter().rposition(|&l| l != 0.0).unwrap() + 1;
    assert!((900..1200).contains(&rest), "{rest}");
    // The end is 1 for the one sample it came to rest at.
    let end = envelope_heard(EnvelopeMode::OneShot, 0.5, Envelope::END, &played);
    let ends: Vec<usize> = (0..end.len()).filter(|&at| end[at] != 0.0).collect();
    assert_eq!(ends, [rest]);
    assert_eq!(end[rest], 1.0);
}

#[test]
fn a_gated_envelope_holds_at_its_sustain_until_the_gate_closes() {
    let played = [pressed(0, 60), released(3000, 60)];
    let level = envelope_heard(EnvelopeMode::Gated, 0.5, Envelope::LEVEL, &played);
    assert!((level[2999] - 0.5).abs() < 1e-3);
    assert!(level[3000..3100].iter().all(|&l| l < 0.5));
}

#[test]
fn a_looping_envelope_attacks_again_after_each_decay_while_the_gate_is_open() {
    let played = [pressed(0, 60), released(3000, 60)];
    let level = envelope_heard(EnvelopeMode::Looping, 0.0, Envelope::LEVEL, &played);
    // A cycle of 48 samples of attack and 480 of decay: full at 47, and again each 528 or so
    // after, as each attack starts from where the decay left it.
    let peaks: Vec<usize> = (0..3000).filter(|&at| level[at] == 1.0).collect();
    assert_eq!(peaks.len(), 6, "{peaks:?}");
    for pair in peaks.windows(2) {
        assert!((520..=530).contains(&(pair[1] - pair[0])), "{peaks:?}");
    }
    // Released with the key, and at rest well before the end.
    assert!(level[4000..].iter().all(|&l| l == 0.0));
}

#[test]
fn a_comparator_opens_at_b_and_closes_only_past_its_hysteresis() {
    // a is a slow sine, b rests at 0.5: open while the sine is at 0.5 or above, closed once it
    // is below 0.4.
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(10.0));
    let compare = patch.add(Comparator { hysteresis: 0.1 });
    patch.set_rest(compare.port(Comparator::B), 0.5).unwrap();
    gestures::connect(&mut patch, sine.port(0), compare.port(Comparator::A)).unwrap();
    let out = heard(&mut patch, compare.port(0), 4800, &[]);
    let mut plain = Document::new();
    let sine = plain.add(Oscillator::hertz(10.0));
    let sine = heard(&mut plain, sine.port(0), 4800, &[]);
    for at in 1..4800 {
        let (was, now) = (out[at - 1] == 1.0, out[at] == 1.0);
        if now && !was {
            assert!(sine[at] >= 0.5, "opened at {at} with {}", sine[at]);
        }
        if was && !now {
            assert!(sine[at] < 0.4 && sine[at - 1] >= 0.4, "closed at {at} with {}", sine[at]);
        }
        assert!(out[at] == 0.0 || out[at] == 1.0);
    }
    assert!(out.contains(&1.0) && out.contains(&0.0));
}

fn math(operator: MathOperator, a: f32, b: f32, mix: f32) -> f32 {
    let mut patch = Document::new();
    let math = patch.add(Math { operator });
    patch.set_rest(math.port(Math::A), a).unwrap();
    patch.set_rest(math.port(Math::B), b).unwrap();
    patch.set_rest(math.port(Math::MIX), mix).unwrap();
    heard(&mut patch, math.port(0), 32, &[])[31]
}

#[test]
fn math_does_what_its_operator_says() {
    assert_eq!(math(MathOperator::Min, 0.25, -0.5, 0.0), -0.5);
    assert_eq!(math(MathOperator::Max, 0.25, -0.5, 0.0), 0.25);
    assert_eq!(math(MathOperator::Difference, 0.25, -0.5, 0.0), 0.75);
    assert_eq!(math(MathOperator::Absolute, -0.75, 0.5, 0.0), 0.75);
    assert_eq!(math(MathOperator::Crossfade, 0.0, 1.0, 0.25), 0.25);
}

#[test]
fn logic_gives_every_operator_its_truth_table() {
    // a is a square of 100 Hz and b one of 200 Hz: in each quarter of a's cycle the two are
    // open and open, open and shut, shut and open, and shut and shut.
    let quarters = |operator, invert| {
        let mut patch = Document::new();
        let (a, b) = (square(&mut patch, 100.0), square(&mut patch, 200.0));
        let logic = patch.add(Logic { operator, invert });
        gestures::connect(&mut patch, a.port(0), logic.port(Logic::A)).unwrap();
        gestures::connect(&mut patch, b.port(0), logic.port(Logic::B)).unwrap();
        let out = heard(&mut patch, logic.port(0), 480, &[]);
        [60, 180, 300, 420].map(|at| out[at])
    };
    assert_eq!(quarters(LogicOperator::And, false), [1.0, 0.0, 0.0, 0.0]);
    assert_eq!(quarters(LogicOperator::Or, false), [1.0, 1.0, 1.0, 0.0]);
    assert_eq!(quarters(LogicOperator::Xor, false), [0.0, 1.0, 1.0, 0.0]);
    assert_eq!(quarters(LogicOperator::A, false), [1.0, 1.0, 0.0, 0.0]);
    assert_eq!(quarters(LogicOperator::And, true), [0.0, 1.0, 1.0, 1.0]);
    assert_eq!(quarters(LogicOperator::A, true), [0.0, 0.0, 1.0, 1.0]);
}

#[test]
fn a_counter_lets_through_one_in_every_count_and_starts_again_at_a_reset() {
    // A trigger of 100 Hz, open for its upper half: ten openings in 4800 samples.
    let mut patch = Document::new();
    let clock = square(&mut patch, 100.0);
    let counter = patch.add(Counter { count: 3 });
    gestures::connect(&mut patch, clock.port(0), counter.port(Counter::TRIGGER)).unwrap();
    let out = heard(&mut patch, counter.port(Counter::OUT), 4800, &[]);
    // Openings 0, 3, 6, and 9 pass, each for as long as the trigger is open.
    let open: Vec<usize> = (0..10).filter(|n| out[480 * n + 120] == 1.0).collect();
    assert_eq!(open, [0, 3, 6, 9]);
    assert!((0..10).all(|n| out[480 * n + 360] == 0.0));

    let mut patch = Document::new();
    let clock = square(&mut patch, 100.0);
    let counter = patch.add(Counter { count: 3 });
    gestures::connect(&mut patch, clock.port(0), counter.port(Counter::TRIGGER)).unwrap();
    let step = heard(&mut patch, counter.port(Counter::STEP), 4800, &[]);
    let steps: Vec<f32> = (0..4).map(|n| step[480 * n + 120]).collect();
    assert_eq!(steps, [0.0, 0.5, 1.0, 0.0]);
}

#[test]
fn a_counter_reset_makes_the_next_opening_the_first() {
    // Reset by a square of 50 Hz whose openings fall with every other of the trigger's: every
    // opening that follows a reset passes, whatever the count.
    let mut patch = Document::new();
    let clock = square(&mut patch, 100.0);
    let reset = square(&mut patch, 50.0);
    let counter = patch.add(Counter { count: 5 });
    gestures::connect(&mut patch, clock.port(0), counter.port(Counter::TRIGGER)).unwrap();
    gestures::connect(&mut patch, reset.port(0), counter.port(Counter::RESET)).unwrap();
    let out = heard(&mut patch, counter.port(Counter::OUT), 4800, &[]);
    let open: Vec<usize> = (0..10).filter(|n| out[480 * n + 120] == 1.0).collect();
    assert_eq!(open, [0, 2, 4, 6, 8]);
}

fn chance(probability: f32) -> (usize, usize) {
    let mut patch = Document::new();
    let clock = square(&mut patch, 100.0);
    let gate = patch.add(ProbabilityGate { probability });
    gestures::connect(&mut patch, clock.port(0), gate.port(ProbabilityGate::TRIGGER)).unwrap();
    let a = heard(&mut patch.clone(), gate.port(0), 48_000, &[]);
    let b = heard(&mut patch, gate.port(1), 48_000, &[]);
    let count = |out: &[f32]| (0..100).filter(|n| out[480 * n + 120] == 1.0).count();
    // Never both, and while the trigger is shut, neither.
    assert!((0..48_000).all(|at| a[at] + b[at] <= 1.0));
    assert!((0..100).all(|n| a[480 * n + 360] == 0.0 && b[480 * n + 360] == 0.0));
    (count(&a), count(&b))
}

#[test]
fn a_probability_gate_sends_each_opening_one_way_by_its_probability() {
    assert_eq!(chance(0.0), (0, 100));
    assert_eq!(chance(1.0), (100, 0));
    let (a, b) = chance(0.5);
    assert_eq!(a + b, 100);
    assert!((30..=70).contains(&a), "{a}");
}

fn lorenz(speed: f32, voicing: Voicing, played: &[Event], samples: usize) -> [Vec<f32>; 3] {
    [Lorenz::X, Lorenz::Y, Lorenz::Z].map(|port| {
        let mut patch = Document::new();
        let lorenz = patch.add(Lorenz { speed });
        patch.set_voicing(lorenz, voicing).unwrap();
        heard(&mut patch, lorenz.port(port), samples, played)
    })
}

#[test]
fn lorenz_wanders_within_its_range_and_stands_still_at_no_speed() {
    let [x, y, z] = lorenz(4.0, Voicing::Global, &[], 480_000);
    for (name, out) in [("x", &x), ("y", &y), ("z", &z)] {
        assert!(out.iter().all(|s| s.abs() <= 1.3), "{name} left its range");
        // It goes somewhere: across most of its range over ten seconds.
        let (low, high) = out.iter().fold((f32::MAX, f32::MIN), |(l, h), &s| (l.min(s), h.max(s)));
        assert!(high - low > 0.8, "{name} from {low} to {high}");
    }
    // x crosses from one lobe to the other now and then, and not like a clock.
    let crossings: Vec<usize> = (1..x.len()).filter(|&at| (x[at - 1] < 0.0) != (x[at] < 0.0)).collect();
    assert!(crossings.len() > 10, "{}", crossings.len());
    let gaps: Vec<usize> = crossings.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(gaps.iter().max().unwrap() > &(2 * gaps.iter().min().unwrap()));

    let [still, ..] = lorenz(0.0, Voicing::Global, &[], 480);
    assert!(still.iter().all(|&s| s == still[0]));
}

#[test]
fn lorenz_per_voice_wanders_its_own_way_in_every_voice() {
    // Two notes held, their x apart after a while though they start a hair apart.
    let one = lorenz(8.0, Voicing::PerVoice, &[pressed(0, 60)], 96_000);
    let two = lorenz(8.0, Voicing::PerVoice, &[pressed(0, 60), pressed(0, 64)], 96_000);
    // The second voice alone is the sum less the first.
    let apart = (48_000..96_000)
        .filter(|&at| (two[0][at] - one[0][at] - one[0][at]).abs() > 0.1)
        .count();
    assert!(apart > 10_000, "{apart}");
}
