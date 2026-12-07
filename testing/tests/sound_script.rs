//! The sound script kit (engine/src/modules/kits/sound_script.rs; docs/foley.md): a note plays
//! its script as the scene alone plays it, to the bit, and the same again at the next note; a
//! point moved is heard where it is moved to; a voice is held while anything of its script is
//! still to come; and a part given more or fewer points, a point split, and a point taken out
//! carry every other point's rests with them.

use std::sync::Arc;

use calmsynth_dsp::foley::scene::{Curve, Kind, OWN, Scene};
use calmsynth_dsp::material::Material;
use calmsynth_dsp::shape::Shape;
use calmsynth_engine::modules::{ScriptPart, ScriptPoint, SoundScript};
use calmsynth_engine::settings::{Reshape, SettingChange};
use calmsynth_engine::{Document, EditError, EngineConfig, Event, ModuleId, ModuleSpec, Played, gestures};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

/// A kit alone, its output the patch's.
fn alone(kit: SoundScript) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let module = patch.add(kit);
    patch.connect(module.port(SoundScript::AUDIO), patch.output().port(0)).unwrap();
    (patch, module)
}

fn pressed(key: u8, at: usize) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

fn released(key: u8, at: usize) -> Event {
    Event { at, played: Played::Released { key } }
}

/// Changes a setting as the editing side does: by the change that moves inputs where it is one.
fn set(patch: &mut Document, module: ModuleId, name: &str, change: SettingChange) -> Result<(), EditError> {
    if gestures::change_setting_moving(patch, module, name, &change)? {
        return Ok(());
    }
    let spec = patch.spec(module).unwrap();
    let changed = spec.with_setting(name, &change)?;
    let forgotten = spec.forgets_rests(name, &change);
    gestures::change_spec(patch, module, changed)?;
    for port in forgotten {
        patch.forget_rest(module.port(port));
    }
    Ok(())
}

fn fires(time: f32) -> ScriptPoint {
    ScriptPoint { time, to: 0.0, sets: None, curve: Curve::Held }
}

/// A board knocked at once, and a brass casing let fall at 0.3 s.
fn knock_and_casing() -> SoundScript {
    let mut board = ScriptPart::new(Kind::Struck);
    board.points = vec![fires(0.0)];
    let mut casing = ScriptPart::new(Kind::Dropped);
    (casing.shape, casing.material, casing.size, casing.thickness) = (Shape::Tube, Material::Brass, 0.99, 0.3);
    (casing.meets, casing.mass, casing.radius, casing.knock, casing.held) = (Material::Concrete, 4.0, 0.5, 1.0, 0.0);
    casing.values[OWN + 2] = 0.5;
    casing.points = vec![fires(0.3)];
    SoundScript::new().with_parts(vec![board, casing])
}

#[test]
fn a_note_plays_its_script_as_the_scene_alone_does_and_the_next_note_the_same() {
    let kit = knock_and_casing();
    let mut scene = Scene::new(CONFIG.sample_rate, &kit.scene());
    let alone_left: Vec<f32> = (0..96_000).map(|_| scene.next()[0]).collect();
    let (patch, _) = alone(kit);
    // The next note once the casing has rung out, six seconds on.
    let played = [pressed(60, 0), released(60, 4800), pressed(62, 288_000)];
    let out = render(&patch, CONFIG, &[384_000], &played);
    assert!(out.left.iter().any(|x| x.abs() > 1e-3), "it sounds");
    assert_same_bits(&out.left[..96_000], &alone_left);
    assert_same_bits(&out.left[288_000..], &alone_left);
    let split = render(&patch, CONFIG, &[100; 3840], &played);
    assert_same_bits(&out.left, &split.left);
    assert_same_bits(&out.right, &split.right);
}

#[test]
fn a_voice_is_held_while_its_casing_is_in_the_air_though_its_key_is_up() {
    // Let fall at 0.3 s from a metre, it lands 0.45 s on, long after the knock has died and
    // the key come up.
    let (patch, _) = alone(knock_and_casing());
    let out = render(&patch, CONFIG, &[96_000], &[pressed(60, 0), released(60, 2400)]);
    let quiet = out.left[24_000..33_000].iter().all(|x| x.abs() < 1e-6);
    let lands = out.left[36_000..40_000].iter().any(|x| x.abs() > 1e-3);
    assert!(quiet && lands, "the casing lands at three quarters of a second");
}

