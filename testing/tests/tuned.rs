//! An oscillator's ratio and linear pitch (engine/src/tuned.rs): the hertz played are the
//! pitch's, or the frequency's, times the ratio, plus the linear pitch. The ratio multiplying a
//! frequency to the bit and a pitch as so many semitones do; the linear pitch adding the same
//! hertz at every key, after the ratio, and not listened to beside a frequency; at rest, and set
//! to where they rest, the same bits; modulated, the same however played; an additive
//! oscillator's by its chain; and every kind that has them having them beside its pitch, built
//! with them, and sounding otherwise for them.

use calmsynth_engine::modules::{HarmonicShape, Harmonics, Oscillator, Render, WavetableOscillator};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, ModuleSpec, Played, Serial, tuned};
use calmsynth_render::{render, render_split};
use calmsynth_testing::reference::render_one_sample_at_a_time;
use calmsynth_testing::{Threads, assert_same_bits};

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);
const RATE: f64 = 48_000.0;

fn pressed(key: u8) -> Event {
    Event { at: 0, played: Played::Pressed { key, velocity: 1.0 } }
}

fn hertz_of(key: u8) -> f64 {
    440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0)
}

/// The level of a sine at `hertz` in a run, by correlating with a sine and a cosine there under
/// a Hann window.
fn level(samples: &[f32], hertz: f64) -> f64 {
    let (mut re, mut im, mut weight) = (0.0, 0.0, 0.0);
    let length = samples.len() as f64;
    for (k, &x) in samples.iter().enumerate() {
        let window = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / length).cos();
        let angle = std::f64::consts::TAU * hertz * k as f64 / RATE;
        re += window * f64::from(x) * angle.cos();
        im += window * f64::from(x) * angle.sin();
        weight += window;
    }
    2.0 * (re * re + im * im).sqrt() / weight
}

/// A sine at `hertz`, free of the keys, straight to the output.
fn free(hertz: f64) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(hertz));
    let output = patch.output();
    patch.connect(sine.port(0), output.port(0)).unwrap();
    (patch, sine)
}

/// A sine that follows the keys, straight to the output.
fn keyed() -> (Document, ModuleId) {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::ratio(1.0));
    let output = patch.output();
    patch.connect(sine.port(0), output.port(0)).unwrap();
    (patch, sine)
}

fn left(patch: &Document, played: &[Event], samples: usize) -> Vec<f32> {
    render(patch, CONFIG, &[samples], played).left
}

/// Where the sine a keyed patch plays is, of `candidates`: the loudest of them.
fn plays(patch: &Document, key: u8, candidates: &[f64]) -> f64 {
    let heard = left(patch, &[pressed(key)], 24_000);
    assert!(heard.iter().all(|x| x.is_finite()));
    *candidates.iter().max_by(|a, b| level(&heard, **a).total_cmp(&level(&heard, **b))).unwrap()
}

#[test]
fn the_ratio_multiplies_a_frequency_to_the_bit() {
    // 200 Hz times 3 is 600 Hz, exactly, and the sine is the sine at 600 Hz.
    let (mut patch, sine) = free(200.0);
    patch.set_rest(sine.port(Oscillator::RATIO), 3.0).unwrap();
    let (plain, _) = free(600.0);
    assert_same_bits(&render(&patch, CONFIG, &[4800], &[]).both(), &render(&plain, CONFIG, &[4800], &[]).both());
    // The linear pitch is not listened to beside a frequency, which is hertz already.
    let inputs = patch.module(sine).unwrap().inputs();
    assert!(inputs[Oscillator::RATIO].used && !inputs[Oscillator::LINEAR].used);
    patch.set_rest(sine.port(Oscillator::LINEAR), 50.0).unwrap();
    assert_same_bits(&render(&patch, CONFIG, &[4800], &[]).both(), &render(&plain, CONFIG, &[4800], &[]).both());
}

