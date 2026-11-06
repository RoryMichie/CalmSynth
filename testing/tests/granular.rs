//! The granular oscillator and the granulator: the cloud plays a sample at the pitch the keys ask
//! for and at its own level; pitch synchronous, it moves a voice's pitch, keeps its formants and
//! its loudness from key to key; the granulator moves a sound's pitch, is the sound at a mix of
//! 0, and plays on over what it held while frozen; both are the same whatever the host's blocks;
//! a saved patch carries the oscillator's sample; and the pitch spread quantized: to the pitches
//! allowed alone, each as likely, the pitch input not quantized, a custom scale begun from the
//! choice before it, copied octave to octave, shown as far as the spread reaches, and saved.

use std::f64::consts::TAU;
use std::sync::Arc;

use calmsynth_engine::modules::{GranularOscillator, Granulator, Quantize, Sampler};
use calmsynth_engine::samples::{SampleAudio, SampleReference};
use calmsynth_engine::settings::{SettingChange, SettingValue};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, Played, Voicing};
use calmsynth_render::render;

const RATE: f64 = 48_000.0;
const CONFIG: EngineConfig = EngineConfig::at(RATE);

fn sine(hz: f64, frames: usize) -> Vec<f32> {
    (0..frames).map(|n| (0.5 * libm::sin(TAU * hz * n as f64 / RATE)) as f32).collect()
}

/// A voice's stand-in: a buzz at `hz` whose harmonics fall as 1 / k but for one formant, the
/// harmonics near `formant` hertz twenty times louder, so that they are the loudest.
fn voice(hz: f64, formant: f64, frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|n| {
            let t = n as f64 / RATE;
            (1..=20)
                .map(|k| {
                    let f = hz * k as f64;
                    let lift = if (f - formant).abs() < hz * 1.5 { 20.0 } else { 1.0 };
                    lift * libm::sin(TAU * f * t) / k as f64
                })
                .sum::<f64>() as f32
                * 0.05
        })
        .collect()
}

fn audio(channel: Vec<f32>, root: u8) -> Arc<SampleAudio> {
    Arc::new(SampleAudio::new(vec![channel], RATE, Some(root), None))
}

fn reference() -> SampleReference {
    SampleReference { name: "test.wav".into(), ..SampleReference::default() }
}

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

fn patch_of(granular: GranularOscillator) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let module = patch.add(granular);
    let output = patch.output();
    patch.connect(module.port(0), output.port(0)).unwrap();
    (patch, module)
}

fn set(patch: &mut Document, module: ModuleId, name: &str, change: SettingChange) {
    let changed = patch.module(module).unwrap().with_setting(name, &change).unwrap();
    patch.replace(module, changed).unwrap();
}

fn rms(samples: &[f32]) -> f64 {
    libm::sqrt(samples.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / samples.len() as f64)
}

/// The amplitude of `hz` in `samples`, by one bin of a Hann-windowed transform.
fn amplitude(samples: &[f32], hz: f64) -> f64 {
    let n = samples.len();
    let (mut re, mut im, mut sum) = (0.0, 0.0, 0.0);
    for (k, &x) in samples.iter().enumerate() {
        let w = 0.5 * (1.0 - libm::cos(TAU * k as f64 / n as f64));
        let angle = TAU * hz * k as f64 / RATE;
        re += w * f64::from(x) * libm::cos(angle);
        im += w * f64::from(x) * libm::sin(angle);
        sum += w;
    }
    2.0 * libm::sqrt(re * re + im * im) / sum
}

/// The amplitude of `hz` in `samples` as grains out of step with one another have it: the
/// root mean square of [`amplitude`] over stretches of 50 ms, each as short as a grain, so that a
/// grain's phase does not cancel another's.
fn heard(samples: &[f32], hz: f64) -> f64 {
    let parts: Vec<f64> = samples.chunks_exact(2400).map(|part| amplitude(part, hz).powi(2)).collect();
    libm::sqrt(parts.iter().sum::<f64>() / parts.len() as f64)
}

fn db(x: f64) -> f64 {
    20.0 * libm::log10(x)
}

