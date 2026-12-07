//! Metamodules (docs/engine/metamodules.md). The time multiplier: every rate of a module it
//! governs multiplied by its multiplier and every time divided by it, after everything else the
//! input hears; a pitch left alone; governed twice, both multiplying; at a multiplier of 1 the
//! same bits as ungoverned; modulated for each voice, moved by what it governs through a delayed
//! loop, and within an oversampled flow, the same bits in blocks of any size, among shards, and
//! as the reference; its tempo sync syncing what it governs; what may govern what; and governings
//! kept through saving, loading, and removal.

use calmsynth_editing::flows::make_flow;
use calmsynth_engine::modules::{
    Compander, Constant, Gain, Lorenz, MidSideProcessor, Noise, NoiseColour, NoteSignals, Oscillator, Oversampler, Pan,
    Shape, Split, Splitter, Stacker, SummedVoices, TimeMultiplier, Undersampler,
};
use calmsynth_engine::settings::{SettingChange, SettingValue};
use calmsynth_engine::{
    Antialiasing, Document, EditError, Engine, EngineConfig, Event, Governs, ModuleId, ModuleSpec, Planner, Played,
    Serial, Tapped, pace_of,
};
use calmsynth_engine::{companded, mid_sided, slowed};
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

/// Sets a module's choice to the option of that name.
fn choose(patch: &mut Document, module: ModuleId, setting: &str, option: &str) {
    let spec = patch.spec(module).unwrap();
    let options = spec
        .settings()
        .into_iter()
        .find_map(|each| match (each.name, each.value) {
            (name, SettingValue::Choice { options, .. }) if name == setting => Some(options),
            _ => None,
        })
        .unwrap();
    let chosen = options.iter().position(|&each| each == option).unwrap();
    patch.replace(module, spec.with_setting(setting, &SettingChange::Choice(chosen)).unwrap()).unwrap();
}

/// Sets a module's setting.
fn set(patch: &mut Document, module: ModuleId, setting: &str, change: SettingChange) {
    let changed = patch.spec(module).unwrap().with_setting(setting, &change).unwrap();
    patch.replace(module, changed).unwrap();
}

/// An undersampler dividing by `divisor`.
fn undersampler(patch: &mut Document, divisor: i64, antialiased: bool) -> ModuleId {
    let under = patch.add(Undersampler::default());
    set(patch, under, "divide by", SettingChange::Whole(divisor));
    set(patch, under, "antialiasing", SettingChange::Switch(antialiased));
    under
}

/// The level in dB of `frequency` in `samples`, over their second half, at 48 kHz.
fn level(samples: &[f32], frequency: f64) -> f64 {
    let half = &samples[samples.len() / 2..];
    let (mut re, mut im) = (0.0, 0.0);
    for (k, &s) in half.iter().enumerate() {
        let window = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / half.len() as f64).cos();
        let w = std::f64::consts::TAU * frequency * k as f64 / 48_000.0;
        re += f64::from(s) * window * w.cos();
        im += f64::from(s) * window * w.sin();
    }
    20.0 * (4.0 * (re * re + im * im).sqrt() / half.len() as f64).log10()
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
    choose(&mut patch, flow, "oversampling", "2x");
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

