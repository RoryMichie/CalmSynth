//! Tempo sync: a module synced to the host's tempo hears its hertz multiplied, and its seconds
//! divided, by the tempo over 120, after everything else its inputs hear; the same in blocks of
//! any size and as the reference hears it, and through a tempo changed while it plays.

use calmsynth_engine::kinds::kinds;
use calmsynth_engine::modules::{Gain, NoteSignals, Oscillator, Shape};
use calmsynth_engine::settings::SettingValue;
use calmsynth_engine::{
    Document, EditError, Engine, EngineConfig, Event, ModuleId, Planner, Played,
    TEMPO_SYNC, Tapped, pace_of,
};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;
use calmsynth_testing::reference::render_one_sample_at_a_time;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

fn pressed(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Pressed { key, velocity: 1.0 },
    }
}

fn tempo(at: usize, bpm: f32) -> Event {
    Event {
        at,
        played: Played::Tempo { bpm },
    }
}

/// A sine at `hertz`, free of the keys, straight to the output.
fn lfo(hertz: f64) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let lfo = patch.add(Oscillator::hertz(hertz));
    let output = patch.output();
    patch.connect(lfo.port(0), output.port(0)).unwrap();
    (patch, lfo)
}

/// What one input of a module heard over `samples`, its first channel, as the engine plays.
fn heard(patch: &Document, module: ModuleId, port: usize, played: &[Event], samples: usize) -> Vec<f32> {
    let mut engine = Engine::new();
    engine.install(Planner::new(CONFIG).plan(patch));
    let (mut left, mut right) = (vec![0.0; samples], vec![0.0; samples]);
    let mut trace = Vec::new();
    engine.process_tapped(
        played,
        &mut left,
        &mut right,
        &[Tapped::Input(module.port(port))],
        &mut |heard| trace.extend_from_slice(heard.left),
    );
    trace
}

#[test]
fn a_synced_rate_is_multiplied_by_the_tempo_over_120() {
    let (mut patch, lfo) = lfo(1.0);
    patch.set_tempo_synced(lfo, true).unwrap();
    let frequency = heard(&patch, lfo, Oscillator::FREQUENCY, &[tempo(0, 140.0)], 64);
    let pace = pace_of(140.0).unwrap();
    assert_eq!(pace, (140.0f64 / 120.0) as f32);
    assert!(frequency.iter().all(|&hz| hz == pace), "{}", frequency[0]);
    // And it sounds so: the same bits as an unsynced sine at that frequency.
    let (plain, _) = self::lfo(f64::from(pace));
    let synced = render(&patch, CONFIG, &[4800], &[tempo(0, 140.0)]).both();
    assert_same_bits(&synced, &render(&plain, CONFIG, &[4800], &[]).both());
}

#[test]
fn a_synced_time_is_divided_by_the_tempo_over_120() {
    let envelope = (kinds().iter().find(|kind| kind.key == "envelope").unwrap().make)();
    let mut patch = Document::new();
    let module = patch.add_named(envelope, "env".into());
    patch.set_rest(module.port(1), 0.25).unwrap();
    patch.set_tempo_synced(module, true).unwrap();
    // At 60 beats a minute, half of 120, a quarter of a second lasts half a second.
    let attack = heard(&patch, module, 1, &[tempo(0, 60.0)], 64);
    assert!(attack.iter().all(|&seconds| seconds == 0.25 * (1.0 / 0.5)), "{}", attack[0]);
}

#[test]
fn at_120_or_with_no_tempo_said_a_synced_module_plays_as_it_would_unsynced() {
    let (plain, _) = lfo(3.0);
    let (mut synced, lfo) = lfo(3.0);
    synced.set_tempo_synced(lfo, true).unwrap();
    let unsynced = render(&plain, CONFIG, &[4800], &[]).both();
    assert_same_bits(&render(&synced, CONFIG, &[4800], &[]).both(), &unsynced);
    assert_same_bits(&render(&synced, CONFIG, &[4800], &[tempo(0, 120.0)]).both(), &unsynced);
}

#[test]
fn an_unsynced_module_ignores_the_tempo() {
    let (patch, _) = lfo(3.0);
    let at_rest = render(&patch, CONFIG, &[4800], &[]).both();
    let at_90 = render(&patch, CONFIG, &[4800], &[tempo(0, 90.0), tempo(2000, 175.0)]).both();
    assert_same_bits(&at_90, &at_rest);
}

#[test]
fn a_tempo_not_above_nothing_is_passed_over() {
    assert_eq!(pace_of(0.0), None);
    assert_eq!(pace_of(-60.0), None);
    assert_eq!(pace_of(f32::NAN), None);
    let (mut patch, lfo) = lfo(1.0);
    patch.set_tempo_synced(lfo, true).unwrap();
    let frequency = heard(&patch, lfo, Oscillator::FREQUENCY, &[tempo(0, 90.0), tempo(10, 0.0)], 64);
    assert!(frequency.iter().all(|&hz| hz == pace_of(90.0).unwrap()));
}