#[test]
fn at_rest_they_change_nothing() {
    // Set to where they rest, by hand: the same bits as never touched.
    let (plain, _) = keyed();
    let (mut patch, sine) = keyed();
    patch.set_rest(sine.port(Oscillator::RATIO), 1.0).unwrap();
    patch.set_rest(sine.port(Oscillator::LINEAR), 0.0).unwrap();
    let played = [pressed(60)];
    assert_same_bits(
        &render(&patch, CONFIG, &[4800], &played).both(),
        &render(&plain, CONFIG, &[4800], &played).both(),
    );
}

#[test]
fn the_ratio_multiplies_the_pitch_and_the_linear_pitch_adds_hertz_after_it() {
    let a = hertz_of(69);
    let low = hertz_of(57);
    let candidates = [low, 1.5 * low, 2.0 * low, low + 110.0, a, 2.0 * a, a + 110.0, 2.0 * a + 110.0, 3.0 * a];
    // A ratio of 2 is the octave above, at any key.
    let (mut patch, sine) = keyed();
    patch.set_rest(sine.port(Oscillator::RATIO), 2.0).unwrap();
    assert_eq!(plays(&patch, 69, &candidates), 2.0 * a);
    assert_eq!(plays(&patch, 57, &candidates), 2.0 * low);
    // As 12 semitones are, within a rounding of the hertz.
    let (mut octave, other) = keyed();
    octave.set_rest(other.port(Oscillator::PITCH), 12.0).unwrap();
    let (by_ratio, by_pitch) = (left(&patch, &[pressed(69)], 4800), left(&octave, &[pressed(69)], 4800));
    assert!(by_ratio.iter().zip(&by_pitch).all(|(a, b)| (a - b).abs() < 1.0e-3));
    // A linear pitch of 110 is 110 Hz more at any key: a quarter more at 440 Hz, a half at 220.
    let (mut patch, sine) = keyed();
    patch.set_rest(sine.port(Oscillator::LINEAR), 110.0).unwrap();
    assert_eq!(plays(&patch, 69, &candidates), a + 110.0);
    assert_eq!(plays(&patch, 57, &candidates), low + 110.0);
    // Both: the ratio first, then the hertz, 2 * 440 + 110 and not 2 * (440 + 110).
    patch.set_rest(sine.port(Oscillator::RATIO), 2.0).unwrap();
    assert_eq!(plays(&patch, 69, &candidates), 2.0 * a + 110.0);
    // Each side by its own: the right an octave up, the left where it was.
    let (mut patch, sine) = keyed();
    let lfo = patch.add(Oscillator::hertz(0.0));
    patch.set_rest(lfo.port(Oscillator::PHASE), 0.25).unwrap();
    patch.connect_side(lfo.port(0), sine.port(Oscillator::RATIO), calmsynth_engine::Side::Right).unwrap();
    let heard = render(&patch, CONFIG, &[24_000], &[pressed(69)]);
    assert!(level(&heard.left, a) > 0.5 && level(&heard.right, a) < 0.05);
    assert!(level(&heard.right, 2.0 * a) > 0.5 && level(&heard.left, 2.0 * a) < 0.05);
}

const NOTES: [Event; 4] = [
    Event { at: 0, played: Played::Pressed { key: 48, velocity: 0.5 } },
    Event { at: 501, played: Played::Pressed { key: 67, velocity: 1.0 } },
    Event { at: 2500, played: Played::Released { key: 48 } },
    Event { at: 3003, played: Played::Released { key: 67 } },
];