/// A saw for each note through a hard clipper and a gain an envelope opens, into the voice sum.
fn clipped() -> (Document, [ModuleId; 4]) {
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let voice = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let name = patch.first_free_name("distortion");
    let clip = patch.add_named((calmsynth_engine::kinds::by_key("distortion").unwrap().make)(), name);
    let envelope = envelope(&mut patch);
    let gain = patch.add(Gain { amplitude: 1.0 });
    let sum = patch.add(SummedVoices { amplitude: 0.25 });
    let output = patch.output();
    patch.connect(note.port(NoteSignals::GATE), envelope.port(0)).unwrap();
    patch.connect(voice.port(0), clip.port(0)).unwrap();
    patch.connect(clip.port(0), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(envelope.port(0), gain.port(Gain::AMPLITUDE)).unwrap();
    patch.connect(gain.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    (patch, [voice, clip, envelope, gain])
}

const NOTES: [Event; 4] = [
    Event { at: 0, played: Played::Pressed { key: 48, velocity: 0.5 } },
    Event { at: 501, played: Played::Pressed { key: 67, velocity: 1.0 } },
    Event { at: 2500, played: Played::Released { key: 48 } },
    Event { at: 3003, played: Played::Released { key: 67 } },
];

#[test]
fn an_oversampler_makes_a_zone_of_what_it_governs_as_a_flow_does() {
    let (mut patch, [voice, clip, _, gain]) = clipped();
    let over = patch.add(Oversampler::default());
    choose(&mut patch, over, "oversampling", "4x");
    patch.govern(over, clip).unwrap();
    patch.govern(over, gain).unwrap();
    assert_eq!((patch.zone_factor(clip), patch.zone_factor(gain), patch.zone_factor(voice)), (4, 4, 1));
    assert!(patch.with_zones().is_some());
    let whole = the_same_however_played(&patch, &NOTES, 5000);
    // The same bits as the same modules made a flow oversampled as much.
    let (mut flowed, [_, clip, _, gain]) = clipped();
    let flow = make_flow(&mut flowed, &[clip, gain]).unwrap();
    choose(&mut flowed, flow, "oversampling", "4x");
    assert_same_bits(&render(&flowed, CONFIG, &[5000], &NOTES).both(), &whole);
    // And not those of the patch at the host's rate.
    let (plain, _) = clipped();
    assert_ne!(render(&plain, CONFIG, &[5000], &NOTES).both(), whole);
    // Within a flow oversampled less, it is the higher of the two.
    choose(&mut flowed, flow, "oversampling", "2x");
    let over = flowed.add(Oversampler::default());
    choose(&mut flowed, over, "oversampling", "8x");
    flowed.govern(over, clip).unwrap();
    assert_eq!((flowed.zone_factor(clip), flowed.zone_factor(gain)), (8, 2));
    the_same_however_played(&flowed, &NOTES, 5000);
}

#[test]
fn an_undersampled_oscillator_is_the_oscillator_at_the_lower_rate_each_sample_held() {
    let (mut patch, lfo) = lfo(440.0);
    let under = undersampler(&mut patch, 4, false);
    patch.govern(under, lfo).unwrap();
    let heard = render(&patch, CONFIG, &[4800], &[]).left;
    let (plain, _) = self::lfo(440.0);
    let slow = render(&plain, EngineConfig::at(12_000.0), &[1200], &[]).left;
    let held: Vec<f32> = (0..4800).map(|n| slow[n / 4]).collect();
    assert_same_bits(&heard, &held);
    // So its pitch is as it is set.
    assert!(level(&heard, 440.0) > -3.0);
}

#[test]
fn an_undersampled_patch_however_played() {
    for antialiased in [false, true] {
        let (mut patch, [voice, clip, envelope, gain]) = clipped();
        let under = undersampler(&mut patch, 3, antialiased);
        for module in [voice, clip, envelope, gain] {
            patch.govern(under, module).unwrap();
        }
        let whole = the_same_however_played(&patch, &NOTES, 5000);
        let (plain, _) = clipped();
        assert_ne!(render(&plain, CONFIG, &[5000], &NOTES).both(), whole);
        // Another divisor is another sound, a module built anew as the setting changes.
        let mut other = patch.clone();
        set(&mut other, under, "divide by", SettingChange::Whole(5));
        assert_ne!(render(&other, CONFIG, &[5000], &NOTES).both(), whole);
    }
}

#[test]
fn antialiasing_keeps_what_is_above_the_lower_rate_from_folding_back() {
    // 9 kHz through a gain at 12 kHz folds back to 3 kHz.
    let folded = |antialiased: bool| {
        let mut patch = Document::new();
        let sine = patch.add(Oscillator::hertz(9000.0));
        let gain = patch.add(Gain { amplitude: 1.0 });
        let output = patch.output();
        patch.connect(sine.port(0), gain.port(Gain::AUDIO)).unwrap();
        patch.connect(gain.port(0), output.port(0)).unwrap();
        let under = undersampler(&mut patch, 4, antialiased);
        patch.govern(under, gain).unwrap();
        level(&render(&patch, CONFIG, &[9600], &[]).left, 3000.0)
    };
    let (raw, clean) = (folded(false), folded(true));
    assert!(raw > -12.0, "{raw}");
    assert!(clean < raw - 40.0, "{clean} against {raw}");
    // What is below it passes: 1 kHz, within a dB.
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(1000.0));
    let gain = patch.add(Gain { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(sine.port(0), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(0), output.port(0)).unwrap();
    let before = level(&render(&patch, CONFIG, &[9600], &[]).left, 1000.0);
    let under = undersampler(&mut patch, 4, true);
    patch.govern(under, gain).unwrap();
    let after = level(&render(&patch, CONFIG, &[9600], &[]).left, 1000.0);
    assert!((after - before).abs() < 1.0, "{before} to {after}");
}

#[test]
fn a_stretch_of_undersampled_modules_is_filtered_at_its_edges_alone() {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(1000.0));
    let (first, second) = (patch.add(Gain { amplitude: 1.0 }), patch.add(Gain { amplitude: 1.0 }));
    let output = patch.output();
    patch.connect(sine.port(0), first.port(Gain::AUDIO)).unwrap();
    patch.connect(first.port(0), second.port(Gain::AUDIO)).unwrap();
    patch.connect(second.port(0), output.port(0)).unwrap();
    let under = undersampler(&mut patch, 4, true);
    patch.govern(under, first).unwrap();
    patch.govern(under, second).unwrap();
    let (a, b) = (slowed::shape(&patch, first).unwrap(), slowed::shape(&patch, second).unwrap());
    assert_eq!((a.divisor, b.divisor), (4, 4));
    assert!(a.filtered_inputs[Gain::AUDIO] && !a.filtered_outputs[0]);
    assert!(!b.filtered_inputs[Gain::AUDIO] && b.filtered_outputs[0]);
    // A parameter is never filtered.
    assert!(!a.filtered_inputs[Gain::AMPLITUDE]);
    // Without antialiasing nothing is.
    set(&mut patch, under, "antialiasing", SettingChange::Switch(false));
    let raw = slowed::shape(&patch, first).unwrap();
    assert!(raw.filtered_inputs.iter().chain(&raw.filtered_outputs).all(|&filtered| !filtered));
    assert_ne!(raw.stamp(), a.stamp());
    // Of two undersamplers the greater divisor is taken; an oversampled module is not undersampled.
    let more = undersampler(&mut patch, 8, false);
    patch.govern(more, first).unwrap();
    assert_eq!(slowed::shape(&patch, first).unwrap().divisor, 8);
    let over = patch.add(Oversampler::default());
    patch.govern(over, first).unwrap();
    assert!(slowed::shape(&patch, first).is_none());
    assert_eq!(patch.zone_factor(first), 2);
}

#[test]
fn builders_govern_what_may_change_its_rate_and_are_saved() {
    let (mut patch, [voice, clip, ..]) = clipped();
    let sum = patch.modules().find(|(_, spec)| spec.sums_voices()).map(|(id, _)| id).unwrap();
    let (over, under) = (patch.add(Oversampler::default()), undersampler(&mut patch, 6, true));
    assert_eq!(patch.govern(over, patch.output()), Err(EditError::NothingToGovern));
    assert_eq!(patch.govern(under, sum), Err(EditError::NothingToGovern));
    assert_eq!(patch.govern(under, over), Err(EditError::NothingToGovern));
    patch.govern(over, clip).unwrap();
    patch.govern(under, voice).unwrap();
    // A builder is played by no connection.
    assert!(patch.with_metas().is_none());
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::save(&patch, None)).unwrap();
    assert_eq!(loaded.governings().count(), 2);
    assert_same_bits(&render(&loaded, CONFIG, &[4000], &NOTES).both(), &render(&patch, CONFIG, &[4000], &NOTES).both());
    // With a time multiplier besides, the builders' governings are kept in the patch as played.
    let time = multiplier(&mut patch, 2.0);
    let envelope = patch.modules().find(|(_, spec)| spec.name() == "envelope").map(|(id, _)| id).unwrap();
    patch.govern(time, envelope).unwrap();
    let played = patch.with_metas().unwrap();
    assert_eq!(played.governings().count(), 2);
    assert_eq!(played.zone_factor(clip), 2);
    the_same_however_played(&patch, &NOTES, 5000);
}

/// A sine at `hertz` through a gain undersampled by 4, antialiased as `mode` says: the level of
/// `heard` hertz in what comes out.
fn through_a_gain_at_12k(hertz: f64, mode: &str, heard: f64) -> f64 {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(hertz));
    let gain = patch.add(Gain { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(sine.port(0), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(0), output.port(0)).unwrap();
    let under = undersampler(&mut patch, 4, false);
    choose(&mut patch, under, "antialiasing", mode);
    patch.govern(under, gain).unwrap();
    let made = render(&patch, CONFIG, &[19_200], &[]).left;
    assert!(made.iter().all(|x| x.is_finite()));
    level(&made, heard)
}

#[test]
fn each_antialiasing_cuts_harder_and_keeps_more_than_the_one_before() {
    // 6.5 kHz, just above half of 12 kHz, folds back to 5.5 kHz.
    let folded: Vec<f64> = ["off", "gentle", "steep", "brickwall"]
        .iter()
        .map(|mode| through_a_gain_at_12k(6500.0, mode, 5500.0))
        .collect();
    assert!(folded[0] > -12.0, "{folded:?}");
    assert!(folded[1] < folded[0] - 20.0, "{folded:?}");
    assert!(folded[2] < folded[1] - 20.0, "{folded:?}");
    assert!(folded[3] < folded[1] - 20.0, "{folded:?}");
    // 5 kHz, below it, is kept: more by each.
    let kept: Vec<f64> =
        ["gentle", "steep", "brickwall"].iter().map(|mode| through_a_gain_at_12k(5000.0, mode, 5000.0)).collect();
    assert!(kept[0] < kept[1] - 6.0 && kept[1] < kept[2], "{kept:?}");
    assert!(kept[2] > -5.0, "{kept:?}");
    // And 1 kHz within a dB of what it is without, by all.
    let plain = through_a_gain_at_12k(1000.0, "off", 1000.0);
    for mode in ["gentle", "steep", "brickwall"] {
        let passed = through_a_gain_at_12k(1000.0, mode, 1000.0);
        assert!((passed - plain).abs() < 1.0, "{mode}: {plain} to {passed}");
    }
    // Every divisor's filters are sound, the highest Q at the lowest cutoff among them.
    for divisor in [2, 3, 17, 64] {
        for mode in ["gentle", "steep", "brickwall"] {
            let (mut patch, lfo) = lfo(100.0);
            let gain = patch.add(Gain { amplitude: 1.0 });
            let output = patch.output();
            patch.connect(lfo.port(0), gain.port(Gain::AUDIO)).unwrap();
            patch.connect(gain.port(0), output.port(0)).unwrap();
            let under = undersampler(&mut patch, divisor, false);
            choose(&mut patch, under, "antialiasing", mode);
            patch.govern(under, gain).unwrap();
            let made = render(&patch, CONFIG, &[48_000], &[]).left;
            assert!(made.iter().all(|x| x.is_finite() && x.abs() < 4.0), "{mode} at {divisor}");
        }
    }
}

#[test]
fn an_antialiasing_saved_as_a_switch_loads_as_off_or_gentle() {
    let (mut patch, lfo) = lfo(440.0);
    let under = undersampler(&mut patch, 4, false);
    choose(&mut patch, under, "antialiasing", "gentle");
    patch.govern(under, lfo).unwrap();
    let text = serde_json::to_string(&calmsynth_patchfile::save(&patch, None)).unwrap();
    assert!(text.contains(r#""antialiasing":"gentle""#));
    for (was, now) in [("true", Antialiasing::Gentle), ("false", Antialiasing::Off)] {
        let old = text.replace(r#""antialiasing":"gentle""#, &format!(r#""antialiasing":{was}"#));
        let loaded = calmsynth_patchfile::load(&serde_json::from_str(&old).unwrap()).unwrap();
        let (_, spec) = loaded.modules().find(|(_, spec)| spec.name() == "undersampler").unwrap();
        assert_eq!(spec.governs(), Some(Governs::Slower { divisor: 4, antialiasing: now }));
    }
}

/// A sine at 1 kHz at `level`, through a gain at `between` and a gain at 1, both companded at
/// `ratio`, to the output: the patch, the two gains, and the compander.
fn companded_gains(level: f32, between: f32, ratio: f64) -> (Document, [ModuleId; 2], ModuleId) {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(1000.0));
    let before = patch.add(Gain { amplitude: level });
    let (first, second) = (patch.add(Gain { amplitude: between }), patch.add(Gain { amplitude: 1.0 }));
    let output = patch.output();
    patch.connect(sine.port(0), before.port(Gain::AUDIO)).unwrap();
    patch.connect(before.port(0), first.port(Gain::AUDIO)).unwrap();
    patch.connect(first.port(0), second.port(Gain::AUDIO)).unwrap();
    patch.connect(second.port(0), output.port(0)).unwrap();
    let compander = patch.add(Compander::default());
    set(&mut patch, compander, "ratio", SettingChange::Number(ratio));
    patch.govern(compander, first).unwrap();
    patch.govern(compander, second).unwrap();
    (patch, [first, second], compander)
}

#[test]
fn a_compander_compresses_going_in_and_expands_coming_out() {
    for level in [0.05f32, 0.25, 0.8] {
        let (patch, [_, second], _) = companded_gains(level, 1.0, 2.0);
        // With nothing done between, what comes out is what went in, within half a dB.
        let out = level_of(&render(&patch, CONFIG, &[24_000], &[]).left);
        assert!((out - 20.0 * f64::from(level).log10()).abs() < 0.5, "{level}: {out}");
        // Between, it is at the root of its level: half as many dB down.
        let between = heard(&patch, second, Gain::AUDIO, &[], 24_000);
        let inside = level_of(&between);
        assert!((inside - 10.0 * f64::from(level).log10()).abs() < 0.5, "{level}: {inside}");
    }
    // What is done to the level between is expanded too: 6 dB down between is 12 down after.
    let (patch, ..) = companded_gains(0.5, 0.5, 2.0);
    let out = level_of(&render(&patch, CONFIG, &[24_000], &[]).left);
    assert!((out - 20.0 * 0.125f64.log10()).abs() < 0.5, "{out}");
    // At a ratio of 1 it does nothing to speak of.
    let (patch, ..) = companded_gains(0.25, 0.5, 1.0);
    let out = level_of(&render(&patch, CONFIG, &[24_000], &[]).left);
    assert!((out - 20.0 * 0.125f64.log10()).abs() < 0.01, "{out}");
}

/// The level in dB of 1 kHz over the second half of `samples`.
fn level_of(samples: &[f32]) -> f64 {
    level(samples, 1000.0)
}

#[test]
fn a_companded_stretch_is_compressed_and_expanded_at_its_edges_alone() {
    let (mut patch, [first, second], compander) = companded_gains(0.25, 1.0, 2.0);
    let (a, b) = (companded::shape(&patch, first).unwrap(), companded::shape(&patch, second).unwrap());
    assert!(a.compressed[Gain::AUDIO] && !a.expanded[0]);
    assert!(!b.compressed[Gain::AUDIO] && b.expanded[0]);
    assert!(!a.compressed[Gain::AMPLITUDE]);
    // Another ratio is another module built.
    set(&mut patch, compander, "ratio", SettingChange::Number(4.0));
    assert_ne!(companded::shape(&patch, first).unwrap().stamp(), a.stamp());
    assert_eq!(
        patch.spec(compander).unwrap().with_setting("ratio", &SettingChange::Number(9.0)).err(),
        Some(EditError::OutOfRange)
    );
    // Nothing without sound is companded, nor a metamodule.
    let envelope = envelope(&mut patch);
    let time = multiplier(&mut patch, 1.0);
    assert_eq!(patch.govern(compander, time), Err(EditError::NothingToGovern));
    let _ = envelope;
}

#[test]
fn a_companded_patch_however_played_and_saved() {
    let (mut patch, [_, clip, _, gain]) = clipped();
    let compander = patch.add(Compander::default());
    set(&mut patch, compander, "release", SettingChange::Number(0.01));
    patch.govern(compander, clip).unwrap();
    patch.govern(compander, gain).unwrap();
    let whole = the_same_however_played(&patch, &NOTES, 5000);
    let (plain, _) = clipped();
    assert_ne!(render(&plain, CONFIG, &[5000], &NOTES).both(), whole);
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::save(&patch, None)).unwrap();
    assert_same_bits(&render(&loaded, CONFIG, &[5000], &NOTES).both(), &whole);
    // With an undersampler on the same modules besides, the compander is around it.
    let under = undersampler(&mut patch, 3, false);
    patch.govern(under, clip).unwrap();
    patch.govern(under, gain).unwrap();
    assert_ne!(the_same_however_played(&patch, &NOTES, 5000), whole);
}

/// A sine at 1 kHz in the left channel alone, so that its mid and its side are each half of it,
/// through `chain` in a row to the output, every one of the chain under a mid side processor
/// working on the side where `side`: the patch, the chain's modules, and the processor.
fn mid_sided_chain(chain: Vec<std::sync::Arc<dyn ModuleSpec>>, side: bool) -> (Document, Vec<ModuleId>, ModuleId) {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(1000.0));
    let pan = patch.add(Pan { pan: -1.0 });
    patch.connect(sine.port(0), pan.port(Pan::AUDIO)).unwrap();
    let processor = patch.add(MidSideProcessor { side, both: false });
    let (mut last, mut modules) = (pan, Vec::new());
    for spec in chain {
        let name = patch.first_free_name(spec.short_name());
        let module = patch.add_named(spec, name);
        patch.connect(last.port(0), module.port(0)).unwrap();
        patch.govern(processor, module).unwrap();
        modules.push(module);
        last = module;
    }
    let output = patch.output();
    patch.connect(last.port(0), output.port(0)).unwrap();
    (patch, modules, processor)
}

fn gain(amplitude: f32) -> std::sync::Arc<dyn ModuleSpec> {
    std::sync::Arc::new(Gain { amplitude })
}

#[test]
fn a_mid_side_processor_has_its_modules_work_on_one_part_alone() {
    let near = |got: &[f32], want: &[f32], scale: f32| {
        for (k, (&got, &want)) in got.iter().zip(want).enumerate().skip(100) {
            assert!((got - want * scale).abs() < 1e-5, "sample {k}: {got} for {}", want * scale);
        }
    };
    let (plain, ..) = mid_sided_chain(Vec::new(), false);
    let dry = render(&plain, CONFIG, &[4800], &[]);
    assert!(dry.left.iter().any(|&x| x.abs() > 0.5) && dry.right.iter().all(|&x| x == 0.0));
    // The mid silenced leaves the side: half the sound on the left, and that turned over on the
    // right. The side silenced leaves the mid: half on both.
    let (patch, ..) = mid_sided_chain(vec![gain(0.0)], false);
    let out = render(&patch, CONFIG, &[4800], &[]);
    near(&out.left, &dry.left, 0.5);
    near(&out.right, &dry.left, -0.5);
    let (patch, ..) = mid_sided_chain(vec![gain(0.0)], true);
    let out = render(&patch, CONFIG, &[4800], &[]);
    near(&out.left, &dry.left, 0.5);
    near(&out.right, &dry.left, 0.5);
    // A gain of 1 changes nothing, and two modules in a row, each wrapped, are the row wrapped:
    // the mid at a quarter and the side whole.
    let (patch, ..) = mid_sided_chain(vec![gain(1.0)], false);
    let out = render(&patch, CONFIG, &[4800], &[]);
    near(&out.left, &dry.left, 1.0);
    near(&out.right, &dry.left, 0.0);
    let (patch, ..) = mid_sided_chain(vec![gain(0.5), gain(0.5)], false);
    let out = render(&patch, CONFIG, &[4800], &[]);
    near(&out.left, &dry.left, 0.125 + 0.5);
    near(&out.right, &dry.left, 0.125 - 0.5);
}

#[test]
fn the_part_gone_by_is_as_late_as_the_module_and_put_back_once() {
    // A linear-phase splitter, a latency late, both bands to the output: under the processor
    // the bands of the mid add up to the mid, late, and the side is as late and added once, so
    // the sound is as it is with no processor.
    let splitter =
        || std::sync::Arc::new(Splitter::new(2).summed(Split::LinearPhase)) as std::sync::Arc<dyn ModuleSpec>;
    let both_bands = |patch: &mut Document, splitter: ModuleId| {
        let output = patch.output();
        patch.connect(splitter.port(1), output.port(0)).unwrap();
    };
    let (mut plain, modules, processor) = mid_sided_chain(vec![splitter()], false);
    both_bands(&mut plain, modules[0]);
    let mut governed = plain.clone();
    let governing = plain.governings().next().unwrap().0;
    plain.ungovern(governing).unwrap();
    let _ = processor;
    let (want, got) = (render(&plain, CONFIG, &[9600], &[]), render(&governed, CONFIG, &[9600], &[]));
    assert!(want.left.iter().any(|&x| x.abs() > 0.5));
    for (k, (got, want)) in got.both().iter().zip(want.both()).enumerate() {
        assert!((got - want).abs() < 1e-4, "sample {k}: {got} for {want}");
    }
    // The side instead is another module built, and the same sound here.
    let before = mid_sided::shape(&governed, modules[0]).unwrap();
    choose(&mut governed, processor, "process", "side");
    let after = mid_sided::shape(&governed, modules[0]).unwrap();
    assert!(!before.side && after.side && before.stamp() != after.stamp());
    let got = render(&governed, CONFIG, &[9600], &[]);
    for (k, (got, want)) in got.both().iter().zip(want.both()).enumerate() {
        assert!((got - want).abs() < 1e-4, "sample {k}: {got} for {want}");
    }
}

#[test]
fn a_mid_side_processor_on_both_parts_has_a_copy_work_on_each() {
    let near = |got: &[f32], want: &[f32], scale: f32| {
        for (k, (&got, &want)) in got.iter().zip(want).enumerate().skip(100) {
            assert!((got - want * scale).abs() < 1e-5, "sample {k}: {got} for {}", want * scale);
        }
    };
    let (plain, ..) = mid_sided_chain(Vec::new(), false);
    let dry = render(&plain, CONFIG, &[4800], &[]);
    // A gain of 1 on both parts changes nothing, and two gains at a half in a row leave a
    // quarter of each: the sound, on the left alone.
    let (mut patch, _, processor) = mid_sided_chain(vec![gain(1.0)], false);
    choose(&mut patch, processor, "process", "both");
    assert_eq!(patch.spec(processor).unwrap().governs(), Some(Governs::Parts));
    let out = render(&patch, CONFIG, &[4800], &[]);
    near(&out.left, &dry.left, 1.0);
    near(&out.right, &dry.left, 0.0);
    let (mut patch, modules, processor) = mid_sided_chain(vec![gain(0.5), gain(0.5)], false);
    choose(&mut patch, processor, "process", "both");
    let out = render(&patch, CONFIG, &[4800], &[]);
    near(&out.left, &dry.left, 0.25);
    near(&out.right, &dry.left, 0.0);
    // Its output says the part: a modulation of the first gain's amplitude from it, from 4 to
    // 0, is 4 in the mid's copy and 0 in the side's. The mid whole and no side: half on both.
    let side = patch.spec(processor).unwrap().outputs().iter().position(|output| output.name == "side").unwrap();
    let made = patch.modulate(processor.port(side), modules[0].port(Gain::AMPLITUDE), 4.0, 0.0).unwrap();
    let out = render(&patch, CONFIG, &[4800], &[]);
    near(&out.left, &dry.left, 0.5);
    near(&out.right, &dry.left, 0.5);
    // The other way round, from 0 to 4: the side whole and no mid.
    patch.set_rest(made.modulation.port(1), 0.0).unwrap();
    patch.set_rest(made.modulation.port(2), 4.0).unwrap();
    let out = render(&patch, CONFIG, &[4800], &[]);
    near(&out.left, &dry.left, 0.5);
    near(&out.right, &dry.left, -0.5);
    // Saved and loaded, and however played.
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::save(&patch, None)).unwrap();
    assert_same_bits(&render(&loaded, CONFIG, &[4800], &[]).both(), &out.both());
    the_same_however_played(&patch, &[], 3000);
    // One part alone has no output, so it is refused while the output is connected.
    let alone = patch.spec(processor).unwrap().with_setting("process", &SettingChange::Choice(1)).unwrap();
    assert!(alone.outputs().is_empty());
    assert_eq!(patch.replace(processor, alone).map(drop), Err(EditError::DifferentPorts));
}

#[test]
fn a_mid_sided_patch_however_played_and_saved() {
    let (mut patch, [_, clip, _, gain]) = clipped();
    let processor = patch.add(MidSideProcessor { side: true, both: false });
    patch.govern(processor, clip).unwrap();
    patch.govern(processor, gain).unwrap();
    assert_eq!(patch.spec(processor).unwrap().governs(), Some(Governs::Part { side: true }));
    let whole = the_same_however_played(&patch, &NOTES, 5000);
    let (plain, _) = clipped();
    assert_ne!(render(&plain, CONFIG, &[5000], &NOTES).both(), whole);
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::save(&patch, None)).unwrap();
    assert_same_bits(&render(&loaded, CONFIG, &[5000], &NOTES).both(), &whole);
    // With a compander and an undersampler on the same modules besides, it is around them: the
    // patch's sound is all mid, so they are heard once it is the mid that is worked on.
    choose(&mut patch, processor, "process", "mid");
    let compander = patch.add(Compander::default());
    let under = undersampler(&mut patch, 3, false);
    for meta in [compander, under] {
        patch.govern(meta, clip).unwrap();
        patch.govern(meta, gain).unwrap();
    }
    assert_ne!(the_same_however_played(&patch, &NOTES, 5000), whole);
    // A metamodule is not so processed.
    assert_eq!(patch.govern(processor, compander), Err(EditError::NothingToGovern));
}

