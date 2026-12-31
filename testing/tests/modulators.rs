//! The envelope's modes and end, modulators giving out sound, and the modules of comparing,
//! arithmetic, logic, counting, chance, and chaos; and the function, the map, and the constant.

use calmsynth_engine::gestures;
use calmsynth_engine::modules::{
    Comparator, Constant, Counter, Envelope, EnvelopeCurves, EnvelopeMode, Function, FunctionRange, Logic,
    LogicOperator, Lookup, Lorenz, Map, Math, MathOperator, Oscillator, ProbabilityGate, Retrigger, Shape,
};
use calmsynth_engine::settings::{SettingChange, SettingValue};
use calmsynth_engine::{Document, End, EngineConfig, Event, ModuleId, ModuleSpec, Played, Voicing};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

fn released(at: usize, key: u8) -> Event {
    Event { at, played: Played::Released { key } }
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
        hold: 0.0,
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

/// A function of `text` over `range`, as the patch file works it out, given `x` at rest.
fn function(text: &str, range: FunctionRange, x: f32) -> f32 {
    let mut patch = Document::new();
    let table = calmsynth_wavetables::function(text).unwrap();
    let function = patch.add(Function::of(text, table, range));
    patch.set_rest(function.port(Function::X), x).unwrap();
    heard(&mut patch, function.port(0), 32, &[])[31]
}

#[test]
fn a_function_is_its_formula_of_x_held_to_its_range() {
    let close = |a: f32, b: f32| (a - b).abs() < 1e-4;
    assert!(close(function("x ^ 2", FunctionRange::Unipolar, 0.5), 0.25));
    assert!(close(function("1 - x", FunctionRange::Unipolar, 0.25), 0.75));
    assert!(close(function("0.0001 * 100 ^ x", FunctionRange::Unipolar, 1.0), 0.01));
    // Between two places of the table, a straight line.
    assert!(close(function("x", FunctionRange::Bipolar, -0.33333), -0.33333));
    // Outside the range the ends are held: at 0 for 0 to 1, and at -1 for -1 to 1.
    assert!(close(function("x ^ 3", FunctionRange::Unipolar, -0.5), 0.0));
    assert!(close(function("x ^ 3", FunctionRange::Bipolar, -0.5), -0.125));
    assert!(close(function("x", FunctionRange::Unipolar, 2.0), 1.0));
    // Where the formula is not a number, 0.
    assert!(close(function("sqrt(x)", FunctionRange::Bipolar, -0.5), 0.0));
    assert!(close(function("sqrt(x)", FunctionRange::Bipolar, 0.25), 0.5));
    // A switch, sharp to within a place of the table.
    assert!(close(function("if(x < 0.5, 0, 1)", FunctionRange::Unipolar, 0.49), 0.0));
    assert!(close(function("if(x < 0.5, 0, 1)", FunctionRange::Unipolar, 0.51), 1.0));
}

#[test]
fn a_function_declares_its_lowest_and_highest_over_its_range() {
    let ends = |text: &str, range| {
        let table = calmsynth_wavetables::function(text).unwrap();
        let function = Function::of(text, table, range);
        let output = &function.outputs()[0];
        (output.lowest, output.highest)
    };
    assert_eq!(ends("1 - x", FunctionRange::Unipolar), (0.0, 1.0));
    assert_eq!(ends("1 - x", FunctionRange::Bipolar), (0.0, 2.0));
    assert_eq!(ends("x ^ 2", FunctionRange::Bipolar), (0.0, 1.0));
    let (low, high) = ends("0.0001 * 100 ^ x", FunctionRange::Unipolar);
    assert!((low - 0.0001).abs() < 1e-6 && (high - 0.01).abs() < 1e-6);
    // Not a number below 0 plays as 0, which the ends count.
    assert_eq!(ends("sqrt(x) + 1", FunctionRange::Bipolar), (0.0, 2.0));
    // A new function is x, to the bit as the formula x makes it, and its setting says so.
    let identity = Function::identity();
    assert_eq!(identity.formula.1.to_vec(), calmsynth_wavetables::function("x").unwrap());
    assert_eq!((identity.outputs()[0].lowest, identity.outputs()[0].highest), (0.0, 1.0));
    assert!(matches!(&identity.settings()[0].value, SettingValue::Formula { text, .. } if text == "x"));
    // A range set changes the ends, keeping the formula.
    let bipolar = identity.with_setting("range", &SettingChange::Choice(0)).unwrap();
    assert_eq!((bipolar.outputs()[0].lowest, bipolar.outputs()[0].highest), (-1.0, 1.0));
    // A table of the wrong length is refused.
    assert!(
        identity
            .with_setting("formula", &SettingChange::Formula(std::sync::Arc::from(vec![0.0; 3]), "x".into()))
            .is_err()
    );
}

/// A function of `text` with its program beside its table, as the patch file and the
/// controller's edits make it, with its range, memory, and reset set by their words.
fn running(text: &str, range: &str, memory: &str, reset: &str) -> std::sync::Arc<dyn ModuleSpec> {
    use calmsynth_engine::settings::FormulaAbout;
    let table = calmsynth_wavetables::function(text).unwrap();
    let change = calmsynth_patchfile::formula_change(text, FormulaAbout::Function, table);
    assert!(matches!(change, SettingChange::Program(..)), "{text} has no program");
    let choice =
        |options: &[&str], words: &str| SettingChange::Choice(options.iter().position(|o| *o == words).unwrap());
    Function::identity()
        .with_setting("formula", &change)
        .unwrap()
        .with_setting("range", &choice(&["-1 to 1", "0 to 1", "any"], range))
        .unwrap()
        .with_setting("memory", &choice(&["off", "max", "min", "formula"], memory))
        .unwrap()
        .with_setting("reset", &choice(&["each note", "all notes released", "reset input"], reset))
        .unwrap()
}

/// A function over any range is its formula of whatever comes in, worked out as it is typed
/// (Rory, 4 October 2026): a key as a key, where a table holds its ends at -1 and 1.
#[test]
fn a_function_over_any_range_is_its_formula_of_whatever_comes_in() {
    let at = |text: &str, x: f32| {
        let mut patch = Document::new();
        let function = patch.add_named(running(text, "any", "off", "each note"), "fn".into());
        patch.set_rest(function.port(Function::X), x).unwrap();
        heard(&mut patch, function.port(0), 64, &[])[63]
    };
    assert_eq!(at("x ^ 2", 5.0), 25.0);
    assert_eq!(at("x ^ 2", -12.0), 144.0);
    assert!((at("0.0001 * 100 ^ x", 2.0) - 1.0).abs() < 1e-5);
    assert!((at("440 * 2 ^ (x / 12)", 12.0) - 880.0).abs() < 1e-2);
    // With no memory, m is nothing.
    assert_eq!(at("x + m", 3.0), 3.0);
    // The reset input and the reset setting are there only with a memory.
    let plain = running("x", "any", "off", "reset input");
    assert!(!plain.inputs()[Function::RESET].used);
    assert!(!plain.settings().iter().any(|setting| setting.name == "reset"));
    let kept = running("x", "any", "max", "reset input");
    assert!(kept.inputs()[Function::RESET].used);
    assert!(kept.settings().iter().any(|setting| setting.name == "reset"));
}

/// A function's memory: the highest and the lowest its formula has given, by the table or by
/// the program, and a formula that hears its own last value; forgotten when a note begins, when
/// one begins with no key held, or when the reset input rises; and the same samples however the
/// spans are cut.
#[test]
fn a_function_remembers_and_forgets() {
    use calmsynth_testing::assert_same_bits;
    // A sine of 480 Hz into x: a hundred samples to a cycle.
    let over_a_sine = |range: &str, memory: &str| {
        let mut patch = Document::new();
        let sine = patch.add(Oscillator::hertz(480.0));
        let function = patch.add_named(running("x * 0.5", range, memory, "each note"), "fn".into());
        patch.connect(sine.port(0), function.port(Function::X)).unwrap();
        heard(&mut patch, function.port(0), 300, &[pressed(0, 60)])
    };
    for range in ["-1 to 1", "any"] {
        let highest = over_a_sine(range, "max");
        assert!(highest.windows(2).all(|pair| pair[1] >= pair[0]), "{range}: the highest fell");
        assert!((highest[299] - 0.5).abs() < 1e-3, "{range}: {}", highest[299]);
        let lowest = over_a_sine(range, "min");
        assert!(lowest.windows(2).all(|pair| pair[1] <= pair[0]), "{range}: the lowest rose");
        assert!((lowest[299] + 0.5).abs() < 1e-3, "{range}: {}", lowest[299]);
    }
    // m + x counts up by x a sample, and begins again at each note.
    let counting = |reset: &str, played: &[Event]| {
        let mut patch = Document::new();
        let function = patch.add_named(running("m + x", "-1 to 1", "formula", reset), "fn".into());
        patch.set_voicing(function, Voicing::Global).unwrap();
        patch.set_rest(function.port(Function::X), 1.0).unwrap();
        heard(&mut patch, function.port(0), 400, played)
    };
    let two_joined = [pressed(0, 60), pressed(100, 64)];
    let each = counting("each note", &two_joined);
    assert_eq!((each[0], each[99], each[100], each[399]), (1.0, 100.0, 1.0, 300.0));
    // With the first key still down the second note is no reset; after every key is up, it is.
    let all = counting("all notes released", &two_joined);
    assert_eq!((all[99], all[100], all[399]), (100.0, 101.0, 400.0));
    let apart = counting("all notes released", &[pressed(0, 60), released(50, 60), pressed(100, 64)]);
    assert_eq!((apart[99], apart[100]), (100.0, 1.0));
    // The reset input: a square of 240 Hz rises every 200 samples.
    let mut patch = Document::new();
    let clock = square(&mut patch, 240.0);
    let function = patch.add_named(running("m + x", "any", "formula", "reset input"), "fn".into());
    patch.set_voicing(function, Voicing::Global).unwrap();
    patch.set_rest(function.port(Function::X), 1.0).unwrap();
    gestures::connect(&mut patch, clock.port(0), function.port(Function::RESET)).unwrap();
    let played = [pressed(0, 60)];
    let counted = heard(&mut patch, function.port(0), 640, &played);
    let most = counted.iter().fold(0.0f32, |most, &value| most.max(value));
    assert!((199.0..=201.0).contains(&most), "it counted to {most} between resets");
    assert!(counted[1..].iter().filter(|&&value| value == 1.0).count() >= 3);
    // The same in other blocks, a sample at a time among them.
    let whole = render(&patch, CONFIG, &[64; 10], &played).left;
    assert_same_bits(&render(&patch, CONFIG, &[7; 91], &played).left[..637], &whole[..637]);
    assert_same_bits(&render(&patch, CONFIG, &[1; 640], &played).left, &whole);
}

/// A program whose x stands still for a span settles and fills the rest of it: the same bits
/// as a sample at a time, for formulas that settle at once, after a sample, slowly, or never,
/// with every memory, on an x that steps every hundred samples.
#[test]
fn a_function_on_a_steady_x_gives_what_it_gives_a_sample_at_a_time() {
    use calmsynth_testing::assert_same_bits;
    let formulas = [
        ("2 ^ (x * 3) + m", "off"),
        ("max(x, m * 0.5)", "formula"),
        ("m * 0.5 + x", "formula"),
        ("m + x", "formula"),
        ("x * x - 2", "max"),
        ("x * x - 2", "min"),
    ];
    for (text, memory) in formulas {
        let mut patch = Document::new();
        let steps = square(&mut patch, 240.0);
        let function = patch.add_named(running(text, "any", memory, "each note"), "fn".into());
        gestures::connect(&mut patch, steps.port(0), function.port(Function::X)).unwrap();
        let output = patch.output();
        patch.connect(function.port(0), output.port(0)).unwrap();
        let played = [pressed(0, 60)];
        let whole = render(&patch, CONFIG, &[64; 10], &played).left;
        assert_same_bits(&render(&patch, CONFIG, &[1; 640], &played).left, &whole);
        assert_same_bits(&render(&patch, CONFIG, &[7; 91], &played).left[..637], &whole[..637]);
    }
}

/// A function with a memory is saved and loaded as it was.
#[test]
fn a_function_with_a_memory_is_saved_and_loaded_as_it_was() {
    let mut patch = Document::new();
    let function =
        patch.add_named(running("max(abs(x), m * 0.9995)", "any", "formula", "all notes released"), "fn".into());
    let output = patch.output();
    patch.connect(function.port(0), output.port(0)).unwrap();
    let saved = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&patch, None));
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&saved).unwrap()).unwrap();
    assert_eq!(calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&loaded, None)), saved);
    let (_, spec) = loaded.modules().find(|(_, spec)| spec.name() == "formula").unwrap();
    let words: Vec<String> = spec
        .settings()
        .iter()
        .map(|setting| match &setting.value {
            SettingValue::Choice { chosen, options } => options[*chosen].to_string(),
            SettingValue::Formula { text, .. } => text.clone(),
            _ => String::new(),
        })
        .collect();
    assert_eq!(words, ["max(abs(x), m * 0.9995)", "any", "formula", "all notes released"]);
}

