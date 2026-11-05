//! Airwindows' effects as Surge XT carries them (engine/src/modules/airwindows/): every one,
//! after a saw played as notes come and go, is the same whatever the host's blocks with each of
//! its inputs moved as it plays and in every option of each choice, heard, and finite; and each
//! is named in its branch of the airwindows category, in the order of Surge's menu.

use std::sync::Arc;

use calmsynth_dsp::airwindows::{EFFECTS, GROUPS, Unit};
use calmsynth_engine::kinds::kinds;
use calmsynth_engine::modules::Oscillator;
use calmsynth_engine::modules::airwindows::Airwindows;
use calmsynth_engine::settings::{SettingChange, SettingValue};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, ModuleSpec, Played};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);
const LENGTH: usize = 24_000;

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

fn released(at: usize, key: u8) -> Event {
    Event { at, played: Played::Released { key } }
}

fn moved(at: usize, module: ModuleId, input: usize, value: f32) -> Event {
    Event { at, played: Played::Rest { input: module.port(input), value } }
}

/// A saw into `effect`, into the output; the effect's id.
fn after_a_saw(effect: Arc<dyn ModuleSpec>) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let source = patch.add(Oscillator::ratio(1.0));
    let id = patch.add_named(effect, "effect".into());
    let output = patch.output();
    patch.connect(source.port(0), id.port(Airwindows::AUDIO)).unwrap();
    patch.connect(id.port(0), output.port(0)).unwrap();
    (patch, id)
}

/// Each input but the sound moved in turn, to a quarter and then three quarters of its range,
/// while notes are pressed and let go.
fn played(effect: &dyn ModuleSpec, module: ModuleId) -> Vec<Event> {
    let mut played = vec![pressed(0, 48), pressed(9_000, 55), released(15_000, 48), released(19_000, 55)];
    let inputs = effect.own_inputs();
    let span = 20_000 / (inputs.len() - 1).max(1);
    for (port, input) in inputs.iter().enumerate().skip(1) {
        let (lowest, highest) = input.automation_range();
        let at = 1_001 + (port - 1) * span;
        played.push(moved(at, module, port, lowest + 0.25 * (highest - lowest)));
        played.push(moved(at + span / 2 + 7, module, port, lowest + 0.75 * (highest - lowest)));
    }
    played.sort_by_key(|event| event.at);
    played
}

fn rms(samples: &[f32]) -> f64 {
    (samples.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
}

/// Every Airwindows effect, with each option of each of its choices, is the same whatever the
/// host's blocks with its inputs moved as it plays and finite, and heard as it is made.
#[test]
fn every_airwindows_effect_is_the_same_whatever_the_blocks() {
    for info in EFFECTS {
        let effect: Arc<dyn ModuleSpec> = Arc::new(Airwindows::by_key(info.key).unwrap());
        let mut variants = vec![effect.clone()];
        for setting in effect.settings() {
            if let SettingValue::Choice { options, .. } = setting.value {
                for option in 0..options.len() {
                    variants.push(effect.with_setting(setting.name, &SettingChange::Choice(option)).unwrap());
                }
            }
        }
        for (n, variant) in variants.into_iter().enumerate() {
            let (patch, module) = after_a_saw(variant.clone());
            let played = played(&*variant, module);
            let whole = render(&patch, CONFIG, &[LENGTH], &played);
            let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 500, LENGTH - 597], &played);
            assert_eq!(whole.left, cut.left, "{variant:?}");
            assert_eq!(whole.right, cut.right, "{variant:?}");
            assert!(whole.left.iter().chain(&whole.right).all(|x| x.is_finite()), "{variant:?}");
            // Heard as it is made; an option may rightly be silent on a saw (De-Bess's "esses
            // only" hears no esses).
            let heard = rms(&whole.left).max(rms(&whole.right));
            assert!(n > 0 || heard > 1e-4, "{variant:?}: {heard}");
        }
    }
}

/// Each effect is a kind in its branch of the airwindows category, Surge's group, and the kinds
/// are in Surge's order: by group, and within one by Surge's display order.
#[test]
fn each_effect_is_a_kind_in_its_branch_in_surges_order() {
    let listed: Vec<_> = kinds().iter().filter(|kind| kind.top() == "airwindows ports").collect();
    assert_eq!(listed.len(), EFFECTS.len());
    let mut last = (0, 0);
    for kind in listed {
        let place = calmsynth_engine::modules::airwindows::shortnames().iter().position(|&s| s == kind.key);
        let info = &EFFECTS[place.expect("an effect")];
        let group = info.category.strip_prefix("airwindows/").unwrap();
        assert_eq!((kind.title, kind.category()), (info.title, &*format!("airwindows ports/{group}")));
        let place = (GROUPS.iter().position(|&g| g == info.category).unwrap(), info.order);
        assert!(place > last, "{} out of order", kind.key);
        last = place;
        let made = (kind.make)();
        assert_eq!(made.name(), kind.key);
        let choices = info.parameters.iter().filter(|p| matches!(p.unit, Unit::Choice(_))).count();
        assert_eq!(made.settings().len(), choices, "{}", kind.key);
        assert_eq!(made.own_inputs().len(), 1 + info.parameters.len() - choices, "{}", kind.key);
    }
}