/// An autostack of `count` copies in `mode`.
fn autostack(patch: &mut Document, count: i64, mode: &str) -> ModuleId {
    let stack = patch.add(Stacker::default());
    set(patch, stack, "count", SettingChange::Whole(count));
    choose(patch, stack, "mode", mode);
    stack
}

/// A new hard clipper.
fn clipper(patch: &mut Document) -> ModuleId {
    let name = patch.first_free_name("distortion");
    patch.add_named((calmsynth_engine::kinds::by_key("distortion").unwrap().make)(), name)
}

/// A sine at 220 Hz through the modules of `chain`, each a gain at that amplitude or, for
/// nothing, a clipper, into the output: the patch and the modules.
fn through(chain: &[Option<f32>]) -> (Document, Vec<ModuleId>) {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(220.0));
    let mut last = sine;
    let mut modules = Vec::new();
    for &link in chain {
        let module = match link {
            Some(amplitude) => patch.add(Gain { amplitude }),
            None => clipper(&mut patch),
        };
        patch.connect(last.port(0), module.port(0)).unwrap();
        modules.push(module);
        last = module;
    }
    let output = patch.output();
    patch.connect(last.port(0), output.port(0)).unwrap();
    (patch, modules)
}

fn rendered(patch: &Document) -> Vec<f32> {
    render(patch, CONFIG, &[4800], &[]).both()
}

