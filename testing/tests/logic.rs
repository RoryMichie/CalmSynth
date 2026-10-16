//! Gates, and the modules that count: an envelope's gate input, the alternator, the flip-flop,
//! and sample and hold as an oscillator.

use calmsynth_engine::gestures::{self, Insert};
use calmsynth_engine::modules::{
    Alternator, AlternatorOrder, Envelope, EnvelopeCurves, EnvelopeMode, FlipFlop, Gain, HoldSource, Oscillator, Retrigger,
    SampleAndHold, Shape, Smoothing, SummedVoices,
};
use calmsynth_engine::settings::SettingValue;
use calmsynth_engine::{Document, End, EngineConfig, Event, Played, Voicing};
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

/// An envelope that is its gate: at full as soon as it opens, and nothing as soon as it closes.
fn square_envelope() -> Envelope {
    Envelope {
        attack: 0.0,
        decay: 0.0,
        sustain: 1.0,
        release: 0.0,
        retrigger: Retrigger::EveryNote,
        mode: EnvelopeMode::Gated,
        hold: 0.0,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::EXPONENTIAL,
    }
}

/// The runs of samples above a half, as (start, length).
fn runs_above_half(samples: &[f32]) -> Vec<(usize, usize)> {
    let mut runs = Vec::new();
    let mut start = None;
    for (at, &sample) in samples.iter().enumerate() {
        match (sample > 0.5, start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                runs.push((from, at - from));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        runs.push((from, samples.len() - from));
    }
    runs
}

/// Where the value changes.
fn changes(samples: &[f32]) -> Vec<usize> {
    samples
        .windows(2)
        .enumerate()
        .filter(|(_, w)| w[0] != w[1])
        .map(|(at, _)| at + 1)
        .collect()
}

/// An envelope gated by a square LFO of 100 Hz, straight to the output. The square's edges are
/// smoothed, which an LFO's are not to begin with, so that its first sample is the middle of its
/// jump, as the timings below count.
fn gated_envelope() -> Document {
    let mut patch = Document::new();
    let rhythm = patch.add(Oscillator {
        smoothing: Smoothing::Smooth,
        ..Oscillator::hertz(100.0).shaped(Shape::Square)
    });
    let envelope = patch.add(square_envelope());
    let output = patch.output();
    gestures::connect(
        &mut patch,
        rhythm.port(0),
        envelope.port(Envelope::GATE),
    )
    .unwrap();
    patch.connect(envelope.port(0), output.port(0)).unwrap();
    patch
}

#[test]
fn a_gate_input_is_connected_straight_and_not_by_a_modulation() {
    let patch = gated_envelope();
    // The oscillator, the envelope, and the output: no modulation between.
    assert_eq!(patch.modules().count(), 3);
    assert!(patch.modules().all(|(_, spec)| !spec.is_modulation()));
}

#[test]
fn an_envelope_with_nothing_at_its_gate_follows_the_key() {
    let mut patch = Document::new();
    let envelope = patch.add(square_envelope());
    let output = patch.output();
    patch.connect(envelope.port(0), output.port(0)).unwrap();
    let played = [pressed(100, 60), released(1000, 60)];
    let left = render(&patch, CONFIG, &[2000], &played).left;
    assert_eq!(runs_above_half(&left), [(100, 900)]);
}

#[test]
fn an_envelope_follows_its_gate_while_the_key_is_held_and_closes_with_the_key() {
    let patch = gated_envelope();
    // Held for 4800 samples, ten cycles of the square; released while the square is high.
    let played = [pressed(0, 60), released(4920, 60)];
    let left = render(&patch, CONFIG, &[9600], &played).left;
    let runs = runs_above_half(&left);
    // Open for the square's high half, 240 samples less the one its smoothed rise takes to pass
    // a half, as its first sample is the middle of its jump; the last run is cut short by the
    // key.
    assert_eq!(runs.len(), 11, "{runs:?}");
    for (n, &run) in runs[..10].iter().enumerate() {
        assert_eq!(run, (480 * n + 1, 239), "{runs:?}");
    }
    assert_eq!(runs[10], (4801, 119), "{runs:?}");
    // The square carries on, but the envelope closes with the key, its release of no time a
    // sample 60 dB down, and stays closed.
    assert_eq!(left[4920], 0.001);
    assert!(left[4921..].iter().all(|&s| s == 0.0), "{:?}", &left[4915..4930]);
}

#[test]
fn a_note_that_begins_an_envelope_again_waits_for_its_gate_to_open() {
    let mut patch = Document::new();
    // A gate that rests shut: the envelope never opens, whatever the key does.
    let envelope = patch.add(square_envelope());
    let output = patch.output();
    patch.set_rest(envelope.port(Envelope::GATE), 0.0).unwrap();
    patch.connect(envelope.port(0), output.port(0)).unwrap();
    let left = render(&patch, CONFIG, &[1000], &[pressed(0, 60)]).left;
    assert!(left.iter().all(|&s| s == 0.0));
}

fn alternator(steps: u32, order: AlternatorOrder) -> Document {
    let mut patch = Document::new();
    let alternator = patch.add(Alternator { steps, order });
    let output = patch.output();
    patch.connect(alternator.port(0), output.port(0)).unwrap();
    patch
}

/// Plays one note after another, each held 100 samples with 100 between, and gives what each
/// sounded at.
fn one_after_another(patch: &Document, notes: usize) -> Vec<f32> {
    let played: Vec<Event> = (0..notes)
        .flat_map(|n| [pressed(200 * n, 60), released(200 * n + 100, 60)])
        .collect();
    let left = render(patch, CONFIG, &[200 * notes], &played).left;
    (0..notes).map(|n| left[200 * n + 50]).collect()
}

#[test]
fn an_alternator_gives_notes_their_steps_in_turn() {
    let flip = alternator(2, AlternatorOrder::InTurn);
    assert_eq!(one_after_another(&flip, 5), [0.0, 1.0, 0.0, 1.0, 0.0]);
    let three = alternator(3, AlternatorOrder::InTurn);
    assert_eq!(one_after_another(&three, 4), [0.0, 0.5, 1.0, 0.0]);
}

#[test]
fn an_alternator_counts_across_voices_and_each_voice_keeps_its_step() {
    // Two notes held together: one is 0 and the other 1, and they sum to 1 while both sound.
    let patch = alternator(2, AlternatorOrder::InTurn);
    let played = [pressed(0, 60), pressed(10, 64), released(100, 60)];
    let left = render(&patch, CONFIG, &[200], &played).left;
    assert_eq!(left[5], 0.0);
    assert_eq!(left[50], 1.0);
    // The first note gone, the second keeps its own step.
    assert_eq!(left[150], 1.0);
}

#[test]
fn an_alternator_at_random_gives_only_its_steps_and_not_always_the_same() {
    let patch = alternator(4, AlternatorOrder::AtRandom);
    let steps = one_after_another(&patch, 40);
    let allowed = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0];
    assert!(steps.iter().all(|s| allowed.contains(s)), "{steps:?}");
    for step in allowed {
        assert!(steps.contains(&step), "{step} never came: {steps:?}");
    }
}

