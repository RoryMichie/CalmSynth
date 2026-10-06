//! A patch saved as a file and loaded again: the same file, and the same sound to the bit.

use std::sync::Arc;

use calmsynth_engine::{EngineConfig, ModuleSpec, Played};
use calmsynth_patchfile::{from_text, load_with, save, to_text};
use calmsynth_render::render;
use calmsynth_testing::{TestOnlyDelay, assert_same_bits, patches};
use proptest::prelude::*;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

/// The synthesizer's kinds of module, and the tests' own delay.
fn blank(kind: &str) -> Option<Arc<dyn ModuleSpec>> {
    match kind {
        "test-only delay" => Some(Arc::new(TestOnlyDelay { samples: 0 })),
        _ => calmsynth_patchfile::blank(kind),
    }
}

proptest! {
    #[test]
    fn any_patch_saved_and_loaded_is_the_same_file_and_the_same_sound(
        patch in patches::patch(),
        played in patches::playing(400),
    ) {
        // A loaded patch numbers its modules afresh, so a rest set names another module there.
        let played: Vec<_> = played
            .into_iter()
            .filter(|event| !matches!(event.played, Played::Rest { .. }))
            .collect();
        let saved = save(&patch, Some("Bass"));
        let loaded = load_with(&from_text(&to_text(&saved)).unwrap(), blank).unwrap();
        prop_assert_eq!(&save(&loaded, Some("Bass")), &saved);
        assert_same_bits(
            &render(&loaded, CONFIG, &[400], &played).both(),
            &render(&patch, CONFIG, &[400], &played).both(),
        );
    }
}

#[test]
fn a_multiband_compressor_saved_with_shared_times_and_ratios_gives_them_to_every_band() {
    // As saved on 4 October 2026, before each band had its own; with a modulation of the shared
    // attack, which is lost.
    let text = r#"{"calmsynth": 4, "name": null, "voices": 16,
        "modules": [
            {"kind": "output", "name": "output", "voicing": "global", "settings": {}, "rests": {}},
            {"kind": "multiband compressor", "name": "multiband1", "voicing": "follow",
             "settings": {"bands": 3, "sum": "Linkwitz-Riley"},
             "rests": {"attack": 0.1, "release": 1.0, "ratio": 20.0, "upward ratio": 4.0,
                       "band 2 threshold": -30.0, "band 3 from": 2500.0}}
        ],
        "connections": [
            {"from": ["multiband1", "audio"], "to": ["output", "audio"], "delayed": false, "combines": "adds"},
            {"from": ["multiband1", "audio"], "to": ["multiband1", "attack"], "delayed": true, "combines": "adds"}
        ]}"#;
    let loaded = calmsynth_patchfile::load(&from_text(text).unwrap()).unwrap();
    let (module, spec) = loaded.modules().find(|(_, spec)| spec.name() == "multiband compressor").unwrap();
    let rest = |name: &str| {
        let port = spec.inputs().iter().position(|input| input.name == name).unwrap();
        loaded.rest(module.port(port)).unwrap_or(spec.inputs()[port].rest)
    };
    for band in 1..=3 {
        assert_eq!(rest(&format!("band {band} attack")), 0.1);
        assert_eq!(rest(&format!("band {band} release")), 1.0);
        assert_eq!(rest(&format!("band {band} ratio")), 20.0);
        assert_eq!(rest(&format!("band {band} upward ratio")), 4.0);
    }
    assert_eq!(rest("band 2 threshold"), -30.0);
    assert_eq!(loaded.connections().count(), 1);
}

/// A new wavetable oscillator is spectral between frames; one saved before the choice existed
/// loads as crossfade, as it played.
#[test]
fn a_wavetable_oscillator_saved_without_an_interpolation_crossfades() {
    use calmsynth_engine::settings::SettingValue;
    let interpolation = |spec: &dyn ModuleSpec| {
        spec.settings()
            .into_iter()
            .find(|setting| setting.name == "interpolation")
            .map(|setting| match setting.value {
                SettingValue::Choice { chosen, options } => options[chosen],
                _ => unreachable!(),
            })
    };
    let made = calmsynth_patchfile::blank("wavetable oscillator").unwrap();
    assert_eq!(interpolation(&*made), Some("spectral"));
    let mut patch = calmsynth_engine::Document::new();
    let id = patch.add_named(made, "WT1".into());
    let mut saved = save(&patch, None);
    let module = saved.modules.iter_mut().find(|module| module.name == "WT1").unwrap();
    assert_eq!(module.settings.get("interpolation").and_then(|v| v.as_str()), Some("spectral"));
    // Saved as it is, it loads as it is.
    let loaded = load_with(&saved, &blank).unwrap();
    let (again, _) = loaded.modules().find(|(other, _)| loaded.name(*other) == patch.name(id)).unwrap();
    assert_eq!(interpolation(loaded.module(again).unwrap()), Some("spectral"));
    // Saved before the choice, it crossfades.
    let module = saved.modules.iter_mut().find(|module| module.name == "WT1").unwrap();
    module.settings.remove("interpolation");
    let loaded = load_with(&saved, &blank).unwrap();
    let (old, _) = loaded.modules().find(|(other, _)| loaded.name(*other) == patch.name(id)).unwrap();
    assert_eq!(interpolation(loaded.module(old).unwrap()), Some("crossfade"));
}