#[test]
fn a_constant_gives_its_value_and_what_is_added_to_it() {
    let mut patch = Document::new();
    let constant = patch.add(Constant::default());
    assert_eq!(heard(&mut patch, constant.port(0), 32, &[])[31], 1.0);
    let mut patch = Document::new();
    let constant = patch.add(Constant::default());
    patch.set_rest(constant.port(Constant::VALUE), 0.25).unwrap();
    // Two modulators summed on it: two constants of 1 added to the quarter are 2.25.
    let one = patch.add(Constant::default());
    let other = patch.add(Constant::default());
    patch.connect(one.port(0), constant.port(Constant::VALUE)).unwrap();
    patch.connect(other.port(0), constant.port(Constant::VALUE)).unwrap();
    assert_eq!(heard(&mut patch, constant.port(0), 32, &[])[31], 2.25);
    let (lowest, highest) = (Constant::default().outputs()[0].lowest, Constant::default().outputs()[0].highest);
    assert_eq!((lowest, highest), (-1.0, 1.0));
}

#[test]
fn a_constants_spread_parts_its_sides() {
    let mut patch = Document::new();
    let constant = patch.add(Constant::default());
    patch.set_rest(constant.port(Constant::VALUE), 0.0).unwrap();
    patch.set_rest(constant.port(Constant::SPREAD), 1.0).unwrap();
    let output = patch.output();
    patch.connect(constant.port(0), output.port(0)).unwrap();
    let rendered = render(&patch, CONFIG, &[32], &[]);
    assert_eq!((rendered.left[31], rendered.right[31]), (-1.0, 1.0));
}