#[test]
fn an_autostack_in_a_row_is_each_module_so_many_times_over() {
    // A gain of 2 and a clipper, each three times: as six modules, the gains first.
    let (mut patch, modules) = through(&[Some(2.0), None]);
    let stack = autostack(&mut patch, 3, "serial");
    patch.govern(stack, modules[0]).unwrap();
    patch.govern(stack, modules[1]).unwrap();
    let (six, _) = through(&[Some(2.0), Some(2.0), Some(2.0), None, None, None]);
    assert_same_bits(&rendered(&patch), &rendered(&six));
    // One module so stacked is as the module's own autostack setting has it.
    let (mut by_setting, modules) = through(&[Some(2.0), None]);
    by_setting.set_stacked(modules[1], 3).unwrap();
    let (mut by_metamodule, modules) = through(&[Some(2.0), None]);
    let stack = autostack(&mut by_metamodule, 3, "serial");
    by_metamodule.govern(stack, modules[1]).unwrap();
    assert_same_bits(&rendered(&by_metamodule), &rendered(&by_setting));
    // A count of 1 is the patch as it is, and stacks nothing.
    set(&mut by_metamodule, stack, "count", SettingChange::Whole(1));
    assert!(by_metamodule.with_stacks().is_none());
}

#[test]
fn an_autostack_in_turn_is_the_run_so_many_times_over() {
    let (mut patch, modules) = through(&[Some(2.0), None]);
    let stack = autostack(&mut patch, 3, "alternating serial");
    patch.govern(stack, modules[0]).unwrap();
    patch.govern(stack, modules[1]).unwrap();
    let (six, _) = through(&[Some(2.0), None, Some(2.0), None, Some(2.0), None]);
    let in_turn = rendered(&patch);
    assert_same_bits(&in_turn, &rendered(&six));
    // Which is not what a row of each is.
    choose(&mut patch, stack, "mode", "serial");
    assert_ne!(rendered(&patch), in_turn);
    // In the patch as played each module is three, itself the first, and the autostack governs
    // nothing; the patch's own is as it was.
    choose(&mut patch, stack, "mode", "alternating serial");
    let played = patch.with_stacks().unwrap();
    assert_eq!(played.modules().count(), patch.modules().count() + 4);
    assert_eq!(played.copies().iter().filter(|(of, _)| *of == modules[0]).count(), 2);
    assert!(played.module(modules[0]).is_some() && played.governings().next().is_none());
    assert!(patch.copies().is_empty() && patch.governings().count() == 2);
}

