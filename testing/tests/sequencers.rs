//! Sequencers (docs/modules/notes/): the step sequencer's notes, numbered, timed by the host's
//! tempo, begun again by a key after silence; a group playing them as it would play the same
//! notes from the keys; a glide holding a number; an envelope hearing each new number as a new
//! note; each the same in any blocks, as the reference has it, and split.

use std::sync::Arc;

use calmsynth_engine::modules::{
    Envelope, EnvelopeCurves, EnvelopeMode, Gain, NoteSignals, Oscillator, Retrigger, Root, Shape, Step, StepKind,
    StepSequencer,
};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, Played, Serial, Voicing};
use calmsynth_render::{render, render_split};
use calmsynth_testing::{Threads, assert_same_bits};

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

/// A sixteenth at 120 beats a minute, in samples.
const STEP: usize = 6000;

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

/// The same in any blocks, as the reference, and split.
fn the_same_everywhere(patch: &Document, played: &[Event], length: usize) -> Vec<f32> {
    let whole = render(patch, CONFIG, &[length], played).both();
    let cut = render(patch, CONFIG, &[1, 31, 32, 33, 1000, 1601, length - 2698], played).both();
    assert_same_bits(&whole, &cut);
    let reference = calmsynth_testing::reference::render_one_sample_at_a_time(patch, CONFIG, length, played).concat();
    assert_same_bits(&whole, &reference);
    for tasks in [2, 5] {
        assert_same_bits(&render_split(patch, CONFIG, &[length], played, tasks, &Threads).both(), &whole);
        assert_same_bits(&render_split(patch, CONFIG, &[length], played, tasks, &Serial).both(), &whole);
    }
    whole
}

/// A step sequencer of these steps, one of its outputs into the output.
fn heard(steps: Vec<Step>, port: usize, played: &[Event], length: usize) -> Vec<f32> {
    let mut patch = Document::new();
    let sequencer = patch.add(StepSequencer { steps: Arc::from(steps), ..StepSequencer::default() });
    let output = patch.output();
    patch.connect(sequencer.port(port), output.port(0)).unwrap();
    let both = the_same_everywhere(&patch, played, length);
    both[..length].to_vec()
}

#[test]
fn each_step_is_a_note_numbered_after_the_last_its_gate_open_for_half_the_step() {
    let played = [pressed(0, 60)];
    let gate = heard(StepSequencer::default().steps.to_vec(), StepSequencer::GATE, &played, 5 * STEP);
    for (k, number) in [1.0, 2.0, 3.0, 4.0, 5.0].into_iter().enumerate() {
        assert_eq!(gate[k * STEP], number, "step {k}");
        assert_eq!(gate[k * STEP + STEP / 2 - 1], number, "step {k}");
        assert_eq!(gate[k * STEP + STEP / 2], 0.0, "step {k}");
    }
    let pitch = heard(StepSequencer::default().steps.to_vec(), StepSequencer::PITCH, &played, 5 * STEP);
    for (k, semitones) in [0.0, 3.0, 7.0, 12.0, 0.0].into_iter().enumerate() {
        assert_eq!(pitch[k * STEP + 10], 60.0 - 69.0 + semitones, "step {k}");
    }
}

#[test]
fn a_glide_keeps_the_number_and_a_rest_closes_the_gate() {
    let steps = vec![
        Step::note(0),
        Step { kind: StepKind::Glide, ..Step::note(5) },
        Step { kind: StepKind::Rest, ..Step::note(0) },
        Step::note(7),
    ];
    let played = [pressed(0, 69)];
    let gate = heard(steps.clone(), StepSequencer::GATE, &played, 4 * STEP);
    // Held on through the first step into the glide, which closes at its own half.
    assert_eq!(gate[STEP - 1], 1.0);
    assert_eq!(gate[STEP], 1.0);
    assert_eq!(gate[STEP + STEP / 2], 0.0);
    assert_eq!(gate[2 * STEP + 10], 0.0);
    assert_eq!(gate[3 * STEP + 10], 2.0);
    let pitch = heard(steps, StepSequencer::PITCH, &played, 4 * STEP);
    assert_eq!(pitch[STEP - 1], 0.0);
    assert_eq!(pitch[STEP], 5.0);
    assert_eq!(pitch[2 * STEP + 10], 5.0);
}

#[test]
fn it_begins_again_when_a_key_goes_down_after_silence_and_follows_the_held_key() {
    let played = [pressed(0, 60), released(STEP + 100, 60), pressed(3 * STEP, 62), pressed(3 * STEP + 3000, 64)];
    let gate = heard(StepSequencer::default().steps.to_vec(), StepSequencer::GATE, &played, 5 * STEP);
    assert_eq!(gate[STEP + 99], 2.0);
    assert_eq!(gate[STEP + 100], 0.0);
    assert_eq!(gate[3 * STEP], 3.0);
    let pitch = heard(StepSequencer::default().steps.to_vec(), StepSequencer::PITCH, &played, 5 * STEP);
    // Begun again from its first step, on the D; the E, pressed within the step, roots the next.
    assert_eq!(pitch[3 * STEP + 10], 62.0 - 69.0);
    assert_eq!(pitch[4 * STEP + 10], 64.0 - 69.0 + 3.0);
    // A fixed root plays from its own key, whatever is held.
    let mut patch = Document::new();
    let sequencer = patch.add(StepSequencer { root: Root::Fixed(48), ..StepSequencer::default() });
    let output = patch.output();
    patch.connect(sequencer.port(StepSequencer::PITCH), output.port(0)).unwrap();
    assert_eq!(render(&patch, CONFIG, &[STEP], &played).left[10], 48.0 - 69.0);
}