/// A constant's range is the function's setting: over 0 to 1 it is held there, declares it, and a
/// modulation from it maps it onto its minimum and maximum, so 0.3 is 0.3 of the way; over any,
/// as a new one and one saved without the setting are, it holds nothing and declares -1 to 1.
#[test]
fn a_constants_range_holds_it_and_maps_its_modulations() {
    let mut patch = Document::new();
    let constant = patch.add(Constant::default());
    assert_eq!(patch.output_range(constant.port(0)), Some((-1.0, 1.0)));
    patch.set_rest(constant.port(Constant::VALUE), 4.0).unwrap();
    assert_eq!(heard(&mut patch, constant.port(0), 32, &[])[31], 4.0);

    let unipolar = |patch: &mut Document| {
        let constant = patch.add(Constant::default());
        let changed = patch.spec(constant).unwrap().with_setting("range", &SettingChange::Choice(1)).unwrap();
        patch.replace(constant, changed).unwrap();
        constant
    };
    let mut patch = Document::new();
    let constant = unipolar(&mut patch);
    assert_eq!(patch.output_range(constant.port(0)), Some((0.0, 1.0)));
    patch.set_rest(constant.port(Constant::VALUE), 0.3).unwrap();
    let gain = patch.add(calmsynth_engine::modules::Gain { amplitude: 1.0 });
    let made = patch.modulate(constant.port(0), gain.port(calmsynth_engine::modules::Gain::DB), 0.0, 6.0).unwrap();
    let mapped = heard(&mut patch, made.modulation.port(0), 32, &[])[31];
    assert!((mapped - 1.8).abs() < 1e-5, "{mapped}");

    let mut patch = Document::new();
    let constant = unipolar(&mut patch);
    patch.set_rest(constant.port(Constant::VALUE), 2.0).unwrap();
    assert_eq!(heard(&mut patch, constant.port(0), 32, &[])[31], 1.0);
}