/// A flip-flop triggered by a square of `hertz`, and the square, each by itself.
fn flipped(hertz: f64, samples: usize) -> (Vec<f32>, Vec<f32>) {
    let mut patch = Document::new();
    let square = patch.add(Oscillator::hertz(hertz).shaped(Shape::Square));
    let flip = patch.add(FlipFlop {
        retrigger: Retrigger::Never,
    });
    let output = patch.output();
    patch.connect(square.port(0), flip.port(FlipFlop::TRIGGER)).unwrap();
    patch.connect(flip.port(0), output.port(0)).unwrap();
    let flip = render(&patch, CONFIG, &[samples], &[]).left;

    let mut patch = Document::new();
    let square = patch.add(Oscillator::hertz(hertz).shaped(Shape::Square));
    let output = patch.output();
    patch.connect(square.port(0), output.port(0)).unwrap();
    let square = render(&patch, CONFIG, &[samples], &[]).left;
    (flip, square)
}

/// Where the signal rises through nothing.
fn rises(samples: &[f32]) -> usize {
    samples.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
}

#[test]
fn a_flip_flop_halves_a_square() {
    // 1234.5 Hz, so that the edges fall anywhere between samples.
    let (flip, square) = flipped(1234.5, 48_000);
    let (halved, whole) = (rises(&flip), rises(&square));
    assert!(halved.abs_diff(whole / 2) <= 1, "{halved} against {whole}");
    // Away from its steps it is -1 or 1, and every step is smoothed, a sample either side.
    let between = flip.iter().filter(|s| s.abs() != 1.0).count();
    assert!(between > 0 && between <= 4 * whole, "{between}");
    assert!(flip.iter().all(|s| s.abs() <= 1.0));
}

#[test]
fn a_flip_flop_is_one_sample_late() {
    let mut patch = Document::new();
    // Smoothed, as an LFO's square is not to begin with, so that its rise falls between samples.
    let square = patch.add(Oscillator {
        smoothing: Smoothing::Smooth,
        ..Oscillator::hertz(1.0).shaped(Shape::Square)
    });
    let flip = patch.add(FlipFlop {
        retrigger: Retrigger::Never,
    });
    let output = patch.output();
    patch.connect(square.port(0), flip.port(FlipFlop::TRIGGER)).unwrap();
    patch.connect(flip.port(0), output.port(0)).unwrap();
    let flip = render(&patch, CONFIG, &[400], &[]).left;
    // The square is 0 at its first sample, its jump smoothed, and 1 at its second, so it rises
    // through a half halfway between them. The flip-flop's step is centred a sample later,
    // halfway between its second and third: -1, then -0.75 and 0.75 by polyBLEP, then 1.
    assert_eq!(&flip[..4], [-1.0, -0.75, 0.75, 1.0]);
    assert!(flip[3..].iter().all(|&s| s == 1.0));
}

