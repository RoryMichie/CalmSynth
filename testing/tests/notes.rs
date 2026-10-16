//! Notes as signals (docs/ideas.md, section 2): MIDI notes gives a channel for each key held, its
//! pitch, its gate carrying the note's number, its velocity, and its pressure; what follows it is
//! copied once for each key held; the same in any blocks, as the reference has it, and split. A
//! group whose note hears them by its inputs plays them as it plays the keys, and as they are
//! changed on the way: moved in pitch, or let through only above a key.

use calmsynth_engine::modules::{
    Comparator, Constant, Envelope, EnvelopeCurves, EnvelopeMode, Flow, Function, Gain, MidiNotes, NoteSignals,
    Oscillator, Retrigger, Shape,
};
use calmsynth_engine::polyphony::{Glide, Polyphony, VoiceSettings};
use calmsynth_engine::{Copies, Document, EngineConfig, Event, ModuleId, Played, Serial, Voicing};
use calmsynth_render::{render, render_split};
use calmsynth_testing::{Threads, assert_same_bits};

const CONFIG: EngineConfig = EngineConfig { sample_rate: 48_000.0 };

fn pressed(at: usize, key: u8, velocity: f32) -> Event {
    Event { at, played: Played::Pressed { key, velocity } }
}

fn released(at: usize, key: u8) -> Event {
    Event { at, played: Played::Released { key } }
}

/// C pressed, E after it, C let go, C again: notes 1, 2, and 3.
fn played() -> Vec<Event> {
    vec![pressed(10, 60, 0.5), pressed(100, 64, 0.25), released(200, 60), pressed(300, 60, 1.0), released(400, 64)]
}

/// One of MIDI notes' outputs straight into the output, every key's added.
fn heard(port: usize) -> Vec<f32> {
    let mut patch = Document::new();
    let notes = patch.add(MidiNotes);
    let output = patch.output();
    patch.connect(notes.port(port), output.port(0)).unwrap();
    render(&patch, CONFIG, &[500], &played()).left
}

#[test]
fn each_key_held_is_a_channel_and_its_gate_its_note_s_number() {
    let gate = heard(MidiNotes::GATE);
    assert_eq!(gate[5], 0.0);
    assert_eq!(gate[50], 1.0);
    assert_eq!(gate[150], 1.0 + 2.0);
    assert_eq!(gate[250], 2.0);
    // C again is a new note: number 3.
    assert_eq!(gate[350], 2.0 + 3.0);
    assert_eq!(gate[450], 3.0);
    let pitch = heard(MidiNotes::PITCH);
    assert_eq!(pitch[150], (60.0 - 69.0) + (64.0 - 69.0));
    let velocity = heard(MidiNotes::VELOCITY);
    assert_eq!(velocity[150], 0.75);
    assert_eq!(velocity[450], 1.0);
}

#[test]
fn what_follows_midi_notes_is_copied_for_its_notes() {
    let mut patch = Document::new();
    let notes = patch.add(MidiNotes);
    let gain = patch.add(Gain { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(notes.port(MidiNotes::PITCH), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(0), output.port(0)).unwrap();
    let copies = patch.voice_groups();
    assert_eq!(copies.get(&notes), Some(&Copies::Notes(notes)));
    assert_eq!(copies.get(&gain), Some(&Copies::Notes(notes)));
    assert_eq!(patch.note_sources(), [notes]);
}

#[test]
fn copies_for_notes_are_the_same_in_any_blocks_as_the_reference_and_split() {
    // A sine for each key, by MIDI notes' pitch, at a frequency of its own, with its velocity
    // as its level; and the patch's own voices playing beside.
    let mut patch = Document::new();
    let notes = patch.add(MidiNotes);
    let sine = patch.add(Oscillator { tracking: 0.0, ..Oscillator::hertz(220.0).shaped(Shape::Sine) });
    patch.set_voicing(sine, Voicing::Follow).unwrap();
    let level = patch.add(Gain { amplitude: 0.0 });
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = patch.output();
    patch.modulate(notes.port(MidiNotes::PITCH), sine.port(Oscillator::FREQUENCY), -100.0, 100.0).unwrap();
    patch.connect(sine.port(0), level.port(Gain::AUDIO)).unwrap();
    patch.connect(notes.port(MidiNotes::VELOCITY), level.port(Gain::AMPLITUDE)).unwrap();
    patch.connect(level.port(0), output.port(0)).unwrap();
    patch.connect(saw.port(0), output.port(0)).unwrap();
    assert_eq!(patch.voice_groups().get(&sine), Some(&Copies::Notes(notes)));
    let played = played();
    let whole = render(&patch, CONFIG, &[500], &played).both();
    assert!(whole.iter().any(|s| s.abs() > 0.1));
    let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 103, 300], &played).both();
    assert_same_bits(&whole, &cut);
    let reference = calmsynth_testing::reference::render_one_sample_at_a_time(&patch, CONFIG, 500, &played).concat();
    assert_same_bits(&whole, &reference);
    for tasks in [2, 5] {
        assert_same_bits(&render_split(&patch, CONFIG, &[500], &played, tasks, &Threads).both(), &whole);
        assert_same_bits(&render_split(&patch, CONFIG, &[500], &played, tasks, &Serial).both(), &whole);
    }
}

