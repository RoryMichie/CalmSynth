//! Metamodules (docs/engine/metamodules.md). The time multiplier: every rate of a module it
//! governs multiplied by its multiplier and every time divided by it, after everything else the
//! input hears; a pitch left alone; governed twice, both multiplying; at a multiplier of 1 the
//! same bits as ungoverned; modulated for each voice, moved by what it governs through a delayed
//! loop, and within an oversampled flow, the same bits in blocks of any size, among shards, and
//! as the reference; its tempo sync syncing what it governs; what may govern what; and governings
//! kept through saving, loading, and removal.

use calmsynth_editing::flows::make_flow;
use calmsynth_engine::modules::{Gain, NoteSignals, Oscillator, Shape, SummedVoices, TimeMultiplier};
use calmsynth_engine::settings::{SettingChange, SettingValue};
use calmsynth_engine::{
    Document, EditError, Engine, EngineConfig, Event, Governs, ModuleId, ModuleSpec, Planner, Played, Serial, Tapped,
    pace_of,
};
use calmsynth_render::{render, render_split};
use calmsynth_testing::reference::render_one_sample_at_a_time;
use calmsynth_testing::{Threads, assert_same_bits};

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

fn pressed(at: usize, key: u8, velocity: f32) -> Event {
    Event { at, played: Played::Pressed { key, velocity } }
}

fn released(at: usize, key: u8) -> Event {
    Event { at, played: Played::Released { key } }
}

fn envelope(patch: &mut Document) -> ModuleId {
    let name = patch.first_free_name("envelope");
    patch.add_named((calmsynth_engine::kinds::by_key("envelope").unwrap().make)(), name)
}

/// A sine at `hertz`, free of the keys, straight to the output.
fn lfo(hertz: f64) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let lfo = patch.add(Oscillator::hertz(hertz));
    let output = patch.output();
    patch.connect(lfo.port(0), output.port(0)).unwrap();
    (patch, lfo)
}

/// A time multiplier resting at `multiplier`.
fn multiplier(patch: &mut Document, multiplier: f32) -> ModuleId {
    let time = patch.add(TimeMultiplier::default());
    patch.set_rest(time.port(TimeMultiplier::MULTIPLIER), multiplier).unwrap();
    time
}

/// What one input of a module heard over `samples`, its first channel, as the engine plays.
fn heard(patch: &Document, module: ModuleId, port: usize, played: &[Event], samples: usize) -> Vec<f32> {
    let mut engine = Engine::new();
    engine.install(Planner::new(CONFIG).plan(patch));
    let (mut left, mut right) = (vec![0.0; samples], vec![0.0; samples]);
    let mut trace = Vec::new();
    engine.process_tapped(played, &[], &mut left, &mut right, &[Tapped::Input(module.port(port))], &mut |heard| {
        trace.extend_from_slice(heard.left)
    });
    trace
}

/// The patch the same in blocks of any size, among shards on threads and in turn, and as the
/// reference; what it gave whole.
fn the_same_however_played(patch: &Document, played: &[Event], samples: usize) -> Vec<f32> {
    let whole = render(patch, CONFIG, &[samples], played).both();
    assert!(whole.iter().any(|&x| x.abs() > 0.01), "the patch sounds");
    assert!(whole.iter().all(|x| x.is_finite()));
    for block in [1, 7, 33, 4096] {
        let blocks: Vec<usize> = (0..samples.div_ceil(block)).map(|n| block.min(samples - n * block)).collect();
        assert_same_bits(&render(patch, CONFIG, &blocks, played).both(), &whole);
        for tasks in [2, 5] {
            assert_same_bits(&render_split(patch, CONFIG, &blocks, played, tasks, &Threads).both(), &whole);
            assert_same_bits(&render_split(patch, CONFIG, &blocks, played, tasks, &Serial).both(), &whole);
        }
    }
    let [left, right] = render_one_sample_at_a_time(patch, CONFIG, samples, played);
    let reference: Vec<f32> = left.into_iter().chain(right).collect();
    assert_same_bits(&whole, &reference);
    whole
}

