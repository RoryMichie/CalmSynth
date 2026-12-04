//! Flows (docs/engine/flows.md): a flow plays as its modules would without it; a control passes
//! its number held to its range, its choice with each option's level faded, and sound; a morph
//! moves each target along its own path between snapshots, and takes up an input's rest when
//! connected; flows are saved, loaded, written to a flow file and inserted from one, updated
//! from it keeping their controls, made, dissolved, copied, deleted, muted, and soloed whole;
//! a module inserted goes into the flow its place is in; and a control's description works out
//! its formulas.

use calmsynth_editing::flows::{dissolve_flow, insert_flow, make_flow, save_flow, update_flow};
use calmsynth_engine::gestures::{self, Insert};
use calmsynth_engine::modules::{
    Control, ControlType, Envelope, EnvelopeCurves, EnvelopeMode, Filter, MOST_SNAPSHOTS, Morph, MorphSpace,
    MorphTarget, Oscillator, Retrigger, Shape, SummedVoices,
};
use calmsynth_engine::settings::{SettingChange, SettingValue};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, Played, Side};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

fn named(document: &Document, name: &str) -> ModuleId {
    document
        .modules()
        .find(|&(id, _)| document.name(id) == Some(name))
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("no module called {name}"))
}

/// A saw into a low pass into the voice sum, an envelope on the cutoff.
struct Synth {
    document: Document,
    saw: ModuleId,
    filter: ModuleId,
    envelope: ModuleId,
    sum: ModuleId,
}