/// A chord, a key let go and pressed again at once, and keys pressed together.
fn chord() -> Vec<Event> {
    vec![
        pressed(0, 60, 0.8),
        pressed(0, 64, 0.6),
        pressed(40, 67, 0.7),
        released(1000, 64),
        pressed(1000, 64, 0.5),
        pressed(1500, 72, 0.9),
        released(2500, 60),
        pressed(2600, 55, 0.4),
        pressed(2600, 76, 0.3),
        released(3000, 72),
    ]
}

/// A saw into the output, in a group of `polyphony`: the patch's own, or a flow with voices of
/// its own; with the group's note and the patch's MIDI notes.
fn group(polyphony: Polyphony, in_flow: bool) -> (Document, ModuleId, ModuleId) {
    let mut patch = Document::new();
    let notes = patch.add(MidiNotes);
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = patch.output();
    patch.connect(saw.port(0), output.port(0)).unwrap();
    let mut voices = VoiceSettings::default();
    voices.set_polyphony(polyphony).unwrap();
    if polyphony.is_mono() {
        voices.set_glide(Glide { time: 0.01, ..Glide::default() }).unwrap();
    }
    let note = match (in_flow, patch.group_note(None)) {
        (false, Some(note)) => {
            let changed = NoteSignals { voices, ..NoteSignals::default() };
            patch.replace(note, std::sync::Arc::new(changed)).unwrap();
            note
        }
        (false, None) => patch.add(NoteSignals { voices, ..NoteSignals::default() }),
        (true, _) => {
            let flow = patch.add(Flow { own_voices: true, ..Flow::default() });
            let note = patch.add(NoteSignals { voices, ..NoteSignals::default() });
            patch.set_flow(note, Some(flow)).unwrap();
            patch.set_flow(saw, Some(flow)).unwrap();
            note
        }
    };
    (patch, notes, note)
}

/// MIDI notes' pitch, gate, and velocity into the note's inputs, but for the input `but`.
fn cable(patch: &mut Document, notes: ModuleId, note: ModuleId, but: Option<usize>) {
    for (from, to) in [
        (MidiNotes::PITCH, NoteSignals::PITCH_IN),
        (MidiNotes::GATE, NoteSignals::GATE_IN),
        (MidiNotes::VELOCITY, NoteSignals::VELOCITY_IN),
    ] {
        if Some(to) != but {
            patch.connect(notes.port(from), note.port(to)).unwrap();
        }
    }
}

/// The same in any blocks, as the reference has it, and split.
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

const POLYPHONIES: [Polyphony; 4] =
    [Polyphony::Poly(16), Polyphony::Poly(2), Polyphony::MonoRetrigger, Polyphony::MonoGlide];

#[test]
fn a_group_cabled_straight_from_midi_notes_plays_as_one_that_hears_the_keys() {
    for polyphony in POLYPHONIES {
        for in_flow in [false, true] {
            let (keyed, ..) = group(polyphony, in_flow);
            let (mut cabled, notes, note) = group(polyphony, in_flow);
            cable(&mut cabled, notes, note, None);
            let heard = render(&keyed, CONFIG, &[4000], &chord()).both();
            assert!(heard.iter().any(|s| s.abs() > 0.1));
            let played = the_same_everywhere(&cabled, &chord(), 4000);
            assert_same_bits(&played, &heard);
        }
    }
}