#[test]
fn the_step_length_follows_the_host_s_tempo() {
    let played = [
        Event {
            at: 0,
            played: Played::Tempo { bpm: 60.0 },
        },
        pressed(0, 60),
    ];
    let gate = heard(StepSequencer::default().steps.to_vec(), StepSequencer::GATE, &played, 3 * STEP);
    // At half the tempo a step is twice as long, its gate open for half of it.
    assert_eq!(gate[STEP - 1], 1.0);
    assert_eq!(gate[STEP], 0.0);
    assert_eq!(gate[2 * STEP - 1], 0.0);
    assert_eq!(gate[2 * STEP], 2.0);
}

/// A saw into the output, played by the patch's own voices; with a step sequencer cabled into
/// its note, or not.
fn played_saw(cabled: bool, polyphony: calmsynth_engine::polyphony::Polyphony) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = patch.output();
    patch.connect(saw.port(0), output.port(0)).unwrap();
    patch.set_polyphony(polyphony).unwrap();
    let note = patch.group_note(None).unwrap();
    let sequencer = patch.add(StepSequencer::default());
    if cabled {
        patch.connect(sequencer.port(StepSequencer::PITCH), note.port(NoteSignals::PITCH_IN)).unwrap();
        patch.connect(sequencer.port(StepSequencer::GATE), note.port(NoteSignals::GATE_IN)).unwrap();
        patch.connect(sequencer.port(StepSequencer::VELOCITY), note.port(NoteSignals::VELOCITY_IN)).unwrap();
    }
    (patch, sequencer)
}

#[test]
fn a_group_plays_a_step_sequencer_s_notes_as_it_plays_the_same_from_the_keys() {
    use calmsynth_engine::polyphony::Polyphony;
    // The C held for five steps: C, E flat, G, the C above, and C again, each half a step long.
    let held = [pressed(0, 60), released(5 * STEP, 60)];
    let mut keys = Vec::new();
    for (k, key) in [60u8, 63, 67, 72, 60].into_iter().enumerate() {
        keys.push(pressed(k * STEP, key));
        keys.push(released(k * STEP + STEP / 2, key));
    }
    for polyphony in [Polyphony::Poly(4), Polyphony::MonoRetrigger] {
        let (cabled, _) = played_saw(true, polyphony);
        let (plain, _) = played_saw(false, polyphony);
        let heard = the_same_everywhere(&cabled, &held, 6 * STEP);
        assert!(heard.iter().any(|s| s.abs() > 0.1));
        assert_same_bits(&heard, &render(&plain, CONFIG, &[6 * STEP], &keys).both());
    }
}

/// A step sequencer's gate into an envelope copied for its notes, begun only by the first note,
/// straight or by way of a gain that keeps the value but not that it is a number; its notes
/// joined with no gap.
fn numbered_envelope(straight: bool) -> Document {
    let mut patch = Document::new();
    let sequencer = patch.add(StepSequencer::default());
    patch.set_rest(sequencer.port(StepSequencer::GATE_LENGTH), 1.0).unwrap();
    let envelope = patch.add(Envelope {
        attack: 0.01,
        decay: 0.01,
        sustain: 0.5,
        release: 0.05,
        hold: 0.0,
        retrigger: Retrigger::FirstNote,
        mode: EnvelopeMode::Gated,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::default(),
    });
    patch.set_voicing(envelope, Voicing::Follow).unwrap();
    let output = patch.output();
    if straight {
        patch.connect(sequencer.port(StepSequencer::GATE), envelope.port(Envelope::GATE)).unwrap();
    } else {
        let gain = patch.add(Gain { amplitude: 1.0 });
        patch.connect(sequencer.port(StepSequencer::GATE), gain.port(Gain::AUDIO)).unwrap();
        patch.connect(gain.port(0), envelope.port(Envelope::GATE)).unwrap();
    }
    patch.connect(envelope.port(Envelope::LEVEL), output.port(0)).unwrap();
    let copies = patch.voice_groups();
    assert_eq!(patch.numbered_inputs(envelope, &copies) != 0, straight);
    patch
}

#[test]
fn a_new_note_number_at_a_gate_that_hears_numbers_begins_an_envelope_again() {
    // Joined with no gap, the gate never closes: an envelope hearing numbers begins again at
    // each step, one hearing only a gate does not.
    let played = [pressed(0, 60)];
    let numbered = the_same_everywhere(&numbered_envelope(true), &played, 2 * STEP);
    let plain = render(&numbered_envelope(false), CONFIG, &[2 * STEP], &played).left;
    assert_same_bits(&numbered[..STEP], &plain[..STEP]);
    assert_eq!(plain[STEP + 240], 0.5);
    assert!(numbered[STEP + 240] > 0.7, "{}", numbered[STEP + 240]);
}