#[test]
fn the_cloud_plays_the_sample_at_its_pitch_and_level() {
    let (patch, _) = patch_of(GranularOscillator::playing(audio(sine(1000.0, 96_000), 69), reference()));
    let level = render(&patch, CONFIG, &[48_000], &[pressed(0, 69)]).left;
    let tail = &level[9600..];
    assert!(amplitude(tail, 1000.0) > 0.2, "{}", amplitude(tail, 1000.0));
    // Grains from unrelated places add in power, so the level is the sine's within a few dB, as
    // grains in step or against one another move it.
    let off = db(rms(tail) / rms(&sine(1000.0, 4800)));
    assert!(off.abs() < 3.0, "{off} dB");
    // An octave up, the grains are read twice as fast.
    let up = render(&patch, CONFIG, &[48_000], &[pressed(0, 81)]).left;
    let tail = &up[9600..];
    assert!(amplitude(tail, 2000.0) > 10.0 * amplitude(tail, 1000.0));
}

#[test]
fn nothing_outside_the_points_is_heard() {
    // Half a second at 500 Hz, then half a second at 2000 Hz, which the end point leaves out.
    let mut sound = sine(500.0, 24_000);
    sound.extend(sine(2000.0, 48_000).into_iter().skip(24_000));
    let granular = GranularOscillator::playing(audio(sound, 69), reference());
    assert_eq!(granular.end, 1.0);
    let (mut patch, module) = patch_of(granular);
    patch.set_rest(module.port(GranularOscillator::END), 0.5).unwrap();
    patch.set_rest(module.port(GranularOscillator::POSITION_SPREAD), 0.2).unwrap();
    let level = render(&patch, CONFIG, &[96_000], &[pressed(0, 69)]).left;
    let tail = &level[4800..];
    assert!(heard(tail, 500.0) > 0.1);
    assert!(heard(tail, 2000.0) < 0.01, "{}", heard(tail, 2000.0));
    // Brought in to the second half, only 2000 Hz is heard.
    patch.set_rest(module.port(GranularOscillator::START), 0.5).unwrap();
    patch.set_rest(module.port(GranularOscillator::END), 1.0).unwrap();
    let level = render(&patch, CONFIG, &[96_000], &[pressed(0, 69)]).left;
    let tail = &level[4800..];
    assert!(heard(tail, 2000.0) > 0.1);
    assert!(heard(tail, 500.0) < 0.01, "{}", heard(tail, 500.0));
}

#[test]
fn the_grain_limit_drops_grains_past_it_and_more_can_be_allowed() {
    // A frozen playhead and grains begun evenly, 1000 a second, each 0.1 s: a hundred at once.
    // Every grain is the same stretch of a 1000 Hz sine begun a millisecond after the last, so
    // all of them together repeat every millisecond, 48 samples; past the limit of 64, grains are
    // dropped in a pattern that repeats about ten times a second, and the sound does not (the
    // granulized sub, Rory, 5 October 2026). A sine that a millisecond is no whole number of
    // cycles of would all but cancel, leaving only rounding to measure.
    type G = GranularOscillator;
    let (mut patch, module) = patch_of(G::playing(audio(sine(1000.0, 48_000), 69), reference()));
    for (input, value) in [(G::SCAN, 0.0), (G::REGULARITY, 1.0), (G::DENSITY, 1000.0), (G::LENGTH, 0.1)] {
        patch.set_rest(module.port(input), value).unwrap();
    }
    // How far the sound is from repeating every 48 samples, against its own level, after the
    // first 0.2 s.
    let unrepeated = |patch: &Document| {
        let level = render(patch, CONFIG, &[48_000], &[pressed(0, 69)]).left;
        let tail = &level[9600..];
        let moved: Vec<f32> = tail.windows(49).map(|w| w[48] - w[0]).collect();
        rms(&moved) / rms(tail)
    };
    let dropped = unrepeated(&patch);
    set(&mut patch, module, "grain limit", SettingChange::Choice(1));
    let whole = unrepeated(&patch);
    assert!(dropped > 0.01, "{dropped}");
    assert!(whole < 1e-4, "{whole} against {dropped}");
    // The limit is saved and loaded with the patch.
    set(&mut patch, module, "embedded", SettingChange::Switch(true));
    let text = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&patch, None));
    assert!(text.contains("grain limit"), "{text}");
    let loaded = calmsynth_patchfile::load_finding(
        &calmsynth_patchfile::from_text(&text).unwrap(),
        calmsynth_patchfile::blank,
        &|_| None,
    )
    .unwrap();
    assert_eq!(unrepeated(&loaded), whole);
}