#[test]
fn sample_and_hold_holds_what_its_input_hears() {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(440.0));
    let hold = patch.add(SampleAndHold {
        source: HoldSource::Input,
        ..SampleAndHold::hertz(1000.0)
    });
    let output = patch.output();
    patch.connect(sine.port(0), hold.port(SampleAndHold::AUDIO)).unwrap();
    patch.connect(hold.port(0), output.port(0)).unwrap();
    let held = render(&patch, CONFIG, &[4800], &[]).left;

    let mut plain = Document::new();
    let sine = plain.add(Oscillator::hertz(440.0));
    let output = plain.output();
    plain.connect(sine.port(0), output.port(0)).unwrap();
    let sine = render(&plain, CONFIG, &[4800], &[]).left;

    let changed = changes(&held);
    // 1000 times a second: every 48 samples.
    assert!(changed.len() >= 98, "{}", changed.len());
    for pair in changed.windows(2) {
        assert!((47..=49).contains(&(pair[1] - pair[0])), "{changed:?}");
    }
    for &at in &changed {
        assert_eq!(held[at], sine[at], "at {at}");
    }
}

#[test]
fn sample_and_hold_follows_the_keyboard_as_an_oscillator() {
    let tracked = SampleAndHold {
        pitch: 0.0,
        tracking: 1.0,
        retrigger: Retrigger::EveryNote,
        ..SampleAndHold::hertz(0.0)
    };
    let count = |key| {
        let mut patch = Document::new();
        let hold = patch.add(tracked);
        let output = patch.output();
        patch.connect(hold.port(0), output.port(0)).unwrap();
        changes(&render(&patch, CONFIG, &[4800], &[pressed(0, key)]).left).len()
    };
    // At the A of 440 Hz, 44 values in a tenth of a second; an octave up, twice as many. Some
    // draws may land on the value before, so a little is allowed.
    let (a, octave) = (count(69), count(81));
    assert!((42..=44).contains(&a), "{a}");
    assert!((86..=88).contains(&octave), "{octave}");
}

#[test]
fn sample_and_hold_gives_out_sound() {
    let spec: &dyn calmsynth_engine::ModuleSpec = &SampleAndHold::hertz(2.0);
    let outputs = spec.outputs();
    assert_eq!(outputs.len(), 1);
    assert!(outputs[0].audio);
    assert_eq!(outputs[0].name, "audio");
}

#[test]
fn sample_and_hold_put_into_a_path_of_sound_holds_that_sound() {
    let mut patch = Document::new();
    let oscillator = patch.add(Oscillator::ratio(1.0));
    let gain = patch.add(Gain { amplitude: 1.0 });
    patch.connect(oscillator.port(0), gain.port(0)).unwrap();
    let connection = patch.connections().next().unwrap().0;
    let hold = gestures::insert(
        &mut patch,
        Insert::Between(connection),
        std::sync::Arc::new(SampleAndHold::hertz(2.0)),
    )
    .unwrap();
    let spec = patch.module(hold).unwrap();
    let setting = |name| {
        spec.settings()
            .into_iter()
            .find(|s| s.name == name)
            .unwrap()
            .value
    };
    assert!(matches!(setting("source"), SettingValue::Choice { chosen: 1, .. }));
    // Its sound in from the oscillator, its sound out to the gain.
    let ends: Vec<(End, End)> = patch.connections().map(|(_, c)| (c.from, c.to)).collect();
    assert!(ends.contains(&(oscillator.port(0), hold.port(SampleAndHold::AUDIO))));
    assert!(ends.contains(&(hold.port(0), gain.port(0))));
    // It plays per voice, as the oscillator that feeds it does.
    assert_eq!(patch.voicing(hold), Some(Voicing::PerVoice));
}

#[test]
fn sample_and_hold_put_before_the_voice_sum_plays_as_what_feeds_it() {
    let mut patch = Document::new();
    let oscillator = patch.add(Oscillator::ratio(1.0));
    let gain = patch.add(Gain { amplitude: 1.0 });
    let summed = patch.add(SummedVoices { amplitude: 1.0 });
    patch.connect(oscillator.port(0), gain.port(0)).unwrap();
    patch.connect(gain.port(0), summed.port(SummedVoices::AUDIO)).unwrap();
    let hold = gestures::insert(
        &mut patch,
        Insert::Before(summed.port(SummedVoices::AUDIO)),
        std::sync::Arc::new(SampleAndHold::hertz(2.0)),
    )
    .unwrap();
    // The gain follows the oscillator, per voice; the sample and hold follows as the gain does,
    // and so holds each voice's sound before the voices are added.
    assert_eq!(patch.voicing(hold), patch.voicing(gain));
    assert!(patch.per_voice().contains(&hold));
}

#[test]
fn a_patch_saved_when_sample_and_hold_gave_out_random_still_loads() {
    let mut patch = Document::new();
    let hold = patch.add(SampleAndHold::hertz(2.0));
    let output = patch.output();
    patch.connect(hold.port(0), output.port(0)).unwrap();
    let mut saved = calmsynth_patchfile::save(&patch, None);
    saved.connections[0].from.1 = "random".into();
    let loaded = calmsynth_patchfile::load(&saved).unwrap();
    assert_eq!(loaded.connections().count(), 1);
}