#[test]
fn a_point_moved_by_its_rest_is_heard_where_it_is_moved_to() {
    let first = |patch: &Document| {
        let out = render(patch, CONFIG, &[48_000], &[pressed(60, 0)]);
        out.left.iter().position(|x| *x != 0.0).unwrap()
    };
    let (mut patch, module) = alone(SoundScript::new());
    let at_once = first(&patch);
    patch.set_rest(module.port(SoundScript::time(0)), 0.25).unwrap();
    assert_eq!(first(&patch) - at_once, 12_000);
}

#[test]
fn a_part_given_points_moves_the_points_after_it_with_their_rests() {
    let (mut patch, module) = alone(knock_and_casing());
    // The casing's point is the second of all, and rests at 0.3 s; moved in the patch to 0.4.
    patch.set_rest(module.port(SoundScript::time(1)), 0.4).unwrap();
    set(&mut patch, module, "part 1 points", SettingChange::Whole(3)).unwrap();
    let kit = patch.spec(module).unwrap();
    assert_eq!(kit.own_inputs().len(), SoundScript::time(0) + 2 * 4);
    assert_eq!(patch.rest(module.port(SoundScript::time(3))), Some(0.4), "the casing's point is the fourth now");
    // The board's new points are half a second apart after its first.
    assert_eq!(patch.rest(module.port(SoundScript::time(1))), Some(0.5));
    assert_eq!(patch.rest(module.port(SoundScript::time(2))), Some(1.0));
    set(&mut patch, module, "part 1 points", SettingChange::Whole(0)).unwrap();
    assert_eq!(patch.rest(module.port(SoundScript::time(0))), Some(0.4));
    assert_eq!(set(&mut patch, module, "part 1 points", SettingChange::Whole(257)), Err(EditError::OutOfRange));
}

#[test]
fn a_point_is_split_and_taken_out_and_the_others_keep_their_places() {
    let (mut patch, module) = alone(knock_and_casing());
    gestures::reshape(&mut patch, module, Reshape::Split(0)).unwrap();
    let times: Vec<f32> = (0..3).map(|k| patch.rest(module.port(SoundScript::time(k))).unwrap()).collect();
    assert_eq!(times, [0.0, 0.5, 0.3], "a firing with none after it is split half a second on");
    gestures::reshape(&mut patch, module, Reshape::Remove(0)).unwrap();
    let times: Vec<f32> = (0..2).map(|k| patch.rest(module.port(SoundScript::time(k))).unwrap()).collect();
    assert_eq!(times, [0.5, 0.3]);
    assert_eq!(gestures::reshape(&mut patch, module, Reshape::Remove(7)), Err(EditError::NoSuchPoint));
}

#[test]
fn a_part_made_another_kind_has_that_kind_s_values_and_its_points_set_what_it_has() {
    let (mut patch, module) = alone(SoundScript::new());
    patch.set_rest(module.port(SoundScript::value(0, OWN)), 3.0).unwrap();
    set(&mut patch, module, "part 1 kind", SettingChange::Choice(4)).unwrap();
    let kit = patch.spec(module).unwrap();
    let inputs = kit.inputs();
    assert_eq!(inputs[SoundScript::value(0, OWN)].name, "part 1 speed");
    assert_eq!(patch.rest(module.port(SoundScript::value(0, OWN))), Some(0.5), "a ball rolling, not the blow's 3 m/s");
    // What fired a struck thing sets a rolling one's level, as rolling does not fire.
    let sets = kit.settings().into_iter().find(|setting| setting.name == "part 1 point 1 action").unwrap();
    assert!(format!("{:?}", sets.value).contains("chosen: 0") && format!("{:?}", sets.value).contains("\"level\""));
    let _: Arc<dyn ModuleSpec> = kit;
}