#[test]
fn four_added_to_the_pitch_on_the_way_plays_every_key_a_third_up() {
    for polyphony in POLYPHONIES {
        let up = |key: u8| key + 4;
        let moved: Vec<Event> = chord()
            .into_iter()
            .map(|event| Event {
                played: match event.played {
                    Played::Pressed { key, velocity } => Played::Pressed { key: up(key), velocity },
                    Played::Released { key } => Played::Released { key: up(key) },
                    other => other,
                },
                ..event
            })
            .collect();
        let (keyed, ..) = group(polyphony, true);
        let (mut cabled, notes, note) = group(polyphony, true);
        cable(&mut cabled, notes, note, Some(NoteSignals::PITCH_IN));
        let pitch = cabled.add(Gain { amplitude: 1.0 });
        let four = cabled.add(Constant { value: 4.0, ..Constant::default() });
        cabled.connect(notes.port(MidiNotes::PITCH), pitch.port(Gain::AUDIO)).unwrap();
        cabled.connect(four.port(Constant::VALUE), pitch.port(Gain::AUDIO)).unwrap();
        cabled.connect(pitch.port(0), note.port(NoteSignals::PITCH_IN)).unwrap();
        let played = the_same_everywhere(&cabled, &chord(), 4000);
        assert_same_bits(&played, &render(&keyed, CONFIG, &[4000], &moved).both());
    }
}

/// The chord, every key a major third up.
fn a_third_up() -> Vec<Event> {
    let up = |key: u8| key + 4;
    chord()
        .into_iter()
        .map(|event| Event {
            played: match event.played {
                Played::Pressed { key, velocity } => Played::Pressed { key: up(key), velocity },
                Played::Released { key } => Played::Released { key: up(key) },
                other => other,
            },
            ..event
        })
        .collect()
}

/// A group whose note hears MIDI notes' gate and velocity, and whose pitch in is wired by
/// `wire` from MIDI notes' pitch, the controller's way (gestures::connect): what it plays, or
/// none where it plays nothing at all.
fn transposed(wire: impl Fn(&mut Document, ModuleId, ModuleId)) -> Vec<f32> {
    let (mut cabled, notes, note) = group(Polyphony::Poly(16), true);
    cable(&mut cabled, notes, note, Some(NoteSignals::PITCH_IN));
    wire(&mut cabled, notes, note);
    the_same_everywhere(&cabled, &chord(), 4000)
}

/// The two ways the description of MIDI notes and docs/engine/voices.md, section 2.2, transpose,
/// each wired as the controller wires it: a constant of 4 added into a gain's sound on the way,
/// and a function of x + 4 with its range any; a function over its first range, 0 to 1, holds the
/// pitch there and does not.
#[test]
fn the_ways_the_controller_transposes_by_a_third_play_every_key_a_third_up() {
    use calmsynth_engine::gestures;
    use calmsynth_protocol as protocol;
    let (keyed, ..) = group(Polyphony::Poly(16), true);
    let wanted = render(&keyed, CONFIG, &[4000], &a_third_up()).both();
    let by_gain = transposed(|patch, notes, note| {
        let gain = patch.add(Gain { amplitude: 1.0 });
        let four = patch.add(Constant::default());
        patch.set_rest(four.port(Constant::VALUE), 4.0).unwrap();
        gestures::connect(patch, notes.port(MidiNotes::PITCH), gain.port(Gain::AUDIO)).unwrap();
        gestures::connect(patch, four.port(0), gain.port(Gain::AUDIO)).unwrap();
        gestures::connect(patch, gain.port(0), note.port(NoteSignals::PITCH_IN)).unwrap();
    });
    assert_same_bits(&by_gain, &wanted);
    let by_function = |range: Option<u32>| {
        transposed(|patch, notes, note| {
            let function = patch.add(Function::identity());
            let set = |patch: &mut Document, setting: &str, value| {
                calmsynth_editing::edit(
                    patch,
                    protocol::Command::SetSetting { module: function.number(), setting: setting.into(), value },
                )
                .unwrap();
            };
            set(patch, "formula", protocol::SettingChange::Formula { text: "x + 4".into() });
            if let Some(chosen) = range {
                set(patch, "range", protocol::SettingChange::Choice { chosen });
            }
            gestures::connect(patch, notes.port(MidiNotes::PITCH), function.port(Function::X)).unwrap();
            gestures::connect(patch, function.port(0), note.port(NoteSignals::PITCH_IN)).unwrap();
        })
    };
    assert_same_bits(&by_function(Some(2)), &wanted);
    assert!(by_function(None) != wanted);
}