fn synth() -> Synth {
    let mut document = Document::new();
    let saw = document.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let filter = document.add(Filter::low_pass(800.0));
    let sum = document.add(SummedVoices { amplitude: 0.3 });
    let envelope = document.add(Envelope {
        attack: 0.01,
        decay: 0.2,
        sustain: 0.3,
        release: 0.1,
        retrigger: Retrigger::EveryNote,
        mode: EnvelopeMode::Gated,
        hold: 0.0,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::default(),
    });
    let output = document.output();
    document.connect(saw.port(0), filter.port(Filter::AUDIO)).unwrap();
    document.connect(filter.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    document.connect(sum.port(0), output.port(0)).unwrap();
    document.modulate(envelope.port(0), filter.port(Filter::CUTOFF), 0.0, 3000.0).unwrap();
    Synth { document, saw, filter, envelope, sum }
}

fn played(document: &Document) -> Vec<f32> {
    render(document, CONFIG, &[24_000], &[pressed(0, 48), pressed(9000, 55)]).left
}

/// The synth made a flow, with a number control, "cutoff", from 0 to 10, moving the filter's
/// cutoff from 100 Hz to 5000 Hz; and the flow.
fn synth_flow() -> (Synth, ModuleId, ModuleId) {
    let mut synth = synth();
    let flow = make_flow(&mut synth.document, &[synth.saw, synth.filter, synth.envelope]).unwrap();
    let control = synth.document.add(Control::number("cutoff", 0.0, 10.0, ""));
    synth.document.set_flow(control, Some(flow)).unwrap();
    synth.document.set_rest(control.port(0), 5.0).unwrap();
    gestures::connect(&mut synth.document, control.port(0), synth.filter.port(Filter::CUTOFF)).unwrap();
    let modulation = synth
        .document
        .modules()
        .find(|&(id, spec)| {
            spec.is_modulation()
                && synth.document.connections().any(|(_, c)| c.from == control.port(0) && c.to.module == id)
        })
        .map(|(id, _)| id)
        .unwrap();
    synth.document.set_rest(modulation.port(1), 100.0).unwrap();
    synth.document.set_rest(modulation.port(2), 5000.0).unwrap();
    synth.document.set_rest(synth.filter.port(Filter::CUTOFF), 0.0).unwrap();
    (synth, flow, control)
}

#[test]
fn a_flow_plays_as_its_modules_would_without_it() {
    let alone = played(&synth().document);
    let mut flowed = synth();
    let flow = make_flow(&mut flowed.document, &[flowed.saw, flowed.filter, flowed.envelope]).unwrap();
    assert_eq!(flowed.document.members(flow).len(), 4, "the three and the envelope's modulation");
    assert_same_bits(&played(&flowed.document), &alone);
    assert!(alone.iter().any(|&x| x != 0.0));
}

#[test]
fn a_modulation_belongs_to_the_nearest_flow_holding_both_its_ends() {
    let (synth, flow, control) = synth_flow();
    let into = |document: &Document, to: ModuleId| {
        document
            .connections()
            .find(|(_, c)| c.to.module == to && document.module(c.from.module).unwrap().is_modulation())
            .map(|(_, c)| c.from.module)
            .unwrap()
    };
    assert_eq!(synth.document.flow(into(&synth.document, synth.filter)), Some(flow));
    let mut document = synth.document.clone();
    let lfo = document.add(Oscillator::hertz(2.0));
    gestures::connect(&mut document, lfo.port(0), control.port(0)).unwrap();
    assert_eq!(document.flow(into(&document, control)), None, "an LFO outside moving a control is the patch's");
}

/// A control alone, its outside input resting at `rest`, its outputs to the left and right of
/// the output, from `left` and `right`; played for `samples`, with `events`.
fn control_heard(
    control: Control,
    rest: f32,
    left: usize,
    right: usize,
    events: &[Event],
    samples: usize,
) -> (Vec<f32>, Vec<f32>) {
    let mut document = Document::new();
    let output = document.output();
    let made = document.add(control);
    document.set_rest(made.port(0), rest).unwrap();
    document.connect_side(made.port(left), output.port(0), Side::Left).unwrap();
    document.connect_side(made.port(right), output.port(0), Side::Right).unwrap();
    let rendered = render(&document, CONFIG, &[samples], events);
    (rendered.left, rendered.right)
}

#[test]
fn a_number_control_passes_its_value_held_to_its_range() {
    let (heard, _) = control_heard(Control::number("cutoff", 0.0, 10.0, ""), 4.5, 0, 0, &[], 64);
    assert!(heard.iter().all(|&x| x == 4.5));
    let (heard, _) = control_heard(Control::number("cutoff", 0.0, 10.0, ""), 12.0, 0, 0, &[], 64);
    assert!(heard.iter().all(|&x| x == 10.0));
    let (heard, _) = control_heard(Control::number("cutoff", 0.0, 10.0, ""), -1.0, 0, 0, &[], 64);
    assert!(heard.iter().all(|&x| x == 0.0));
}

#[test]
fn sound_passes_through_a_control_as_it_came() {
    let mut through = synth();
    let connection = through.document.connections().find(|(_, c)| c.from == through.filter.port(0)).unwrap().0;
    gestures::insert(
        &mut through.document,
        Insert::Between(connection),
        std::sync::Arc::new(Control::sound("out", ControlType::Out)),
    )
    .unwrap();
    assert_same_bits(&played(&through.document), &played(&synth().document));
}

#[test]
fn a_choice_fades_from_the_option_before_to_the_one_chosen_and_passes_none_between() {
    let fade = (calmsynth_engine::modules::CHOICE_FADE_SECONDS * CONFIG.sample_rate).round() as usize;
    let choice = || Control::choice("shape", "one, two, three");
    let at = 1000;
    let set = |value| vec![Event { at, played: Played::Rest { input: ModuleId::from_number(1).port(0), value } }];
    // The options' levels: one to the left, three to the right. They turn where the next chunk
    // begins, so that whether an option is silent is known for a whole chunk.
    let turns = at.next_multiple_of(calmsynth_engine::CHUNK);
    let (one, three) = control_heard(choice(), 1.0, 1, 3, &set(3.0), 2000);
    assert!(one[..turns].iter().all(|&x| x == 1.0) && three[..turns].iter().all(|&x| x == 0.0));
    assert!(one[turns + fade..].iter().all(|&x| x == 0.0) && three[turns + fade..].iter().all(|&x| x == 1.0));
    for k in 0..fade {
        let along = (k + 1) as f32 / fade as f32;
        assert!((three[turns + k] - along).abs() < 1e-5, "three at {k}: {}", three[turns + k]);
        assert!((one[turns + k] + three[turns + k] - 1.0).abs() < 1e-5);
    }
    // Option two is never heard on the way, and the choice is three at once.
    let (two, chosen) = control_heard(choice(), 1.0, 2, 0, &set(3.0), 2000);
    assert!(two.iter().all(|&x| x == 0.0));
    assert!(chosen[..at].iter().all(|&x| x == 1.0) && chosen[at..].iter().all(|&x| x == 3.0));
}

#[test]
fn a_choice_and_a_morph_play_the_same_bits_whatever_the_blocks() {
    let mut document = Document::new();
    let output = document.output();
    let choice = document.add(Control::choice("shape", "one, two, three"));
    let lfo = document.add(Oscillator::hertz(37.0));
    gestures::connect(&mut document, lfo.port(0), choice.port(0)).unwrap();
    let morph = document.add(Morph {
        snapshots: 3,
        targets: vec![MorphTarget {
            unit: 1,
            space: MorphSpace::Exponential,
            at: [100.0, 1600.0, 400.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        }],
    });
    gestures::connect(&mut document, lfo.port(0), morph.port(Morph::POSITION)).unwrap();
    document.connect_side(choice.port(2), output.port(0), Side::Left).unwrap();
    document.connect_side(morph.port(0), output.port(0), Side::Right).unwrap();
    let whole = render(&document, CONFIG, &[4800], &[]);
    let cut = render(&document, CONFIG, &[7, 100, 33, 1, 4659], &[]);
    assert_same_bits(&whole.left, &cut.left);
    assert_same_bits(&whole.right, &cut.right);
    assert!(whole.left.iter().any(|&x| x > 0.0 && x < 1.0), "a fade is heard");
}

#[test]
fn a_morph_goes_between_snapshots_each_target_in_its_own_space() {
    let morph = Morph {
        snapshots: 3,
        targets: vec![
            MorphTarget { unit: 0, space: MorphSpace::Straight, at: [0.0, 10.0, 4.0, 0.0, 0.0, 0.0, 0.0, 0.0] },
            MorphTarget {
                unit: 1,
                space: MorphSpace::Exponential,
                at: [100.0, 1600.0, 400.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            },
        ],
    };
    let mut document = Document::new();
    let output = document.output();
    let made = document.add(morph.clone());
    document.connect_side(made.port(0), output.port(0), Side::Left).unwrap();
    document.connect_side(made.port(1), output.port(0), Side::Right).unwrap();
    for (position, straight, exponential) in [
        (0.0, 0.0, 100.0),
        (0.25, 5.0, 400.0),
        (0.5, 10.0, 1600.0),
        (0.75, 7.0, 800.0),
        (1.0, 4.0, 400.0),
        (1.5, 4.0, 400.0),
    ] {
        document.set_rest(made.port(Morph::POSITION), position).unwrap();
        let rendered = render(&document, CONFIG, &[64], &[]);
        assert!((rendered.left[63] - straight).abs() < 1e-3, "{position}: {}", rendered.left[63]);
        assert!((rendered.right[63] - exponential).abs() < 1e-2, "{position}: {}", rendered.right[63]);
        assert!((morph.value(0, f64::from(position)) - f64::from(straight)).abs() < 1e-9);
    }
}

#[test]
fn a_morph_connected_to_an_input_takes_up_its_rest_and_nothing_is_heard_to_change() {
    let before = played(&synth().document);
    let mut morphed = synth();
    let morph = morphed.document.add(Morph::default());
    gestures::connect(&mut morphed.document, morph.port(0), morphed.filter.port(Filter::CUTOFF)).unwrap();
    assert_eq!(morphed.document.rest(morphed.filter.port(Filter::CUTOFF)), Some(0.0));
    let settings = morphed.document.settings(morph);
    let value = |name: &str| settings.iter().find(|s| s.name == name).map(|s| s.value.clone()).unwrap();
    assert_eq!(value("target 1 snapshot 1"), SettingValue::Number { value: 800.0, unit: "Hz" });
    assert_eq!(value("target 1 snapshot 2"), SettingValue::Number { value: 800.0, unit: "Hz" });
    assert!(matches!(value("target 1 space"), SettingValue::Choice { chosen: 1, .. }), "hertz go exponentially");
    let into = morphed.document.connections().find(|(_, c)| c.from == morph.port(0)).unwrap().1;
    assert_eq!(into.to, morphed.filter.port(Filter::CUTOFF), "straight, by no modulation");
    assert_same_bits(&played(&morphed.document), &before);
    // A second connection from the same target takes nothing up.
    gestures::connect(&mut morphed.document, morph.port(0), morphed.saw.port(Oscillator::PITCH)).unwrap();
    assert!(matches!(
        morphed.document.settings(morph).iter().find(|s| s.name == "target 1 snapshot 1").unwrap().value,
        SettingValue::Number { value: 800.0, .. }
    ));
    let _ = MOST_SNAPSHOTS;
}

#[test]
fn a_patch_with_flows_is_saved_and_loaded_with_each_module_in_its_flow() {
    let (synth, flow, control) = synth_flow();
    let mut document = synth.document;
    let inner = make_flow(&mut document, &[synth.envelope]).unwrap();
    let saved = calmsynth_patchfile::save(&document, None);
    let loaded =
        calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&calmsynth_patchfile::to_text(&saved)).unwrap())
            .unwrap();
    for (id, _) in document.modules() {
        let name = document.name(id).unwrap();
        let flow_name = document.flow(id).and_then(|flow| document.name(flow));
        let there = named(&loaded, name);
        assert_eq!(loaded.flow(there).and_then(|flow| loaded.name(flow)), flow_name, "{name}");
    }
    assert_eq!(document.flow(inner), Some(flow));
    assert_eq!(document.flow(control), Some(flow));
    assert_same_bits(&played(&loaded), &played(&document));
}

fn scratch(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("calmsynth-flows-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name).to_string_lossy().into_owned()
}

#[test]
fn a_flow_saved_to_a_file_and_inserted_plays_as_it_did_with_its_controls_as_they_were() {
    let (synth, flow, _) = synth_flow();
    let mut document = synth.document;
    document.rename(flow, "Mini").unwrap();
    let path = scratch("mini.calmflow");
    save_flow(&mut document, flow, &path).unwrap();
    assert!(
        matches!(&document.settings(flow).iter().find(|s| s.name == "file").unwrap().value, SettingValue::Text { text } if *text == path)
    );

    // Into the barest patch, beside a saw of its own, which is taken out to hear the flow alone.
    let mut other = calmsynth_editing::saw_patch();
    let saw = named(&other, "waves1");
    other.remove(saw).unwrap();
    let made = insert_flow(&mut other, &path, None).unwrap().made[0];
    assert_eq!(other.name(made), Some("Mini"));
    assert_eq!(other.within(made).len(), document.within(flow).len());
    let faces = calmsynth_engine::flows::interface(&other, made);
    assert_eq!(faces.len(), 1);
    assert_eq!(faces[0].label, "cutoff");
    assert_eq!(other.rest(faces[0].control.port(0)), Some(5.0));
    // The voice sum here is the saw patch's, at a quarter; the synth's is at 0.3.
    let sum = named(&other, "voice sum");
    other.set_rest(sum.port(SummedVoices::AMPLITUDE), 0.3).unwrap();
    assert_same_bits(&played(&other), &played(&document));

    // Twice, and every name is still one module's.
    let again = insert_flow(&mut other, &path, None).unwrap().made[0];
    assert_ne!(other.name(again), Some("Mini"));
    let mut names: Vec<&str> = other.modules().map(|(id, _)| other.name(id).unwrap()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), other.modules().count());
    assert!(insert_flow(&mut other, &scratch("missing.calmflow"), None).is_err());
}

#[test]
fn a_flow_updated_from_its_file_keeps_its_name_its_controls_and_what_moves_them() {
    let (synth, flow, control) = synth_flow();
    let mut document = synth.document;
    let path = scratch("update.calmflow");
    save_flow(&mut document, flow, &path).unwrap();
    // The player turns the cutoff and puts an LFO on it, and renames the flow.
    document.set_rest(control.port(0), 7.0).unwrap();
    let lfo = document.add(Oscillator::hertz(3.0));
    gestures::connect(&mut document, lfo.port(0), control.port(0)).unwrap();
    document.rename(flow, "Lead").unwrap();
    // The maker adds a control and counts the version up, in the file.
    let mut maker = calmsynth_editing::flows::flow_document(&document, flow).unwrap();
    let theirs = named(&maker, "Lead");
    let added = maker.add(Control::number("drive", 0.0, 1.0, ""));
    maker.set_flow(added, Some(theirs)).unwrap();
    let spec = maker.spec(theirs).unwrap().with_setting("version", &SettingChange::Whole(2)).unwrap();
    maker.replace(theirs, spec).unwrap();
    save_flow(&mut maker, theirs, &path).unwrap();

    let said = update_flow(&mut document, flow).unwrap();
    assert_eq!(said, vec!["Lead from version 0 to 2.".to_string(), "New: drive.".to_string()]);
    let made = named(&document, "Lead");
    let faces = calmsynth_engine::flows::interface(&document, made);
    let cutoff = faces.iter().find(|face| face.label == "cutoff").unwrap();
    assert_eq!(document.rest(cutoff.control.port(0)), Some(7.0));
    let moved_by_lfo = document.connections().any(|(_, c)| {
        c.to == cutoff.control.port(0)
            && document.connections().any(|(_, d)| d.from == lfo.port(0) && d.to.module == c.from.module)
    });
    assert!(moved_by_lfo, "the LFO still moves the cutoff");
    assert!(faces.iter().any(|face| face.label == "drive"));
    assert!(!document.modules().any(|(id, _)| id == flow), "the old flow is gone");
}

#[test]
fn a_flow_deleted_takes_everything_within_it_and_what_moved_its_controls() {
    let (mut synth, flow, control) = synth_flow();
    let lfo = synth.document.add(Oscillator::hertz(3.0));
    gestures::connect(&mut synth.document, lfo.port(0), control.port(0)).unwrap();
    let before = synth.document.modules().count();
    let within = synth.document.within(flow).len();
    gestures::remove_module(&mut synth.document, flow).unwrap();
    // The flow, everything within it, and the LFO's modulation of the control.
    assert_eq!(synth.document.modules().count(), before - within - 2);
    assert!(synth.document.module(lfo).is_some());
}

#[test]
fn a_flow_copied_is_copied_whole_with_what_moves_its_controls_from_outside() {
    let (mut synth, flow, control) = synth_flow();
    let lfo = synth.document.add(Oscillator::hertz(3.0));
    gestures::connect(&mut synth.document, lfo.port(0), control.port(0)).unwrap();
    let copy = gestures::duplicate(&mut synth.document, flow).unwrap();
    assert_eq!(synth.document.within(copy).len(), synth.document.within(flow).len());
    let faces = calmsynth_engine::flows::interface(&synth.document, copy);
    assert_eq!(faces.len(), 1);
    assert_eq!(synth.document.rest(faces[0].control.port(0)), Some(5.0));
    let modulations_from_lfo = synth.document.connections().filter(|(_, c)| c.from == lfo.port(0)).count();
    assert_eq!(modulations_from_lfo, 2);
}

#[test]
fn a_flow_dissolved_leaves_its_modules_playing_as_they_did() {
    let (mut synth, flow, _) = synth_flow();
    let before = played(&synth.document);
    dissolve_flow(&mut synth.document, flow).unwrap();
    assert!(synth.document.modules().all(|(id, _)| synth.document.flow(id).is_none()));
    assert_same_bits(&played(&synth.document), &before);
}

#[test]
fn a_flow_muted_is_silent_and_soloed_silences_what_is_beside_it() {
    let (mut synth, flow, _) = synth_flow();
    synth.document.set_muted(flow, true).unwrap();
    assert!(played(&synth.document).iter().all(|&x| x == 0.0));
    synth.document.set_muted(flow, false).unwrap();
    let whole = played(&synth.document);
    // A second saw beside the flow, which its solo silences.
    let other = synth.document.add(Oscillator::ratio(2.0));
    synth.document.connect(other.port(0), synth.sum.port(SummedVoices::AUDIO)).unwrap();
    synth.document.set_soloed(flow, true).unwrap();
    assert_same_bits(&played(&synth.document), &whole);
}

#[test]
fn a_module_inserted_goes_into_the_flow_its_place_is_in() {
    let (mut synth, flow, control) = synth_flow();
    let into_filter = synth.document.connections().find(|(_, c)| c.to == synth.filter.port(Filter::AUDIO)).unwrap().0;
    let between = gestures::insert(
        &mut synth.document,
        Insert::Between(into_filter),
        std::sync::Arc::new(Filter::low_pass(5000.0)),
    )
    .unwrap();
    assert_eq!(synth.document.flow(between), Some(flow));
    let before = gestures::insert(
        &mut synth.document,
        Insert::Before(control.port(0)),
        std::sync::Arc::new(Oscillator::hertz(1.0)),
    )
    .unwrap();
    assert_eq!(synth.document.flow(before), None, "an LFO on a control is outside its flow");
    let beside =
        gestures::insert(&mut synth.document, Insert::Beside(synth.saw), std::sync::Arc::new(Oscillator::ratio(1.0)))
            .unwrap();
    assert_eq!(synth.document.flow(beside), Some(flow));
}

#[test]
fn a_control_s_description_works_out_its_formulas() {
    let (mut synth, flow, control) = synth_flow();
    let spec = synth
        .document
        .spec(control)
        .unwrap()
        .with_setting(
            "description",
            &SettingChange::Text("Cutoff. At {value}, {100 * 2 ^ value} Hz; {nonsense +}.".into()),
        )
        .unwrap();
    synth.document.replace(control, spec).unwrap();
    let face = calmsynth_editing::flows::face(&synth.document, flow, control).unwrap();
    assert_eq!(face.description, "Cutoff. At 5, 3200 Hz; {nonsense +}.");
    assert_eq!(face.label, "cutoff");
    let message = calmsynth_editing::patch_message(&synth.document, None, 0, 0);
    let module = message.patch.modules.iter().find(|m| m.id == control.number()).unwrap();
    assert_eq!(module.flow, Some(flow.number()));
    assert_eq!(module.face.as_ref().unwrap().description, face.description);
}

#[test]
fn a_flow_cannot_hold_itself_nor_be_replaced() {
    let (mut synth, flow, _) = synth_flow();
    let inner = make_flow(&mut synth.document, &[synth.envelope]).unwrap();
    assert!(synth.document.set_flow(flow, Some(inner)).is_err());
    assert!(synth.document.set_flow(flow, Some(flow)).is_err());
    assert!(synth.document.set_flow(synth.saw, Some(synth.filter)).is_err());
    assert!(gestures::replace(&mut synth.document, flow, std::sync::Arc::new(Filter::low_pass(100.0))).is_err());
}

fn voicing(document: &mut Document, flow: ModuleId, for_all_voices: bool) -> Result<(), String> {
    calmsynth_editing::edit(
        document,
        calmsynth_protocol::Command::SetSetting {
            module: flow.number(),
            setting: "voicing".into(),
            value: calmsynth_protocol::SettingChange::Choice { chosen: u32::from(for_all_voices) },
        },
    )
    .map(|_| ())
}

#[test]
fn a_flow_for_all_voices_plays_everything_within_it_global_and_gives_back_their_own_voicings() {
    let (mut synth, flow, control) = synth_flow();
    let as_made = played(&synth.document);
    let (saw, filter, envelope) = (synth.saw, synth.filter, synth.envelope);
    let own: Vec<_> = [saw, filter, envelope].iter().map(|&id| synth.document.voicing(id)).collect();
    voicing(&mut synth.document, flow, true).unwrap();
    let settled = synth.document.per_voice();
    for id in [saw, filter, envelope, control] {
        assert!(!settled.contains(&id), "{:?}", synth.document.name(id));
    }
    // As though each had been made global itself, to the bit; and a chord is one voice's worth.
    let mut global = synth_flow().0;
    for id in [saw, filter, envelope] {
        global.document.set_voicing(id, calmsynth_engine::Voicing::Global).unwrap();
    }
    assert_same_bits(&played(&synth.document), &played(&global.document));
    assert_ne!(played(&synth.document), as_made);
    // The flow says the voicing: a module within cannot change it, and keeps its own.
    let refused = calmsynth_editing::edit(
        &mut synth.document,
        calmsynth_protocol::Command::SetVoicing {
            module: envelope.number(),
            voicing: calmsynth_protocol::Voicing::PerVoice,
        },
    );
    assert_eq!(refused.unwrap_err(), "its flow plays it for all voices");
    // Saved and loaded, still for all voices.
    let saved = calmsynth_patchfile::save(&synth.document, None);
    let loaded =
        calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&calmsynth_patchfile::to_text(&saved)).unwrap())
            .unwrap();
    assert_same_bits(&played(&loaded), &played(&global.document));
    // Back to its modules' own voicings, as it was made.
    voicing(&mut synth.document, flow, false).unwrap();
    let back: Vec<_> = [saw, filter, envelope].iter().map(|&id| synth.document.voicing(id)).collect();
    assert_eq!(back, own);
    assert_same_bits(&played(&synth.document), &as_made);
}

