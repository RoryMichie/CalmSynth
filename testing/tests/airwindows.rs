//! Airwindows' effects as Surge XT carries them (engine/src/modules/airwindows/): every one,
//! after a saw played as notes come and go, is the same whatever the host's blocks with each of
//! its inputs moved as it plays and in every option of each choice, heard, and finite; and each
//! is named in its branch of the airwindows ports category, in the order of Surge's menu. And the
//! library's, every Airwindows effect (engine/src/modules/airwindows/library.rs): each a kind in
//! its branch, described by Chris Johnson's post, the same whatever the blocks, and finite; its
//! parameters in what the plugin shows, each knob shown and set again the knob it was.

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

/// Each effect is a kind tagged by Surge's group, ported, and the kinds are in Surge's order: by
/// group, and within one by Surge's display order.
#[test]
fn each_effect_is_a_kind_tagged_by_its_group_in_surges_order() {
    let listed: Vec<_> = kinds().iter().filter(|kind| kind.origin() == "Airwindows" && kind.is_port()).collect();
    assert_eq!(listed.len(), EFFECTS.len());
    let mut last = (0, 0);
    for kind in listed {
        let place = calmsynth_engine::modules::airwindows::shortnames().iter().position(|&s| s == kind.key);
        let info = &EFFECTS[place.expect("an effect")];
        let group = info.category.strip_prefix("airwindows/").unwrap();
        assert_eq!((kind.title, kind.tags), (info.title, calmsynth_engine::kinds::airwindows_tags(group, true)));
        assert!(kind.tags.ends_with(&["Airwindows", "port"]), "{}", kind.key);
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

/// Every effect of the library (engine/src/modules/airwindows/library.rs) is a kind tagged by
/// Airwindows Consolidated's category, its description Chris's
/// post about it where airwin2rack has one, and each port's description ends in the post of the
/// effect it was ported from.
#[test]
fn every_library_effect_is_a_kind_tagged_by_its_category_described_by_chris_s_post() {
    use calmsynth_engine::modules::airwindows::library::Library;
    let effects = calmsynth_airwin::effects();
    let listed: Vec<_> = kinds().iter().filter(|kind| kind.origin() == "Airwindows" && !kind.is_port()).collect();
    assert_eq!(listed.len(), effects.len());
    for kind in &listed {
        let made = (kind.make)();
        let effect = effects.iter().find(|e| e.name == kind.title).expect("an effect");
        assert_eq!(made.name(), kind.key);
        assert_eq!(kind.tags, calmsynth_engine::kinds::airwindows_tags(&effect.category.to_lowercase(), false));
        assert_eq!(made.own_inputs().len(), 1 + effect.parameters.len(), "{}", kind.key);
        let text = calmsynth_engine::kinds::description_of(kind.key);
        match effect.doc {
            Some(doc) => {
                let end: String = text.chars().rev().take(40).collect::<Vec<_>>().into_iter().rev().collect();
                assert!(doc.replace("\r\n", "\n").contains(&end), "{}", kind.key);
            }
            None => assert_eq!(text, effect.what),
        }
        assert!(!made.short_name().ends_with(|c: char| c.is_ascii_digit()), "{}", kind.key);
        let _ = Library::AUDIO;
    }
    let density = calmsynth_engine::kinds::by_name("Density (Airwindows)").unwrap();
    // By the shortnames they had before tags (9 November 2026), the library's and a port's.
    assert!(std::ptr::eq(calmsynth_engine::kinds::by_key("airwindows/distortion/density").unwrap(), density));
    let port = calmsynth_engine::kinds::by_key("airwindows ports/saturation/density").unwrap();
    assert_eq!(port.key, "Density (Airwindows port)");
    assert!(calmsynth_engine::kinds::description_of(density.key).starts_with("Density is a Swiss Army Knife"));
    for kind in kinds().iter().filter(|kind| kind.is_port()) {
        let text = calmsynth_engine::kinds::description_of(kind.key);
        assert!(text.contains("Chris Johnson's post about it:"), "{}", kind.key);
    }
}

/// Every effect of the library is the same whatever the host's blocks with its inputs moved as
/// it plays, and finite; and nearly all are heard after a saw (a meter or a tool may rightly be
/// silent on one).
#[test]
fn every_library_effect_is_the_same_whatever_the_blocks() {
    const SHORT: usize = 6_000;
    let mut silent = Vec::new();
    let listed: Vec<_> = kinds().iter().filter(|kind| kind.origin() == "Airwindows" && !kind.is_port()).collect();
    for kind in &listed {
        let effect = (kind.make)();
        let (patch, module) = after_a_saw(effect.clone());
        // The same moves as the ports', in a quarter of the time.
        let played: Vec<Event> = played(&*effect, module)
            .into_iter()
            .map(|mut e| {
                e.at = e.at * SHORT / 24_000;
                e
            })
            .collect();
        let whole = render(&patch, CONFIG, &[SHORT], &played);
        let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 500, SHORT - 597], &played);
        assert_eq!(whole.left, cut.left, "{}", kind.key);
        assert_eq!(whole.right, cut.right, "{}", kind.key);
        assert!(whole.left.iter().chain(&whole.right).all(|x| x.is_finite()), "{}", kind.key);
        if rms(&whole.left).max(rms(&whole.right)) < 1e-4 {
            silent.push(kind.key);
        }
    }
    assert!(silent.len() * 20 < listed.len(), "silent: {silent:?}");
}

