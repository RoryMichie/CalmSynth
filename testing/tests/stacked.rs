//! Autostack (engine/src/stacked.rs): a module stacked plays, bit for bit, as so many of it in a
//! row made by hand, modulations and all, in any blocks and as the reference plays it; a rest set
//! while playing reaches every instance; the row is as late as its instances together; its
//! minimixer is around the whole row; it runs in a feedback loop; which modules offer it; and it
//! is saved with the patch.

use std::sync::Arc;

use calmsynth_engine::gestures;
use calmsynth_engine::minimixer::Role;
use calmsynth_engine::modules::{
    Envelope, EnvelopeCurves, EnvelopeMode, Filter, FilterTable, Gain, Oscillator, Retrigger, Shape, SummedVoices,
};
use calmsynth_engine::settings::{SettingChange, SettingValue};
use calmsynth_engine::{
    AUTOSTACK, Document, EditError, EngineConfig, Event, MOST_STACKED, ModuleId, ModuleSpec, Played, stack_ports,
};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;
use calmsynth_testing::reference::render_one_sample_at_a_time;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

fn notes() -> Vec<Event> {
    vec![pressed(0, 48), pressed(700, 55)]
}

/// A saw into a low pass per voice, into the voice sum; an envelope on the cutoff.
fn filtered() -> (Document, ModuleId) {
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let filter = patch.add(Filter::low_pass(900.0));
    let sum = patch.add(SummedVoices { amplitude: 0.3 });
    let envelope = patch.add(Envelope {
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
    let output = patch.output();
    patch.connect(saw.port(0), filter.port(Filter::AUDIO)).unwrap();
    patch.connect(filter.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    patch.modulate(envelope.port(0), filter.port(Filter::CUTOFF), 0.0, 3000.0).unwrap();
    (patch, filter)
}

/// The same in any blocks and as the reference plays it; what it plays.
fn plays(patch: &Document, played: &[Event]) -> Vec<f32> {
    let whole = render(patch, CONFIG, &[1500], played).both();
    let cut = render(patch, CONFIG, &[1, 31, 64, 7, 97, 300, 1000], played).both();
    assert_same_bits(&cut, &whole);
    let [left, right] = render_one_sample_at_a_time(patch, CONFIG, 1500, played);
    assert_same_bits(&[left, right].concat(), &whole);
    assert!(whole.iter().all(|sample| sample.is_finite()) && whole.iter().any(|&sample| sample != 0.0));
    whole
}

#[test]
fn a_stacked_module_plays_as_so_many_in_a_row() {
    let (mut stacked, filter) = filtered();
    let once = plays(&stacked, &notes());
    stacked.set_stacked(filter, 3).unwrap();
    assert_eq!(stacked.stacked(filter), 3);
    let (mut by_hand, filter) = filtered();
    gestures::duplicate(&mut by_hand, filter).unwrap();
    gestures::duplicate(&mut by_hand, filter).unwrap();
    let heard = plays(&stacked, &notes());
    assert_same_bits(&heard, &plays(&by_hand, &notes()));
    assert_ne!(heard, once);
    // Back at one it is the module alone.
    stacked.set_stacked(filter, 1).unwrap();
    assert_same_bits(&plays(&stacked, &notes()), &once);
}

#[test]
fn a_rest_set_while_playing_reaches_every_instance() {
    let (mut stacked, filter) = filtered();
    stacked.set_stacked(filter, 2).unwrap();
    let (mut by_hand, original) = filtered();
    let copy = gestures::duplicate(&mut by_hand, original).unwrap();
    let rest = |module: ModuleId| Event {
        at: 400,
        played: Played::Rest { input: module.port(Filter::Q), value: 6.0 },
    };
    let mut played = notes();
    played.insert(1, rest(filter));
    let mut played_by_hand = notes();
    played_by_hand.insert(1, rest(original));
    played_by_hand.insert(2, rest(copy));
    let heard = plays(&stacked, &played);
    assert_same_bits(&heard, &plays(&by_hand, &played_by_hand));
    assert_ne!(heard, plays(&stacked, &notes()));
}

fn linear_filter_table() -> Arc<dyn ModuleSpec> {
    FilterTable::default().with_setting("phase mode", &SettingChange::Choice(1)).unwrap()
}

/// A saw into a late module and on to the output, and the saw straight to the output beside it.
fn late() -> (Document, ModuleId) {
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::hertz(220.0));
    let table = patch.add_named(linear_filter_table(), "table1".into());
    let output = patch.output();
    patch.connect(saw.port(0), table.port(0)).unwrap();
    patch.connect(table.port(0), output.port(0)).unwrap();
    patch.connect(saw.port(0), output.port(0)).unwrap();
    (patch, table)
}

#[test]
fn a_row_is_as_late_as_its_instances_together() {
    let (mut stacked, table) = late();
    let one = render(&stacked, CONFIG, &[3000], &[]).latency;
    assert!(one > 0);
    stacked.set_stacked(table, 3).unwrap();
    let rendered = render(&stacked, CONFIG, &[3000, 1, 999], &[]);
    assert_eq!(rendered.latency, 3 * one);
    // And what goes beside it is padded to arrive with it, as beside three by hand.
    let (mut by_hand, table) = late();
    gestures::duplicate(&mut by_hand, table).unwrap();
    gestures::duplicate(&mut by_hand, table).unwrap();
    assert_same_bits(&rendered.both(), &render(&by_hand, CONFIG, &[4000], &[]).both());
    let [left, right] = render_one_sample_at_a_time(&stacked, CONFIG, 4000, &[]);
    assert_same_bits(&[left, right].concat(), &rendered.both());
}

#[test]
fn the_minimixer_is_around_the_whole_row() {
    // The dry mixed in is the sound before the first instance: a row of three with half its dry
    // is the three by hand plus half the saw.
    let port = |patch: &Document, module: ModuleId, role: Role| {
        patch.module(module).unwrap().minimixer().unwrap().port(role).unwrap()
    };
    let mut stacked = Document::new();
    let saw = stacked.add(Oscillator::hertz(220.0));
    let filter = stacked.add(Filter::low_pass(900.0));
    let output = stacked.output();
    stacked.connect(saw.port(0), filter.port(Filter::AUDIO)).unwrap();
    stacked.connect(filter.port(0), output.port(0)).unwrap();
    let mut by_hand = stacked.clone();
    stacked.set_stacked(filter, 3).unwrap();
    let dry = port(&stacked, filter, Role::DryAmplitude);
    stacked.set_rest(filter.port(dry), 0.5).unwrap();
    let heard = plays(&stacked, &[]);

    gestures::duplicate(&mut by_hand, filter).unwrap();
    gestures::duplicate(&mut by_hand, filter).unwrap();
    let wet = render(&by_hand, CONFIG, &[1500], &[]).both();
    let mut alone = Document::new();
    let saw = alone.add(Oscillator::hertz(220.0));
    let output = alone.output();
    alone.connect(saw.port(0), output.port(0)).unwrap();
    let dry = render(&alone, CONFIG, &[1500], &[]).both();
    for (k, &sample) in heard.iter().enumerate() {
        assert!((sample - (wet[k] + 0.5 * dry[k])).abs() < 1e-5, "sample {k}");
    }
}

#[test]
fn a_row_runs_in_a_feedback_loop() {
    // A saw into a gain stacked three times, which feeds itself, a sample late, through a filter.
    let build = |stack: bool| {
        let mut patch = Document::new();
        let saw = patch.add(Oscillator::hertz(220.0));
        let gain = patch.add(Gain { amplitude: 0.7 });
        let filter = patch.add(Filter::low_pass(2000.0));
        let output = patch.output();
        patch.connect(saw.port(0), gain.port(Gain::AUDIO)).unwrap();
        patch.connect(gain.port(0), filter.port(Filter::AUDIO)).unwrap();
        assert!(patch.connect(filter.port(0), gain.port(Gain::AUDIO)).unwrap().delayed);
        patch.connect(gain.port(0), output.port(0)).unwrap();
        if stack {
            patch.set_stacked(gain, 3).unwrap();
        }
        (patch, gain)
    };
    let (stacked, _) = build(true);
    let heard = plays(&stacked, &[]);
    // As one gain of 0.7 cubed, within rounding.
    let (mut one, gain) = build(false);
    one.set_rest(gain.port(Gain::AMPLITUDE), 0.7 * 0.7 * 0.7).unwrap();
    let cubed = plays(&one, &[]);
    for (k, &sample) in heard.iter().enumerate() {
        assert!((sample - cubed[k]).abs() < 1e-4, "sample {k}: {sample} and {}", cubed[k]);
    }
}

#[test]
fn autostack_is_offered_where_a_module_works_on_sound() {
    let stack_of = |patch: &Document, id: ModuleId| {
        patch.settings(id).into_iter().find(|setting| setting.name == AUTOSTACK).map(|setting| setting.value)
    };
    let (mut patch, filter) = filtered();
    assert_eq!(stack_of(&patch, filter), Some(SettingValue::Whole { value: 1, least: 1, most: MOST_STACKED as i64 }));
    patch.set_stacked(filter, 8).unwrap();
    assert_eq!(stack_of(&patch, filter), Some(SettingValue::Whole { value: 8, least: 1, most: MOST_STACKED as i64 }));
    assert_eq!(patch.set_stacked(filter, 0), Err(EditError::OutOfRange));
    assert_eq!(patch.set_stacked(filter, MOST_STACKED + 1), Err(EditError::OutOfRange));
    assert_eq!(patch.stacked(filter), 8);
    // Not an oscillator, an envelope, the voice sum, or the output.
    for (id, spec) in patch.modules() {
        if id != filter {
            assert_eq!(stack_of(&patch, id), None, "{}", spec.name());
            assert_eq!(patch.stacked(id), 1);
        }
    }
    let saw = patch.modules().find(|(_, spec)| spec.is_oscillator()).unwrap().0;
    assert_eq!(patch.set_stacked(saw, 2), Err(EditError::NoSuchSetting));
    // Every kind that offers it has sound in and sound out, and none that makes sound does.
    for kind in calmsynth_engine::kinds::kinds() {
        let spec = (kind.make)();
        if let Some((input, output)) = stack_ports(&*spec) {
            assert!(spec.own_inputs()[input].audio && spec.outputs()[output].audio, "{}", kind.key);
            let maker = matches!(kind.function(), "oscillators" | "kits" | "notes" | "flows");
            assert!(!maker || kind.key == "sample and hold", "{}", kind.key);
        }
    }
}

#[test]
fn autostack_is_saved_with_the_patch_and_copied_with_the_module() {
    let (mut patch, filter) = filtered();
    patch.set_stacked(filter, 5).unwrap();
    let saved = calmsynth_patchfile::save(&patch, None);
    let loaded = calmsynth_patchfile::load(&saved).unwrap();
    let (id, _) = loaded.modules().find(|(id, _)| loaded.name(*id) == patch.name(filter)).unwrap();
    assert_eq!(loaded.stacked(id), 5);
    assert_same_bits(&plays(&loaded, &notes()), &plays(&patch, &notes()));
    let copy = gestures::duplicate(&mut patch, filter).unwrap();
    assert_eq!(patch.stacked(copy), 5);
    // At one it is not written, so a patch from before autostack reads as it did.
    let (patch, _) = filtered();
    let text = serde_json::to_string(&calmsynth_patchfile::save(&patch, None)).unwrap();
    assert!(!text.contains("autostack"));
}