#[test]
fn an_empty_one_is_silent() {
    let (patch, _) = patch_of(GranularOscillator::empty());
    let level = render(&patch, CONFIG, &[4800], &[pressed(0, 60)]).left;
    assert!(level.iter().all(|&x| x == 0.0));
}

/// A patch of the voice at 110 Hz, A 2, played pitch synchronously.
fn synchronous() -> (Document, ModuleId) {
    let (mut patch, module) =
        patch_of(GranularOscillator::playing(audio(voice(110.0, 880.0, 96_000), 45), reference()));
    set(&mut patch, module, "mode", SettingChange::Choice(1));
    (patch, module)
}

#[test]
fn pitch_synchronous_moves_the_pitch_and_keeps_the_formant_and_loudness() {
    let (patch, _) = synchronous();
    let original = voice(110.0, 880.0, 48_000);
    let mut louds = Vec::new();
    for key in [33u8, 45, 52, 57, 64] {
        let hz = 440.0 * libm::exp2((f64::from(key) - 69.0) / 12.0);
        let level = render(&patch, CONFIG, &[48_000], &[pressed(0, key)]).left;
        let tail = &level[4800..];
        // The note's fundamental is there.
        assert!(amplitude(tail, hz) > 0.005, "key {key}: {}", amplitude(tail, hz));
        // The loudest harmonic is still in the formant, from 770 to 990 Hz, give or take a
        // harmonic of the note.
        let loudest = (1..=(4000.0 / hz) as usize)
            .max_by(|&a, &b| amplitude(tail, hz * a as f64).total_cmp(&amplitude(tail, hz * b as f64)))
            .unwrap();
        let at = hz * loudest as f64;
        assert!((at - 880.0).abs() <= 110.0 + hz, "key {key}: loudest at {at} Hz");
        louds.push(db(rms(tail) / rms(&original)));
    }
    // At its own key it is the recording again, and every key within 2 dB of it.
    assert!(louds[1].abs() < 0.5, "{louds:?}");
    assert!(louds.iter().all(|l| l.abs() < 2.0), "{louds:?}");
}

#[test]
fn the_formant_moves_the_formant_alone() {
    let (mut patch, module) = synchronous();
    patch.set_rest(module.port(GranularOscillator::FORMANT), 12.0).unwrap();
    let level = render(&patch, CONFIG, &[48_000], &[pressed(0, 45)]).left;
    let tail = &level[4800..];
    assert!(amplitude(tail, 110.0) > 0.002);
    let loudest = (1..=30)
        .max_by(|&a, &b| amplitude(tail, 110.0 * a as f64).total_cmp(&amplitude(tail, 110.0 * b as f64)))
        .unwrap();
    let at = 110.0 * loudest as f64;
    assert!((at - 1760.0).abs() <= 250.0, "loudest at {at} Hz");
}

#[test]
fn long_grains_keep_the_note_s_harmonics_near_the_recording_s() {
    // The buzz at 110 Hz played at E3, 164.8 Hz. The note's second harmonic, 329.6 Hz, is within
    // half a hertz of the recording's third, 330; its first is 55 Hz from any of the recording's.
    // A grain of two periods is a hump of the recording's spectrum some 110 Hz wide, which takes
    // both; one of 16 periods is some 14 Hz wide about each of the recording's harmonics, and
    // takes only the second (Rory, 5 October 2026). Measured: the first 107 dB down at 16
    // periods, where it is 7 dB over the second at 2.
    let (mut patch, module) = synchronous();
    let e3 = 440.0 * libm::exp2(-17.0 / 12.0);
    // Each of the note's first eight harmonics, in dB from the whole sound's level.
    let mut harmonics = |periods: f32| -> Vec<f64> {
        patch.set_rest(module.port(GranularOscillator::PERIODS), periods).unwrap();
        let level = render(&patch, CONFIG, &[48_000], &[pressed(0, 52)]).left;
        let tail = &level[9600..];
        (1..=8).map(|k| db(amplitude(tail, e3 * k as f64) / rms(tail))).collect()
    };
    let psola = harmonics(2.0);
    let long = harmonics(16.0);
    let short = harmonics(0.5);
    // Two periods keep the first; sixteen take it away, the second staying.
    assert!(psola[0] > psola[1] - 10.0, "{psola:?}");
    assert!(long[0] < long[1] - 60.0, "{long:?}");
    // Half a period widens the hump: the seventh, 1154 Hz, past the formant, is far louder.
    assert!(short[6] > psola[6] + 10.0, "{short:?} against {psola:?}");
}

