//! An envelope's times and sustain are inputs: turned while a note sounds, the envelope goes on
//! from where it is; modulated, each note takes its own. A timed stage keeps the time it began
//! with.

use calmsynth_engine::modules::{
    Envelope, EnvelopeCurves, EnvelopeMode, NoteSignals, Retrigger, StageShape,
};
use calmsynth_engine::settings::SettingValue;
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, ModuleSpec, Played, gestures};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

fn pressed(at: usize, key: u8, velocity: f32) -> Event {
    Event {
        at,
        played: Played::Pressed { key, velocity },
    }
}

fn envelope() -> Envelope {
    Envelope {
        attack: 0.0,
        decay: 0.01,
        sustain: 0.5,
        release: 0.1,
        retrigger: Retrigger::EveryNote,
        mode: EnvelopeMode::Gated,
        hold: 0.0,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::EXPONENTIAL,
    }
}

fn heard(patch: &Document, played: &[Event], samples: usize) -> Vec<f32> {
    render(patch, CONFIG, &[samples], played).left
}

fn alone() -> (Document, ModuleId) {
    let mut patch = Document::new();
    let envelope = patch.add(envelope());
    let output = patch.output();
    patch.connect(envelope.port(Envelope::LEVEL), output.port(0)).unwrap();
    (patch, envelope)
}

#[test]
fn a_sustain_turned_while_a_note_sounds_is_gone_to_from_where_the_envelope_is() {
    let (patch, envelope) = alone();
    let played = [
        pressed(0, 60, 1.0),
        Event {
            at: 2000,
            played: Played::Rest {
                input: envelope.port(Envelope::SUSTAIN),
                value: 0.25,
            },
        },
    ];
    let level = heard(&patch, &played, 6000);
    assert!((level[1999] - 0.5).abs() < 1e-4, "{}", level[1999]);
    // No attack again: the level falls from 0.5 towards 0.25, never rising.
    assert!(level[1999..].windows(2).all(|pair| pair[1] <= pair[0] + 1e-7));
    assert!((level[5999] - 0.25).abs() < 1e-4, "{}", level[5999]);
}

#[test]
fn velocity_modulating_the_decay_gives_each_note_its_own() {
    let (mut patch, envelope) = alone();
    let note = patch.add(NoteSignals::default());
    // Velocity adds up to 0.1 seconds of decay.
    gestures::connect(
        &mut patch,
        note.port(NoteSignals::VELOCITY),
        envelope.port(Envelope::DECAY),
    )
    .unwrap();
    // The modulation made starts at the input's depth, from nothing to 0.1 seconds.
    let soft = heard(&patch, &[pressed(0, 60, 0.0)], 2000);
    let hard = heard(&patch, &[pressed(0, 60, 1.0)], 2000);
    // After 0.01 seconds, the soft note has fallen 60 dB of its way to the sustain; the hard
    // one, with 0.11 seconds of decay, has 1000 ^ (-0.01 / 0.11) of its way left: 0.767.
    assert!(soft[480] < 0.501, "{}", soft[480]);
    let left = libm::powf(1000.0, -0.01 / 0.11);
    assert!((hard[480] - (0.5 + 0.5 * left)).abs() < 2e-3, "{}", hard[480]);
}

#[test]
fn a_patch_saved_with_the_times_as_settings_loads_them_as_rests() {
    let text = r#"{
  "calmsynth": 1,
  "name": null,
  "voices": 16,
  "glide": { "by": "time", "time": 0.1, "rate": 24.0 },
  "modules": [
    { "kind": "output", "name": "output", "voicing": "global", "settings": {}, "rests": {} },
    { "kind": "envelope", "name": "env 1", "voicing": "per_voice",
      "settings": { "attack": 0.25, "decay": 0.5, "sustain": 0.125, "release": 2.0,
                    "mode": "gated", "retrigger": "every note" },
      "rests": { "gate": 1.0 } }
  ],
  "connections": [
    { "from": ["env 1", "level"], "to": ["output", "audio"], "delayed": false, "combines": "adds" }
  ],
  "tables": []
}"#;
    let saved = calmsynth_patchfile::from_text(text).unwrap();
    let patch = calmsynth_patchfile::load(&saved).unwrap();
    let (id, _) = patch
        .modules()
        .find(|(_, spec)| spec.name() == "envelope")
        .unwrap();
    let rests: Vec<f32> = (Envelope::ATTACK..=Envelope::RELEASE)
        .map(|port| patch.rest(id.port(port)).unwrap())
        .collect();
    assert_eq!(rests, [0.25, 0.5, 0.125, 2.0]);
}