#[test]
fn a_flow_for_all_voices_cannot_hold_a_module_per_voice_by_its_nature() {
    let (mut synth, flow, _) = synth_flow();
    let piano = synth.document.add_named(calmsynth_engine::kinds::entry("piano").unwrap().make(), "piano".into());
    let inner = make_flow(&mut synth.document, &[piano]).unwrap();
    // Not into it, whole or within a flow of its own, nor made one while it holds one.
    voicing(&mut synth.document, flow, true).unwrap();
    assert!(synth.document.set_flow(piano, Some(flow)).is_err());
    assert!(synth.document.set_flow(inner, Some(flow)).is_err());
    voicing(&mut synth.document, flow, false).unwrap();
    synth.document.set_flow(inner, Some(flow)).unwrap();
    let refused = voicing(&mut synth.document, flow, true).unwrap_err();
    assert_eq!(refused, "a flow for all voices cannot hold a module that is per voice by its nature");
    // Nor can a module within it be replaced by one.
    synth.document.set_flow(inner, None).unwrap();
    voicing(&mut synth.document, flow, true).unwrap();
    let lone = synth.document.add(Filter::low_pass(800.0));
    synth.document.set_flow(lone, Some(flow)).unwrap();
    let piano_spec = calmsynth_engine::kinds::entry("piano").unwrap().make();
    assert_eq!(synth.document.replace(lone, piano_spec), Err(calmsynth_engine::EditError::PerVoiceInFlowForAllVoices));
}