/// The input of `module` called `name`.
fn input(patch: &Document, module: ModuleId, name: &str) -> usize {
    patch.module(module).unwrap().inputs().iter().position(|input| input.name == name).unwrap()
}

/// A constant at 1 that an autostack of three copies in `mode` stacks, its value times its copy's
/// number, so 1, 2, and 3, moving `gain`'s amplitude along a line from nothing at 0 to 1 at 1, by a
/// connection that multiplies: the patch's gain at rest times the constant's value.
fn moved_by_copies(patch: &mut Document, gain: ModuleId, mode: &str) -> (ModuleId, ModuleId) {
    let constant = patch.add(Constant::default());
    let stack = autostack(patch, 3, mode);
    patch.govern(stack, constant).unwrap();
    let k = function(patch, stack, "k");
    calmsynth_engine::gestures::connect(patch, stack.port(k), constant.port(Constant::VALUE)).unwrap();
    let made = patch.modulate(constant.port(0), gain.port(Gain::AMPLITUDE), 0.0, 1.0).unwrap();
    set(patch, made.modulation, "lowest", SettingChange::Number(0.0));
    set(patch, made.modulation, "highest", SettingChange::Number(1.0));
    patch.set_combines(made.to.id, calmsynth_engine::Combines::Multiplies).unwrap();
    (stack, constant)
}