/// The same patch rendered whole and in odd blocks, with rests moved as it plays.
fn same_whatever_the_blocks(patch: &Document, moves: &[(usize, ModuleId, usize, f32)]) {
    let mut played = vec![pressed(0, 50), pressed(7001, 57)];
    for &(at, module, input, value) in moves {
        played.push(Event { at, played: Played::Rest { input: module.port(input), value } });
    }
    played.sort_by_key(|e| e.at);
    let whole = render(patch, CONFIG, &[20_000], &played);
    let cut = render(patch, CONFIG, &[1, 7, 31, 32, 100, 19_829], &played);
    assert_eq!(whole.left, cut.left);
    assert_eq!(whole.right, cut.right);
    assert!(whole.left.iter().any(|&x| x != 0.0));
}

#[test]
fn the_oscillator_is_the_same_whatever_the_blocks() {
    type G = GranularOscillator;
    for mode in [0, 1] {
        let (mut patch, module) = patch_of(G::playing(audio(voice(130.0, 700.0, 30_000), 48), reference()));
        set(&mut patch, module, "mode", SettingChange::Choice(mode));
        // Quantized, in both modes: dorian, made custom.
        set(&mut patch, module, "pitch quantize", SettingChange::Choice(5));
        set(&mut patch, module, "pitch quantize", SettingChange::Choice(15));
        for (input, value) in [
            (G::POSITION_SPREAD, 0.05),
            (G::PITCH_SPREAD, 3.0),
            (G::PAN_SPREAD, 1.0),
            (G::REVERSE, 0.3),
            (G::SCAN, 0.5),
        ] {
            patch.set_rest(module.port(input), value).unwrap();
        }
        same_whatever_the_blocks(&patch, &[(3000, module, G::DENSITY, 45.0), (9000, module, G::FORMANT, -3.0)]);
    }
}

/// A patch of two seconds of a sine, all voices', into a granulator into the output.
fn granulated(hz: f64, granulator: Granulator) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let sampler = Sampler::playing(audio(sine(hz, 96_000), 69), reference());
    let source = patch.add(sampler);
    patch.set_voicing(source, Voicing::Global).unwrap();
    let module = patch.add(granulator);
    let output = patch.output();
    patch.connect(source.port(Sampler::AUDIO), module.port(Granulator::AUDIO)).unwrap();
    patch.connect(module.port(0), output.port(0)).unwrap();
    (patch, module)
}

#[test]
fn the_granulator_at_no_mix_is_the_sound() {
    let (patch, _) = granulated(500.0, Granulator { mix: 0.0, ..Granulator::default() });
    let level = render(&patch, CONFIG, &[24_000], &[pressed(0, 69)]).left;
    let sine = sine(500.0, 24_000);
    for at in 0..24_000 {
        assert!((level[at] - sine[at]).abs() < 1e-3, "{at}");
    }
}

#[test]
fn the_granulator_moves_the_pitch() {
    let (patch, _) = granulated(500.0, Granulator { mix: 1.0, pitch: 12.0, ..Granulator::default() });
    let level = render(&patch, CONFIG, &[48_000], &[pressed(0, 69)]).left;
    let tail = &level[12_000..];
    assert!(amplitude(tail, 1000.0) > 10.0 * amplitude(tail, 500.0));
    assert!(db(rms(tail) / rms(&sine(500.0, 4800))).abs() < 3.0);
}

#[test]
fn frozen_it_plays_on_over_what_it_held() {
    // The sine stops at two seconds; the freeze opens at half a second and holds it.
    let (mut patch, module) = granulated(500.0, Granulator { mix: 1.0, ..Granulator::default() });
    let mut played = vec![pressed(0, 69)];
    played.push(Event { at: 24_000, played: Played::Rest { input: module.port(Granulator::FREEZE), value: 1.0 } });
    let level = render(&patch, CONFIG, &[240_000], &played).left;
    // Two seconds, some forty grains, as a few grains' level wanders.
    let late = &level[144_000..];
    // Every grain is the same stretch, begun at random, so they are out of step with one
    // another and add in power. Two at once of Hann's window is less than one grain's power, so
    // the cloud is not lifted, and is 1.25 dB under the sine's level of 0.35: within 3 dB of it.
    assert!(db(rms(late) / 0.3536).abs() < 3.0, "{}", rms(late));
    // Not frozen, it falls silent once the sound has gone by.
    patch.set_rest(module.port(Granulator::FREEZE), 0.0).unwrap();
    let mut unfrozen = played.clone();
    unfrozen.remove(1);
    let level = render(&patch, CONFIG, &[144_000], &unfrozen).left;
    assert!(rms(&level[120_000..]) < 1e-3);
}