/// A synced sine bending a note's pitch, and a synced envelope on its level, through tempos
/// changed while two notes sound, in blocks of every size and one sample at a time.
#[test]
fn the_same_in_blocks_of_any_size_and_as_the_reference_hears_it() {
    let mut patch = Document::new();
    let note = patch.add(NoteSignals);
    let voice = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let vibrato = patch.add(Oscillator::hertz(5.0));
    let envelope = (kinds().iter().find(|kind| kind.key == "envelope").unwrap().make)();
    let envelope = patch.add_named(envelope, "env".into());
    // The envelope's level multiplies the gain's amplitude, which rests at 1.
    let gain = patch.add(Gain { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(note.port(NoteSignals::GATE), envelope.port(0)).unwrap();
    patch.connect(vibrato.port(0), voice.port(Oscillator::PITCH)).unwrap();
    patch.connect(voice.port(0), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(envelope.port(0), gain.port(Gain::AMPLITUDE)).unwrap();
    patch.connect(gain.port(0), output.port(0)).unwrap();
    patch.set_rest(envelope.port(1), 0.01).unwrap();
    patch.set_tempo_synced(vibrato, true).unwrap();
    patch.set_tempo_synced(envelope, true).unwrap();
    let played = [
        tempo(0, 97.0),
        pressed(0, 60),
        tempo(301, 150.0),
        pressed(333, 64),
        tempo(1000, 61.5),
        tempo(1000, 133.0),
    ];
    let whole = render(&patch, CONFIG, &[3000], &played).both();
    assert!(whole.iter().any(|&sample| sample.abs() > 0.1), "the patch sounds");
    let cut = render(&patch, CONFIG, &[1, 31, 64, 7, 97, 300, 1000, 1500], &played).both();
    assert_same_bits(&cut, &whole);
    let [left, right] = render_one_sample_at_a_time(&patch, CONFIG, 3000, &played);
    assert_same_bits(&[left, right].concat(), &whole);
    // The tempo is heard: unsynced, the same notes sound otherwise.
    let mut unsynced = patch.clone();
    unsynced.set_tempo_synced(vibrato, false).unwrap();
    assert_ne!(render(&unsynced, CONFIG, &[3000], &played).both(), whole);
}

#[test]
fn tempo_sync_is_offered_where_a_module_has_a_time_and_nowhere_else() {
    let (mut patch, lfo) = lfo(1.0);
    let setting = |patch: &Document, id| {
        patch
            .settings(id)
            .into_iter()
            .find(|setting| setting.name == TEMPO_SYNC)
            .map(|setting| setting.value)
    };
    assert_eq!(setting(&patch, lfo), Some(SettingValue::Switch(false)));
    patch.set_tempo_synced(lfo, true).unwrap();
    assert_eq!(setting(&patch, lfo), Some(SettingValue::Switch(true)));
    assert_eq!(patch.tempo_synced(lfo), Some(true));
    // A gain has nothing in hertz or seconds.
    let gain = patch.add(Gain { amplitude: 1.0 });
    assert_eq!(setting(&patch, gain), None);
    assert_eq!(patch.tempo_synced(gain), None);
    assert_eq!(patch.set_tempo_synced(gain, true), Err(EditError::NoSuchSetting));
    // Every kind with an input in hertz, seconds, or milliseconds offers it.
    for kind in kinds() {
        let spec = (kind.make)();
        let timed = spec
            .inputs()
            .iter()
            .any(|input| matches!(input.unit, "Hz" | "seconds" | "milliseconds"));
        assert_eq!(calmsynth_engine::offers_tempo_sync(&*spec), timed, "{}", kind.name);
    }
}

#[test]
fn tempo_sync_is_saved_with_the_patch() {
    let (mut patch, lfo) = lfo(1.0);
    patch.set_tempo_synced(lfo, true).unwrap();
    let saved = calmsynth_patchfile::save(&patch, None);
    let loaded = calmsynth_patchfile::load(&saved).unwrap();
    let (id, _) = loaded
        .modules()
        .find(|(id, _)| loaded.name(*id) == patch.name(lfo))
        .unwrap();
    assert_eq!(loaded.tempo_synced(id), Some(true));
    // Off, it is not written, so a patch from before tempo sync reads as it did.
    patch.set_tempo_synced(lfo, false).unwrap();
    let text = serde_json::to_string(&calmsynth_patchfile::save(&patch, None)).unwrap();
    assert!(!text.contains("tempo_sync"));
}