/// The synth's flow with an exposed control showing the filter's Q, labelled "resonance".
fn exposing(part: &str) -> (Synth, ModuleId, ModuleId) {
    let (mut synth, flow, _) = synth_flow();
    let control = synth.document.add(Control { kind: ControlType::Exposed, ..Control::default() });
    synth.document.set_flow(control, Some(flow)).unwrap();
    let filter_name = synth.document.name(synth.filter).unwrap().to_string();
    for (setting, text) in
        [("label", "resonance"), ("exposes", filter_name.as_str()), ("part", part), ("description", "Q {value}.")]
    {
        let spec =
            synth.document.spec(control).unwrap().with_setting(setting, &SettingChange::Text(text.into())).unwrap();
        synth.document.replace(control, spec).unwrap();
    }
    (synth, flow, control)
}

#[test]
fn an_exposed_control_names_the_part_it_shows_and_says_its_value() {
    let (mut synth, flow, control) = exposing("Q");
    synth.document.set_rest(synth.filter.port(Filter::Q), 4.0).unwrap();
    let face = calmsynth_editing::flows::face(&synth.document, flow, control).unwrap();
    assert_eq!(face.kind, calmsynth_protocol::FaceKind::Exposed);
    assert_eq!((face.exposes, face.part.as_str()), (Some(synth.filter.number()), "Q"));
    assert_eq!(face.description, "Q 4.");
    // A module outside the flow is not exposed, nor one that is not there.
    let outside = synth.document.add(Filter::low_pass(300.0));
    let name = synth.document.name(outside).unwrap().to_string();
    let spec = synth.document.spec(control).unwrap().with_setting("exposes", &SettingChange::Text(name)).unwrap();
    synth.document.replace(control, spec).unwrap();
    assert_eq!(calmsynth_editing::flows::face(&synth.document, flow, control).unwrap().exposes, None);
    // An exposed control plays nothing: the patch is as without it.
    let (alone, _, _) = synth_flow();
    let (with, _, _) = exposing("Q");
    assert_same_bits(&played(&with.document), &played(&alone.document));
}