/// A map of `entries`, looked up by `lookup`, given `x` at rest.
fn map(entries: &[(f32, f32)], lookup: Lookup, x: f32) -> f32 {
    let mut patch = Document::new();
    let map = patch.add(Map::of(entries.to_vec(), lookup));
    patch.set_rest(map.port(Map::IN), x).unwrap();
    heard(&mut patch, map.port(0), 32, &[])[31]
}

#[test]
fn a_map_looks_its_input_up_by_nearest_step_or_line() {
    // A major scale's notes, typed out of order, as a quantizer: nearest snaps to the scale.
    let scale = [(0.0, 0.0), (4.0, 4.0), (2.0, 2.0), (7.0, 7.0), (5.0, 5.0), (9.0, 9.0), (11.0, 11.0), (12.0, 12.0)];
    assert_eq!(map(&scale, Lookup::Nearest, 0.4), 0.0);
    assert_eq!(map(&scale, Lookup::Nearest, 1.2), 2.0);
    assert_eq!(map(&scale, Lookup::Nearest, 6.4), 7.0);
    assert_eq!(map(&scale, Lookup::Nearest, 30.0), 12.0);
    assert_eq!(map(&scale, Lookup::Nearest, -30.0), 0.0);
    // A tie goes to the first entry typed.
    assert_eq!(map(&[(0.0, 10.0), (2.0, 20.0)], Lookup::Nearest, 1.0), 10.0);
    assert_eq!(map(&[(2.0, 20.0), (0.0, 10.0)], Lookup::Nearest, 1.0), 20.0);
    // Velocity layers: step holds the entry at or below.
    let layers = [(0.0, 1.0), (0.5, 2.0), (0.8, 3.0)];
    assert_eq!(map(&layers, Lookup::Step, 0.49), 1.0);
    assert_eq!(map(&layers, Lookup::Step, 0.5), 2.0);
    assert_eq!(map(&layers, Lookup::Step, 0.95), 3.0);
    assert_eq!(map(&layers, Lookup::Step, -1.0), 1.0);
    // A curve of three points: linear draws lines between them, and holds the ends beyond.
    let points = [(1.0, 10.0), (0.0, 0.0), (2.0, 40.0)];
    assert_eq!(map(&points, Lookup::Linear, 0.5), 5.0);
    assert_eq!(map(&points, Lookup::Linear, 1.5), 25.0);
    assert_eq!(map(&points, Lookup::Linear, 1.0), 10.0);
    assert_eq!(map(&points, Lookup::Linear, -3.0), 0.0);
    assert_eq!(map(&points, Lookup::Linear, 5.0), 40.0);
    // One entry alone is given for everything.
    assert_eq!(map(&[(3.0, 7.0)], Lookup::Linear, -2.0), 7.0);
    assert_eq!(map(&[(3.0, 7.0)], Lookup::Step, 9.0), 7.0);
}

