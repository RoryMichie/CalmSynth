//! Groups of voices (docs/ideas.md, section 2.6): a flow with voices of its own plays its notes
//! by its own note's polyphony beside the patch's, each group as it would alone, the same in any
//! blocks, as the reference has it, and split among shards; what comes from one group's voices
//! into another's arrives summed.

use calmsynth_engine::modules::{Flow, Gain, NoteSignals, Oscillator, Shape};
use calmsynth_engine::polyphony::{Polyphony, VoiceSettings};
use calmsynth_engine::{Copies, Document, EngineConfig, Event, ModuleId, Played, Serial};
use calmsynth_render::{render, render_split};
use calmsynth_testing::{Threads, assert_same_bits};

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

fn pressed(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Pressed { key, velocity: 0.8 },
    }
}

fn released(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Released { key },
    }
}

/// A chord of three, a key let go, and another pressed.
fn chord() -> Vec<Event> {
    vec![pressed(0, 60), pressed(0, 64), pressed(40, 67), released(1000, 64), pressed(1500, 72), released(2500, 60)]
}

/// A flow with voices of its own in `patch`, its note's polyphony `polyphony`, holding a saw an
/// octave up; and the saw.
fn group(patch: &mut Document, polyphony: Polyphony) -> (ModuleId, ModuleId) {
    let flow = patch.add(Flow { own_voices: true, ..Flow::default() });
    let mut voices = VoiceSettings::default();
    voices.set_polyphony(polyphony).unwrap();
    let note = patch.add(NoteSignals { voices, ..NoteSignals::default() });
    patch.set_flow(note, Some(flow)).unwrap();
    let saw = patch.add(Oscillator::ratio(2.0).shaped(Shape::Saw));
    patch.set_flow(saw, Some(flow)).unwrap();
    (flow, saw)
}

/// The patch's own voices playing a sine, and a group of `polyphony` playing a saw an octave up,
/// both into the output; or either alone, the group's then the patch's own and mono as it was.
fn patch(sine: bool, saw: Option<Polyphony>) -> Document {
    let mut patch = Document::new();
    let output = patch.output();
    if sine {
        let sine = patch.add(Oscillator::ratio(1.0).shaped(Shape::Sine));
        patch.connect(sine.port(0), output.port(0)).unwrap();
    }
    match saw {
        Some(polyphony) if sine => {
            let (_, saw) = group(&mut patch, polyphony);
            patch.connect(saw.port(0), output.port(0)).unwrap();
        }
        Some(polyphony) => {
            patch.set_polyphony(polyphony).unwrap();
            let saw = patch.add(Oscillator::ratio(2.0).shaped(Shape::Saw));
            patch.connect(saw.port(0), output.port(0)).unwrap();
        }
        None => {}
    }
    patch
}

#[test]
fn a_flow_with_voices_of_its_own_is_a_group_and_its_modules_have_its_voices() {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::ratio(1.0));
    let (flow, saw) = group(&mut patch, Polyphony::MonoRetrigger);
    assert_eq!(patch.groups(), [None, Some(flow)]);
    assert_eq!(patch.group_of(saw), Some(flow));
    assert_eq!(patch.group_settings(Some(flow)).polyphony, Polyphony::MonoRetrigger);
    assert_eq!(patch.polyphony(), Polyphony::Poly(16));
    // A gain in the group, which follows, fed by the patch's own voices, is not made per voice by
    // them: they arrive summed. Fed by the group's own, it is per voice of the group.
    let gain = patch.add(Gain { amplitude: 1.0 });
    patch.set_flow(gain, Some(flow)).unwrap();
    patch.connect(sine.port(0), gain.port(Gain::AUDIO)).unwrap();
    let groups = patch.voice_groups();
    assert_eq!(groups.get(&sine), Some(&Copies::Voices(None)));
    assert_eq!(groups.get(&saw), Some(&Copies::Voices(Some(flow))));
    assert_eq!(groups.get(&gain), None);
    patch.connect(saw.port(0), gain.port(Gain::AUDIO)).unwrap();
    assert_eq!(patch.voice_groups().get(&gain), Some(&Copies::Voices(Some(flow))));
}