/// The patch the same in blocks of any size, among shards on threads and in turn, and as the
/// reference; what it gave whole.
fn the_same_however_played(patch: &Document, played: &[Event], samples: usize) -> Vec<f32> {
    let whole = render(patch, CONFIG, &[samples], played).both();
    assert!(whole.iter().any(|&x| x.abs() > 0.01), "the patch sounds");
    assert!(whole.iter().all(|x| x.is_finite()));
    for block in [1, 7, 33, 4096] {
        let blocks: Vec<usize> = (0..samples.div_ceil(block)).map(|n| block.min(samples - n * block)).collect();
        assert_same_bits(&render(patch, CONFIG, &blocks, played).both(), &whole);
        for tasks in [2, 5] {
            assert_same_bits(&render_split(patch, CONFIG, &blocks, played, tasks, &Threads).both(), &whole);
            assert_same_bits(&render_split(patch, CONFIG, &blocks, played, tasks, &Serial).both(), &whole);
        }
    }
    let [left, right] = render_one_sample_at_a_time(patch, CONFIG, samples, played);
    let reference: Vec<f32> = left.into_iter().chain(right).collect();
    assert_same_bits(&whole, &reference);
    whole
}

#[test]
fn modulated_they_are_the_same_however_played() {
    // The patch a new instance has, its wavetable oscillator's ratio and linear pitch each moved
    // by an LFO, and the ratio's rest moved while it plays.
    let mut patch = calmsynth_editing::default_patch();
    let voice = patch.modules().find(|(_, spec)| spec.name() == "wavetable").map(|(id, _)| id).unwrap();
    let plain = the_same_however_played(&patch, &NOTES, 5000);
    let slow = patch.add(Oscillator::hertz(5.0));
    let fast = patch.add(Oscillator::hertz(130.0));
    calmsynth_engine::gestures::connect(&mut patch, slow.port(0), voice.port(WavetableOscillator::RATIO)).unwrap();
    calmsynth_engine::gestures::connect(&mut patch, fast.port(0), voice.port(WavetableOscillator::LINEAR)).unwrap();
    let rest = Event { at: 1700, played: Played::Rest { input: voice.port(WavetableOscillator::RATIO), value: 1.5 } };
    let played: Vec<Event> = NOTES[..2].iter().copied().chain([rest]).chain(NOTES[2..].iter().copied()).collect();
    let moved = the_same_however_played(&patch, &played, 5000);
    assert_ne!(moved, plain);
    // Saved and loaded, rests and connections and all.
    patch.set_rest(voice.port(WavetableOscillator::LINEAR), 3.0).unwrap();
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::save(&patch, None)).unwrap();
    assert_same_bits(
        &render(&loaded, CONFIG, &[5000], &played).both(),
        &render(&patch, CONFIG, &[5000], &played).both(),
    );
}

#[test]
fn an_additive_oscillators_are_worked_out_by_its_chain() {
    // One sine of partials into a render: the ratio and the linear pitch move it as they move
    // any oscillator, though no module of partials is built alone.
    let mut patch = Document::new();
    let source = patch.add(Harmonics::of(HarmonicShape::Sine, 1));
    let renderer = patch.add(Render::default());
    let output = patch.output();
    patch.connect(source.port(0), renderer.port(Render::PARTIALS)).unwrap();
    patch.connect(renderer.port(0), output.port(0)).unwrap();
    let inputs = patch.module(source).unwrap().inputs();
    let ratio = inputs.iter().position(|input| input.name == tuned::RATIO).unwrap();
    let linear = inputs.iter().position(|input| input.name == tuned::LINEAR).unwrap();
    let a = hertz_of(69);
    let candidates = [a, 2.0 * a, a + 110.0, 2.0 * a + 110.0, 3.0 * a];
    assert_eq!(plays(&patch, 69, &candidates), a);
    patch.set_rest(source.port(ratio), 2.0).unwrap();
    assert_eq!(plays(&patch, 69, &candidates), 2.0 * a);
    patch.set_rest(source.port(linear), 110.0).unwrap();
    assert_eq!(plays(&patch, 69, &candidates), 2.0 * a + 110.0);
    the_same_however_played(&patch, &NOTES, 5000);
}

/// A new module of the kind, where it has a linear pitch.
fn tuned_kinds() -> Vec<(&'static str, std::sync::Arc<dyn ModuleSpec>)> {
    calmsynth_engine::kinds::kinds()
        .iter()
        .map(|kind| (kind.key, (kind.make)()))
        .filter(|(_, spec)| spec.inputs().iter().any(|input| input.name == tuned::LINEAR))
        .collect()
}