#[test]
fn a_modulator_stacked_with_what_it_moves_moves_copy_by_copy() {
    // Three gains at 1 side by side, each moved by its own copy of the constant, 1, 2, and 3:
    // six times the one gain, where the first copy moving all three were three times, and the
    // three added moving all three eighteen.
    let (plain, _) = through(&[Some(1.0)]);
    let (mut patch, modules) = through(&[Some(1.0)]);
    let (stack, constant) = moved_by_copies(&mut patch, modules[0], "parallel");
    patch.govern(stack, modules[0]).unwrap();
    assert!(close(&rendered(&plain), &rendered(&patch), 6.0));
    // The modulation between them is copied with them, and nothing sums the constant.
    let played = patch.with_stacks().unwrap();
    assert_eq!(played.modules().filter(|(_, spec)| spec.is_modulation()).count(), 3);
    assert_eq!(played.modules().filter(|(_, spec)| spec.name() == "stack sum").count(), 1);
    // In a row, three gains one after another, each by its own: 1 * 2 * 3.
    choose(&mut patch, stack, "mode", "serial");
    assert!(close(&rendered(&plain), &rendered(&patch), 6.0));
    let _ = constant;
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::save(&patch, None)).unwrap();
    assert_same_bits(&rendered(&loaded), &rendered(&patch));
    the_same_however_played(&patch, &[], 3000);
}

#[test]
fn what_a_stacked_modulator_gives_outside_the_stack_is_the_autostacks_to_say() {
    // The constant alone stacked, moving a gain that is not: its first copy, 1, unless told its
    // three added, 6, or their mean, 2.
    let (plain, _) = through(&[Some(1.0)]);
    let (mut patch, modules) = through(&[Some(1.0)]);
    let (stack, _) = moved_by_copies(&mut patch, modules[0], "parallel");
    assert!(close(&rendered(&plain), &rendered(&patch), 1.0));
    for mode in ["parallel", "parallel average", "serial"] {
        choose(&mut patch, stack, "mode", mode);
        choose(&mut patch, stack, "outside hears", "total");
        assert!(close(&rendered(&plain), &rendered(&patch), 6.0), "{mode}");
        choose(&mut patch, stack, "outside hears", "average");
        assert!(close(&rendered(&plain), &rendered(&patch), 2.0), "{mode}");
    }
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::save(&patch, None)).unwrap();
    assert_same_bits(&rendered(&loaded), &rendered(&patch));
    the_same_however_played(&patch, &[], 3000);
    choose(&mut patch, stack, "outside hears", "first copy");
    assert!(close(&rendered(&plain), &rendered(&patch), 1.0));
}

#[test]
fn a_stacked_modules_minimixer_is_each_copys() {
    // A gain whose minimixer is in use is stacked as any other: four at a quarter side by side,
    // each with its output at a half, are a half of the one at 1.
    let (plain, _) = through(&[Some(1.0)]);
    let (mut patch, modules) = through(&[Some(0.25)]);
    let out = input(&patch, modules[0], "minimixer output amplitude");
    patch.set_rest(modules[0].port(out), 0.5).unwrap();
    assert!(patch.minimixer_in_use(modules[0]).is_some());
    let stack = autostack(&mut patch, 4, "parallel");
    patch.govern(stack, modules[0]).unwrap();
    assert!(close(&rendered(&plain), &rendered(&patch), 0.5));
    // A function reaches a copy's minimixer: each copy's output times its number, 1 + 2 + 3 + 4.
    let k = function(&mut patch, stack, "k");
    calmsynth_engine::gestures::connect(&mut patch, stack.port(k), modules[0].port(out)).unwrap();
    assert!(close(&rendered(&plain), &rendered(&patch), 1.25));
    // In a row each copy has its own: three gains of 2, each with its output at a half, are 1.
    let (mut patch, modules) = through(&[Some(2.0)]);
    patch.set_rest(modules[0].port(out), 0.5).unwrap();
    let stack = autostack(&mut patch, 3, "serial");
    patch.govern(stack, modules[0]).unwrap();
    assert!(close(&rendered(&plain), &rendered(&patch), 1.0));
    // And a rest of it set while playing reaches every copy's.
    let rest = Event { at: 1000, played: Played::Rest { input: modules[0].port(out), value: 1.0 } };
    let moved = render(&patch, CONFIG, &[4800], &[rest]).both();
    let (eight, _) = through(&[Some(8.0)]);
    let (moved, eight) = (&moved[4000..4800], &rendered(&eight)[4000..4800]);
    assert!(close(eight, moved, 1.0));
    the_same_however_played(&patch, &[rest], 3000);
}