#[test]
fn a_maps_entries_are_a_setting_that_adds_at_the_end() {
    let map = Map::new();
    assert_eq!(map.inputs().len(), 5);
    assert_eq!(map.inputs()[Map::entry_in(1)].name, "entry 2 in");
    assert_eq!(map.inputs()[Map::entry_out(1)].category, "entry 2");
    let four = map.with_setting("entries", &SettingChange::Whole(4)).unwrap();
    assert_eq!(four.inputs().len(), 9);
    // One past the last, in and out.
    assert_eq!((four.inputs()[Map::entry_in(3)].rest, four.inputs()[Map::entry_out(3)].rest), (3.0, 3.0));
    let output = &four.outputs()[0];
    assert_eq!((output.lowest, output.highest), (0.0, 3.0));
    let one = four.with_setting("entries", &SettingChange::Whole(1)).unwrap();
    assert_eq!(one.inputs().len(), 3);
    assert!(map.with_setting("entries", &SettingChange::Whole(0)).is_err());
}

#[test]
fn a_maps_range_is_its_entries_outs_as_they_rest_and_a_modulation_takes_it() {
    let mut patch = Document::new();
    let map = patch.add(Map::new());
    assert_eq!(patch.output_range(map.port(0)), Some((0.0, 1.0)));
    patch.set_rest(map.port(Map::entry_out(0)), -28.8).unwrap();
    patch.set_rest(map.port(Map::entry_out(1)), 3.0).unwrap();
    assert_eq!(patch.output_range(map.port(0)), Some((-28.8, 3.0)));
    // A modulation made from it maps those ends onto its minimum and maximum: the map's own
    // numbers, when they are asked for.
    let gain = patch.add(calmsynth_engine::modules::Gain { amplitude: 1.0 });
    let made = patch.modulate(map.port(0), gain.port(calmsynth_engine::modules::Gain::DB), -28.8, 3.0).unwrap();
    let settings = patch.module(made.modulation).unwrap().settings();
    let number = |name: &str| match settings.iter().find(|s| s.name == name).unwrap().value {
        SettingValue::Number { value, .. } => value as f32,
        _ => panic!("a number"),
    };
    assert_eq!((number("lowest"), number("highest")), (-28.8, 3.0));
    // The patch message says the range as it stands.
    let message = calmsynth_editing::patch_message(&patch, None, 0, 0);
    let said = message.patch.modules.iter().find(|m| m.kind == "lookup table").unwrap();
    assert_eq!((said.outputs[0].lowest, said.outputs[0].highest), (-28.8, 3.0));
    // An entry typed afterwards moves the map's range, and the modulation takes the new ends
    // while its minimum and maximum stay as they were set, so the map's numbers still pass.
    patch.set_rest(map.port(Map::entry_out(1)), 6.0).unwrap();
    let settings = patch.module(made.modulation).unwrap().settings();
    let number = |name: &str| match settings.iter().find(|s| s.name == name).unwrap().value {
        SettingValue::Number { value, .. } => value as f32,
        _ => panic!("a number"),
    };
    assert_eq!((number("lowest"), number("highest")), (-28.8, 6.0));
    assert_eq!(patch.rest(made.modulation.port(calmsynth_engine::modules::Modulation::MINIMUM)), Some(-28.8));
    assert_eq!(patch.rest(made.modulation.port(calmsynth_engine::modules::Modulation::MAXIMUM)), Some(3.0));
}