#[test]
fn an_exposed_input_keeps_where_it_was_set_through_an_update() {
    let (mut synth, flow, _) = exposing("Q");
    let path = scratch("exposed.calmflow");
    save_flow(&mut synth.document, flow, &path).unwrap();
    synth.document.set_rest(synth.filter.port(Filter::Q), 6.0).unwrap();
    update_flow(&mut synth.document, flow).unwrap();
    let made = named(&synth.document, synth.document.name(flow).unwrap_or("flow1"));
    let filter = calmsynth_engine::flows::interface(&synth.document, made)
        .into_iter()
        .find(|face| face.label == "resonance")
        .and_then(|face| calmsynth_engine::flows::exposed(&synth.document, made, face.control))
        .unwrap()
        .0;
    assert_eq!(synth.document.rest(filter.port(Filter::Q)), Some(6.0));
}

/// A pedal: sound in through a gain at half to out, saved as a flow file of the name given, so tests running at once never write one file.
fn pedal(file: &str) -> String {
    let mut document = Document::new();
    let input = document.add(Control::sound("in", ControlType::SoundIn));
    let gain = document.add(calmsynth_engine::modules::Gain { amplitude: 0.5 });
    let out = document.add(Control::sound("out", ControlType::Out));
    document.connect(input.port(0), gain.port(0)).unwrap();
    document.connect(gain.port(0), out.port(0)).unwrap();
    // As its maker had it, the out to the output, which a place stands for.
    let output = document.output();
    document.connect(out.port(0), output.port(0)).unwrap();
    let flow = make_flow(&mut document, &[input, gain, out]).unwrap();
    document.rename(flow, "Pedal").unwrap();
    let path = scratch(file);
    save_flow(&mut document, flow, &path).unwrap();
    path
}