/// Each library parameter is heard in what the plugin shows for it (Rory, 10 November 2026):
/// Distortion's input and output in dB from -12 to 12, its mode a choice of Chris's five, and its
/// dry/wet the knob itself.
#[test]
fn a_library_effect_s_parameters_are_in_what_the_plugin_shows() {
    use calmsynth_engine::modules::airwindows::library::{Scale, scale};
    let (input, knob) = scale("Distortion (Airwindows)", "input").unwrap();
    assert!(matches!(input, Scale::Linear { unit: "dB", .. }), "{input:?}");
    assert_eq!((input.shown(0.0), input.shown(knob), input.shown(1.0)), (-12.0, 0.0, 12.0));
    let (mode, _) = scale("Distortion (Airwindows)", "mode").unwrap();
    let Scale::Choice { options, .. } = mode else { panic!("{mode:?}") };
    assert_eq!(*options, ["Density", "Drive", "Spiral", "Mojo", "Dyno"]);
    // Chris's switch is floor(knob * 4.999): Drive from 0.2001 to 0.4001.
    assert_eq!(mode.shown(0.3), 1.0);
    assert!((0.2001..0.4001).contains(&mode.knob(1.0)));
    assert_eq!(*scale("Distortion (Airwindows)", "dry/wet").unwrap().0, Scale::Plain);
    let made = kinds().iter().find(|kind| kind.key == "Distortion (Airwindows)").unwrap();
    let inputs = (made.make)().inputs();
    let mode = inputs.iter().find(|i| i.name == "mode").unwrap();
    assert_eq!(mode.options, ["Density", "Drive", "Spiral", "Mojo", "Dyno"]);
    assert_eq!(inputs.iter().find(|i| i.name == "output").unwrap().unit, "dB");
}

/// Every library parameter's knob, at each of its 201 places read, shown in its units and set
/// from them again, is the knob it was, or in the same step or option: so a patch from before its
/// units, its rests turned into them, sets every effect as it did (patchfile/src/migrate.rs, the
/// step to format 11); and the host's lane for it is that knob.
#[test]
fn every_library_parameter_shown_and_set_again_is_where_its_knob_was() {
    use calmsynth_engine::modules::airwindows::library::{Scale, scale};
    let mut counts = [0usize; 5];
    for kind in kinds().iter().filter(|kind| kind.origin() == "Airwindows" && !kind.is_port()) {
        let effect = (kind.make)();
        for input in effect.inputs().iter().skip(1).filter(|input| !input.name.starts_with("minimixer")) {
            let (scale, _) = scale(kind.key, input.name).unwrap();
            counts[match scale {
                Scale::Plain => 0,
                Scale::Linear { .. } => 1,
                Scale::Curve { .. } => 2,
                Scale::Steps { .. } => 3,
                Scale::Choice { .. } => 4,
            }] += 1;
            for k in 0..=200 {
                let knob = k as f32 / 200.0;
                let again = scale.knob(scale.shown(knob));
                let same = match scale {
                    Scale::Steps { .. } | Scale::Choice { .. } => scale.shown(again) == scale.shown(knob),
                    // A curve shown in whole numbers stands still along each; set from one, the
                    // knob is in its middle, which the plugin shows alike.
                    Scale::Curve { .. } => (again - knob).abs() < 1e-4 || scale.shown(again) == scale.shown(knob),
                    _ => (again - knob).abs() < 1e-4,
                };
                assert!(same, "{} {}: knob {knob} shown {} set {again}", kind.key, input.name, scale.shown(knob));
                // The host's lane is the knob: a lane drawn before the units means what it did.
                if let Some(lane) = input.lane {
                    let near = |a: f32, b: f32| (a - b).abs() <= 1e-5 * (1.0 + b.abs());
                    let shown = scale.shown(knob);
                    assert!(near(lane.units(knob), shown), "{} {}: {knob}", kind.key, input.name);
                    assert!(near(scale.shown(lane.along(shown)), shown), "{} {}: {knob}", kind.key, input.name);
                } else {
                    assert_eq!(*scale, Scale::Plain);
                }
            }
            let (lowest, highest) = input.automation_range();
            assert!(lowest <= input.rest && input.rest <= highest, "{} {}", kind.key, input.name);
        }
    }
    // Most show their knob; many a unit; some words, steps, or curves.
    assert!(counts.iter().all(|&count| count > 0), "{counts:?}");
}