#[test]
fn a_patch_saved_when_the_surroundings_and_a_part_s_point_were_both_its_place_loads() {
    // As the kit was saved on its first day: the setting "place", and each part's "place".
    let mut kit = knock_and_casing();
    kit.place = 2;
    let mut rolling = ScriptPart::new(Kind::Rolling);
    rolling.values[OWN + 6] = 0.8;
    kit.parts.push(rolling);
    let (mut patch, module) = alone(kit);
    patch.set_rest(module.port(SoundScript::value(0, OWN + 1)), 0.6).unwrap();
    let text = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&patch, None));
    assert!(text.contains("\"surroundings\"") && text.contains("part 1 strike point") && text.contains("part 3 contact point"));
    let before = text
        .replace("\"surroundings\"", "\"place\"")
        .replace("part 1 strike point", "part 1 place")
        .replace("part 3 contact point", "part 3 place");
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&before).unwrap()).unwrap();
    let (id, spec) = loaded.modules().find(|(_, spec)| spec.name() == "sound script").unwrap();
    let surroundings = spec.settings().into_iter().find(|setting| setting.name == "surroundings").unwrap();
    assert!(format!("{:?}", surroundings.value).contains("chosen: 2"));
    assert_eq!(loaded.rest(id.port(SoundScript::value(0, OWN + 1))), Some(0.6));
    assert_eq!(loaded.rest(id.port(SoundScript::value(2, OWN + 6))), Some(0.8));
}

/// Where each knock begins, in seconds to the hundredth: where the sound comes within a third
/// of its loudest, having been under that for 50 ms.
fn knocks(out: &[f32]) -> Vec<f64> {
    let peak = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    let mut knocks = Vec::new();
    let mut quiet = usize::MAX;
    for (n, x) in out.iter().enumerate() {
        if x.abs() > peak / 3.0 {
            if quiet >= 2400 {
                knocks.push((n as f64 / 480.0).round() / 100.0);
            }
            quiet = 0;
        } else {
            quiet = quiet.saturating_add(1);
        }
    }
    knocks
}

/// A small damped bar knocked 0.1 s into a script half a second long, close by.
fn knocked() -> (Document, ModuleId) {
    let mut bar = ScriptPart::new(Kind::Struck);
    (bar.shape, bar.size, bar.thickness, bar.held) = (Shape::Bar, 10.0, 10.0, 200.0);
    bar.points = vec![fires(0.1)];
    let (mut patch, module) = alone(SoundScript::new().with_parts(vec![bar]));
    patch.set_rest(module.port(SoundScript::LENGTH), 0.5).unwrap();
    patch.set_rest(module.port(SoundScript::value(0, 3)), 0.0).unwrap();
    (patch, module)
}

#[test]
fn a_script_loops_while_its_key_is_held_and_ends_as_its_setting_says() {
    let (mut patch, module) = knocked();
    let held = [pressed(60, 0), released(60, 60_000)];
    // Not looping, the key does nothing: one knock.
    assert_eq!(knocks(&render(&patch, CONFIG, &[144_000], &held).left), [0.1]);
    // Looping, the key up at 1.25 s: the loop it is in is played out, and no more.
    set(&mut patch, module, "loop", SettingChange::Choice(1)).unwrap();
    assert_eq!(knocks(&render(&patch, CONFIG, &[144_000], &held).left), [0.1, 0.6, 1.1]);
    // Released 1.05 s in, before that loop's knock, and ending at once: it does not come.
    set(&mut patch, module, "loop ends", SettingChange::Choice(1)).unwrap();
    let early = [pressed(60, 0), released(60, 50_400)];
    assert_eq!(knocks(&render(&patch, CONFIG, &[144_000], &early).left), [0.1, 0.6]);
    // By its count, whatever the key does; and there and back.
    set(&mut patch, module, "loop ends", SettingChange::Choice(2)).unwrap();
    set(&mut patch, module, "loop count", SettingChange::Whole(5)).unwrap();
    assert_eq!(knocks(&render(&patch, CONFIG, &[144_000], &early).left), [0.1, 0.6, 1.1, 1.6, 2.1]);
    set(&mut patch, module, "loop", SettingChange::Choice(3)).unwrap();
    assert_eq!(knocks(&render(&patch, CONFIG, &[144_000], &early).left), [0.1, 0.9, 1.1, 1.9, 2.1]);
    // By the clock.
    set(&mut patch, module, "loop", SettingChange::Choice(1)).unwrap();
    set(&mut patch, module, "loop ends", SettingChange::Choice(3)).unwrap();
    patch.set_rest(module.port(SoundScript::LOOP_TIME), 1.5).unwrap();
    assert_eq!(knocks(&render(&patch, CONFIG, &[144_000], &early).left), [0.1, 0.6, 1.1]);
    // Synced to a tempo twice the 120 that changes nothing, every time is half as long: the
    // script, its point, and how long it loops.
    patch.set_tempo_synced(module, true).unwrap();
    let fast = [Event { at: 0, played: Played::Tempo { bpm: 240.0 } }, pressed(60, 0), released(60, 50_400)];
    assert_eq!(knocks(&render(&patch, CONFIG, &[144_000], &fast).left), [0.05, 0.3, 0.55]);
    patch.set_tempo_synced(module, false).unwrap();
    // And the same whatever the host's blocks.
    let whole = render(&patch, CONFIG, &[144_000], &early);
    let split = render(&patch, CONFIG, &[100; 1440], &early);
    assert_same_bits(&whole.left, &split.left);
}