#[test]
fn each_group_plays_its_notes_by_its_own_polyphony_as_it_would_alone() {
    // The patch's own sixteen voices play the chord on a sine; the group, mono, plays the last
    // key held on a saw. Together they are the two alone, added, to the bit.
    for polyphony in [Polyphony::MonoRetrigger, Polyphony::MonoGlide, Polyphony::Poly(2)] {
        let both = render(&patch(true, Some(polyphony)), CONFIG, &[4000], &chord());
        let sine = render(&patch(true, None), CONFIG, &[4000], &chord());
        let saw = render(&patch(false, Some(polyphony)), CONFIG, &[4000], &chord());
        let added: Vec<f32> = sine.both().iter().zip(saw.both()).map(|(a, b)| a + b).collect();
        assert_same_bits(&both.both(), &added);
        assert!(saw.both().iter().any(|s| s.abs() > 0.1), "{polyphony:?}");
    }
}

#[test]
fn groups_are_the_same_in_any_blocks_as_the_reference_and_split() {
    let mut patch = patch(true, Some(Polyphony::Poly(3)));
    // A per-voice LFO of the patch's own voices moving the group's saw's pitch: it arrives
    // summed, the newest voice's, as from beyond the group.
    let lfo = patch.add(Oscillator::ratio(0.01).shaped(Shape::Triangle));
    let saw = patch
        .modules()
        .find(|(id, spec)| spec.name() == "VA oscillator" && patch.group_of(*id).is_some())
        .map(|(id, _)| id)
        .unwrap();
    patch.modulate(lfo.port(0), saw.port(Oscillator::PITCH), -1.0, 1.0).unwrap();
    let played = chord();
    let whole = render(&patch, CONFIG, &[4000], &played).both();
    let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 700, 3203], &played).both();
    assert_same_bits(&whole, &cut);
    let reference = calmsynth_testing::reference::render_one_sample_at_a_time(&patch, CONFIG, 4000, &played).concat();
    assert_same_bits(&whole, &reference);
    for tasks in [2, 3, 5] {
        let split = render_split(&patch, CONFIG, &[4000], &played, tasks, &Threads).both();
        assert_same_bits(&split, &whole);
        let in_turn = render_split(&patch, CONFIG, &[4000], &played, tasks, &Serial).both();
        assert_same_bits(&in_turn, &whole);
    }
}

#[test]
fn a_flow_given_voices_of_its_own_has_a_note_and_goes_through_a_file_with_it() {
    use calmsynth_editing::flows::{insert_flow, make_flow, save_flow};
    let mut patch = Document::new();
    let output = patch.output();
    let saw = patch.add(Oscillator::ratio(2.0).shaped(Shape::Saw));
    patch.connect(saw.port(0), output.port(0)).unwrap();
    let flow = make_flow(&mut patch, &[saw]).unwrap();
    let set = |patch: &mut Document, module: ModuleId, setting: &str, chosen: u32| {
        calmsynth_editing::edit(
            patch,
            calmsynth_protocol::Command::SetSetting {
                module: module.number(),
                setting: setting.into(),
                value: calmsynth_protocol::SettingChange::Choice { chosen },
            },
        )
        .unwrap();
    };
    // Its own voices, the third of the flow's voicings: a note is made within it.
    set(&mut patch, flow, "voicing", 2);
    assert_eq!(patch.groups(), [None, Some(flow)]);
    let note = patch.group_note(Some(flow)).expect("the group's note");
    assert_eq!(patch.flow(note), Some(flow));
    assert!(!patch.is_core(note));
    // Mono retriggering by its note, it plays as a mono patch of the saw alone.
    set(&mut patch, note, "polyphony", 1);
    let alone = render(&self::patch(false, Some(Polyphony::MonoRetrigger)), CONFIG, &[4000], &chord());
    assert_same_bits(&render(&patch, CONFIG, &[4000], &chord()).both(), &alone.both());
    // Saved and inserted into another patch, it is a group there with its own note, beside the
    // other patch's own.
    let path = std::env::temp_dir().join(format!("calmsynth-group-{}.calmflow", std::process::id()));
    let path = path.to_str().unwrap();
    save_flow(&mut patch, flow, path).unwrap();
    let mut other = self::patch(true, None);
    let made = insert_flow(&mut other, path, None).unwrap().made[0];
    let _ = std::fs::remove_file(path);
    assert_eq!(other.groups(), [None, Some(made)]);
    let theirs = other.group_note(Some(made)).expect("the group's note, come with it");
    assert_eq!(other.group_settings(Some(made)).polyphony, Polyphony::MonoRetrigger);
    assert_ne!(Some(theirs), other.group_note(None));
}