#[test]
fn a_governed_rate_is_multiplied_and_sounds_so() {
    let (mut patch, lfo) = lfo(3.0);
    let time = multiplier(&mut patch, 2.0);
    patch.govern(time, lfo).unwrap();
    let frequency = heard(&patch, lfo, Oscillator::FREQUENCY, &[], 64);
    assert!(frequency.iter().all(|&hz| hz == 6.0), "{}", frequency[0]);
    // The same bits as a sine at that frequency.
    let (plain, _) = self::lfo(6.0);
    assert_same_bits(&render(&patch, CONFIG, &[4800], &[]).both(), &render(&plain, CONFIG, &[4800], &[]).both());
}

#[test]
fn a_governed_time_is_divided_and_a_pitch_left_alone() {
    let mut patch = Document::new();
    let envelope = envelope(&mut patch);
    let voice = patch.add(Oscillator::ratio(1.0));
    patch.set_rest(envelope.port(1), 0.25).unwrap();
    let time = multiplier(&mut patch, 4.0);
    patch.govern(time, envelope).unwrap();
    patch.govern(time, voice).unwrap();
    let attack = heard(&patch, envelope, 1, &[], 64);
    assert!(attack.iter().all(|&seconds| seconds == 0.0625), "{}", attack[0]);
    // The oscillator's pitch, in semitones, is as it rests; its frequency, in hertz, is not.
    let pitch = heard(&patch, voice, Oscillator::PITCH, &[], 64);
    let mut ungoverned = patch.clone();
    for (id, _) in patch.governings() {
        ungoverned.ungovern(id).unwrap();
    }
    assert_same_bits(&pitch, &heard(&ungoverned, voice, Oscillator::PITCH, &[], 64));
}

#[test]
fn two_multipliers_on_one_module_multiply() {
    let (mut patch, lfo) = lfo(3.0);
    let (a, b) = (multiplier(&mut patch, 2.0), multiplier(&mut patch, 0.5));
    patch.govern(a, lfo).unwrap();
    assert!(heard(&patch, lfo, Oscillator::FREQUENCY, &[], 8).iter().all(|&hz| hz == 6.0));
    patch.govern(b, lfo).unwrap();
    assert!(heard(&patch, lfo, Oscillator::FREQUENCY, &[], 8).iter().all(|&hz| hz == 3.0));
}

#[test]
fn at_a_multiplier_of_1_a_governed_module_plays_as_it_would_ungoverned() {
    let (plain, _) = lfo(3.0);
    let (mut patch, lfo) = lfo(3.0);
    let time = multiplier(&mut patch, 1.0);
    // Governing nothing, the multiplier changes nothing, and is not played by anything.
    assert!(patch.with_metas().is_none());
    assert_same_bits(&render(&patch, CONFIG, &[4800], &[]).both(), &render(&plain, CONFIG, &[4800], &[]).both());
    patch.govern(time, lfo).unwrap();
    assert!(patch.with_metas().is_some());
    assert_same_bits(&render(&patch, CONFIG, &[4800], &[]).both(), &render(&plain, CONFIG, &[4800], &[]).both());
}

#[test]
fn the_multiplier_is_held_to_its_range() {
    assert_eq!(TimeMultiplier::held(0.0), TimeMultiplier::LEAST);
    assert_eq!(TimeMultiplier::held(-3.0), TimeMultiplier::LEAST);
    assert_eq!(TimeMultiplier::held(1.0e9), TimeMultiplier::MOST);
    assert_eq!(TimeMultiplier::held(f32::NAN), 1.0);
    let (mut patch, lfo) = lfo(3.0);
    let time = multiplier(&mut patch, 0.0);
    patch.govern(time, lfo).unwrap();
    assert!(render(&patch, CONFIG, &[480], &[]).both().iter().all(|x| x.is_finite()));
}