/// A modulation made from a function keeps the input's minimum and maximum the player set and
/// takes the function's new ends when its range setting is changed, where before it kept the
/// ends it was made with: a stretch meant to add 0.005 semitones added 0.47.
#[test]
fn a_functions_range_changed_moves_the_ends_of_the_modulations_made_from_it() {
    let mut patch = Document::new();
    let function = patch.add(Function::identity());
    let gain = patch.add(calmsynth_engine::modules::Gain { amplitude: 1.0 });
    let made = patch.modulate(function.port(0), gain.port(calmsynth_engine::modules::Gain::DB), -3.0, 3.0).unwrap();
    let ends = |patch: &Document| {
        let settings = patch.module(made.modulation).unwrap().settings();
        let number = |name: &str| match settings.iter().find(|s| s.name == name).unwrap().value {
            SettingValue::Number { value, .. } => value as f32,
            _ => panic!("a number"),
        };
        (number("lowest"), number("highest"))
    };
    assert_eq!(ends(&patch), (0.0, 1.0));
    let bipolar = patch.spec(function).unwrap().with_setting("range", &SettingChange::Choice(0)).unwrap();
    patch.replace(function, bipolar).unwrap();
    assert_eq!(ends(&patch), (-1.0, 1.0));
    assert_eq!(patch.rest(made.modulation.port(calmsynth_engine::modules::Modulation::MINIMUM)), Some(-3.0));
    assert_eq!(patch.rest(made.modulation.port(calmsynth_engine::modules::Modulation::MAXIMUM)), Some(3.0));
}