#[test]
fn a_gate_let_through_only_above_a_key_splits_the_keyboard() {
    // The gate multiplied by whether the pitch is above the E above middle C: of the chord, only
    // the G, the high C, and the high E sound.
    let (keyed, ..) = group(Polyphony::Poly(16), true);
    let (mut cabled, notes, note) = group(Polyphony::Poly(16), true);
    cable(&mut cabled, notes, note, Some(NoteSignals::GATE_IN));
    let above = cabled.add(Comparator { hysteresis: 0.0 });
    cabled.set_rest(above.port(Comparator::B), 64.5 - 69.0).unwrap();
    let gate = cabled.add(Gain { amplitude: 1.0 });
    cabled.connect(notes.port(MidiNotes::PITCH), above.port(Comparator::A)).unwrap();
    cabled.connect(notes.port(MidiNotes::GATE), gate.port(Gain::AUDIO)).unwrap();
    cabled.connect(above.port(0), gate.port(Gain::AMPLITUDE)).unwrap();
    cabled.connect(gate.port(0), note.port(NoteSignals::GATE_IN)).unwrap();
    let high: Vec<Event> = chord()
        .into_iter()
        .filter(|event| matches!(event.played, Played::Pressed { key, .. } | Played::Released { key } if key > 64))
        .collect();
    let played = the_same_everywhere(&cabled, &chord(), 4000);
    assert_same_bits(&played, &render(&keyed, CONFIG, &[4000], &high).both());
}

#[test]
fn a_pitch_moving_under_held_notes_the_release_hold_the_pedal_and_the_global_modules_are_as_the_reference_has_them() {
    // The keys' pitch with a slow sine added on the way, moving each note held where a chunk
    // begins; releases held back 20 ms; the pedal down over a release and up again; and a global
    // oscillator, which follows the keys as they come where the patch's own group plays cables.
    let mut events = chord();
    events.push(Event { at: 1200, played: Played::Pedal { down: true } });
    events.push(released(1300, 67));
    events.push(Event { at: 2400, played: Played::Pedal { down: false } });
    events.push(released(2000, 55));
    events.push(pressed(2005, 55, 0.6));
    events.sort_by_key(|event| event.at);
    let made = |polyphony: Polyphony, in_flow: bool, wobbling: bool| {
        let (mut patch, notes, note) = group(polyphony, in_flow);
        let mut voices = patch.group_settings(patch.flow(note)).clone();
        voices.set_release_hold_ms(20.0).unwrap();
        let changed = NoteSignals { voices, ..NoteSignals::default() };
        patch.replace(note, std::sync::Arc::new(changed)).unwrap();
        cable(&mut patch, notes, note, Some(NoteSignals::PITCH_IN));
        let pitch = patch.add(Gain { amplitude: 1.0 });
        patch.connect(notes.port(MidiNotes::PITCH), pitch.port(Gain::AUDIO)).unwrap();
        if wobbling {
            let wobble = patch.add(Oscillator { tracking: 0.0, ..Oscillator::hertz(3.0).shaped(Shape::Sine) });
            patch.set_voicing(wobble, Voicing::Global).unwrap();
            patch.connect(wobble.port(0), pitch.port(Gain::AUDIO)).unwrap();
        }
        patch.connect(pitch.port(0), note.port(NoteSignals::PITCH_IN)).unwrap();
        let follows = patch.add(Oscillator::ratio(0.5).shaped(Shape::Triangle));
        patch.set_voicing(follows, Voicing::Global).unwrap();
        let output = patch.output();
        patch.connect(follows.port(0), output.port(0)).unwrap();
        patch
    };
    for polyphony in POLYPHONIES {
        for in_flow in [false, true] {
            let patch = made(polyphony, in_flow, true);
            let heard = the_same_everywhere(&patch, &events, 4000);
            assert!(heard.iter().any(|s| s.abs() > 0.1), "{polyphony:?} {in_flow}");
            // Without the sine on the way it is not the same; nor, where the G let go under the
            // pedal still sounds then, without the pedal.
            assert_ne!(
                render(&made(polyphony, in_flow, false), CONFIG, &[4000], &events).both(),
                heard,
                "{polyphony:?} {in_flow}"
            );
            if polyphony == Polyphony::Poly(16) {
                let unpedalled: Vec<Event> =
                    events.iter().copied().filter(|event| !matches!(event.played, Played::Pedal { .. })).collect();
                assert_ne!(render(&patch, CONFIG, &[4000], &unpedalled).both(), heard, "{in_flow}");
            }
        }
    }
}