#[test]
fn a_flow_inserted_before_the_output_takes_the_sound_through_its_controls() {
    let path = pedal("pedal before.calmflow");
    let mut patch = calmsynth_editing::saw_patch();
    let before = played(&patch);
    let output = patch.output();
    let flow = calmsynth_editing::flows::insert_flow_at(&mut patch, &path, None, Insert::Before(output.port(0)))
        .unwrap()
        .made[0];
    let faces = calmsynth_engine::flows::interface(&patch, flow);
    let (input, out) = (faces[0].control, faces[1].control);
    let sum = named(&patch, "voice sum");
    let into_output: Vec<_> =
        patch.connections().filter(|(_, c)| c.to == output.port(0)).map(|(_, c)| c.from.module).collect();
    assert_eq!(into_output, vec![out], "the out alone reaches the output");
    assert!(patch.connections().any(|(_, c)| c.from.module == sum && c.to == input.port(0)));
    let after = played(&patch);
    for (a, b) in after.iter().zip(&before) {
        assert!((a - 0.5 * b).abs() < 1e-6);
    }
}

#[test]
fn a_flow_with_no_out_goes_beside_where_it_was_saved_to_go_and_is_refused_between() {
    let (mut synth, flow, _) = synth_flow();
    let path = scratch("beside.calmflow");
    save_flow(&mut synth.document, flow, &path).unwrap();
    let mut patch = calmsynth_editing::saw_patch();
    let saw = named(&patch, "waves1");
    let made = calmsynth_editing::flows::insert_flow_at(&mut patch, &path, None, Insert::Beside(saw)).unwrap().made[0];
    let sum = named(&patch, "voice sum");
    assert!(patch.connections().any(|(_, c)| patch.flow(c.from.module) == Some(made) && c.to.module == sum));
    let into_sum = patch.connections().find(|(_, c)| c.from.module == saw).unwrap().0;
    let refused = calmsynth_editing::flows::insert_flow_at(&mut patch, &path, None, Insert::Between(into_sum));
    assert!(refused.unwrap_err().contains("no out control"));
}

#[test]
fn a_modulation_from_the_note_into_a_flow_is_saved_with_it_and_inserted_again() {
    let (mut synth, flow, _) = synth_flow();
    let note = synth.document.add(calmsynth_engine::modules::NoteSignals::default());
    synth.document.modulate(note.port(0), synth.filter.port(Filter::CUTOFF), 0.0, 2000.0).unwrap();
    let path = scratch("velocity.calmflow");
    save_flow(&mut synth.document, flow, &path).unwrap();
    let mut patch = calmsynth_editing::saw_patch();
    let made = insert_flow(&mut patch, &path, None).unwrap().made[0];
    let note = named(&patch, "note");
    let carried = patch.modules().any(|(id, spec)| {
        spec.is_modulation()
            && patch.connections().any(|(_, c)| c.from.module == note && c.to.module == id)
            && patch.connections().any(|(_, c)| c.from.module == id && patch.flow(c.to.module) == Some(made))
    });
    assert!(carried, "the velocity still moves the cutoff");
}

#[test]
fn a_flow_carrying_the_voices_to_the_output_is_put_between_the_voice_sum_and_what_it_fed() {
    // An ensemble: the voice sum through a gain at half to the output, as a flow.
    let mut maker = calmsynth_editing::saw_patch();
    let sum = named(&maker, "voice sum");
    let output = maker.output();
    let into_output = maker.connections().find(|(_, c)| c.from.module == sum && c.to.module == output).unwrap().0;
    let gain = gestures::insert(
        &mut maker,
        Insert::Between(into_output),
        std::sync::Arc::new(calmsynth_engine::modules::Gain { amplitude: 0.5 }),
    )
    .unwrap();
    let flow = make_flow(&mut maker, &[gain]).unwrap();
    let path = scratch("ensemble.calmflow");
    save_flow(&mut maker, flow, &path).unwrap();

    let mut patch = calmsynth_editing::saw_patch();
    let before = played(&patch);
    let made = insert_flow(&mut patch, &path, None).unwrap().made[0];
    let sum = named(&patch, "voice sum");
    let output = patch.output();
    assert!(
        !patch.connections().any(|(_, c)| c.from.module == sum && c.to.module == output),
        "the voices no longer go past it"
    );
    assert!(patch.connections().any(|(_, c)| patch.flow(c.from.module) == Some(made) && c.to.module == output));
    let after = played(&patch);
    for (a, b) in after.iter().zip(&before) {
        assert!((a - 0.5 * b).abs() < 1e-6);
    }
}

#[test]
fn a_flow_in_place_of_a_module_takes_its_sound_in_and_gives_it_out() {
    let path = pedal("pedal in place.calmflow");
    let mut patch = calmsynth_editing::saw_patch();
    let sum = named(&patch, "voice sum");
    let gain = gestures::insert(
        &mut patch,
        Insert::Before(sum.port(0)),
        std::sync::Arc::new(calmsynth_engine::modules::Gain { amplitude: 0.5 }),
    )
    .unwrap();
    let halved = played(&patch);
    let flow = calmsynth_editing::flows::replace_with_flow(&mut patch, &path, gain).unwrap().made[0];
    assert!(patch.module(gain).is_none());
    assert_eq!(patch.flow(flow), None);
    // The pedal halves as the gain did.
    assert_same_bits(&played(&patch), &halved);
}

