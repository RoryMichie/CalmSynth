//! The pitch detector (engine/src/modules/notes/pitch_detector.rs): notes from what the host sends
//! in, numbered, at the sound's pitch; nothing from silence, from a sound below the threshold, or
//! from noise above it; one note through a glide in continuous mode and a note a semitone in notes
//! mode, vibrato about a note keeping it; a syllable on one pitch a note of its own with transients
//! and not without; a group playing its notes; and each the same in any blocks, as the reference,
//! and split.

use calmsynth_engine::modules::{HostInputSignals, NoteSignals, Oscillator, PitchDetector, Shape};
use calmsynth_engine::{Document, EngineConfig, Serial};
use calmsynth_render::{render_split_with_input, render_with_input};
use calmsynth_testing::reference::render_one_sample_at_a_time_with_input;
use calmsynth_testing::{Threads, assert_same_bits};

const RATE: f64 = 48_000.0;
const CONFIG: EngineConfig = EngineConfig::at(RATE);

fn samples(seconds: f64) -> usize {
    (seconds * RATE) as usize
}

/// A sung vowel's harmonics, the fundamental quieter than the second and third, at `level`, its
/// frequency in hertz at each sample.
fn vowel(frequencies: impl Iterator<Item = f64>, level: impl Fn(usize) -> f64) -> Vec<f32> {
    let mut phase = 0.0f64;
    frequencies
        .enumerate()
        .map(|(n, frequency)| {
            phase = (phase + frequency / RATE).fract();
            let wave: f64 = [0.3, 0.5, 0.4, 0.2, 0.1]
                .iter()
                .enumerate()
                .map(|(k, a)| a * (std::f64::consts::TAU * phase * (k + 1) as f64).sin())
                .sum();
            (level(n) * wave) as f32
        })
        .collect()
}

fn steady(frequency: f64, seconds: f64, level: f64) -> Vec<f32> {
    vowel(std::iter::repeat_n(frequency, samples(seconds)), |_| level)
}

fn silence(seconds: f64) -> Vec<f32> {
    vec![0.0; samples(seconds)]
}

fn semitones(frequency: f64) -> f32 {
    (12.0 * (frequency / 440.0).log2()) as f32
}

/// A detector hearing the host's main input, one of its outputs into the output.
fn detecting(detector: PitchDetector, port: usize) -> Document {
    let mut patch = Document::new();
    let host = patch.add(HostInputSignals::default());
    let detector = patch.add(detector);
    let output = patch.output();
    patch.connect(host.port(0), detector.port(PitchDetector::AUDIO)).unwrap();
    patch.connect(detector.port(port), output.port(0)).unwrap();
    patch
}

/// What one output gives for this sound, sent on both channels.
fn heard(detector: PitchDetector, port: usize, sound: &[f32]) -> Vec<f32> {
    let patch = detecting(detector, port);
    render_with_input(&patch, CONFIG, &[sound.len()], &[], &[sound.to_vec(), sound.to_vec()]).left
}

/// The numbers the gate gave, in order, each once.
fn numbers(gate: &[f32]) -> Vec<f32> {
    let mut seen: Vec<f32> = Vec::new();
    for &g in gate {
        if g != 0.0 && seen.last() != Some(&g) {
            seen.push(g);
        }
    }
    seen
}

#[test]
fn a_sung_note_is_a_note_at_its_pitch_numbered_after_the_last_and_ends_in_silence() {
    let sound = [silence(0.2), steady(220.0, 0.5, 0.3), silence(0.3), steady(329.6, 0.5, 0.3)].concat();
    let gate = heard(PitchDetector::default(), PitchDetector::GATE, &sound);
    let pitch = heard(PitchDetector::default(), PitchDetector::PITCH, &sound);
    // Nothing in the silence; the first note within 40 ms of the sound.
    assert!(gate[..samples(0.2)].iter().all(|&g| g == 0.0));
    assert_eq!(gate[samples(0.24)], 1.0);
    assert!((pitch[samples(0.5)] - semitones(220.0)).abs() < 0.05, "{}", pitch[samples(0.5)]);
    // Ended within the hold and the follower's fall of the silence.
    assert_eq!(gate[samples(0.8)], 0.0);
    assert_eq!(gate[samples(1.2)], 2.0);
    assert!((pitch[samples(1.3)] - semitones(329.6)).abs() < 0.05, "{}", pitch[samples(1.3)]);
    assert_eq!(numbers(&gate), [1.0, 2.0]);
}