/// A function's formula changed moves the ends of the modulations made from it to what it now
/// reaches, their minimum and maximum kept, so that a formula is a curve between the two (Viv, 31
/// December 2026); so `x / 2`, a straight line still, is heard as `x` was.
#[test]
fn a_functions_formula_changed_moves_the_ends_of_the_modulations_made_from_it() {
    use calmsynth_engine::settings::FormulaAbout;
    let mut patch = Document::new();
    let function = patch.add(Function::identity());
    let gain = patch.add(calmsynth_engine::modules::Gain { amplitude: 1.0 });
    let made = patch.modulate(function.port(0), gain.port(calmsynth_engine::modules::Gain::DB), 0.0, 6.0).unwrap();
    let ends = |patch: &Document| {
        let settings = patch.module(made.modulation).unwrap().settings();
        let number = |name: &str| match settings.iter().find(|s| s.name == name).unwrap().value {
            SettingValue::Number { value, .. } => value as f32,
            _ => panic!("a number"),
        };
        (number("lowest"), number("highest"))
    };
    let formula = |patch: &mut Document, text: &str| {
        let table = calmsynth_wavetables::function(text).unwrap();
        let change = calmsynth_patchfile::formula_change(text, FormulaAbout::Function, table);
        let changed = patch.spec(function).unwrap().with_setting("formula", &change).unwrap();
        patch.replace(function, changed).unwrap();
    };
    formula(&mut patch, "x / 2");
    assert_eq!(ends(&patch), (0.0, 0.5));
    let bipolar = patch.spec(function).unwrap().with_setting("range", &SettingChange::Choice(0)).unwrap();
    patch.replace(function, bipolar).unwrap();
    assert_eq!(ends(&patch), (-0.5, 0.5));
    formula(&mut patch, "x ^ 2");
    assert_eq!(ends(&patch), (0.0, 1.0));
    assert_eq!(patch.rest(made.modulation.port(calmsynth_engine::modules::Modulation::MINIMUM)), Some(0.0));
    assert_eq!(patch.rest(made.modulation.port(calmsynth_engine::modules::Modulation::MAXIMUM)), Some(6.0));
}

/// A function inserted after an oscillator, into its sound, before its output, or between it and
/// a modulation, takes it up by x over -1 to 1, and the modulation spans what the function
/// reaches; deleted, the oscillator is joined to where it went, at its own ends.
#[test]
fn a_function_inserted_after_an_oscillator_hears_all_of_it_and_its_modulations_follow() {
    use calmsynth_engine::gestures::Insert;
    use calmsynth_engine::modules::Gain;
    let ends = |patch: &Document, modulation| {
        let number = |setting: calmsynth_engine::settings::Setting| match setting.value {
            SettingValue::Number { value, .. } => value as f32,
            _ => panic!("a number"),
        };
        patch.module(modulation).unwrap().settings().into_iter().map(number).collect::<Vec<_>>()
    };
    let squared = || {
        std::sync::Arc::new(Function::of(
            "x ^ 2",
            calmsynth_wavetables::function("x ^ 2").unwrap(),
            FunctionRange::Unipolar,
        ))
    };
    for between in [true, false] {
        let mut patch = Document::new();
        let sine = patch.add(Oscillator::hertz(480.0));
        let gain = patch.add(Gain { amplitude: 1.0 });
        let output = patch.output();
        let plain = patch.connect(sine.port(0), output.port(0)).unwrap().id;
        let made = patch.modulate(sine.port(0), gain.port(Gain::DB), -3.0, 3.0).unwrap();
        assert_eq!(ends(&patch, made.modulation), [-1.0, 1.0]);
        let how = if between { Insert::Between(made.from.id) } else { Insert::Leaving(sine.port(0)) };
        let function = gestures::insert(&mut patch, how, squared()).unwrap();
        assert_eq!(patch.output_range(function.port(0)), Some((0.0, 1.0)));
        assert_eq!(ends(&patch, made.modulation), [0.0, 1.0]);
        let into = patch.connections().find(|(_, c)| c.to == function.port(Function::X)).unwrap().1;
        assert_eq!(into.from, sine.port(0));
        // The whole cycle is squared, its lower half too: the modulation heard alone.
        let mut alone = patch.clone();
        let others: Vec<_> = alone.connections().filter(|(_, c)| c.to == output.port(0)).map(|(id, _)| id).collect();
        for id in others {
            alone.disconnect(id).unwrap();
        }
        let out = heard(&mut alone, made.modulation.port(0), 200, &[pressed(0, 60)]);
        // Above 2.5 dB is |sine| above 0.957, some 9 samples about each of the cycle's two peaks.
        let high = out[100..].iter().filter(|&&db| db > 2.5).count();
        assert!((16..=20).contains(&high), "{high}");
        assert!((out[125] - 3.0).abs() < 0.05 && (out[175] - 3.0).abs() < 0.05, "{} {}", out[125], out[175]);
        // Deleted, all is as it was.
        gestures::remove_module(&mut patch, function).unwrap();
        assert_eq!(ends(&patch, made.modulation), [-1.0, 1.0]);
        assert!(patch.connections().any(|(_, c)| c.from == sine.port(0) && c.to.module == made.modulation));
        assert!(patch.connections().any(|(_, c)| c.from == sine.port(0) && c.to == output.port(0)));
        if between {
            // Into the plain connection, and before the input it goes to.
            gestures::insert(&mut patch, Insert::Between(plain), squared()).unwrap();
            let last = gestures::insert(&mut patch, Insert::Before(output.port(0)), squared()).unwrap();
            assert_eq!(patch.connections().filter(|(_, c)| c.to == output.port(0)).count(), 1);
            assert!(patch.connections().any(|(_, c)| c.from == last.port(0) && c.to == output.port(0)));
        }
    }
}