/// A new envelope's decay and release are timed, each lasting the seconds it says, with
/// exponential the second of the shapes, and every stage is straight (Rory, 2 October 2026).
#[test]
fn a_new_envelope_is_timed_with_exponential_its_second_shape() {
    let spec = calmsynth_patchfile::blank("envelope").unwrap();
    for name in ["decay shape", "release shape"] {
        let setting = spec.settings().into_iter().find(|s| s.name == name).unwrap();
        let SettingValue::Choice { chosen, options } = setting.value else {
            panic!("{name} is not a choice");
        };
        assert_eq!((chosen, options), (0, &["timed", "exponential", "timed from full"][..]), "{name}");
    }
    let rests: Vec<f32> = spec.inputs()[Envelope::ATTACK_HALFWAY..=Envelope::RELEASE_HALFWAY]
        .iter()
        .map(|input| input.rest)
        .collect();
    assert_eq!(rests, [0.5, 0.5, 0.5]);
}

/// A halfway is in use only while its stage is timed, as an exponential stage has no curve to
/// set; the attack is always timed.
#[test]
fn a_halfway_is_used_only_while_its_stage_is_timed() {
    let used = |curves: EnvelopeCurves| -> Vec<bool> {
        let spec = Envelope { curves, ..envelope() };
        spec.inputs()[Envelope::ATTACK_HALFWAY..=Envelope::RELEASE_HALFWAY]
            .iter()
            .map(|input| input.used)
            .collect()
    };
    assert_eq!(used(EnvelopeCurves::EXPONENTIAL), [true, false, false]);
    assert_eq!(used(EnvelopeCurves::default()), [true, true, true]);
    let timed_release = EnvelopeCurves {
        release: StageShape::Timed,
        ..EnvelopeCurves::EXPONENTIAL
    };
    assert_eq!(used(timed_release), [true, false, true]);
}

fn timed_release() -> (Document, ModuleId) {
    let mut patch = Document::new();
    let envelope = patch.add(Envelope {
        curves: EnvelopeCurves {
            release: StageShape::Timed,
            ..EnvelopeCurves::EXPONENTIAL
        },
        ..envelope()
    });
    let output = patch.output();
    patch.connect(envelope.port(Envelope::LEVEL), output.port(0)).unwrap();
    (patch, envelope)
}

fn released(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Released { key },
    }
}

#[test]
fn a_timed_release_ends_at_nothing_on_its_last_sample() {
    let (patch, _) = timed_release();
    // 0.1 seconds of release from sample 2400: its last is 2400 + 4800 - 1.
    let level = heard(&patch, &[pressed(0, 60, 1.0), released(2400, 60)], 8000);
    assert!((level[2399] - 0.5).abs() < 1e-4, "{}", level[2399]);
    // Straight, it is half way down half way through.
    assert!((level[4799] - 0.25).abs() < 1e-3, "{}", level[4799]);
    assert!(level[7198] > 0.0);
    assert!(level[7199..].iter().all(|&l| l == 0.0));
}

#[test]
fn a_timed_release_keeps_the_time_it_began_with() {
    let (patch, envelope) = timed_release();
    let played = [
        pressed(0, 60, 1.0),
        released(2400, 60),
        Event {
            at: 3000,
            played: Played::Rest {
                input: envelope.port(Envelope::RELEASE),
                value: 2.0,
            },
        },
    ];
    let turned = heard(&patch, &played, 8000);
    let left = heard(&patch, &played[..2], 8000);
    assert_eq!(turned, left);
}

#[test]
fn the_release_halfway_input_bends_a_timed_release() {
    let (patch, envelope) = timed_release();
    let played = [
        Event {
            at: 0,
            played: Played::Rest {
                input: envelope.port(Envelope::RELEASE_HALFWAY),
                value: 0.9,
            },
        },
        pressed(0, 60, 1.0),
        released(2400, 60),
    ];
    let level = heard(&patch, &played, 8000);
    // Halfway through, nine tenths of where it began.
    let expected = 0.5 * 0.9;
    assert!((level[4799] - expected).abs() < 1e-3, "{}", level[4799]);
    assert!(level[7199..].iter().all(|&l| l == 0.0));
}