#[test]
fn a_sound_below_the_threshold_and_noise_above_it_play_nothing() {
    let quiet = steady(220.0, 0.5, 0.003);
    assert!(heard(PitchDetector::default(), PitchDetector::GATE, &quiet).iter().all(|&g| g == 0.0));
    let mut seed = 7u32;
    let noise: Vec<f32> = (0..samples(1.0))
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            0.5 * ((seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5)
        })
        .collect();
    assert!(heard(PitchDetector::default(), PitchDetector::GATE, &noise).iter().all(|&g| g == 0.0));
    let clarity = heard(PitchDetector::default(), PitchDetector::CLARITY, &noise);
    assert!(clarity.iter().all(|&c| c < 0.7));
}

/// An octave's glide up from 220 Hz over a second, after a tenth of a second at 220.
fn glide() -> Vec<f32> {
    let frequencies = (0..samples(1.2)).map(|n| 220.0 * 2f64.powf(((n as f64 / RATE) - 0.1).clamp(0.0, 1.0)));
    vowel(frequencies, |_| 0.3)
}

#[test]
fn continuous_mode_follows_a_glide_as_one_note_and_notes_mode_gives_a_note_a_semitone() {
    let sound = glide();
    let gate = heard(PitchDetector::default(), PitchDetector::GATE, &sound);
    assert_eq!(numbers(&gate), [1.0]);
    let pitch = heard(PitchDetector::default(), PitchDetector::PITCH, &sound);
    for at in [0.4f64, 0.7, 1.0] {
        // Late by about 1 / lowest, 17 ms.
        let then = 220.0 * 2f64.powf((at - 0.1 - 0.017).clamp(0.0, 1.0));
        assert!(
            (pitch[samples(at)] - semitones(then)).abs() < 0.25,
            "at {at}: {} for {}",
            pitch[samples(at)],
            semitones(then)
        );
    }
    let notes = PitchDetector { notes: true, ..PitchDetector::default() };
    let gate = heard(notes.clone(), PitchDetector::GATE, &sound);
    let count = numbers(&gate).len();
    assert!((12..=14).contains(&count), "{count} notes");
    let pitch = heard(notes, PitchDetector::PITCH, &sound);
    assert!(pitch[samples(0.1)..].iter().all(|&p| p == p.round()));
    assert_eq!(pitch[samples(0.1)], semitones(220.0).round());
    assert_eq!(pitch[samples(1.19)], 0.0);
}

#[test]
fn in_notes_mode_vibrato_about_a_note_keeps_it() {
    // A third of a semitone either way, five times a second.
    let frequencies = (0..samples(1.0))
        .map(|n| 220.0 * 2f64.powf(0.3 / 12.0 * (std::f64::consts::TAU * 5.0 * n as f64 / RATE).sin()));
    let sound = vowel(frequencies, |_| 0.3);
    let gate = heard(PitchDetector { notes: true, ..PitchDetector::default() }, PitchDetector::GATE, &sound);
    assert_eq!(numbers(&gate), [1.0]);
}

#[test]
fn with_transients_a_syllable_on_the_same_pitch_is_a_note_of_its_own() {
    // Two syllables: a dip of 20 dB for 40 ms between, still above the threshold and pitched.
    let (dip, back) = (samples(0.4), samples(0.44));
    let sound = vowel(std::iter::repeat_n(220.0, samples(0.8)), |n| if (dip..back).contains(&n) { 0.03 } else { 0.3 });
    let with = heard(PitchDetector::default(), PitchDetector::GATE, &sound);
    assert_eq!(numbers(&with), [1.0, 2.0]);
    assert_eq!(with[back + samples(0.005)], 2.0);
    let without = heard(PitchDetector { transients: false, ..PitchDetector::default() }, PitchDetector::GATE, &sound);
    assert_eq!(numbers(&without), [1.0]);
}