#[test]
fn the_copies_of_a_stack_draw_at_random_apart() {
    // Noise stacked: two copies' mean is not the one's, as two of the same noise would be.
    let noisy = |count: i64| {
        let mut patch = Document::new();
        let noise = patch.add(Noise { colour: NoiseColour::White, stereo: false });
        let output = patch.output();
        patch.connect(noise.port(0), output.port(0)).unwrap();
        if count > 1 {
            let stack = autostack(&mut patch, count, "parallel average");
            patch.govern(stack, noise).unwrap();
        }
        patch
    };
    let heard = |patch: &Document| render(patch, CONFIG, &[4800], &NOTES).both();
    let (one, two) = (heard(&noisy(1)), heard(&noisy(2)));
    assert!(one.iter().any(|sample| sample.abs() > 0.01) && !close(&one, &two, 1.0));
    // Uncorrelated, their mean is about 3 dB under the one.
    let ratio = level_of(&two) / level_of(&one);
    assert!((0.6..0.8).contains(&ratio), "{ratio}");
    the_same_however_played(&noisy(3), &NOTES, 3000);
    // A Lorenz system stacked wanders its own way in each copy: the first copy, heard outside, is
    // the one not stacked, and the three added are not three of it.
    let wandering = |outside: Option<&str>| {
        let mut patch = Document::new();
        let lorenz = patch.add(Lorenz { speed: 400.0 });
        let output = patch.output();
        patch.connect(lorenz.port(Lorenz::X), output.port(0)).unwrap();
        if let Some(outside) = outside {
            let stack = autostack(&mut patch, 3, "serial");
            patch.govern(stack, lorenz).unwrap();
            choose(&mut patch, stack, "outside hears", outside);
        }
        patch
    };
    let alone = rendered(&wandering(None));
    assert_same_bits(&rendered(&wandering(Some("first copy"))), &alone);
    assert!(!close(&alone, &rendered(&wandering(Some("total"))), 3.0));
    the_same_however_played(&wandering(Some("average")), &[], 3000);
}

#[test]
fn an_autostack_side_by_side_adds_its_copies_or_takes_their_mean() {
    let (plain, _) = through(&[Some(0.25)]);
    let once = rendered(&plain);
    let (mut patch, modules) = through(&[Some(0.25)]);
    let stack = autostack(&mut patch, 4, "parallel");
    patch.govern(stack, modules[0]).unwrap();
    let added = rendered(&patch);
    assert!(once.iter().zip(&added).all(|(once, added)| (once * 4.0 - added).abs() < 1.0e-6));
    choose(&mut patch, stack, "mode", "parallel average");
    let mean = rendered(&patch);
    assert!(once.iter().zip(&mean).all(|(once, mean)| (once - mean).abs() < 1.0e-6));
    // A run side by side is the run for each copy: a gain into a clipper, four times, added.
    let (mut patch, modules) = through(&[Some(3.0), None]);
    let stack = autostack(&mut patch, 4, "parallel");
    patch.govern(stack, modules[0]).unwrap();
    patch.govern(stack, modules[1]).unwrap();
    let (single, _) = through(&[Some(3.0), None]);
    let (one, four) = (rendered(&single), rendered(&patch));
    assert!(one.iter().zip(&four).all(|(one, four)| (one * 4.0 - four).abs() < 1.0e-5));
}

#[test]
fn an_autostacked_patch_however_played_and_saved() {
    for mode in ["serial", "alternating serial", "parallel average"] {
        let (mut patch, [voice, clip, _, gain]) = clipped();
        let stack = autostack(&mut patch, 3, mode);
        patch.govern(stack, clip).unwrap();
        patch.govern(stack, gain).unwrap();
        let whole = the_same_however_played(&patch, &NOTES, 5000);
        let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::save(&patch, None)).unwrap();
        assert_same_bits(&render(&loaded, CONFIG, &[5000], &NOTES).both(), &whole);
        // An oscillator side by side, and a time multiplier and an undersampler on what is stacked.
        let other = autostack(&mut patch, 2, "parallel average");
        patch.govern(other, voice).unwrap();
        let under = undersampler(&mut patch, 2, false);
        patch.govern(under, clip).unwrap();
        let envelope = patch.modules().find(|(_, spec)| spec.name() == "envelope").map(|(id, _)| id).unwrap();
        let time = multiplier(&mut patch, 2.0);
        patch.govern(time, envelope).unwrap();
        the_same_however_played(&patch, &NOTES, 5000);
    }
    // What an autostack may not apply to.
    let (mut patch, _) = clipped();
    let stack = autostack(&mut patch, 2, "serial");
    let sum = patch.modules().find(|(_, spec)| spec.sums_voices()).map(|(id, _)| id).unwrap();
    assert_eq!(patch.govern(stack, sum), Err(EditError::NothingToGovern));
    assert_eq!(patch.govern(stack, patch.output()), Err(EditError::NothingToGovern));
}

#[test]
fn a_rest_set_while_playing_reaches_every_copy() {
    let (mut patch, modules) = through(&[Some(0.5)]);
    let stack = autostack(&mut patch, 3, "serial");
    patch.govern(stack, modules[0]).unwrap();
    let (three, gains) = through(&[Some(0.5), Some(0.5), Some(0.5)]);
    let rest =
        |module: ModuleId| Event { at: 1000, played: Played::Rest { input: module.port(Gain::AMPLITUDE), value: 1.5 } };
    let stacked = render(&patch, CONFIG, &[4800], &[rest(modules[0])]).both();
    let by_hand = render(&three, CONFIG, &[4800], &[rest(gains[0]), rest(gains[1]), rest(gains[2])]).both();
    assert_same_bits(&stacked, &by_hand);
    assert_ne!(stacked, rendered(&patch));
}

/// Gives an autostack one more function, of `formula`, and says which output it is.
fn function(patch: &mut Document, stack: ModuleId, formula: &str) -> usize {
    let count = patch.module(stack).unwrap().outputs().len();
    set(patch, stack, "functions", SettingChange::Whole(count as i64 + 1));
    let about = calmsynth_engine::settings::FormulaAbout::Copies;
    let table = calmsynth_patchfile::formula_table(formula, about).unwrap();
    let name = format!("function {} formula", count + 1);
    set(patch, stack, &name, calmsynth_patchfile::formula_change(formula, about, table));
    count
}

fn close(a: &[f32], b: &[f32], times: f32) -> bool {
    a.iter().zip(b).all(|(a, b)| (a * times - b).abs() < 1.0e-5)
}