#[test]
fn a_hold_keeps_full_between_the_attack_and_the_decay() {
    // 10 ms of hold at 48 kHz: 480 samples at full, then the decay towards the sustain.
    let mut patch = Document::new();
    let envelope = patch.add(Envelope { hold: 0.01, ..envelope() });
    let output = patch.output();
    patch.connect(envelope.port(Envelope::LEVEL), output.port(0)).unwrap();
    let level = heard(&patch, &[pressed(0, 60, 1.0)], 2000);
    assert!(level[1..=480].iter().all(|&l| l == 1.0), "{:?}", &level[470..490]);
    assert!(level[600] < 0.99, "{}", level[600]);
    assert!((level[1999] - 0.5).abs() < 0.01, "{}", level[1999]);
}

#[test]
fn a_release_timed_from_full_lasts_its_share_of_its_time() {
    // A release of 0.1 s from full, let go at the sustain level of 0.5: half its time, 2400
    // samples from sample 2400. The halfway is in use, as for any timed stage.
    let mut patch = Document::new();
    let curves = EnvelopeCurves {
        release: StageShape::TimedFromFull,
        ..EnvelopeCurves::default()
    };
    let module = patch.add(Envelope { curves, ..envelope() });
    let output = patch.output();
    patch.connect(module.port(Envelope::LEVEL), output.port(0)).unwrap();
    let level = heard(&patch, &[pressed(0, 60, 1.0), released(2400, 60)], 8000);
    assert_eq!(level[2399], 0.5);
    assert!(level[4798] > 0.0);
    assert!(level[4799..].iter().all(|&l| l == 0.0));
    let spec = Envelope { curves, ..envelope() };
    assert!(spec.inputs()[Envelope::RELEASE_HALFWAY].used);
}

#[test]
fn a_release_timed_from_full_plays_what_a_release_fed_its_own_level_plays() {
    // As an analog envelope is rebuilt in a patch: its level, a sample late, times a second,
    // the timed release's time, against the release timed from full at a second.
    let made = |from_full: bool| {
        let mut patch = Document::new();
        let curves = EnvelopeCurves {
            release: if from_full { StageShape::TimedFromFull } else { StageShape::Timed },
            ..EnvelopeCurves::default()
        };
        let module = patch.add(Envelope { curves, release: if from_full { 1.0 } else { 0.0 }, ..envelope() });
        let output = patch.output();
        if !from_full {
            assert!(patch.connect(module.port(Envelope::LEVEL), module.port(Envelope::RELEASE)).unwrap().delayed);
        }
        patch.connect(module.port(Envelope::LEVEL), output.port(0)).unwrap();
        heard(&patch, &[pressed(0, 60, 1.0), released(2400, 60), pressed(30000, 62, 1.0), released(30100, 62)], 60000)
    };
    calmsynth_testing::assert_same_bits(&made(true), &made(false));
}

/// Holding its sustain, where the decay's next step leaves its level as it is, nothing it hears
/// moving, an envelope fills the rest of a span with the sample it has
/// (engine/src/modules/modulators/envelope.rs): the same bits in any blocks and
/// as the reference, through a sustain turned while it holds, the time it takes to arrive and
/// settle, and the release.
#[test]
fn an_envelope_holding_its_sustain_sounds_as_one_working_every_sample() {
    let (patch, envelope) = alone();
    let played = [
        pressed(0, 60, 1.0),
        Event {
            at: 20_000,
            played: Played::Rest {
                input: envelope.port(Envelope::SUSTAIN),
                value: 0.25,
            },
        },
        Event {
            at: 40_000,
            played: Played::Released { key: 60 },
        },
    ];
    let samples = 48_000;
    let whole = heard(&patch, &played, samples);
    // It has stopped moving, where the decay's next step leaves it, at its sustain and at the new.
    assert_eq!(whole[19_000], whole[19_999]);
    assert!((whole[19_999] - 0.5).abs() < 1e-5);
    assert_eq!(whole[39_000], whole[39_999]);
    assert!((whole[39_999] - 0.25).abs() < 1e-5);
    let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 9000, 7, 19_000, 1000, 18_896], &played).left;
    calmsynth_testing::assert_same_bits(&cut, &whole);
    let [left, _] = calmsynth_testing::reference::render_one_sample_at_a_time(&patch, CONFIG, samples, &played);
    calmsynth_testing::assert_same_bits(&left, &whole);
}