/// A saw played by the patch's voices, its note cabled from a detector hearing the host.
fn played() -> Document {
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = patch.output();
    patch.connect(saw.port(0), output.port(0)).unwrap();
    patch.set_polyphony(calmsynth_engine::polyphony::Polyphony::MonoRetrigger).unwrap();
    let note = patch.group_note(None).unwrap();
    let host = patch.add(HostInputSignals::default());
    let detector = patch.add(PitchDetector { notes: true, ..PitchDetector::default() });
    patch.connect(host.port(0), detector.port(PitchDetector::AUDIO)).unwrap();
    for (from, to) in [
        (PitchDetector::PITCH, NoteSignals::PITCH_IN),
        (PitchDetector::GATE, NoteSignals::GATE_IN),
        (PitchDetector::VELOCITY, NoteSignals::VELOCITY_IN),
    ] {
        patch.connect(detector.port(from), note.port(to)).unwrap();
    }
    patch
}

#[test]
fn a_group_plays_the_notes_it_hears_and_each_is_the_same_in_any_blocks_as_the_reference_and_split() {
    let sound = [silence(0.1), steady(220.0, 0.3, 0.3), silence(0.2), glide()].concat();
    let input = [sound.clone(), sound.clone()];
    let length = sound.len();
    let patch = played();
    let rendered = render_with_input(&patch, CONFIG, &[length], &[], &input);
    // Silent before the voice, sounding while it sings.
    assert!(rendered.left[..samples(0.1)].iter().all(|&s| s == 0.0));
    assert!(rendered.left[samples(0.2)..samples(0.3)].iter().any(|s| s.abs() > 0.1));
    let whole = rendered.both();
    let cut = render_with_input(&patch, CONFIG, &[1, 31, 32, 33, 1000, 1601, length - 2698], &[], &input).both();
    assert_same_bits(&whole, &cut);
    let reference = render_one_sample_at_a_time_with_input(&patch, CONFIG, length, &[], &[&sound, &sound]).concat();
    assert_same_bits(&whole, &reference);
    for tasks in [2, 5] {
        assert_same_bits(
            &render_split_with_input(&patch, CONFIG, &[length], &[], &input, tasks, &Threads).both(),
            &whole,
        );
        assert_same_bits(
            &render_split_with_input(&patch, CONFIG, &[length], &[], &input, tasks, &Serial).both(),
            &whole,
        );
    }
}

#[test]
fn a_probe_on_it_reads_each_sung_note_with_no_key_pressed() {
    use calmsynth_engine::modules::{Probe, ProbeReads, ProbeWhen};
    // At its gate, of the latest note: the source's own, as no key is pressed.
    let mut patch = detecting(PitchDetector::default(), PitchDetector::PITCH);
    let detector = patch.modules().find(|(_, spec)| spec.name() == "notes/pitch detector").unwrap().0;
    let probe = patch.add(Probe {
        reads: ProbeReads::Note,
        when: ProbeWhen::Trigger,
        windup: 0.0,
        interval: 1.0,
        every_voice: false,
    });
    patch.connect(detector.port(PitchDetector::PITCH), probe.port(Probe::AUDIO)).unwrap();
    patch.connect(detector.port(PitchDetector::GATE), probe.port(Probe::TRIGGER)).unwrap();
    let sound = [
        silence(0.1),
        steady(220.0, 0.3, 0.3),
        silence(0.2),
        steady(329.6, 0.3, 0.3),
        silence(0.2),
        steady(440.0, 0.3, 0.3),
    ]
    .concat();
    let rendered = render_with_input(&patch, CONFIG, &[sound.len()], &[], &[sound.clone(), sound.clone()]);
    let told: Vec<f32> = rendered
        .readings
        .iter()
        .filter(|reading| reading.module == probe)
        .map(|reading| reading.report.left[0])
        .collect();
    assert_eq!(told.len(), 3, "{told:?}");
    for (heard, frequency) in told.iter().zip([220.0, 329.6, 440.0]) {
        assert!((heard - semitones(frequency)).abs() < 0.1, "{told:?}");
    }
}