/// The synth's flow with a wavetable oscillator and a wavetable control choosing its table from
/// two: a saw and a square, made by formula.
fn with_tables() -> (Synth, ModuleId, ModuleId, ModuleId) {
    let (mut synth, flow, _) = synth_flow();
    let wt = synth.document.add_named(calmsynth_engine::kinds::entry("wavetable").unwrap().make(), "wt".into());
    synth.document.set_flow(wt, Some(flow)).unwrap();
    let control = synth.document.add(Control { kind: ControlType::Wavetable, ..Control::default() });
    synth.document.set_flow(control, Some(flow)).unwrap();
    let set = |document: &mut Document, name: &str, change: SettingChange| {
        let spec = document.spec(control).unwrap().with_setting(name, &change).unwrap();
        document.replace(control, spec).unwrap();
    };
    set(&mut synth.document, "type", SettingChange::Choice(5));
    set(&mut synth.document, "label", SettingChange::Text("wave".into()));
    set(&mut synth.document, "exposes", SettingChange::Text("wt".into()));
    set(&mut synth.document, "tables", SettingChange::Whole(2));
    let table = |harmonic: usize| {
        let mut table = calmsynth_wavetables::Table::silent(1);
        table.set_harmonic(0, harmonic, 1.0, 0.0);
        std::sync::Arc::new(table.to_wavetable())
    };
    set(&mut synth.document, "table 1", SettingChange::Table(table(1), "saw".into()));
    set(&mut synth.document, "table 2", SettingChange::Table(table(3), "square".into()));
    (synth, flow, control, wt)
}

fn table_name(document: &Document, module: ModuleId) -> String {
    document
        .settings(module)
        .into_iter()
        .find_map(|s| match s.value {
            SettingValue::Table { name } if s.name == "table" => Some(name),
            _ => None,
        })
        .unwrap()
}

#[test]
fn a_wavetable_control_puts_the_table_chosen_into_its_oscillator_and_custom_leaves_it() {
    let (mut synth, flow, control, wt) = with_tables();
    let face = calmsynth_editing::flows::face(&synth.document, flow, control).unwrap();
    assert_eq!(face.kind, calmsynth_protocol::FaceKind::Wavetable);
    assert_eq!(face.options, vec!["saw", "square", "custom"]);
    assert_eq!(face.exposes, Some(wt.number()));
    let choose = |document: &mut Document, chosen: u32| {
        calmsynth_editing::edit(
            document,
            calmsynth_protocol::Command::SetSetting {
                module: control.number(),
                setting: "chosen".into(),
                value: calmsynth_protocol::SettingChange::Choice { chosen },
            },
        )
        .unwrap();
    };
    choose(&mut synth.document, 1);
    assert_eq!(table_name(&synth.document, wt), "square");
    choose(&mut synth.document, 0);
    assert_eq!(table_name(&synth.document, wt), "saw");
    // Custom keeps what the oscillator has, the player's own.
    choose(&mut synth.document, 2);
    assert_eq!(table_name(&synth.document, wt), "saw");
}

#[test]
fn a_wavetable_control_keeps_its_tables_through_a_flow_file() {
    let (mut synth, flow, _, _) = with_tables();
    let path = scratch("tables.calmflow");
    save_flow(&mut synth.document, flow, &path).unwrap();
    let mut other = calmsynth_editing::saw_patch();
    let made = insert_flow(&mut other, &path, None).unwrap().made[0];
    let face = calmsynth_engine::flows::interface(&other, made).into_iter().find(|f| f.label == "wave").unwrap();
    let options = calmsynth_editing::flows::face(&other, made, face.control).unwrap().options;
    assert_eq!(options, vec!["saw", "square", "custom"]);
}

#[test]
fn a_control_s_condition_is_on_its_face() {
    let (mut synth, flow, control) = synth_flow();
    for (setting, text) in [("shown by", " shape "), ("shown on", "saw, square")] {
        let spec =
            synth.document.spec(control).unwrap().with_setting(setting, &SettingChange::Text(text.into())).unwrap();
        synth.document.replace(control, spec).unwrap();
    }
    let face = calmsynth_editing::flows::face(&synth.document, flow, control).unwrap();
    assert_eq!(
        (face.shown_by.as_str(), face.shown_on.clone()),
        ("shape", vec!["saw".to_string(), "square".to_string()])
    );
}

#[test]
fn a_control_its_maker_chose_for_fitting_says_so_on_its_face_with_its_range() {
    use calmsynth_protocol::{Confidence, FaceFit};
    let (mut synth, flow, control) = synth_flow();
    assert_eq!(calmsynth_editing::flows::face(&synth.document, flow, control).unwrap().fit, None);
    set(&mut synth.document, control, "fitted", SettingChange::Choice(3));
    assert_eq!(
        calmsynth_editing::flows::face(&synth.document, flow, control).unwrap().fit,
        Some(FaceFit { confidence: Confidence::High, lowest: 0.0, highest: 10.0 })
    );
    // An exposed input's range is the input's own; an exposed setting, or the whole module, has none.
    let (mut synth, flow, control) = exposing("Q");
    set(&mut synth.document, control, "fitted", SettingChange::Choice(1));
    let (lowest, highest) = synth.document.module(synth.filter).unwrap().inputs()[Filter::Q].automation_range();
    assert_eq!(
        calmsynth_editing::flows::face(&synth.document, flow, control).unwrap().fit,
        Some(FaceFit { confidence: Confidence::Low, lowest, highest })
    );
    set(&mut synth.document, control, "part", SettingChange::Text(String::new()));
    assert_eq!(calmsynth_editing::flows::face(&synth.document, flow, control).unwrap().fit, None);
}

/// A flow of a cutoff from 20 Hz to 20 kHz, a choice of three, and a drive in a category of its
/// own, for randomizing.
fn rollable() -> (Document, ModuleId, ModuleId, ModuleId, ModuleId) {
    let mut document = Document::new();
    let flow = document.add(calmsynth_engine::modules::Flow::default());
    let cutoff = document.add(Control::number("cutoff", 20.0, 20_000.0, "Hz"));
    let shape = document.add(Control::choice("shape", "sine, saw, square"));
    let drive = document.add(Control { category: "Drive".into(), ..Control::number("drive", 0.0, 10.0, "") });
    for control in [cutoff, shape, drive] {
        document.set_flow(control, Some(flow)).unwrap();
    }
    (document, flow, cutoff, shape, drive)
}

fn set(document: &mut Document, module: ModuleId, name: &str, change: SettingChange) {
    let spec = document.spec(module).unwrap().with_setting(name, &change).unwrap();
    document.replace(module, spec).unwrap();
}

use calmsynth_editing::flows::randomize;