/// A group of sixteen voices in a flow, a saw whose pitch an LFO moves and whose level is the
/// velocity: the LFO begun with each note, its rate moved by the velocity too. Made for the
/// keys' channels and heard by note, or made in the group from its note; the group cabled from
/// MIDI notes or hearing the keys; with an envelope that rings on after a key, and a release
/// hold, or neither; the LFO arriving a sample late, or not.
fn by_note(in_channels: bool, cabled: bool, ringing: bool, late: bool) -> Document {
    let (mut patch, notes, note) = group(Polyphony::Poly(16), true);
    let flow = patch.flow(note);
    if cabled {
        cable(&mut patch, notes, note, None);
    }
    if ringing {
        let mut voices = patch.group_settings(flow).clone();
        voices.set_release_hold_ms(10.0).unwrap();
        patch.replace(note, std::sync::Arc::new(NoteSignals { voices, ..NoteSignals::default() })).unwrap();
    }
    let saw = patch
        .modules()
        .find(|(id, spec)| spec.name() == "VA oscillator" && patch.group_of(*id).is_some())
        .map(|(id, _)| id)
        .unwrap();
    let output = patch.output();
    let level = patch.add(Gain { amplitude: 1.0 });
    patch.set_flow(level, flow).unwrap();
    let straight = patch.connections().find(|(_, connection)| connection.from.module == saw).unwrap().0;
    patch.disconnect(straight).unwrap();
    patch.connect(saw.port(0), level.port(Gain::AUDIO)).unwrap();
    patch.connect(level.port(0), output.port(0)).unwrap();
    if ringing {
        let envelope = patch.add(Envelope {
            attack: 0.0,
            decay: 0.0,
            sustain: 1.0,
            release: 0.02,
            hold: 0.0,
            retrigger: Retrigger::EveryNote,
            mode: EnvelopeMode::Gated,
            retrigger_on_glide: false,
            curves: EnvelopeCurves::default(),
        });
        patch.set_flow(envelope, flow).unwrap();
        patch.connect(envelope.port(0), level.port(Gain::AMPLITUDE)).unwrap();
    }
    let lfo =
        patch.add(Oscillator { retrigger: Retrigger::EveryNote, ..Oscillator::hertz(4.0).shaped(Shape::Triangle) });
    patch.set_voicing(lfo, Voicing::Follow).unwrap();
    let (velocity, from) = if in_channels {
        (notes.port(MidiNotes::VELOCITY), notes)
    } else {
        patch.set_flow(lfo, flow).unwrap();
        (note.port(NoteSignals::VELOCITY), note)
    };
    let _ = from;
    patch.modulate(velocity, lfo.port(Oscillator::FREQUENCY), 0.0, 40.0).unwrap();
    let wobble = patch.modulate(lfo.port(0), saw.port(Oscillator::PITCH), -2.0, 2.0).unwrap();
    if late {
        let into = patch.connections().find(|(_, connection)| connection.to == saw.port(Oscillator::PITCH)).unwrap().0;
        patch.set_delayed(into, true).unwrap();
    }
    let _ = wobble;
    patch.connect(velocity, level.port(Gain::AMPLITUDE)).unwrap();
    patch
}

#[test]
fn a_group_s_voices_hear_what_is_made_for_the_keys_channels_by_note() {
    // While every key is held, what is made for the key's channel is what is made in the voice
    // that plays it, to the bit, whether the group hears the keys or its cables. (A voice let go,
    // or its key pressed again, sounds to the next chunk, holding what it last heard.)
    let held: Vec<Event> = chord()
        .into_iter()
        .filter(|event| matches!(event.played, Played::Pressed { .. }) && event.at != 1000)
        .collect();
    for cabled in [false, true] {
        for late in [false, true] {
            let in_group = render(&by_note(false, cabled, false, late), CONFIG, &[4000], &held).both();
            assert!(in_group.iter().any(|s| s.abs() > 0.1));
            let patch = by_note(true, cabled, false, late);
            let heard = the_same_everywhere(&patch, &held, 4000);
            assert_same_bits(&heard, &in_group);
        }
    }
}

#[test]
fn a_voice_whose_key_is_gone_holds_what_it_last_heard_by_note() {
    // Ringing on after its key, through a release hold and an envelope's release, and with its
    // key pressed again under it, a voice holds the last of its channel: not the same as the LFO
    // made in the voice, which runs on, and the same in any blocks, as the reference, and split.
    for cabled in [false, true] {
        for late in [false, true] {
            let heard = the_same_everywhere(&by_note(true, cabled, true, late), &chord(), 4000);
            let in_group = render(&by_note(false, cabled, true, late), CONFIG, &[4000], &chord()).both();
            assert_ne!(heard, in_group);
            // Up to the first key let go, they are the same.
            assert_same_bits(&heard[..1000], &in_group[..1000]);
        }
    }
}