#[test]
fn an_autostacks_function_multiplies_an_input_for_each_copy() {
    // Four gains at a quarter side by side, each copy's amplitude times its number: 1 + 2 + 3 + 4
    // quarters, ten times one.
    let (plain, _) = through(&[Some(0.25)]);
    let (mut patch, modules) = through(&[Some(0.25)]);
    let stack = autostack(&mut patch, 4, "parallel");
    patch.govern(stack, modules[0]).unwrap();
    let k = function(&mut patch, stack, "k");
    calmsynth_engine::gestures::connect(&mut patch, stack.port(k), modules[0].port(Gain::AMPLITUDE)).unwrap();
    // It is connected straight, multiplying, by no modulation.
    let (_, made) = patch.connections().find(|(_, c)| c.from.module == stack).unwrap();
    assert_eq!((made.to, made.combines), (modules[0].port(Gain::AMPLITUDE), calmsynth_engine::Combines::Multiplies));
    assert!(close(&rendered(&plain), &rendered(&patch), 10.0));
    // The module: two gains in turn, twice, the second's amplitude times 3: 0.5 * 1.5 twice over.
    let (plain, _) = through(&[Some(0.5)]);
    let (mut patch, modules) = through(&[Some(0.5), Some(0.5)]);
    let stack = autostack(&mut patch, 2, "alternating serial");
    patch.govern(stack, modules[0]).unwrap();
    patch.govern(stack, modules[1]).unwrap();
    let m = function(&mut patch, stack, "2 * m - 1");
    for &module in &modules {
        calmsynth_engine::gestures::connect(&mut patch, stack.port(m), module.port(Gain::AMPLITUDE)).unwrap();
    }
    assert!(close(&rendered(&plain), &rendered(&patch), 2.0 * 0.75 * 0.75));
    // In a row the module is still its place in the run: 0.5 twice, then 1.5 twice.
    choose(&mut patch, stack, "mode", "serial");
    assert!(close(&rendered(&plain), &rendered(&patch), 2.0 * 0.5 * 0.5 * 1.5 * 1.5));
    // Both: the second copy of the second module alone is times 4.
    let both = function(&mut patch, stack, "1 + 3 * (k - 1) * (m - 1)");
    calmsynth_engine::gestures::connect(&mut patch, stack.port(both), modules[1].port(Gain::AMPLITUDE)).unwrap();
    assert!(close(&rendered(&plain), &rendered(&patch), 2.0 * 0.5 * 0.5 * 1.5 * 1.5 * 4.0));
    // Saved and loaded, formulas and all.
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::save(&patch, None)).unwrap();
    assert_same_bits(&rendered(&loaded), &rendered(&patch));
    the_same_however_played(&patch, &[], 3000);
}

#[test]
fn an_autostacks_function_has_the_count() {
    // Gains at 1 side by side, each copy's amplitude k / n: (1 + ... + n) / n, half of n + 1,
    // whatever the count, and worked out anew as the count changes with nothing typed again.
    let (plain, _) = through(&[Some(1.0)]);
    let (mut patch, modules) = through(&[Some(1.0)]);
    let stack = autostack(&mut patch, 4, "parallel");
    patch.govern(stack, modules[0]).unwrap();
    let share = function(&mut patch, stack, "k / n");
    calmsynth_engine::gestures::connect(&mut patch, stack.port(share), modules[0].port(Gain::AMPLITUDE)).unwrap();
    assert!(close(&rendered(&plain), &rendered(&patch), 2.5));
    set(&mut patch, stack, "count", SettingChange::Whole(7));
    assert!(close(&rendered(&plain), &rendered(&patch), 4.0));
    // An even spread from 0 to 1: three copies at 0, a half, and 1.
    let spread = function(&mut patch, stack, "(k - 1) / (n - 1)");
    set(&mut patch, stack, "count", SettingChange::Whole(3));
    let spec = patch.spec(stack).unwrap();
    let made = &spec.as_stacker().unwrap().functions[spread];
    assert_eq!([made.at(0, 0, 3), made.at(1, 0, 3), made.at(2, 0, 3)], [0.0, 0.5, 1.0]);
    assert_eq!([made.at(0, 0, 5), made.at(1, 0, 5), made.at(4, 0, 5)], [0.0, 0.25, 1.0]);
    // Saved and loaded, and however played.
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::save(&patch, None)).unwrap();
    assert_same_bits(&rendered(&loaded), &rendered(&patch));
    the_same_however_played(&patch, &[], 3000);
}

#[test]
fn an_autostacks_function_elsewhere_changes_nothing() {
    // Connected to a module the autostack does not apply to, or with nothing stacked, it is 1.
    let (plain, _) = through(&[Some(0.5)]);
    let (mut patch, modules) = through(&[Some(0.5)]);
    let stack = autostack(&mut patch, 3, "serial");
    let k = function(&mut patch, stack, "k + 7");
    calmsynth_engine::gestures::connect(&mut patch, stack.port(k), modules[0].port(Gain::AMPLITUDE)).unwrap();
    assert_same_bits(&rendered(&patch), &rendered(&plain));
    // A formula names k, m, and n, and nothing else.
    let about = calmsynth_engine::settings::FormulaAbout::Copies;
    assert!(calmsynth_patchfile::formula_table("x + 1", about).is_err());
    assert!(calmsynth_patchfile::formula_table("1 / (k - 3)", about).unwrap_err().to_string().contains("k = 3"));
    assert_eq!(calmsynth_patchfile::formula_table("2 ^ (k / 12)", about).unwrap().len(), 64 * 16 * 64);
    // Not a number at a copy there is, refused; at a count of 1, which stacks nothing, it is not.
    let refused = calmsynth_patchfile::formula_table("1 / (n - k)", about).unwrap_err().to_string();
    assert!(refused.contains("k = 2, m = 1, n = 2"), "{refused}");
    assert!(calmsynth_patchfile::formula_table("(k - 1) / (n - 1)", about).is_ok());
    // Fewer functions: the last goes, and what it was connected to with it.
    let lost = patch.spec(stack).unwrap().with_setting("functions", &SettingChange::Whole(0)).unwrap();
    assert_eq!(patch.replace(stack, lost), Err(EditError::DifferentPorts));
}

#[test]
fn a_wavetable_oscillator_is_stacked_side_by_side_with_its_copies_apart() {
    // Three of the oscillator a new patch has, each a fifth of a semitone above the last.
    let mut patch = calmsynth_editing::default_patch();
    let voice = patch.modules().find(|(_, spec)| spec.name() == "wavetable").map(|(id, _)| id).unwrap();
    let pitch = patch.module(voice).unwrap().inputs().iter().position(|input| input.name == "pitch").unwrap();
    let stack = autostack(&mut patch, 3, "parallel average");
    patch.govern(stack, voice).unwrap();
    let alike = the_same_however_played(&patch, &NOTES, 5000);
    // Identical copies averaged are the one.
    let plain = render(&calmsynth_editing::default_patch(), CONFIG, &[5000], &NOTES).both();
    assert!(plain.iter().zip(&alike).all(|(one, three)| (one - three).abs() < 1.0e-5));
    let detune = function(&mut patch, stack, "2 ^ ((k - 1) / 60)");
    calmsynth_engine::gestures::connect(&mut patch, stack.port(detune), voice.port(pitch)).unwrap();
    let apart = the_same_however_played(&patch, &NOTES, 5000);
    assert_ne!(apart, alike);
}
