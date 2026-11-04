//! The import's structure on the seven presets in tests/data: what each scene becomes, the mixer,
//! the filter block's settings, the envelopes, the routings as modulations of the depths Surge
//! adds, and that the batch is the steps' lines. That the steps build the patch their batch makes
//! is held by the command line's `a_surge_import_built_from_its_steps_is_the_patch_its_batch_makes`.

use calmsynth_steps::Step;
use calmsynth_surge::import::{Import, Places, import};
use calmsynth_surge::patch::Patch;

fn made(name: &str) -> (Patch, Import) {
    let path = format!("{}/tests/data/{name}.fxp", env!("CARGO_MANIFEST_DIR"));
    let patch = Patch::read(&std::fs::read(&path).unwrap(), true).unwrap();
    let scratch = std::env::temp_dir().join(format!("calmsynth-surge-import-test-{}-{name}", std::process::id()));
    let made = import(&patch, &Places::usual(scratch.clone()));
    let _ = std::fs::remove_dir_all(&scratch);
    (patch, made)
}

fn inserted(made: &Import, name: &str) -> Option<(String, Option<String>)> {
    made.steps.iter().find_map(|s| match s {
        Step::Insert { kind, name: n } if n == name => Some((kind.clone(), None)),
        Step::InsertInto { kind, name: n, flow } if n == name => Some((kind.clone(), Some(flow.clone()))),
        _ => None,
    })
}

fn rest(made: &Import, module: &str, input: &str) -> Option<f64> {
    made.steps.iter().rev().find_map(|s| match s {
        Step::Set { module: m, input: i, value } if m == module && i == input => Some(*value),
        _ => None,
    })
}

fn setting(made: &Import, module: &str, setting: &str) -> Option<String> {
    made.steps.iter().rev().find_map(|s| match s {
        Step::Setting { module: m, setting: n, value } if m == module && n == setting => Some(value.clone()),
        _ => None,
    })
}

#[test]
fn a_scene_is_a_flow_of_its_own_voices_with_a_voice_flow_at_twice_the_rate() {
    for name in ["Flute 1", "Messy", "Ripping Sequence", "Busy", "Drum One", "Snare Tight", "12 A Slew Limiter"] {
        let (_, made) = made(name);
        assert_eq!(made.batch, made.steps.iter().map(Step::line).collect::<Vec<_>>(), "{name}");
        assert_eq!(inserted(&made, "Scene A"), Some(("flow".into(), None)), "{name}");
        assert_eq!(setting(&made, "Scene A", "voicing").as_deref(), Some("its own voices"), "{name}");
        assert!(made.steps.contains(&Step::Rename { module: "note1".into(), name: "Scene A note".into() }), "{name}");
        assert_eq!(inserted(&made, "Scene A voice"), Some(("flow".into(), Some("Scene A".into()))), "{name}");
        assert_eq!(setting(&made, "Scene A voice", "oversampling").as_deref(), Some("2x"), "{name}");
        assert_eq!(inserted(&made, "A Filter block"), Some(("sxt filter block".into(), Some("Scene A voice".into()))));
        assert_eq!(inserted(&made, "A Amp EG"), Some(("sxt envelope".into(), Some("Scene A".into()))));
        assert!(inserted(&made, "Master volume").is_some(), "{name}");
    }
}

#[test]
fn the_mixer_and_the_filter_block_take_surge_s_units() {
    let (patch, made) = made("Messy");
    let sv = patch.scene(0);
    // Each heard oscillator's level cubed, the pre-filter gain in dB.
    let level = sv.param("level_o1").value.f() as f64;
    assert!((rest(&made, "A Osc 1 level", "amplitude").unwrap() - level.powi(3)).abs() < 1e-6);
    assert_eq!(rest(&made, "A Osc 1 level", "dB"), Some(sv.param("level_pfg").value.f() as f64));
    // The scene's volume cubed; VCA gain as a gain, multiplied by the amp envelope.
    let volume = sv.param("volume").value.f() as f64;
    assert!((rest(&made, "A Filter block", "volume").unwrap() - volume.powi(3)).abs() < 1e-6);
    let vca = sv.param("vca_level").value.f() as f64;
    assert!((rest(&made, "A Filter block", "gain").unwrap() - 10f64.powf(vca / 20.0)).abs() < 1e-6);
    assert!(made.steps.contains(&Step::Combines { modulation: "A amp EG to gain".into(), multiplies: true }));
    // Envelope times are 2^v seconds.
    let attack = sv.env(0).param("attack").value.f() as f64;
    assert!((rest(&made, "A Amp EG", "attack").unwrap() - attack.exp2()).abs() < 1e-9);
}

#[test]
fn a_routing_onto_a_line_is_a_modulation_of_the_depth_at_the_source_s_ends() {
    // Every routing Surge plays whose target is a straight line: the modulation's span is the
    // depth times the source's span in Surge's units, times the line's slope.
    for name in ["Flute 1", "Messy", "Ripping Sequence", "Busy"] {
        let (patch, made) = made(name);
        for r in patch.routings.iter().filter(|r| !r.muted) {
            let spec = &calmsynth_surge::patch::specs()[r.target];
            if !spec.name.ends_with("_cutoff") || r.source != 1 {
                continue;
            }
            // Velocity, 0 to 1, onto a cutoff in semitones: 0 to the depth.
            let found = made.steps.iter().any(|s| match s {
                Step::Modulate { output, minimum, maximum, .. } => {
                    output == "velocity" && minimum.abs() < 1e-9 && (maximum - r.depth as f64).abs() < 1e-6
                }
                _ => false,
            });
            assert!(found, "{name}: velocity onto {}", spec.name);
        }
    }
}

#[test]
fn a_routing_onto_a_bend_goes_through_a_function_of_the_conversion_s_ratio() {
    // Any routing onto an envelope's time multiplies it by 2^(depth x source).
    for name in ["Flute 1", "Messy", "Ripping Sequence", "Busy", "Drum One", "Snare Tight", "12 A Slew Limiter"] {
        let (_, made) = made(name);
        for s in &made.steps {
            if let Step::Setting { module, setting, value } = s {
                if setting == "formula" && module.ends_with(" curve") && module.contains(" EG attack") {
                    assert!(value.starts_with("2 ^ (1 * ("), "{name}: {value}");
                }
            }
        }
    }
}
