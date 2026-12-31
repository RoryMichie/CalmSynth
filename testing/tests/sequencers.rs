//! Sequencers (engine/src/modules/notes/): the step sequencer's notes, numbered, timed by the host's
//! tempo, begun again by a key after silence; a group playing them as it would play the same
//! notes from the keys; a glide holding a number; an envelope hearing each new number as a new
//! note; each the same in any blocks, as the reference has it, and split.

use std::sync::Arc;

use calmsynth_engine::modules::{
    Envelope, EnvelopeCurves, EnvelopeMode, Gain, NoteSignals, Oscillator, PolySequencer, Retrigger, Root,
    SequencedNote, Shape, Step, StepKind, StepSequencer,
};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, Played, Serial, Voicing};
use calmsynth_render::{render, render_split};
use calmsynth_testing::{Threads, assert_same_bits};

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

/// A sixteenth at 120 beats a minute, in samples.
const STEP: usize = 6000;

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

fn released(at: usize, key: u8) -> Event {
    Event { at, played: Played::Released { key } }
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
    let played = [Event { at: 0, played: Played::Tempo { bpm: 60.0 } }, pressed(0, 60)];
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

/// A beat at 120 a minute, in samples.
const BEAT: usize = 24_000;

fn poly(notes: Vec<SequencedNote>, loop_length: f64) -> PolySequencer {
    PolySequencer { notes: notes.into(), loop_length, ..PolySequencer::default() }
}

/// A polyphonic sequencer, one of its outputs into the output, every channel's added.
fn heard_poly(sequencer: PolySequencer, port: usize, played: &[Event], length: usize) -> Vec<f32> {
    let mut patch = Document::new();
    let module = patch.add(sequencer);
    let output = patch.output();
    patch.connect(module.port(port), output.port(0)).unwrap();
    the_same_everywhere(&patch, played, length)[..length].to_vec()
}

#[test]
fn each_note_takes_the_lowest_channel_free_for_the_whole_of_it_round_the_loop() {
    // 0 to 1.5 on the first, 1 to 2.5 on the second, 2 to 3.5 on the first again, 3 to 4 on the
    // second: two channels.
    assert_eq!(PolySequencer::default().channels(), 2);
    // Running past the loop's end, into a note at its start: they overlap.
    assert_eq!(poly(vec![SequencedNote::new(0.0, 1.0, 0), SequencedNote::new(1.5, 1.0, 0)], 2.0).channels(), 2);
    assert_eq!(poly(vec![SequencedNote::new(0.0, 1.0, 0), SequencedNote::new(1.0, 1.0, 0)], 2.0).channels(), 1);
}

#[test]
fn the_notes_are_numbered_in_the_order_they_start_every_time_round() {
    let played = [pressed(0, 60)];
    let gate = heard_poly(PolySequencer::default(), PolySequencer::GATE, &played, 6 * BEAT);
    // Both channels' numbers added: the first note, 1; with the second, 1 + 2.
    assert_eq!(gate[BEAT - 1], 1.0);
    assert_eq!(gate[BEAT], 1.0 + 2.0);
    assert_eq!(gate[3 * BEAT / 2], 2.0);
    assert_eq!(gate[2 * BEAT], 2.0 + 3.0);
    assert_eq!(gate[3 * BEAT], 3.0 + 4.0);
    // Round again: 5, then with the sixth.
    assert_eq!(gate[4 * BEAT], 5.0);
    assert_eq!(gate[5 * BEAT], 5.0 + 6.0);
    let pitch = heard_poly(PolySequencer::default(), PolySequencer::PITCH, &played, 2 * BEAT);
    assert_eq!(pitch[BEAT + 10], (60.0 - 69.0) * 2.0 + 4.0);
}

#[test]
fn a_note_running_past_the_loop_s_end_carries_on_into_the_next_time_round_but_not_before_the_first() {
    let sequencer = poly(vec![SequencedNote::new(1.5, 1.0, 0)], 2.0);
    let gate = heard_poly(sequencer, PolySequencer::GATE, &[pressed(0, 60)], 5 * BEAT);
    assert_eq!(gate[BEAT / 4], 0.0);
    assert_eq!(gate[3 * BEAT / 2], 1.0);
    assert_eq!(gate[2 * BEAT + BEAT / 4], 1.0);
    assert_eq!(gate[2 * BEAT + BEAT / 2], 0.0);
    assert_eq!(gate[3 * BEAT + BEAT / 2], 2.0);
}

#[test]
fn a_group_plays_a_polyphonic_sequencer_s_notes_as_it_plays_the_same_from_the_keys() {
    use calmsynth_engine::polyphony::Polyphony;
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = patch.output();
    patch.connect(saw.port(0), output.port(0)).unwrap();
    patch.set_polyphony(Polyphony::Poly(4)).unwrap();
    let plain = patch.clone();
    let note = patch.group_note(None).unwrap();
    let sequencer = patch.add(PolySequencer::default());
    for (from, to) in [
        (PolySequencer::PITCH, NoteSignals::PITCH_IN),
        (PolySequencer::GATE, NoteSignals::GATE_IN),
        (PolySequencer::VELOCITY, NoteSignals::VELOCITY_IN),
    ] {
        patch.connect(sequencer.port(from), note.port(to)).unwrap();
    }
    let held = [pressed(0, 60), released(4 * BEAT, 60)];
    let keys = vec![
        pressed(0, 60),
        pressed(BEAT, 64),
        released(3 * BEAT / 2, 60),
        pressed(2 * BEAT, 67),
        released(5 * BEAT / 2, 64),
        pressed(3 * BEAT, 72),
        released(7 * BEAT / 2, 67),
        released(4 * BEAT, 72),
    ];
    let heard = the_same_everywhere(&patch, &held, 5 * BEAT);
    assert!(heard.iter().any(|s| s.abs() > 0.1));
    assert_same_bits(&heard, &render(&plain, CONFIG, &[5 * BEAT], &keys).both());
}

#[test]
fn split_and_removed_a_note_is_two_halves_or_gone() {
    use calmsynth_engine::settings::Reshape;
    let spec = PolySequencer::default();
    let (split, _) = calmsynth_engine::ModuleSpec::reshaped(&spec, Reshape::Split(0), &[]).unwrap();
    let names: Vec<String> = split.settings().iter().map(|setting| setting.name.to_string()).collect();
    assert!(names.contains(&"note 5 start".to_string()));
    let (removed, _) = calmsynth_engine::ModuleSpec::reshaped(&spec, Reshape::Remove(0), &[]).unwrap();
    assert!(!removed.settings().iter().any(|setting| setting.name == "note 4 start"));
}

/// A saw played by the patch's own voices, its note cabled from a stack of the keys three times
/// over, at 0, 4, and 7 semitones.
fn stacked_chords() -> Document {
    use calmsynth_engine::modules::{MidiNotes, Stack};
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = patch.output();
    patch.connect(saw.port(0), output.port(0)).unwrap();
    patch.set_polyphony(calmsynth_engine::polyphony::Polyphony::Poly(16)).unwrap();
    let note = patch.group_note(None).unwrap();
    let notes = patch.add(MidiNotes);
    let stack = patch.add(Stack { semitones: vec![0, 4, 7].into(), channels: 16 });
    for k in 0..3 {
        patch.connect(notes.port(MidiNotes::PITCH), stack.port(Stack::pitch(k))).unwrap();
        patch.connect(notes.port(MidiNotes::GATE), stack.port(Stack::gate(k))).unwrap();
        patch.connect(notes.port(MidiNotes::VELOCITY), stack.port(Stack::velocity(k))).unwrap();
    }
    patch.connect(stack.port(Stack::PITCH), note.port(NoteSignals::PITCH_IN)).unwrap();
    patch.connect(stack.port(Stack::GATE), note.port(NoteSignals::GATE_IN)).unwrap();
    patch.connect(stack.port(Stack::VELOCITY), note.port(NoteSignals::VELOCITY_IN)).unwrap();
    patch
}

#[test]
fn a_stack_of_the_keys_at_0_4_and_7_plays_every_key_held_as_a_major_chord() {
    let chords = [
        pressed(0, 60),
        pressed(2000, 62),
        released(5000, 60),
        pressed(7000, 61),
        released(9000, 62),
        released(11_000, 61),
    ];
    // As the three keys of each chord, pressed together and in that order.
    let mut keys = Vec::new();
    for event in chords {
        for third in [0u8, 4, 7] {
            keys.push(Event {
                played: match event.played {
                    Played::Pressed { key, velocity } => Played::Pressed { key: key + third, velocity },
                    Played::Released { key } => Played::Released { key: key + third },
                    other => other,
                },
                ..event
            });
        }
    }
    let mut plain = Document::new();
    let saw = plain.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = plain.output();
    plain.connect(saw.port(0), output.port(0)).unwrap();
    let heard = the_same_everywhere(&stacked_chords(), &chords, 12_000);
    assert!(heard.iter().any(|s| s.abs() > 0.1));
    assert_same_bits(&heard, &render(&plain, CONFIG, &[12_000], &keys).both());
}

#[test]
fn a_stack_of_a_step_sequencer_and_the_keys_plays_both_as_the_reference_has_it() {
    use calmsynth_engine::modules::{MidiNotes, Stack};
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = patch.output();
    patch.connect(saw.port(0), output.port(0)).unwrap();
    patch.set_polyphony(calmsynth_engine::polyphony::Polyphony::Poly(8)).unwrap();
    let note = patch.group_note(None).unwrap();
    let notes = patch.add(MidiNotes);
    let steps = patch.add(StepSequencer::default());
    patch.set_rest(steps.port(StepSequencer::STEP_LENGTH), 1.0 / 32.0).unwrap();
    let stack = patch.add(Stack { semitones: vec![12, 0].into(), channels: 4 });
    for (k, (pitch, gate, velocity)) in [
        (steps.port(StepSequencer::PITCH), steps.port(StepSequencer::GATE), steps.port(StepSequencer::VELOCITY)),
        (notes.port(MidiNotes::PITCH), notes.port(MidiNotes::GATE), notes.port(MidiNotes::VELOCITY)),
    ]
    .into_iter()
    .enumerate()
    {
        patch.connect(pitch, stack.port(Stack::pitch(k))).unwrap();
        patch.connect(gate, stack.port(Stack::gate(k))).unwrap();
        patch.connect(velocity, stack.port(Stack::velocity(k))).unwrap();
    }
    patch.connect(stack.port(Stack::PITCH), note.port(NoteSignals::PITCH_IN)).unwrap();
    patch.connect(stack.port(Stack::GATE), note.port(NoteSignals::GATE_IN)).unwrap();
    patch.connect(stack.port(Stack::VELOCITY), note.port(NoteSignals::VELOCITY_IN)).unwrap();
    // More keys than the stack has channels for: those past them are not carried.
    let played = [
        pressed(0, 60),
        pressed(1000, 64),
        pressed(1500, 67),
        pressed(1600, 71),
        pressed(1700, 72),
        released(3000, 64),
        pressed(3500, 74),
        released(6000, 60),
    ];
    let heard = the_same_everywhere(&patch, &played, 8000);
    assert!(heard.iter().any(|s| s.abs() > 0.1));
}

#[test]
fn past_the_most_sources_and_groups_a_source_plays_as_a_global_module_and_a_flow_s_voices_are_the_patch_s() {
    use calmsynth_engine::modules::Flow;
    use calmsynth_engine::{MOST_NOTE_SOURCES, MOST_VOICE_GROUPS};
    let mut patch = Document::new();
    let output = patch.output();
    let sequencers: Vec<ModuleId> = (0..MOST_NOTE_SOURCES + 2).map(|_| patch.add(StepSequencer::default())).collect();
    for &sequencer in &sequencers {
        patch.connect(sequencer.port(StepSequencer::PITCH), output.port(0)).unwrap();
    }
    let flows: Vec<ModuleId> =
        (0..MOST_VOICE_GROUPS + 1).map(|_| patch.add(Flow { own_voices: true, ..Flow::default() })).collect();
    assert_eq!(patch.note_sources().len(), MOST_NOTE_SOURCES);
    assert_eq!(patch.groups().len(), MOST_VOICE_GROUPS);
    let last = *flows.last().unwrap();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    patch.set_flow(saw, Some(last)).unwrap();
    assert_eq!(patch.group_of(saw), None);
    patch.connect(saw.port(0), output.port(0)).unwrap();
    let heard = the_same_everywhere(&patch, &[pressed(0, 60)], 4000);
    assert!(heard.iter().any(|s| s.abs() > 0.1));
}

fn position(at: usize, beats: f64, playing: bool) -> Event {
    Event { at, played: Played::Position { beats, bar_start: 8.0, bar_length: 3.0, playing } }
}

/// The transport's output `port` into the output.
fn transport_heard(port: usize, played: &[Event], length: usize) -> Vec<f32> {
    use calmsynth_engine::modules::TransportSignals;
    let mut patch = Document::new();
    let transport = patch.add(TransportSignals);
    let output = patch.output();
    patch.connect(transport.port(port), output.port(0)).unwrap();
    the_same_everywhere(&patch, played, length)[..length].to_vec()
}

#[test]
fn the_transport_follows_the_host_s_song_from_where_it_last_said_and_at_its_tempo() {
    use calmsynth_engine::modules::TransportSignals;
    // Stopped at beat 9 of a bar of three from beat 8; playing from sample 100; at 60 a minute
    // from sample 24_100, a beat in 48_000 samples; told again where it already is, which
    // changes nothing; then moved back to beat 0.
    let played = [
        position(0, 9.0, false),
        position(100, 9.0, true),
        Event { at: 24_100, played: Played::Tempo { bpm: 60.0 } },
        position(30_100, 9.0 + 1.0 + 6000.0 / 48_000.0, true),
        position(40_000, 0.0, true),
    ];
    let position_heard = transport_heard(TransportSignals::POSITION, &played, 41_000);
    assert_eq!(position_heard[50], 9.0);
    assert_eq!(position_heard[100], 9.0);
    assert_eq!(position_heard[100 + 12_000], 9.5);
    assert_eq!(position_heard[24_100], 10.0);
    assert_eq!(position_heard[24_100 + 12_000], 10.25);
    assert_eq!(position_heard[40_000], 0.0);
    let bar = transport_heard(TransportSignals::BAR_PHASE, &played, 41_000);
    assert_eq!(bar[100], 1.0 / 3.0);
    let playing = transport_heard(TransportSignals::PLAYING, &played, 41_000);
    assert_eq!((playing[50], playing[150]), (0.0, 1.0));
    let tempo = transport_heard(TransportSignals::TEMPO, &played, 41_000);
    assert_eq!((tempo[100], tempo[30_000]), (120.0, 60.0));
}

#[test]
fn with_the_host_a_sequencer_s_steps_and_loop_fall_on_the_song_s_beats() {
    // The song playing from beat 0; the key pressed a step and a half in: the step sequencer
    // joins at its second step, its gate already past its half, and goes on with the song.
    let played = [position(0, 0.0, true), pressed(STEP + STEP / 2, 60)];
    let mut patch = Document::new();
    let sequencer = patch.add(StepSequencer { with_host: true, ..StepSequencer::default() });
    let output = patch.output();
    patch.connect(sequencer.port(StepSequencer::GATE), output.port(0)).unwrap();
    let gate = the_same_everywhere(&patch, &played, 4 * STEP)[..4 * STEP].to_vec();
    assert_eq!(gate[STEP + STEP / 2], 0.0);
    assert_eq!(gate[2 * STEP], 2.0);
    assert_eq!(gate[3 * STEP], 3.0);
    let mut patch = Document::new();
    let sequencer = patch.add(StepSequencer { with_host: true, ..StepSequencer::default() });
    let output = patch.output();
    patch.connect(sequencer.port(StepSequencer::PITCH), output.port(0)).unwrap();
    let pitch = render(&patch, CONFIG, &[4 * STEP], &played).left;
    assert_eq!(pitch[2 * STEP + 10], 60.0 - 69.0 + 7.0);
    // The polyphonic sequencer, joined a beat and a half in, plays the second note's last half.
    let mut patch = Document::new();
    let sequencer = patch.add(PolySequencer { with_host: true, ..PolySequencer::default() });
    let output = patch.output();
    patch.connect(sequencer.port(PolySequencer::GATE), output.port(0)).unwrap();
    let played = [position(0, 0.0, true), pressed(3 * BEAT / 2, 60)];
    let gate = the_same_everywhere(&patch, &played, 3 * BEAT)[..3 * BEAT].to_vec();
    assert_eq!(gate[3 * BEAT / 2], 2.0);
    assert_eq!(gate[2 * BEAT], 2.0 + 3.0);
}

/// An arpeggiator of short notes, one channel, its pitch into the output, the keys pressed in
/// the order given at the start; the key it plays at each of `steps` steps.
fn arpeggiated(
    arp: calmsynth_engine::modules::Arpeggiator,
    octaves: f32,
    pattern: Option<[bool; 16]>,
    keys: &[u8],
    steps: usize,
) -> Vec<f32> {
    use calmsynth_engine::modules::Arpeggiator;
    let mut patch = Document::new();
    let module = patch.add(Arpeggiator { channels: 1, ..arp });
    patch.set_rest(module.port(Arpeggiator::NOTE_LENGTH), 0.05).unwrap();
    patch.set_rest(module.port(Arpeggiator::OCTAVES), octaves).unwrap();
    if let Some(pattern) = pattern {
        patch.set_rest(module.port(Arpeggiator::PATTERN), 1.0).unwrap();
        for (k, on) in pattern.into_iter().enumerate() {
            patch.set_rest(module.port(Arpeggiator::step(k)), if on { 1.0 } else { 0.0 }).unwrap();
        }
    }
    let output = patch.output();
    patch.connect(module.port(Arpeggiator::PITCH), output.port(0)).unwrap();
    let played: Vec<Event> = keys.iter().map(|&key| pressed(0, key)).collect();
    let heard = the_same_everywhere(&patch, &played, steps * STEP);
    (0..steps).map(|k| heard[k * STEP + 10] + 69.0).collect()
}

#[test]
fn a_pattern_s_steps_move_their_notes_and_its_length_begins_it_again() {
    use calmsynth_engine::modules::Arpeggiator;
    let mut patch = Document::new();
    let module = patch.add(Arpeggiator { channels: 1, ..Arpeggiator::default() });
    patch.set_rest(module.port(Arpeggiator::NOTE_LENGTH), 0.05).unwrap();
    patch.set_rest(module.port(Arpeggiator::PATTERN), 1.0).unwrap();
    patch.set_rest(module.port(Arpeggiator::PATTERN_LENGTH), 3.0).unwrap();
    patch.set_rest(module.port(Arpeggiator::step_semitones(1)), 12.0).unwrap();
    patch.set_rest(module.port(Arpeggiator::step_semitones(2)), -5.0).unwrap();
    let output = patch.output();
    patch.connect(module.port(Arpeggiator::PITCH), output.port(0)).unwrap();
    // One key held: the three steps move it 0, 12, and -5, then the pattern begins again.
    let heard = the_same_everywhere(&patch, &[pressed(0, 60)], 6 * STEP);
    let keys: Vec<f32> = (0..6).map(|k| heard[k * STEP + 10] + 69.0).collect();
    assert_eq!(keys, [60.0, 72.0, 55.0, 60.0, 72.0, 55.0]);
}

#[test]
fn swing_makes_every_second_step_late_by_a_third_of_a_step_at_full() {
    use calmsynth_engine::modules::Arpeggiator;
    let mut patch = Document::new();
    let module = patch.add(Arpeggiator { channels: 1, ..Arpeggiator::default() });
    patch.set_rest(module.port(Arpeggiator::NOTE_LENGTH), 0.05).unwrap();
    patch.set_rest(module.port(Arpeggiator::SWING), 1.0).unwrap();
    let output = patch.output();
    patch.connect(module.port(Arpeggiator::PITCH), output.port(0)).unwrap();
    let heard = the_same_everywhere(&patch, &[pressed(0, 60), pressed(0, 64)], 4 * STEP);
    // The second key comes at a step and a third, not a step; the third key back at two steps.
    let at = |k: f64| heard[(k * STEP as f64) as usize + 10] + 69.0;
    assert_eq!([at(0.0), at(1.0), at(1.34), at(2.0)], [60.0, 60.0, 64.0, 60.0]);
    // Two steps swinging together: steps at 0, 4/3, 8/3, and 10/3, then 4.
    patch.set_rest(module.port(Arpeggiator::SWING_STEPS), 2.0).unwrap();
    let heard = the_same_everywhere(&patch, &[pressed(0, 60), pressed(0, 64)], 5 * STEP);
    let at = |k: f64| heard[(k * STEP as f64) as usize + 10] + 69.0;
    assert_eq!(
        [at(1.3), at(1.34), at(2.6), at(2.67), at(3.3), at(3.34), at(4.0)],
        [60.0, 64.0, 64.0, 60.0, 60.0, 64.0, 60.0]
    );
}

#[test]
fn a_sliding_step_moves_evenly_from_the_key_to_its_pitch_and_a_step_s_steps_hold_its_note() {
    use calmsynth_engine::modules::Arpeggiator;
    let mut patch = Document::new();
    let module = patch.add(Arpeggiator { channels: 1, ..Arpeggiator::default() });
    patch.set_rest(module.port(Arpeggiator::NOTE_LENGTH), 0.05).unwrap();
    patch.set_rest(module.port(Arpeggiator::PATTERN), 1.0).unwrap();
    patch.set_rest(module.port(Arpeggiator::PATTERN_LENGTH), 2.0).unwrap();
    patch.set_rest(module.port(Arpeggiator::step_semitones(1)), 12.0).unwrap();
    patch.set_rest(module.port(Arpeggiator::step_slide(1)), 1.0).unwrap();
    let output = patch.output();
    patch.connect(module.port(Arpeggiator::PITCH), output.port(0)).unwrap();
    // The second step sets out from the key and is halfway at half the step, there at its end.
    let heard = the_same_everywhere(&patch, &[pressed(0, 60)], 3 * STEP);
    let at = |k: f64| heard[(k * STEP as f64) as usize] + 69.0;
    assert_eq!(at(0.5), 60.0);
    assert!((at(1.5) - 66.0).abs() < 0.1, "{}", at(1.5));
    assert!((at(1.99) - 71.88).abs() < 0.05, "{}", at(1.99));
    assert_eq!(at(2.5), 60.0);
    // The first step's note sounds for two steps, through the second's place, set off.
    let gate = |steps: f32| {
        let mut patch = Document::new();
        let module = patch.add(Arpeggiator { channels: 1, ..Arpeggiator::default() });
        patch.set_rest(module.port(Arpeggiator::NOTE_LENGTH), 0.05).unwrap();
        patch.set_rest(module.port(Arpeggiator::PATTERN), 1.0).unwrap();
        patch.set_rest(module.port(Arpeggiator::PATTERN_LENGTH), 2.0).unwrap();
        patch.set_rest(module.port(Arpeggiator::step(1)), 0.0).unwrap();
        patch.set_rest(module.port(Arpeggiator::step_steps(0)), steps).unwrap();
        let output = patch.output();
        patch.connect(module.port(Arpeggiator::GATE), output.port(0)).unwrap();
        the_same_everywhere(&patch, &[pressed(0, 60)], 2 * STEP)[STEP + STEP / 2]
    };
    assert_eq!(gate(0.0), 0.0);
    assert_eq!(gate(2.0), 1.0);
}

#[test]
fn the_arpeggiator_walks_the_keys_as_pressed_in_each_of_its_modes() {
    use calmsynth_engine::modules::{ArpMode, Arpeggiator};
    // Pressed E, C, G: forward is the order pressed, at each octave in turn.
    let keys = [64, 60, 67];
    let mode = |mode| Arpeggiator { mode, ..Arpeggiator::default() };
    assert_eq!(Arpeggiator::default().mode, ArpMode::Forward);
    assert_eq!(arpeggiated(mode(ArpMode::Forward), 2.0, None, &keys, 7), [64.0, 60.0, 67.0, 76.0, 72.0, 79.0, 64.0]);
    assert_eq!(arpeggiated(mode(ArpMode::Back), 2.0, None, &keys, 7), [79.0, 72.0, 76.0, 67.0, 60.0, 64.0, 79.0]);
    assert_eq!(
        arpeggiated(mode(ArpMode::ForwardAndBack), 2.0, None, &keys, 12),
        [64.0, 60.0, 67.0, 76.0, 72.0, 79.0, 72.0, 76.0, 67.0, 60.0, 64.0, 60.0]
    );
    assert_eq!(
        arpeggiated(mode(ArpMode::BackAndForward), 2.0, None, &keys, 8),
        [79.0, 72.0, 76.0, 67.0, 60.0, 64.0, 60.0, 67.0]
    );
    assert_eq!(
        arpeggiated(mode(ArpMode::ForwardAndBackEndsTwice), 2.0, None, &keys, 14),
        [64.0, 60.0, 67.0, 76.0, 72.0, 79.0, 79.0, 72.0, 76.0, 67.0, 60.0, 64.0, 64.0, 60.0]
    );
    assert_eq!(
        arpeggiated(mode(ArpMode::BackAndForwardEndsTwice), 2.0, None, &keys, 8),
        [79.0, 72.0, 76.0, 67.0, 60.0, 64.0, 64.0, 60.0]
    );
    // By pitch, whatever the order pressed: the lowest between the others up, or down from the
    // top, or alone.
    assert_eq!(arpeggiated(mode(ArpMode::PedalUp), 1.0, None, &keys, 6), [60.0, 64.0, 60.0, 67.0, 60.0, 64.0]);
    assert_eq!(arpeggiated(mode(ArpMode::PedalDown), 1.0, None, &keys, 6), [67.0, 60.0, 64.0, 60.0, 67.0, 60.0]);
    assert_eq!(arpeggiated(mode(ArpMode::Lowest), 1.0, None, &keys, 3), [60.0, 60.0, 60.0]);
    // A chord on the newest key, in semitones or in steps of C major.
    let chord = |text: &str, scale| Arpeggiator {
        chord: calmsynth_engine::modules::Chord::parse(text).unwrap(),
        chord_counts: usize::from(scale),
        ..Arpeggiator::default()
    };
    assert_eq!(arpeggiated(chord("0 3 7", false), 1.0, None, &keys, 4), [67.0, 70.0, 74.0, 67.0]);
    assert_eq!(arpeggiated(chord("0 2 4", true), 1.0, None, &[62], 4), [62.0, 65.0, 69.0, 62.0]);
    // Electra's triads: B flat major, F sharp minor, B with a perfect fifth.
    let electra = |text: &str| Arpeggiator {
        chord: calmsynth_engine::modules::Chord::parse(text).unwrap(),
        chord_counts: 2,
        ..Arpeggiator::default()
    };
    assert_eq!(arpeggiated(electra("0 2 4 7"), 1.0, None, &[70], 4), [70.0, 74.0, 77.0, 82.0]);
    assert_eq!(arpeggiated(electra("0 2 4"), 1.0, None, &[66], 3), [66.0, 69.0, 73.0]);
    assert_eq!(arpeggiated(electra("0 2 4"), 1.0, None, &[71], 3), [71.0, 74.0, 78.0]);
    assert_eq!(arpeggiated(chord("0 2 4", true), 1.0, None, &[61], 3), [61.0, 64.0, 68.0]);
    assert_eq!(arpeggiated(chord("0 7", true), 2.0, None, &[64], 4), [64.0, 76.0, 76.0, 88.0]);
    // With a pattern, a step whose place is off plays nothing; the next goes on from the last.
    let mut pattern = [true; 16];
    pattern[1] = false;
    let heard = arpeggiated(Arpeggiator::default(), 1.0, Some(pattern), &keys, 4);
    assert_eq!([heard[0], heard[2], heard[3]], [64.0, 60.0, 67.0]);
}

#[test]
fn a_group_plays_the_arpeggiator_s_notes_as_the_same_keys_played_and_a_note_returned_to_begins_again() {
    use calmsynth_engine::modules::Arpeggiator;
    use calmsynth_engine::polyphony::Polyphony;
    let group = |note_length: f32| {
        let mut patch = Document::new();
        let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
        let output = patch.output();
        patch.connect(saw.port(0), output.port(0)).unwrap();
        patch.set_polyphony(Polyphony::Poly(8)).unwrap();
        let plain = patch.clone();
        let note = patch.group_note(None).unwrap();
        let arp = patch.add(Arpeggiator::default());
        patch.set_rest(arp.port(Arpeggiator::NOTE_LENGTH), note_length).unwrap();
        for (from, to) in [
            (Arpeggiator::PITCH, NoteSignals::PITCH_IN),
            (Arpeggiator::GATE, NoteSignals::GATE_IN),
            (Arpeggiator::VELOCITY, NoteSignals::VELOCITY_IN),
        ] {
            patch.connect(arp.port(from), note.port(to)).unwrap();
        }
        (patch, plain)
    };
    // C and E held for four steps.
    let held = [pressed(0, 60), pressed(0, 64), released(4 * STEP, 60), released(4 * STEP, 64)];
    // Notes a step and a half long: C, E, C, E, each its own note, overlapping the next.
    let (patch, plain) = group(0.1875);
    let keys = [
        pressed(0, 60),
        pressed(STEP, 64),
        released(STEP + STEP / 2, 60),
        pressed(2 * STEP, 60),
        released(2 * STEP + STEP / 2, 64),
        pressed(3 * STEP, 64),
        released(3 * STEP + STEP / 2, 60),
        released(4 * STEP, 64),
    ];
    let heard = the_same_everywhere(&patch, &held, 5 * STEP);
    assert!(heard.iter().any(|s| s.abs() > 0.1));
    assert_same_bits(&heard, &render(&plain, CONFIG, &[5 * STEP], &keys).both());
    // Notes longer than two steps: the C and the E, returned to while they sound, begin again,
    // as their keys let go and pressed at once would.
    let (patch, plain) = group(0.3);
    let keys = [
        pressed(0, 60),
        pressed(STEP, 64),
        released(2 * STEP, 60),
        pressed(2 * STEP, 60),
        released(3 * STEP, 64),
        pressed(3 * STEP, 64),
        released(4 * STEP, 60),
        released(4 * STEP, 64),
    ];
    let heard = the_same_everywhere(&patch, &held, 5 * STEP);
    assert_same_bits(&heard, &render(&plain, CONFIG, &[5 * STEP], &keys).both());
}

#[test]
fn off_or_with_a_pattern_of_no_step_the_arpeggiator_plays_the_keys_as_they_are_held() {
    use calmsynth_engine::modules::{ArpMode, Arpeggiator};
    use calmsynth_engine::polyphony::Polyphony;
    let group = |arp: Arpeggiator, patterned: bool| {
        let mut patch = Document::new();
        let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
        let output = patch.output();
        patch.connect(saw.port(0), output.port(0)).unwrap();
        patch.set_polyphony(Polyphony::Poly(8)).unwrap();
        let plain = patch.clone();
        let note = patch.group_note(None).unwrap();
        let arp = patch.add(arp);
        // Only the keys from middle C up.
        patch.set_rest(arp.port(Arpeggiator::LOWEST_KEY), 60.0).unwrap();
        if patterned {
            patch.set_rest(arp.port(Arpeggiator::PATTERN), 1.0).unwrap();
            for k in 0..16 {
                patch.set_rest(arp.port(Arpeggiator::step(k)), 0.0).unwrap();
            }
        }
        for (from, to) in [
            (Arpeggiator::PITCH, NoteSignals::PITCH_IN),
            (Arpeggiator::GATE, NoteSignals::GATE_IN),
            (Arpeggiator::VELOCITY, NoteSignals::VELOCITY_IN),
        ] {
            patch.connect(arp.port(from), note.port(to)).unwrap();
        }
        (patch, plain)
    };
    // A chord, a key below the range, a key let go and pressed again at once, and keys let go.
    let played = [
        pressed(0, 60),
        pressed(0, 64),
        pressed(100, 55),
        pressed(2000, 67),
        released(3000, 64),
        pressed(3000, 64),
        released(5000, 60),
        released(7000, 64),
        released(8000, 67),
        released(8000, 55),
    ];
    let in_range: Vec<Event> = played
        .iter()
        .copied()
        .filter(|event| !matches!(event.played, Played::Pressed { key: 55, .. } | Played::Released { key: 55 }))
        .collect();
    for (arp, patterned) in
        [(Arpeggiator { mode: ArpMode::Off, ..Arpeggiator::default() }, false), (Arpeggiator::default(), true)]
    {
        let (patch, plain) = group(arp, patterned);
        let heard = the_same_everywhere(&patch, &played, 9000);
        assert_same_bits(&heard, &render(&plain, CONFIG, &[9000], &in_range).both());
    }
}

#[test]
fn keys_that_sound_until_played_sound_from_their_press_and_begin_again_at_their_first_step() {
    use calmsynth_engine::modules::Arpeggiator;
    use calmsynth_engine::polyphony::Polyphony;
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = patch.output();
    patch.connect(saw.port(0), output.port(0)).unwrap();
    patch.set_polyphony(Polyphony::Poly(8)).unwrap();
    let plain = patch.clone();
    let note = patch.group_note(None).unwrap();
    let arp = patch.add(Arpeggiator { until_played: true, ..Arpeggiator::default() });
    // Notes of 4800 samples, steps of 6000.
    patch.set_rest(arp.port(Arpeggiator::NOTE_LENGTH), 0.1).unwrap();
    for (from, to) in [
        (Arpeggiator::PITCH, NoteSignals::PITCH_IN),
        (Arpeggiator::GATE, NoteSignals::GATE_IN),
        (Arpeggiator::VELOCITY, NoteSignals::VELOCITY_IN),
    ] {
        patch.connect(arp.port(from), note.port(to)).unwrap();
    }
    let held = [pressed(0, 60), pressed(0, 64), released(4 * STEP, 60), released(4 * STEP, 64)];
    // C and E both from their press; the C played at once, its note begun as it sounds; the E
    // sounding until its step, where it begins again; then each a note of its own at its steps.
    let keys = [
        pressed(0, 60),
        pressed(0, 64),
        released(4800, 60),
        released(STEP, 64),
        pressed(STEP, 64),
        released(STEP + 4800, 64),
        pressed(2 * STEP, 60),
        released(2 * STEP + 4800, 60),
        pressed(3 * STEP, 64),
        released(3 * STEP + 4800, 64),
    ];
    let heard = the_same_everywhere(&patch, &held, 5 * STEP);
    assert_same_bits(&heard, &render(&plain, CONFIG, &[5 * STEP], &keys).both());
}

/// An arpeggiator hears its controls as one for all its channels, however they are split among
/// shards: what comes to them from its own channels, its pitch by way of a modulation into its
/// step length and its velocity straight into its note length, is heard as from beyond its
/// channels, a modulation's first channel and the rest summed, where each shard had heard its own
/// first channel's and played other notes than the whole.
#[test]
fn an_arpeggiator_fed_by_its_own_channels_plays_the_same_split() {
    use calmsynth_engine::modules::Arpeggiator;
    let mut patch = Document::new();
    let arp = patch.add(Arpeggiator { channels: 4, ..Arpeggiator::default() });
    patch.set_rest(arp.port(Arpeggiator::NOTE_LENGTH), 0.2).unwrap();
    let modulated =
        patch.modulate(arp.port(Arpeggiator::PITCH), arp.port(Arpeggiator::STEP_LENGTH), 0.0625, 0.5).unwrap();
    assert!(modulated.from.delayed || modulated.to.delayed);
    assert!(patch.connect(arp.port(Arpeggiator::VELOCITY), arp.port(Arpeggiator::NOTE_LENGTH)).unwrap().delayed);
    let output = patch.output();
    patch.connect(arp.port(Arpeggiator::PITCH), output.port(0)).unwrap();
    patch.connect(arp.port(Arpeggiator::GATE), output.port(0)).unwrap();
    let played = [pressed(0, 48), pressed(0, 79), pressed(0, 64), pressed(0, 55), released(3 * STEP, 79)];
    let heard = the_same_everywhere(&patch, &played, 5 * STEP);
    assert!(heard.iter().any(|&sample| sample != 0.0));
}

#[test]
fn a_mono_voice_moved_by_an_ending_onto_a_channel_begun_again_is_not_taken_for_its_note() {
    // A polyphonic sequencer playing a mono glide patch: the song jumps back to where two of its
    // notes sound, the one on the second channel wrapped round from the loop's end, so that both
    // end and begin again at one sample. The first ending moves the voice onto the second
    // channel, and the second ends it; it rings on, a bow's, and keeps what it heard. The
    // reference took up the channels' new numbers before the endings, so the voice ringing on
    // was taken for the note begun again on the channel it was moved to, and heard its pitch.
    // The pan adds the voices: a modulation straight into the output hears the newest alone.
    use calmsynth_engine::modules::{Bow, Modulation};
    use calmsynth_engine::polyphony::{Glide, GlideBy, Polyphony};
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    patch.set_polyphony(Polyphony::MonoGlide).unwrap();
    patch
        .set_glide(Glide {
            by: GlideBy::Rate,
            time: 0.0035321134622355514,
            rate: 3830.9282961154904,
            halfway: 0.5,
            always: false,
        })
        .unwrap();
    let sequencer = patch.add(PolySequencer {
        notes: vec![
            SequencedNote::new(0.125, 0.09375, 7),
            SequencedNote::new(0.234375, 0.140625, -5),
            SequencedNote::new(0.0, 0.046875, -8),
            SequencedNote::new(0.03125, 0.1875, 6),
        ]
        .into(),
        loop_length: 0.25,
        with_host: true,
        ..PolySequencer::default()
    });
    let bow = patch.add(Bow { velocity: 0.8600224, force: 0.9312373 });
    let heard = patch.add(Modulation { lowest: -1.0, highest: 1.0, minimum: 0.28218123, maximum: -0.5883984 });
    let output = patch.output();
    patch.connect(sequencer.port(PolySequencer::GATE), note.port(NoteSignals::GATE_IN)).unwrap();
    patch.connect(sequencer.port(PolySequencer::PITCH), heard.port(Modulation::MAXIMUM)).unwrap();
    patch.connect(bow.port(0), heard.port(Modulation::MAXIMUM)).unwrap();
    let pan = patch.add(calmsynth_engine::modules::Pan { pan: -0.63772774 });
    patch.connect(heard.port(0), pan.port(0)).unwrap();
    patch.connect(pan.port(0), output.port(0)).unwrap();
    let played = [
        Event {
            at: 53,
            played: Played::Position {
                beats: 6.821717996466604,
                bar_start: 3.1373658907870756,
                bar_length: 6.0603294798205285,
                playing: true,
            },
        },
        Event { at: 63, played: Played::Pressed { key: 61, velocity: 0.26443234 } },
        Event {
            at: 315,
            played: Played::Position {
                beats: 3.797488681300439,
                bar_start: 3.3651017750041037,
                bar_length: 1.917051515721292,
                playing: true,
            },
        },
    ];
    let engine = calmsynth_render::render_as_planned(&patch, CONFIG, &[64; 7], &played).both();
    let reference = calmsynth_testing::reference::render_one_sample_at_a_time(&patch, CONFIG, 448, &played).concat();
    assert_same_bits(&engine, &reference);
}