/// A new lookup table put between an oscillator and its modulation takes the oscillator up by its
/// in, its entries at -1 and 1, which are saved and loaded; an envelope's stay at 0 and 1, and
/// entries that are not a new one's are left. Deleted, the oscillator is joined again.
#[test]
fn a_map_inserted_after_an_oscillator_hears_all_of_it_and_its_modulations_follow() {
    use calmsynth_engine::gestures::Insert;
    use calmsynth_engine::modules::Gain;
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(480.0));
    let gain = patch.add(Gain { amplitude: 1.0 });
    let made = patch.modulate(sine.port(0), gain.port(Gain::DB), -3.0, 3.0).unwrap();
    let map = gestures::insert(&mut patch, Insert::Between(made.from.id), std::sync::Arc::new(Map::new())).unwrap();
    assert!(patch.connections().any(|(_, c)| c.from == sine.port(0) && c.to == map.port(Map::IN)));
    assert!(patch.connections().any(|(_, c)| c.from == map.port(0) && c.to.module == made.modulation));
    assert_eq!(patch.output_range(map.port(0)), Some((-1.0, 1.0)));
    // By nearest, a sine is a square between the minimum and the maximum.
    let out = heard(&mut patch.clone(), made.modulation.port(0), 200, &[pressed(0, 60)]);
    assert!((out[125] - 3.0).abs() < 1e-4 && (out[175] + 3.0).abs() < 1e-4, "{} {}", out[125], out[175]);
    let saved = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&patch, None));
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&saved).unwrap()).unwrap();
    let (id, _) = loaded.modules().find(|(_, spec)| spec.name() == "lookup table").unwrap();
    assert_eq!(loaded.output_range(id.port(0)), Some((-1.0, 1.0)));
    assert_eq!(loaded.rest(id.port(Map::entry_in(0))), Some(-1.0));
    gestures::remove_module(&mut patch, map).unwrap();
    assert!(patch.connections().any(|(_, c)| c.from == sine.port(0) && c.to.module == made.modulation));
    // The hook itself: nothing changes above 0, nor for entries of someone's own.
    assert!(Map::new().hearing(0.0, 1.0).is_none());
    assert!(Map::of(vec![(0.0, 5.0), (1.0, 7.0)], Lookup::Linear).hearing(-1.0, 1.0).is_none());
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
    let apart = (48_000..96_000).filter(|&at| (two[0][at] - one[0][at] - one[0][at]).abs() > 0.1).count();
    assert!(apart > 10_000, "{apart}");
}