/// Two notes, a saw each through a gain an envelope opens, the envelope governed by a multiplier
/// the velocity moves from 1 to 4: the harder note's envelope is faster.
fn by_velocity() -> (Document, ModuleId, ModuleId) {
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let voice = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let envelope = envelope(&mut patch);
    let gain = patch.add(Gain { amplitude: 1.0 });
    let sum = patch.add(SummedVoices { amplitude: 0.25 });
    let output = patch.output();
    patch.connect(note.port(NoteSignals::GATE), envelope.port(0)).unwrap();
    patch.connect(voice.port(0), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(envelope.port(0), gain.port(Gain::AMPLITUDE)).unwrap();
    patch.connect(gain.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    patch.set_rest(envelope.port(1), 0.02).unwrap();
    let time = multiplier(&mut patch, 1.0);
    patch.govern(time, envelope).unwrap();
    patch.modulate(note.port(NoteSignals::VELOCITY), time.port(TimeMultiplier::MULTIPLIER), 1.0, 4.0).unwrap();
    (patch, time, envelope)
}

#[test]
fn a_multiplier_moved_for_each_voice_is_heard_by_each_voice_however_played() {
    let (patch, time, envelope) = by_velocity();
    // The multiplier follows what moves it, and is per voice with it; so is what it governs.
    let per_voice = patch.per_voice();
    assert!(per_voice.contains(&time) && per_voice.contains(&envelope));
    let played = [pressed(0, 48, 0.25), pressed(500, 60, 1.0), released(2500, 48), released(3000, 60)];
    let whole = the_same_however_played(&patch, &played, 5000);
    // It is heard: with the governing gone, the same notes sound otherwise.
    let mut ungoverned = patch.clone();
    let (id, _) = ungoverned.governings().next().unwrap();
    ungoverned.ungovern(id).unwrap();
    assert_ne!(render(&ungoverned, CONFIG, &[5000], &played).both(), whole);
}

#[test]
fn a_multiplier_moved_by_what_it_governs_is_a_delayed_loop_however_played() {
    // An LFO that speeds itself up: governed first, so the modulation back closes the loop.
    let (mut patch, lfo) = lfo(40.0);
    let time = multiplier(&mut patch, 1.0);
    assert!(!patch.govern(time, lfo).unwrap().delayed);
    let made = patch.modulate(lfo.port(0), time.port(TimeMultiplier::MULTIPLIER), 1.0, 3.0).unwrap();
    assert!(made.from.delayed || made.to.delayed, "the loop has a delay in it");
    let whole = the_same_however_played(&patch, &[], 4000);
    let (plain, _) = self::lfo(40.0);
    assert_ne!(render(&plain, CONFIG, &[4000], &[]).both(), whole);

    // Modulated first, it is the governing that closes the loop, and is delayed.
    let (mut patch, lfo) = self::lfo(40.0);
    let time = multiplier(&mut patch, 1.0);
    let made = patch.modulate(lfo.port(0), time.port(TimeMultiplier::MULTIPLIER), 1.0, 3.0).unwrap();
    assert!(!made.from.delayed && !made.to.delayed);
    let governed = patch.govern(time, lfo).unwrap();
    assert!(governed.delayed);
    // Its delay cannot be taken off while nothing else in the loop has one.
    assert_eq!(patch.set_delayed(governed.id, false), Err(EditError::WouldCloseCycle));
    the_same_however_played(&patch, &[], 4000);
}

#[test]
fn a_governed_module_within_an_oversampled_flow_however_played() {
    let (mut patch, time, envelope) = by_velocity();
    let vibrato = patch.add(Oscillator::hertz(6.0));
    let voice =
        patch.modules().find(|(_, spec)| spec.name() == Oscillator::ratio(1.0).name()).map(|(id, _)| id).unwrap();
    patch.connect(vibrato.port(0), voice.port(Oscillator::PITCH)).unwrap();
    patch.govern(time, vibrato).unwrap();
    let flow = make_flow(&mut patch, &[envelope, vibrato]).unwrap();
    let spec = patch.spec(flow).unwrap();
    let options = spec
        .settings()
        .into_iter()
        .find_map(|setting| match (setting.name, setting.value) {
            ("oversampling", SettingValue::Choice { options, .. }) => Some(options),
            _ => None,
        })
        .unwrap();
    let chosen = options.iter().position(|&each| each == "2x").unwrap();
    patch.replace(flow, spec.with_setting("oversampling", &SettingChange::Choice(chosen)).unwrap()).unwrap();
    assert!(patch.with_metas().unwrap().with_zones().is_some());
    let played = [pressed(0, 48, 0.25), pressed(500, 60, 1.0), released(2500, 48), released(3000, 60)];
    the_same_however_played(&patch, &played, 5000);
}

#[test]
fn its_tempo_sync_syncs_what_it_governs() {
    let tempo = |bpm| Event { at: 0, played: Played::Tempo { bpm } };
    let (mut patch, lfo) = lfo(1.0);
    let time = multiplier(&mut patch, 2.0);
    patch.govern(time, lfo).unwrap();
    assert_eq!(patch.tempo_synced(time), Some(false));
    let unsynced = heard(&patch, lfo, Oscillator::FREQUENCY, &[tempo(150.0)], 16);
    assert!(unsynced.iter().all(|&hz| hz == 2.0));
    patch.set_tempo_synced(time, true).unwrap();
    let synced = heard(&patch, lfo, Oscillator::FREQUENCY, &[tempo(150.0)], 16);
    let pace = pace_of(150.0).unwrap();
    assert!(synced.iter().all(|&hz| hz == 2.0 * pace), "{}", synced[0]);
    // The module's own tempo sync besides is the same sync, not a second.
    patch.set_tempo_synced(lfo, true).unwrap();
    assert_same_bits(&heard(&patch, lfo, Oscillator::FREQUENCY, &[tempo(150.0)], 16), &synced);
    // The player's own module is as they set it.
    patch.set_tempo_synced(lfo, false).unwrap();
    assert_eq!(patch.tempo_synced(lfo), Some(false));
}

#[test]
fn only_a_metamodule_governs_and_only_what_it_changes() {
    let (mut patch, lfo) = lfo(1.0);
    let gain = patch.add(Gain { amplitude: 1.0 });
    let time = multiplier(&mut patch, 1.0);
    let other = multiplier(&mut patch, 1.0);
    assert_eq!(patch.govern(lfo, gain), Err(EditError::NotAMetamodule));
    assert_eq!(patch.govern(time, gain), Err(EditError::NothingToGovern));
    assert_eq!(patch.govern(time, other), Err(EditError::NothingToGovern));
    assert_eq!(patch.govern(time, time), Err(EditError::NothingToGovern));
    assert!(patch.may_govern(Governs::Time, lfo) && !patch.may_govern(Governs::Time, gain));
    let made = patch.govern(time, lfo).unwrap();
    assert_eq!(patch.govern(time, lfo), Err(EditError::AlreadyConnected));
    assert_eq!(patch.governing(made.id).map(|g| (g.from, g.to)), Some((time, lfo)));
    // The player's module has no outputs; the one played has the two the inputs hear.
    assert!(patch.module(time).unwrap().outputs().is_empty());
    assert_eq!(patch.with_metas().unwrap().module(time).unwrap().outputs().len(), 2);
    // Removing either end takes the governing with it.
    let mut without = patch.clone();
    without.remove(lfo).unwrap();
    assert_eq!(without.governings().count(), 0);
    let mut without = patch.clone();
    without.remove(time).unwrap();
    assert_eq!(without.governings().count(), 0);
    patch.ungovern(made.id).unwrap();
    assert_eq!(patch.ungovern(made.id), Err(EditError::NoSuchConnection));
}

#[test]
fn governings_are_saved_with_the_patch() {
    let (mut patch, time, _) = by_velocity();
    patch.set_tempo_synced(time, true).unwrap();
    let played = [pressed(0, 48, 0.25), pressed(500, 60, 1.0), released(2500, 48)];
    let saved = calmsynth_patchfile::save(&patch, None);
    let loaded = calmsynth_patchfile::load(&saved).unwrap();
    assert_eq!(loaded.governings().count(), 1);
    assert_same_bits(
        &render(&loaded, CONFIG, &[4000], &played).both(),
        &render(&patch, CONFIG, &[4000], &played).both(),
    );
    // A loop is delayed where it was.
    let (mut looped, lfo) = lfo(40.0);
    let time = multiplier(&mut looped, 1.0);
    looped.modulate(lfo.port(0), time.port(TimeMultiplier::MULTIPLIER), 1.0, 3.0).unwrap();
    looped.govern(time, lfo).unwrap();
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::save(&looped, None)).unwrap();
    assert!(loaded.governings().all(|(_, governing)| governing.delayed));
    assert!(loaded.connections().all(|(_, connection)| !connection.delayed));
    assert_same_bits(&render(&loaded, CONFIG, &[4000], &[]).both(), &render(&looped, CONFIG, &[4000], &[]).both());
    // Where nothing governs, nothing is written, so a patch from before reads as it did.
    let (plain, _) = self::lfo(1.0);
    let text = serde_json::to_string(&calmsynth_patchfile::save(&plain, None)).unwrap();
    assert!(!text.contains("governs"));
}