#[test]
fn the_granulator_is_the_same_whatever_the_blocks() {
    type G = Granulator;
    let (mut patch, module) = granulated(
        300.0,
        Granulator {
            mix: 0.7,
            rests: calmsynth_engine::modules::GrainRests {
                position_spread: 0.05,
                pitch_spread: 5.0,
                pan_spread: 1.0,
                reverse: 0.5,
                ..Default::default()
            },
            ..Granulator::default()
        },
    );
    patch.set_rest(module.port(G::LENGTH), 0.03).unwrap();
    same_whatever_the_blocks(&patch, &[(4000, module, G::FREEZE, 1.0), (12_000, module, G::PITCH, 7.0)]);
}

#[test]
fn an_embedded_sample_is_saved_and_loaded_whole() {
    let (mut patch, module) = synchronous();
    set(&mut patch, module, "embedded", SettingChange::Switch(true));
    let text = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&patch, None));
    let loaded = calmsynth_patchfile::load_finding(
        &calmsynth_patchfile::from_text(&text).unwrap(),
        calmsynth_patchfile::blank,
        &|_| None,
    )
    .unwrap();
    let played = [pressed(0, 52)];
    let a = render(&patch, CONFIG, &[9600], &played).left;
    let b = render(&loaded, CONFIG, &[9600], &played).left;
    assert_eq!(a, b);
}

/// The choices of the pitch quantize, by their number.
const OFF: usize = 0;
const OCTAVES: usize = 2;
const OCTAVES_AND_FIFTHS: usize = 3;
const DORIAN: usize = 5;
const CUSTOM: usize = 15;

#[test]
fn quantized_each_pitch_allowed_within_the_spread_is_as_likely() {
    let draws = 10_000;
    let moved = |quantize: &Quantize, spread: f64| -> Vec<f64> {
        (0..draws).map(|k| quantize.semitones(-1.0 + 2.0 * (k as f64 + 0.5) / draws as f64, spread)).collect()
    };
    let fifths = Quantize { chosen: OCTAVES_AND_FIFTHS, ..Quantize::default() };
    let moves = moved(&fifths, 12.0);
    for pitch in [-12.0, -5.0, 0.0, 7.0, 12.0] {
        let count = moves.iter().filter(|&&m| m == pitch).count();
        assert_eq!(count, draws / 5, "{pitch}");
    }
    // Short of the nearest pitch allowed but the grain's own, nothing moves.
    assert!(moved(&Quantize { chosen: OCTAVES, ..Quantize::default() }, 11.0).iter().all(|&m| m == 0.0));
    // Nothing allowed, nothing moves either.
    let none = Quantize { chosen: CUSTOM, octaves: [0; 9] };
    assert!(moved(&none, 24.0).iter().all(|&m| m == 0.0));
    // Off, the spread is the draw's, anywhere within it.
    let off = Quantize { chosen: OFF, ..Quantize::default() };
    assert_eq!(off.semitones(0.25, 12.0), 3.0);
}

/// A granulator on a 500 Hz sine with the pitch spread an octave, quantized as `chosen`, its
/// pitch input at `pitch`: its sound after a quarter of a second.
fn spread_an_octave(chosen: usize, pitch: f32) -> Vec<f32> {
    let granulator = Granulator {
        mix: 1.0,
        pitch,
        quantize: Quantize { chosen, ..Quantize::default() },
        rests: calmsynth_engine::modules::GrainRests { pitch_spread: 12.0, ..Default::default() },
        ..Granulator::default()
    };
    let (patch, _) = granulated(500.0, granulator);
    render(&patch, CONFIG, &[96_000], &[pressed(0, 69)]).left[12_000..].to_vec()
}

#[test]
fn quantized_to_octaves_the_grains_are_at_octaves_alone() {
    let tritone = 500.0 * libm::exp2(6.0 / 12.0);
    let octaves = spread_an_octave(OCTAVES, 0.0);
    let off = spread_an_octave(OFF, 0.0);
    for hz in [250.0, 500.0, 1000.0] {
        assert!(heard(&octaves, hz) > 30.0 * heard(&octaves, tritone), "{hz}");
    }
    // Off, the tritone between is heard as any pitch within the octave is.
    assert!(heard(&off, tritone) > 10.0 * heard(&octaves, tritone));
}

