//! Module settings: what each module lists, and what it refuses.

use std::sync::Arc;

use calmsynth_engine::modules::{Envelope, EnvelopeMode, Macro, Oscillator, Retrigger, WavetableOscillator};
use calmsynth_engine::settings::{SettingChange, SettingValue};
use calmsynth_engine::{EditError, ModuleSpec};
use calmsynth_testing::test_table;

fn every_kind_with_settings() -> Vec<Arc<dyn ModuleSpec>> {
    vec![
        Arc::new(Oscillator::ratio(1.0)),
        Arc::new(Envelope {
            attack: 0.01,
            decay: 0.2,
            sustain: 0.5,
            release: 0.3,
            retrigger: Retrigger::FirstNote,
            mode: EnvelopeMode::Gated,
            hold: 0.0,
            retrigger_on_glide: false,
            curves: Default::default(),
        }),
        Arc::new(Macro::new(2)),
        Arc::new(WavetableOscillator::ratio(test_table(), 1.0).copies(3)),
    ]
}

/// The change that sets a setting to what it already is.
fn same(value: &SettingValue) -> Option<SettingChange> {
    Some(match value {
        SettingValue::Number { value, .. } => SettingChange::Number(*value),
        SettingValue::Whole { value, .. } => SettingChange::Whole(*value),
        SettingValue::Choice { chosen, .. } => SettingChange::Choice(*chosen),
        SettingValue::Switch(on) => SettingChange::Switch(*on),
        SettingValue::Key { value } => SettingChange::Whole(i64::from(*value)),
        SettingValue::Text { text } => SettingChange::Text(text.clone()),
        SettingValue::Table { .. } | SettingValue::Sample { .. } | SettingValue::Formula { .. } => return None,
    })
}

#[test]
fn every_setting_can_be_set_to_what_it_is() {
    for spec in every_kind_with_settings() {
        let settings = spec.settings();
        assert!(!settings.is_empty(), "{} lists nothing", spec.name());
        for setting in &settings {
            let Some(change) = same(&setting.value) else {
                continue;
            };
            let changed = spec.with_setting(setting.name, &change).unwrap();
            assert_eq!(
                changed.settings(),
                settings,
                "{} {}",
                spec.name(),
                setting.name
            );
        }
    }
}

#[test]
fn every_choice_can_be_made_and_goes_no_further() {
    for spec in every_kind_with_settings() {
        for setting in spec.settings() {
            match setting.value {
                SettingValue::Choice { options, .. } => {
                    for chosen in 0..options.len() {
                        let changed = spec
                            .with_setting(setting.name, &SettingChange::Choice(chosen))
                            .unwrap();
                        let now = changed
                            .settings()
                            .into_iter()
                            .find(|other| other.name == setting.name)
                            .unwrap();
                        assert!(
                            matches!(now.value, SettingValue::Choice { chosen: c, .. } if c == chosen),
                            "{} {} {chosen}",
                            spec.name(),
                            setting.name
                        );
                    }
                    let beyond =
                        spec.with_setting(setting.name, &SettingChange::Choice(options.len()));
                    assert_eq!(beyond.err(), Some(EditError::OutOfRange));
                }
                SettingValue::Whole { least, most, .. } => {
                    let below = spec.with_setting(setting.name, &SettingChange::Whole(least - 1));
                    let above = spec.with_setting(setting.name, &SettingChange::Whole(most + 1));
                    assert_eq!(below.err(), Some(EditError::OutOfRange));
                    assert_eq!(above.err(), Some(EditError::OutOfRange));
                }
                _ => {}
            }
        }
    }
}

#[test]
fn a_setting_refuses_the_wrong_kind_of_value_and_a_name_it_does_not_have() {
    let osc = Oscillator::ratio(1.0);
    assert_eq!(
        osc.with_setting("shape", &SettingChange::Number(2.0)).err(),
        Some(EditError::WrongKindOfValue)
    );
    assert_eq!(
        osc.with_setting("colour", &SettingChange::Switch(true))
            .err(),
        Some(EditError::NoSuchSetting)
    );
}

#[test]
fn a_new_table_is_taken_with_its_name() {
    let spec = WavetableOscillator::ratio(test_table(), 1.0);
    let changed = spec
        .with_setting(
            "table",
            &SettingChange::Table(test_table(), "Harmonic 11".into()),
        )
        .unwrap();
    assert_eq!(
        changed.settings()[0].value,
        SettingValue::Table {
            name: "Harmonic 11".into()
        }
    );
}