#[test]
fn a_randomize_draws_hertz_in_equal_ratios_and_the_same_seed_draws_the_same() {
    let (document, flow, cutoff, _, _) = rollable();
    let mut below = 0;
    for seed in 0..2000 {
        let mut rolled = document.clone();
        randomize(&mut rolled, flow, &[], 1.0, seed).unwrap();
        let value = rolled.rest(cutoff.port(0)).unwrap();
        assert!((20.0..=20_000.0).contains(&value));
        // Half below the geometric middle, 632 Hz, where a draw in hertz would put a thousandth.
        below += usize::from(value < 632.0);
        let mut again = document.clone();
        randomize(&mut again, flow, &[], 1.0, seed).unwrap();
        assert_eq!(again.rest(cutoff.port(0)), Some(value));
    }
    assert!((900..1100).contains(&below), "{below}");
}

#[test]
fn a_normal_is_drawn_within_its_range_about_its_mean() {
    let (mut document, flow, _, _, drive) = rollable();
    set(&mut document, drive, "distribution", SettingChange::Choice(1));
    set(&mut document, drive, "mean", SettingChange::Number(0.8));
    set(&mut document, drive, "sigma", SettingChange::Number(0.1));
    let values: Vec<f32> = (0..2000)
        .map(|seed| {
            let mut rolled = document.clone();
            randomize(&mut rolled, flow, &[], 1.0, seed).unwrap();
            rolled.rest(drive.port(0)).unwrap()
        })
        .collect();
    assert!(values.iter().all(|v| (0.0..=10.0).contains(v)));
    let mean = values.iter().sum::<f32>() / values.len() as f32;
    // Truncated at 10, a tenth of the range above a mean of 8 at two sigmas: a little below 8.
    assert!((7.6..8.0).contains(&mean), "{mean}");
    // Not heaped at the top, as holding to the range would.
    assert!(values.iter().filter(|&&v| v >= 9.99).count() < 20);
}

#[test]
fn a_randomize_leaves_what_is_pinned_or_not_randomized_or_outside_its_category_and_moves_by_its_amount() {
    let (mut document, flow, cutoff, shape, drive) = rollable();
    set(&mut document, cutoff, "pinned", SettingChange::Switch(true));
    set(&mut document, shape, "randomized", SettingChange::Switch(false));
    let before = |document: &Document| {
        (document.rest(cutoff.port(0)), document.rest(shape.port(0)), document.rest(drive.port(0)))
    };
    let was = before(&document);
    let mut rolled = document.clone();
    randomize(&mut rolled, flow, &[], 1.0, 7).unwrap();
    assert_eq!(before(&rolled).0, was.0);
    assert_eq!(before(&rolled).1, was.1);
    assert_ne!(before(&rolled).2, was.2);
    // A category alone.
    set(&mut document, cutoff, "pinned", SettingChange::Switch(false));
    let mut drive_only = document.clone();
    randomize(&mut drive_only, flow, &["drive".into()], 1.0, 7).unwrap();
    assert_eq!(before(&drive_only).0, was.0);
    // An amount of 0 moves nothing; of a half, halfway in the unit's space.
    let mut none = document.clone();
    randomize(&mut none, flow, &[], 0.0, 7).unwrap();
    assert_eq!(before(&none), was);
    let mut full = document.clone();
    randomize(&mut full, flow, &[], 1.0, 9).unwrap();
    let mut half = document.clone();
    randomize(&mut half, flow, &[], 0.5, 9).unwrap();
    let (rest, drawn) = (f64::from(was.2.unwrap()), f64::from(before(&full).2.unwrap()));
    assert!((f64::from(before(&half).2.unwrap()) - (rest + 0.5 * (drawn - rest))).abs() < 1e-5);
    // Undone by setting the controls back.
    calmsynth_editing::flows::set_controls(&mut full, &[(drive, was.2.unwrap())]).unwrap();
    assert_eq!(full.rest(drive.port(0)), was.2);
}

#[test]
fn a_choice_is_drawn_by_its_weights() {
    let (mut document, flow, _, shape, _) = rollable();
    set(&mut document, shape, "weights", SettingChange::Text("0, 1, 3".into()));
    let mut counts = [0; 3];
    for seed in 0..4000 {
        let mut rolled = document.clone();
        randomize(&mut rolled, flow, &[], 1.0, seed).unwrap();
        counts[rolled.rest(shape.port(0)).unwrap() as usize - 1] += 1;
    }
    assert_eq!(counts[0], 0);
    assert!((850..1150).contains(&counts[1]) && (2850..3150).contains(&counts[2]), "{counts:?}");
}

#[test]
fn a_saved_file_does_not_say_whose_folder_a_flow_came_from() {
    use calmsynth_patchfile::{local_path, portable_path};
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap();
    let (synth, flow, _) = synth_flow();
    let mut document = synth.document;
    document.rename(flow, "Mini").unwrap();
    // The scratch folder is within the user's own on Windows; a path there is made by hand, so
    // that the test says the same anywhere.
    let within = format!("{home}/flows/mini.calmflow");
    assert_eq!(portable_path(&within), "~/flows/mini.calmflow");
    assert_eq!(portable_path(&within.to_uppercase()), "~/FLOWS/MINI.CALMFLOW");
    assert_eq!(portable_path(&format!("{home}er/mini.calmflow")), format!("{home}er/mini.calmflow"));
    assert_eq!(local_path("~/flows/mini.calmflow"), within);
    assert_eq!(local_path("mini~.calmflow"), "mini~.calmflow");

    // The flow file records no path at all, and a patch holding the flow records it from ~.
    let path = scratch("portable.calmflow");
    save_flow(&mut document, flow, &path).unwrap();
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(written.contains("\"file\": \"\""), "the flow file records a path");
    let mut other = calmsynth_editing::saw_patch();
    insert_flow(&mut other, &path, None).unwrap();
    let text = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&other, None));
    let kept = portable_path(&path).replace('\\', "\\\\");
    assert!(text.contains(&format!("\"file\": \"{kept}\"")), "the patch does not record {kept}");
    // Loaded again, the flow is updated from the file all the same.
    let mut loaded = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&text).unwrap()).unwrap();
    let made = named(&loaded, "Mini");
    calmsynth_editing::flows::update_flow(&mut loaded, made).unwrap();
}