#[test]
fn the_pitch_input_is_not_quantized() {
    // Moved a minor third and spread by octaves, the grains are at the third and its octaves,
    // not brought back to the sound's own.
    let third = spread_an_octave(OCTAVES, 3.0);
    let hz = 500.0 * libm::exp2(3.0 / 12.0);
    for at in [hz / 2.0, hz, hz * 2.0] {
        assert!(heard(&third, at) > 10.0 * heard(&third, 500.0), "{at}");
    }
}

/// Whether each custom semitone of a module is ticked, by its name.
fn ticked(patch: &Document, module: ModuleId, name: &str) -> bool {
    match patch.module(module).unwrap().settings().into_iter().find(|s| s.name == name).unwrap().value {
        SettingValue::Switch(on) => on,
        other => panic!("{other:?}"),
    }
}

#[test]
fn custom_begins_as_the_choice_before_it_and_copies_an_octave_to_all() {
    let (mut patch, module) = patch_of(GranularOscillator::playing(audio(sine(440.0, 4800), 69), reference()));
    // Not custom, it lists no semitones.
    set(&mut patch, module, "pitch quantize", SettingChange::Choice(DORIAN));
    assert!(!patch.module(module).unwrap().settings().iter().any(|s| s.category.starts_with("octave ")));
    set(&mut patch, module, "pitch quantize", SettingChange::Choice(CUSTOM));
    for octave in [-4, 0, 3] {
        assert!(ticked(&patch, module, &format!("octave {octave} minor third")));
        assert!(!ticked(&patch, module, &format!("octave {octave} major third")));
    }
    set(&mut patch, module, "octave 1 major third", SettingChange::Switch(true));
    set(&mut patch, module, "octave 1 minor third", SettingChange::Switch(false));
    assert!(ticked(&patch, module, "octave 0 minor third"));
    set(&mut patch, module, "octave 1 to all", SettingChange::Switch(true));
    for octave in -4..=4 {
        assert!(ticked(&patch, module, &format!("octave {octave} major third")), "{octave}");
        assert!(!ticked(&patch, module, &format!("octave {octave} minor third")), "{octave}");
    }
    // Chosen again, custom keeps what it was.
    set(&mut patch, module, "pitch quantize", SettingChange::Choice(CUSTOM));
    assert!(ticked(&patch, module, "octave 0 major third"));
}

#[test]
fn only_the_octaves_the_spread_reaches_are_shown() {
    let (mut patch, module) = patch_of(GranularOscillator::playing(audio(sine(440.0, 4800), 69), reference()));
    set(&mut patch, module, "pitch quantize", SettingChange::Choice(CUSTOM));
    patch.set_rest(module.port(GranularOscillator::PITCH_SPREAD), 12.0).unwrap();
    let spec = patch.module(module).unwrap();
    let hidden = spec.unused_settings_resting(&patch.rests_of(module));
    let shown: Vec<&str> = spec
        .settings()
        .into_iter()
        .filter(|s| s.category.starts_with("octave ") && !hidden.contains(&s.name))
        .map(|s| s.category)
        .collect();
    assert_eq!(shown.len(), 36);
    for octave in ["octave -1", "octave 0", "octave 1"] {
        assert!(shown.contains(&octave), "{octave}");
    }
}

#[test]
fn a_custom_scale_is_saved_and_loaded() {
    let (mut patch, module) = granulated(500.0, Granulator::default());
    set(&mut patch, module, "pitch quantize", SettingChange::Choice(OCTAVES_AND_FIFTHS));
    set(&mut patch, module, "pitch quantize", SettingChange::Choice(CUSTOM));
    set(&mut patch, module, "octave -2 tritone", SettingChange::Switch(true));
    set(&mut patch, module, "octave 2 fifth", SettingChange::Switch(false));
    let text = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&patch, None));
    let loaded = calmsynth_patchfile::load_finding(
        &calmsynth_patchfile::from_text(&text).unwrap(),
        calmsynth_patchfile::blank,
        &|_| None,
    )
    .unwrap();
    let (_, granulator) = loaded.modules().find(|(_, spec)| spec.name() == "effects/granulator").unwrap();
    let before = patch.module(module).unwrap().settings();
    assert_eq!(granulator.settings(), before);
}
