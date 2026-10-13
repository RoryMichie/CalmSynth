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

/// A new wavetable oscillator crossfades between frames and draws its random phases by time;
/// one saved before either choice existed loads as it played, crossfading and by note. (A new
/// one was spectral between frames for a while; saved so, it loads so.)
#[test]
fn a_wavetable_oscillator_saved_without_an_interpolation_or_seed_plays_as_it_did() {
    use calmsynth_engine::settings::SettingValue;
    let choice = |spec: &dyn ModuleSpec, name: &str| {
        spec.settings()
            .into_iter()
            .find(|setting| setting.name == name)
            .map(|setting| match setting.value {
                SettingValue::Choice { chosen, options } => options[chosen],
                _ => unreachable!(),
            })
    };
    let made = calmsynth_patchfile::blank("wavetable oscillator").unwrap();
    assert_eq!(choice(&*made, "interpolation"), Some("crossfade"));
    assert_eq!(choice(&*made, "random seed"), Some("by time"));
    let mut patch = calmsynth_engine::Document::new();
    let id = patch.add_named(made, "WT1".into());
    let mut saved = save(&patch, None);
    let module = saved.modules.iter_mut().find(|module| module.name == "WT1").unwrap();
    assert_eq!(module.settings.get("random seed").and_then(|v| v.as_str()), Some("by time"));
    // Saved spectral, it loads spectral.
    module.settings.insert("interpolation".into(), "spectral".into());
    let loaded = load_with(&saved, &blank).unwrap();
    let (again, _) = loaded.modules().find(|(other, _)| loaded.name(*other) == patch.name(id)).unwrap();
    assert_eq!(choice(loaded.module(again).unwrap(), "interpolation"), Some("spectral"));
    assert_eq!(choice(loaded.module(again).unwrap(), "random seed"), Some("by time"));
    // Saved before the choices, it crossfades and draws by note.
    let module = saved.modules.iter_mut().find(|module| module.name == "WT1").unwrap();
    module.settings.remove("interpolation");
    module.settings.remove("random seed");
    let loaded = load_with(&saved, &blank).unwrap();
    let (old, _) = loaded.modules().find(|(other, _)| loaded.name(*other) == patch.name(id)).unwrap();
    assert_eq!(choice(loaded.module(old).unwrap(), "interpolation"), Some("crossfade"));
    assert_eq!(choice(loaded.module(old).unwrap(), "random seed"), Some("by note"));
}

/// A new wavetable oscillator rebuilds its wave every 3 ms; one saved at 7 keeps 7, and one
/// saved before the setting existed loads at 7, as it played.
#[test]
fn a_wavetable_oscillator_saved_without_a_rebuild_time_rebuilds_every_7_ms() {
    use calmsynth_engine::settings::SettingValue;
    let rebuild = |spec: &dyn ModuleSpec| {
        spec.settings()
            .into_iter()
            .find(|setting| setting.name == "rebuild time")
            .map(|setting| match setting.value {
                SettingValue::Number { value, .. } => value,
                _ => unreachable!(),
            })
    };
    let made = calmsynth_patchfile::blank("wavetable oscillator").unwrap();
    assert_eq!(rebuild(&*made), Some(3.0));
    let mut patch = calmsynth_engine::Document::new();
    let id = patch.add_named(made, "WT1".into());
    let mut saved = save(&patch, None);
    let module = saved.modules.iter_mut().find(|module| module.name == "WT1").unwrap();
    assert_eq!(module.settings.get("rebuild time").and_then(|v| v.as_f64()), Some(3.0));
    module.settings.insert("rebuild time".into(), 7.0.into());
    let loaded = load_with(&saved, &blank).unwrap();
    let (kept, _) = loaded.modules().find(|(other, _)| loaded.name(*other) == patch.name(id)).unwrap();
    assert_eq!(rebuild(loaded.module(kept).unwrap()), Some(7.0));
    let module = saved.modules.iter_mut().find(|module| module.name == "WT1").unwrap();
    module.settings.remove("rebuild time");
    let loaded = load_with(&saved, &blank).unwrap();
    let (old, _) = loaded.modules().find(|(other, _)| loaded.name(*other) == patch.name(id)).unwrap();
    assert_eq!(rebuild(loaded.module(old).unwrap()), Some(7.0));
}

/// A glide saved before it could bend or glide always loads straight and not always, and a file
/// with neither changed says neither; one bent and always keeps both.
#[test]
fn a_glide_saved_without_a_curve_or_always_loads_straight() {
    use calmsynth_engine::polyphony::{Glide, STRAIGHT};
    let text = r#"{"calmsynth": 4, "name": null, "voices": 1, "mono": "glide",
        "glide": {"by": "time", "time": 0.2, "rate": 24.0},
        "modules": [{"kind": "output", "name": "output", "voicing": "global", "settings": {}, "rests": {}}],
        "connections": []}"#;
    let loaded = calmsynth_patchfile::load(&from_text(text).unwrap()).unwrap();
    assert_eq!((loaded.glide().time, loaded.glide().halfway, loaded.glide().always), (0.2, STRAIGHT, false));
    let written = to_text(&save(&loaded, None));
    assert!(!written.contains("halfway") && !written.contains("always"), "{written}");
    let mut bent = loaded.clone();
    bent.set_glide(Glide { halfway: 0.25, always: true, ..loaded.glide() }).unwrap();
    let again = calmsynth_patchfile::load(&from_text(&to_text(&save(&bent, None))).unwrap()).unwrap();
    assert_eq!(again.glide(), bent.glide());
    // A halfway outside 0 to 1 is refused.
    assert!(bent.set_glide(Glide { halfway: 1.5, ..loaded.glide() }).is_err());
}