#[test]
fn every_kind_that_has_them_has_them_beside_its_pitch() {
    let kinds = tuned_kinds();
    assert!(kinds.len() >= 20, "{}", kinds.len());
    for (key, spec) in &kinds {
        let inputs = spec.inputs();
        let names: Vec<&str> = inputs.iter().map(|input| input.name).collect();
        let pitch = names.iter().position(|&name| name == "pitch").unwrap_or_else(|| panic!("{key} has a pitch"));
        // The pitch, the frequency where there is one, the ratio, the linear pitch: in a row.
        let after = &names[pitch + 1..];
        let after = if after[0] == "frequency" { &after[1..] } else { after };
        assert!(matches!(after[0], tuned::RATIO | tuned::PITCH_RATIO), "{key}: {names:?}");
        assert_eq!(after[1], tuned::LINEAR, "{key}");
        // They are found, and the module is built with them, or is one of partials, whose
        // chain works them out.
        let found = tuned::ports(&inputs).unwrap_or_else(|| panic!("{key}"));
        // A new sample and hold has no key tracking, and plays its frequency.
        assert!(matches!(inputs[found.hertz].name, "pitch" | "frequency"), "{key}");
        assert!(tuned::tunes(&**spec) != calmsynth_engine::partials::carries(&**spec), "{key}");
        // Each is described.
        for part in [inputs[found.ratio].name, tuned::LINEAR] {
            let about = calmsynth_engine::about::part(spec.name(), calmsynth_engine::about::Part::Input, part);
            assert!(about.is_some_and(|about| !about.is_empty()), "{key}: {part}");
        }
    }
    // Every oscillator with a pitch has them, but the FM kit, whose operators have ratios and
    // frequencies of their own.
    for kind in calmsynth_engine::kinds::kinds() {
        let spec = (kind.make)();
        if spec.is_oscillator() && spec.inputs().iter().any(|input| input.name == "pitch") && kind.key != "classic FM" {
            assert!(kinds.iter().any(|(key, _)| *key == kind.key), "{}", kind.key);
        }
    }
}

#[test]
fn every_kind_built_alone_sounds_otherwise_for_them_and_never_breaks() {
    for (key, spec) in tuned_kinds() {
        if calmsynth_engine::partials::carries(&*spec) {
            continue;
        }
        let found = tuned::ports(&spec.inputs()).unwrap();
        let mut patch = Document::new();
        let module = patch.add_named(spec, "tuned".into());
        let output = patch.output();
        patch.connect(module.port(0), output.port(0)).unwrap();
        let played = [pressed(57)];
        let plain = render(&patch, CONFIG, &[30_000], &played).both();
        // A sampler with no sample is silent, and says nothing either way.
        let sounds = plain.iter().any(|x| x.abs() > 1.0e-4);
        patch.set_rest(module.port(found.ratio), 2.0).unwrap();
        let doubled = render(&patch, CONFIG, &[30_000], &played).both();
        assert!(!sounds || doubled != plain, "{key}: the ratio is heard");
        patch.set_rest(module.port(found.ratio), 1.0).unwrap();
        if let Some(linear) = found.linear {
            patch.set_rest(module.port(linear), 70.0).unwrap();
            let shifted = render(&patch, CONFIG, &[30_000], &played).both();
            assert!(!sounds || shifted != plain, "{key}: the linear pitch is heard");
        }
        // Nothing, and far below nothing: whatever is heard, it is a number.
        for (ratio, hertz) in [(0.0, 0.0), (1.0, -5000.0), (-3.0, 20.0)] {
            patch.set_rest(module.port(found.ratio), ratio).unwrap();
            if let Some(linear) = found.linear {
                patch.set_rest(module.port(linear), hertz).unwrap();
            }
            let heard = render(&patch, CONFIG, &[30_000], &played).both();
            assert!(heard.iter().all(|x| x.is_finite()), "{key}: at a ratio of {ratio} and {hertz} Hz");
        }
    }
}