#[test]
fn a_part_that_goes_on_sounds_as_it_is_chosen_and_stops_at_the_script_s_length() {
    for kind in [2usize, 3, 4, 5, 6, 7, 9] {
        let (mut patch, module) = alone(SoundScript::new());
        set(&mut patch, module, "part 1 kind", SettingChange::Choice(kind)).unwrap();
        set(&mut patch, module, "part 1 points", SettingChange::Whole(0)).unwrap();
        patch.set_rest(module.port(SoundScript::LENGTH), 1.0).unwrap();
        let out = render(&patch, CONFIG, &[288_000], &[pressed(60, 0), released(60, 4800)]);
        let loud = |piece: &[f32]| piece.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(loud(&out.left[..48_000]) > 1e-4, "kind {kind} sounds with nothing set");
        assert!(loud(&out.left[240_000..]) < 1e-6, "kind {kind} has stopped: {}", loud(&out.left[240_000..]));
    }
}

#[test]
fn a_patch_saved_under_the_kit_s_first_names_loads() {
    let mut kit = knock_and_casing();
    let mut blast = ScriptPart::new(Kind::Blast);
    blast.points = vec![ScriptPoint { time: 0.5, to: 2.0, sets: Some(OWN), curve: Curve::Ratio }];
    let mut ball = ScriptPart::new(Kind::Rolling);
    (ball.flaw, ball.mass, ball.held) = (0.7, 263.0, 3.0);
    kit.parts.extend([blast, ball]);
    let (mut patch, module) = alone(kit);
    patch.set_rest(module.port(SoundScript::value(2, OWN)), 4.0).unwrap();
    patch.set_rest(module.port(SoundScript::value(3, OWN + 4)), 0.25).unwrap();
    let text = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&patch, None));
    let swaps = [
        ("part 3 point 1 action", "part 3 point 1 sets"),
        ("\"duration\"", "\"length\""),
        ("part 3 duration", "part 3 length"),
        ("\"exponential\"", "\"even in ratio\""),
        ("\"trigger\"", "\"fires\""),
        ("part 1 point 1 action", "part 1 point 1 sets"),
        ("part 4 flat spots", "part 4 flaw"),
        ("part 4 beating", "part 4 flaw"),
        ("part 4 striker mass", "part 4 mass"),
        ("part 4 damping", "part 4 held"),
        ("part 4 normalize", "part 4 even"),
        ("angle convention", "directions"),
    ];
    let mut before = text.clone();
    for (now, was) in swaps {
        assert!(before.contains(now), "{now} is saved");
        before = before.replace(now, was);
    }
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&before).unwrap()).unwrap();
    assert_eq!(calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&loaded, None)), text);
}

#[test]
fn a_part_is_named_and_its_name_is_saved_and_nothing_else_of_it_is_called_otherwise() {
    let (mut patch, module) = alone(knock_and_casing());
    set(&mut patch, module, "part 2 name", SettingChange::Text("  casing ".into())).unwrap();
    let kit = patch.spec(module).unwrap();
    let name = kit.settings().into_iter().find(|setting| setting.name == "part 2 name").unwrap();
    assert!(format!("{:?}", name.value).contains("\"casing\""), "{:?}", name.value);
    assert_eq!(name.category, "part 2");
    assert_eq!(kit.inputs()[SoundScript::value(1, OWN)].name, "part 2 height");
    let text = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&patch, None));
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&text).unwrap()).unwrap();
    assert_eq!(calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&loaded, None)), text);
    assert!(text.contains("casing"));
}
