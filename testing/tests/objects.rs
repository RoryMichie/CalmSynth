//! The object-based kit (engine/src/modules/kits/objects.rs; docs/object-based-kit.md): a note
//! striking its key's bar at its pitch, a harder note louder and brighter, glass shattered past its
//! strength and mended by the repair gate, a thrown ball heard to fall and bounce, each bounce
//! sooner than the last, and the kit the same in any blocks.

use calmsynth_dsp::material::Material;
use calmsynth_dsp::shape::Shape;
use calmsynth_dsp::world::{Hand, Motion, Role, Striker};
use calmsynth_engine::modules::objects::port;
use calmsynth_engine::modules::{LaunchMode, LauncherSettings, ObjectKit};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, Played};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const RATE: f64 = 48_000.0;

const CONFIG: EngineConfig = EngineConfig::at(RATE);

fn pressed(at: usize, key: u8, velocity: f32) -> Event {
    Event { at, played: Played::Pressed { key, velocity } }
}

fn released(at: usize, key: u8) -> Event {
    Event { at, played: Played::Released { key } }
}

/// The kit into the output.
fn patch_of(kit: ObjectKit) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let kit = patch.add(kit);
    let output = patch.output();
    patch.connect(kit.port(0), output.port(0)).unwrap();
    (patch, kit)
}

/// The level of `hertz` in `piece`, as an amplitude, by one bin under a Hann window.
fn level(piece: &[f32], hertz: f64) -> f64 {
    let (mut re, mut im, mut weight) = (0.0, 0.0, 0.0);
    let n = piece.len() as f64;
    for (k, &sample) in piece.iter().enumerate() {
        let window = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n).cos();
        let w = std::f64::consts::TAU * hertz * k as f64 / RATE;
        re += window * f64::from(sample) * w.cos();
        im += window * f64::from(sample) * w.sin();
        weight += window;
    }
    2.0 * (re * re + im * im).sqrt() / weight
}

/// The loudest frequency within 40 cents of `near`, a fiftieth of a cent at a time.
fn peak(piece: &[f32], near: f64) -> f64 {
    let mut best = near;
    for step in [2.0, 0.2, 0.02] {
        let centre = best;
        best = (-20..=20)
            .map(|s| centre * 2f64.powf(f64::from(s) * step / 1200.0))
            .max_by(|a, b| level(piece, *a).total_cmp(&level(piece, *b)))
            .unwrap();
    }
    best
}

fn energy(piece: &[f32]) -> f64 {
    piece.iter().map(|&x| f64::from(x) * f64::from(x)).sum()
}

fn seconds(s: f64) -> usize {
    (s * RATE) as usize
}

#[test]
fn a_note_strikes_its_key_s_bar_at_its_pitch() {
    let (patch, _) = patch_of(ObjectKit::new());
    let heard = render(&patch, CONFIG, &[seconds(1.0)], &[pressed(0, 69, 0.8)]).left;
    let piece = &heard[seconds(0.05)..seconds(0.6)];
    let found = peak(piece, 440.0);
    let cents = 1200.0 * (found / 440.0).log2();
    assert!(cents.abs() < 1.0, "{found} Hz, {cents} cents");
    // A free bar's second mode, 2.756 times up.
    let second = peak(piece, 440.0 * 2.756);
    assert!((1200.0 * (second / (440.0 * 2.756)).log2()).abs() < 5.0, "{second}");
}

#[test]
fn a_harder_note_is_louder_and_brighter() {
    let (patch, _) = patch_of(ObjectKit::new());
    let soft = render(&patch, CONFIG, &[seconds(0.5)], &[pressed(0, 57, 0.1)]).left;
    let hard = render(&patch, CONFIG, &[seconds(0.5)], &[pressed(0, 57, 1.0)]).left;
    let (soft, hard) = (&soft[seconds(0.02)..], &hard[seconds(0.02)..]);
    assert!(energy(hard) > 10.0 * energy(soft), "{} {}", energy(hard), energy(soft));
    // A faster blow is a shorter one, and rings the upper modes more beside the lowest.
    let bright = |piece: &[f32]| level(piece, 220.0 * 5.404) / level(piece, 220.0);
    assert!(bright(hard) > bright(soft), "{} {}", bright(hard), bright(soft));
}

/// A glass plate, 30 cm across and 4 mm thick, that breaks at 1 m/s, struck by a steel ball
/// from 0.5 m/s at the softest to 10 at the hardest.
fn glass() -> ObjectKit {
    ObjectKit::new()
        .with_object(0, Role::Placed, Shape::Plate, Material::Glass, 8, false)
        .resting(port::of_object(0, port::SIZE), 30.0)
        .resting(port::of_object(0, port::THICKNESS), 0.4)
        .resting(port::of_object(0, port::STRENGTH), 1.0)
        .resting(port::of_launcher(0, port::FASTEST), 10.0)
        .with_launcher(
            0,
            LauncherSettings {
                mode: LaunchMode::Strike,
                lowest: 0,
                highest: 127,
                object: 0,
                striker: Striker::Ball,
                material: Material::Steel,
                hand: Hand::Lifts,
                motion: Motion::ThereAndBack,
                striker_silent: false,
                short_of: false,
            },
        )
}

#[test]
fn glass_struck_past_its_strength_shatters_and_the_repair_gate_mends_it() {
    let lowest = Shape::Plate.lowest(0.3, 0.004, &Material::Glass.properties());
    let (patch, kit) = patch_of(glass());
    let soft_at = seconds(1.0);
    let after_soft = |heard: &[f32]| level(&heard[soft_at + seconds(0.01)..soft_at + seconds(0.4)], lowest);
    // Struck softly alone, it rings.
    let whole = render(&patch, CONFIG, &[seconds(1.5)], &[pressed(soft_at, 60, 0.0)]).left;
    // Shattered first, the soft blow finds nothing there.
    let shattered = render(
        &patch,
        CONFIG,
        &[seconds(1.5)],
        &[pressed(0, 60, 1.0), released(seconds(0.1), 60), pressed(soft_at, 60, 0.0)],
    )
    .left;
    assert!(after_soft(&shattered) < 0.1 * after_soft(&whole), "{} {}", after_soft(&shattered), after_soft(&whole));
    // Mended between, it rings again.
    let repair = calmsynth_engine::End { module: kit, port: port::REPAIR };
    let mended = render(
        &patch,
        CONFIG,
        &[seconds(1.5)],
        &[
            pressed(0, 60, 1.0),
            released(seconds(0.1), 60),
            Event { at: seconds(0.9), played: Played::Rest { input: repair, value: 1.0 } },
            pressed(soft_at, 60, 0.0),
        ],
    )
    .left;
    assert!(after_soft(&mended) > 0.5 * after_soft(&whole), "{} {}", after_soft(&mended), after_soft(&whole));
    // Its rest set to 1 and straight back to 0 at one sample, as the controller's Repair objects
    // sets it, mends it as well, though the rest never slides past 0.5.
    let pulsed = render(
        &patch,
        CONFIG,
        &[seconds(1.5)],
        &[
            pressed(0, 60, 1.0),
            released(seconds(0.1), 60),
            Event { at: seconds(0.9), played: Played::Rest { input: repair, value: 1.0 } },
            Event { at: seconds(0.9), played: Played::Rest { input: repair, value: 0.0 } },
            pressed(soft_at, 60, 0.0),
        ],
    )
    .left;
    assert!(after_soft(&pulsed) > 0.5 * after_soft(&whole), "{} {}", after_soft(&pulsed), after_soft(&whole));
}

#[test]
fn the_kits_outputs_pulse_as_glass_is_struck_and_shatters_and_its_damage_holds_until_mended() {
    // Each of object 1's outputs alone into the output.
    let heard = |part: usize, events: &[Event]| {
        let mut patch = Document::new();
        let kit = patch.add(glass());
        let output = patch.output();
        patch.connect(kit.port(port::output_of(0, part)), output.port(0)).unwrap();
        let repair = calmsynth_engine::End { module: kit, port: port::REPAIR };
        let events: Vec<Event> = events
            .iter()
            .map(|event| match event.played {
                Played::Rest { value, .. } => Event { at: event.at, played: Played::Rest { input: repair, value } },
                _ => *event,
            })
            .collect();
        render(&patch, CONFIG, &[seconds(1.5)], &events).left
    };
    let (damage, hit, broke) = (0, 1, 3);
    let soft = [pressed(0, 60, 0.0), released(seconds(0.1), 60)];
    let hard = [pressed(0, 60, 1.0), released(seconds(0.1), 60)];
    // A soft blow is a hit for a millisecond, and leaves it whole.
    let hits = heard(hit, &soft);
    let high: Vec<usize> = (0..hits.len()).filter(|&at| hits[at] > 0.5).collect();
    assert!(!high.is_empty() && high.len() <= 2 * seconds(0.001), "{}", high.len());
    assert!(heard(damage, &soft).iter().all(|&x| x == 0.0));
    assert!(heard(broke, &soft).iter().all(|&x| x == 0.0));
    // A hard one breaks it, and its damage holds.
    assert!(heard(broke, &hard).iter().any(|&x| x > 0.5));
    let broken = heard(damage, &hard);
    assert!(*broken.last().unwrap() > 0.5, "{}", broken.last().unwrap());
    // Until it is mended (the module a placeholder, replaced by the kit).
    let repair = calmsynth_engine::End { module: ModuleId::from_number(0), port: port::REPAIR };
    let mended = heard(
        damage,
        &[hard[0], hard[1], Event { at: seconds(1.0), played: Played::Rest { input: repair, value: 1.0 } }],
    );
    assert_eq!(*mended.last().unwrap(), 0.0);
}

#[test]
fn sidespin_curves_a_light_ball_right_and_its_opposite_left() {
    // A ping-pong ball, 4 cm and 2 g, thrown north at 10 m/s, weightless, in a room 4 m wide and
    // 9 deep: spun 50 turns a second it curves round some 5.7 m and meets a side wall first. The
    // air slows it, so that in 3 s it goes some 11 m, and its curve tightens as it slows: 20 deep,
    // it never met the north wall, and 10 wide, spun, it wound round within the room and met
    // none.
    let first_wall = |sidespin: f32| {
        let kit = ObjectKit::new()
            .with_object(0, Role::Launched, Shape::Shell, Material::Plastic, 3, false)
            .resting(port::of_object(0, port::SIZE), 4.0)
            .resting(port::of_object(0, port::THICKNESS), 0.04)
            .resting(port::WIDTH, 4.0)
            .resting(port::DEPTH, 9.0)
            .resting(port::HEIGHT, 10.0)
            .resting(port::GRAVITY, 0.0)
            .resting(port::of_launcher(0, port::SLOWEST), 10.0)
            .resting(port::of_launcher(0, port::FASTEST), 10.0)
            .resting(port::of_launcher(0, port::FROM_X), 2.0)
            .resting(port::of_launcher(0, port::FROM_Y), 1.0)
            .resting(port::of_launcher(0, port::FROM_Z), 5.0)
            .resting(port::of_launcher(0, port::ELEVATION), 0.0)
            .resting(port::of_launcher(0, port::SIDESPIN), sidespin)
            .with_launcher(0, LauncherSettings { mode: LaunchMode::Throw, ..LauncherSettings::OFF });
        let (patch, _) = patch_of(kit);
        let heard = render(&patch, CONFIG, &[seconds(3.0)], &[pressed(0, 60, 1.0)]);
        heard
            .readings
            .iter()
            .filter(|reading| reading.report.reads == "hit")
            .flat_map(|reading| reading.report.left)
            .map(|code| code as u32)
            .find(|code| (303..=306).contains(code))
    };
    // The north, east, and west walls.
    assert_eq!(first_wall(0.0), Some(303));
    assert_eq!(first_wall(50.0), Some(304));
    assert_eq!(first_wall(-50.0), Some(306));
}

/// A rubber ball 5 cm across, dropped from 1.5 m, in a room heard without its echoes.
fn dropped() -> ObjectKit {
    ObjectKit::new()
        .resting(port::REFLECTIONS, -120.0)
        .resting(port::REVERB, -120.0)
        .with_object(0, Role::Launched, Shape::Ball, Material::Rubber, 3, false)
        .resting(port::of_object(0, port::SIZE), 5.0)
        .resting(port::of_launcher(0, port::SLOWEST), 0.0)
        .resting(port::of_launcher(0, port::FASTEST), 0.0)
        .resting(port::of_launcher(0, port::FROM_Z), 1.5)
        .resting(port::of_launcher(0, port::ELEVATION), -90.0)
        .with_launcher(0, LauncherSettings { mode: LaunchMode::Throw, ..LauncherSettings::OFF })
}

/// Where the sound comes in bursts: the starts of the 5 ms frames of its first difference, which
/// leaves out the floor's low thud, far louder than the four frames before and no less than a
/// ten-thousandth of the loudest, a burst every 30 ms at most. A rubber ball hardens as it is
/// pressed, so its first landing is far brighter than its fourth: a thousandth of the loudest,
/// and the fourth was not heard.
fn onsets(heard: &[f32]) -> Vec<f64> {
    let frame = seconds(0.005);
    let changes: Vec<f32> = heard.windows(2).map(|pair| pair[1] - pair[0]).collect();
    let levels: Vec<f64> = changes.chunks(frame).map(energy).collect();
    let loudest = levels.iter().copied().fold(0.0, f64::max);
    let mut found: Vec<f64> = Vec::new();
    for k in 4..levels.len() {
        let before = levels[k - 4..k].iter().sum::<f64>() / 4.0;
        if levels[k] > 8.0 * before && levels[k] > 1e-4 * loudest {
            let at = k as f64 * 0.005;
            if found.last().is_none_or(|&last| at - last > 0.03) {
                found.push(at);
            }
        }
    }
    found
}

#[test]
fn a_dropped_ball_is_heard_to_bounce_each_time_sooner() {
    let (patch, _) = patch_of(dropped());
    let heard = render(&patch, CONFIG, &[seconds(3.0)], &[pressed(0, 60, 0.5), released(seconds(0.1), 60)]).left;
    let found = onsets(&heard);
    assert!(found.len() >= 4, "{found:?}");
    // From 1.5 m it lands after sqrt(2 * 1.5 / 9.81) = 0.55 s, a little later as it is heard
    // across the room.
    assert!((0.54..0.6).contains(&found[0]), "{found:?}");
    for gaps in found.windows(3).take(3) {
        assert!(gaps[2] - gaps[1] < gaps[1] - gaps[0], "{found:?}");
    }
}

#[test]
fn a_ball_thrown_down_to_start_short_of_the_floor_bounces_off_it_at_once() {
    // The dropped ball, thrown down at 4 m/s from 1.5 m, but begun touching the floor.
    let kit = dropped()
        .resting(port::of_launcher(0, port::SLOWEST), 4.0)
        .resting(port::of_launcher(0, port::FASTEST), 4.0)
        .with_launcher(0, LauncherSettings { mode: LaunchMode::Throw, short_of: true, ..LauncherSettings::OFF });
    let (patch, _) = patch_of(kit);
    let heard = render(&patch, CONFIG, &[seconds(2.0)], &[pressed(0, 60, 0.5), released(seconds(0.1), 60)]).left;
    // Heard as soon as it reaches the microphones, some 5 ms, as loud there as anywhere after.
    let loudest_at_once = heard[..seconds(0.02)].iter().fold(0.0f32, |m, x| m.max(x.abs()));
    let loudest = heard.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    assert!(loudest_at_once > 0.0 && loudest_at_once >= 0.9 * loudest, "{loudest_at_once} {loudest}");
    // And bounces on: its second landing after its rebound's flight, 2 * v / g at about 2.1 m/s.
    let found = onsets(&heard);
    assert!(found.first().is_some_and(|&second| (0.38..0.47).contains(&second)), "{found:?}");
}

#[test]
fn the_kit_is_the_same_in_any_blocks() {
    for kit in [glass(), dropped()] {
        let (patch, _) = patch_of(kit);
        let played = [pressed(0, 60, 1.0), released(seconds(0.1), 60), pressed(seconds(0.3), 64, 0.5)];
        let whole = render(&patch, CONFIG, &[seconds(1.0)], &played);
        let mut blocks = Vec::new();
        while blocks.iter().sum::<usize>() < seconds(1.0) {
            blocks.extend([1, 7, 64, 333, 4096]);
        }
        let cut = render(&patch, CONFIG, &blocks, &played);
        assert_same_bits(&whole.left, &cut.left[..whole.left.len()]);
        assert_same_bits(&whole.right, &cut.right[..whole.right.len()]);
    }
}

#[test]
fn every_patch_of_the_kit_loads_and_plays_a_hard_note_within_full_scale() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../patches/objects");
    let mut found = 0;
    for entry in std::fs::read_dir(&folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "calmsynth") {
            continue;
        }
        found += 1;
        let text = std::fs::read_to_string(&path).unwrap();
        let saved = calmsynth_patchfile::from_text(&text).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        let patch = calmsynth_patchfile::load(&saved).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        let played = [pressed(0, 60, 1.0), released(seconds(0.3), 60), pressed(seconds(0.5), 72, 0.5)];
        let heard = render(&patch, CONFIG, &[seconds(2.0)], &played);
        for &x in heard.left.iter().chain(&heard.right) {
            assert!(x.is_finite() && x.abs() < 2.0, "{path:?}: {x}");
        }
        assert!(energy(&heard.left) > 0.0, "{path:?} is silent");
    }
    assert!(found >= 9, "{found}");
}

#[test]
fn postprocessed_the_hardest_blow_is_held_under_full_scale_and_the_kit_is_a_millisecond_late() {
    // Rory: extreme settings auditorily extreme without actually being loud. Glass struck at
    // 40 m/s with steel peaks far over full scale as the room gives it.
    use calmsynth_engine::ModuleSpec;
    use calmsynth_engine::modules::objects::Postprocessing;
    let struck = |postprocessing: Postprocessing| {
        let kit = glass()
            .with_postprocessing(postprocessing)
            .resting(port::of_launcher(0, port::SLOWEST), 40.0)
            .resting(port::of_launcher(0, port::FASTEST), 40.0);
        let late = kit.latency(&CONFIG);
        let (patch, _) = patch_of(kit);
        let heard = render(&patch, CONFIG, &[seconds(1.0)], &[pressed(0, 60, 1.0), released(seconds(0.1), 60)]);
        (heard.left.iter().chain(&heard.right).fold(0.0f32, |m, x| m.max(x.abs())), late)
    };
    let (raw, none) = struck(Postprocessing::None);
    let (held, late) = struck(Postprocessing::LimitedSoftened);
    assert_eq!((none, late), (0, 48));
    assert!(raw > 1.0 && held <= 0.892, "{raw} {held}");
}

#[test]
fn the_kit_tells_of_a_ball_hitting_the_floor_after_its_key_is_let_go() {
    let (patch, _) = patch_of(dropped());
    let heard = render(&patch, CONFIG, &[seconds(1.5)], &[pressed(0, 60, 0.5), released(seconds(0.1), 60)]);
    // Object 1 hitting the floor, 301, at about the speed it fell at, 5.4 m/s, after the key.
    let hits: Vec<_> = heard.readings.iter().filter(|r| r.report.reads == "hit").collect();
    let first = hits.first().expect("a hit told of");
    assert_eq!(first.report.left, [1.0, 301.0]);
    assert!((first.report.right[0] - 5.4).abs() < 0.2, "{:?}", first.report.right);
    assert!(first.time > seconds(0.5) as u64);
    assert!(heard.readings.iter().any(|r| r.report.reads == "room"));
}

#[test]
fn the_kit_tells_of_a_launcher_aimed_at_an_object_that_is_off_and_leaves_it_aimed_there() {
    // Andrew Gillespie: a launcher switched to throw kept the object it struck, which was off,
    // and threw nothing. Rory: not aimed elsewhere, but told, as an object held smaller is.
    let kit = dropped().with_object(0, Role::Off, Shape::Ball, Material::Rubber, 3, false);
    let (patch, _) = patch_of(kit);
    let heard = render(&patch, CONFIG, &[seconds(0.5)], &[pressed(0, 60, 0.5), released(seconds(0.1), 60)]);
    let aims: Vec<_> = heard.readings.iter().filter(|r| r.report.reads == "aims").collect();
    assert_eq!(aims.len(), 1);
    assert_eq!((aims[0].report.left, aims[0].report.right[0]), ([1.0, 1.0], 2.0));
    assert!(!heard.readings.iter().any(|r| r.report.reads == "hit"));
    // Aimed at one that is on, nothing is told.
    let (patch, _) = patch_of(dropped());
    let heard = render(&patch, CONFIG, &[seconds(0.5)], &[pressed(0, 60, 0.5)]);
    assert!(!heard.readings.iter().any(|r| r.report.reads == "aims"));
}

/// The kit with object 1 a placed oak bar, which dies in a fraction of a second, sounding by `sound`, struck by launcher 1 only from
/// key 0 to 59, and a sine on the note into object 1's audio.
fn fed(sound: &str) -> Document {
    use calmsynth_engine::modules::Oscillator;
    use calmsynth_engine::settings::SettingChange;
    let sounds = ["its modes", "the input from where it is", "the input by its hits", "the input through its modes"];
    // As the room gives it: limited, it is a millisecond late.
    let kit = ObjectKit::new()
        .with_postprocessing(calmsynth_engine::modules::objects::Postprocessing::None)
        .with_object(0, Role::Placed, Shape::Bar, Material::Oak, 8, false)
        .with_launcher(
            0,
            LauncherSettings {
                mode: LaunchMode::Strike,
                highest: 59,
                material: Material::Rubber,
                ..LauncherSettings::OFF
            },
        );
    let chosen = sounds.iter().position(|s| *s == sound).unwrap();
    let kit =
        calmsynth_engine::ModuleSpec::with_setting(&kit, "object 1 sound", &SettingChange::Choice(chosen)).unwrap();
    let mut patch = Document::new();
    let kit = patch.add_named(kit, "objects".into());
    let sine = patch.add(Oscillator::ratio(1.0));
    let output = patch.output();
    patch.connect(kit.port(0), output.port(0)).unwrap();
    patch.connect(sine.port(0), kit.port(port::of_object(0, port::AUDIO))).unwrap();
    patch
}

#[test]
fn an_object_sounds_by_its_input_from_where_it_is_by_its_hits_or_through_its_modes() {
    // The A at 440 Hz held from the start, feeding the sine; middle C below the launcher's
    // keys is not, so a strike is C3.
    let held = [pressed(0, 69, 0.8)];
    let struck = [pressed(0, 69, 0.8), pressed(seconds(0.5), 48, 1.0)];
    let at = |heard: &[f32], from: f64, to: f64| level(&heard[seconds(from)..seconds(to)], 440.0);
    // Its modes: the input is not heard.
    let modes = render(&fed("its modes"), CONFIG, &[seconds(0.4)], &held).left;
    assert!(at(&modes, 0.1, 0.4) < 1e-6, "{}", at(&modes, 0.1, 0.4));
    // From where it is: heard at once, from 1.5 m off, 4.4 ms later.
    let carried = render(&fed("the input from where it is"), CONFIG, &[seconds(0.4)], &held).left;
    assert!(at(&carried, 0.1, 0.4) > 0.01, "{}", at(&carried, 0.1, 0.4));
    let first = carried.iter().position(|x| x.abs() > 1e-6).unwrap();
    assert!((first as f64 / RATE - 1.5 / 343.0).abs() < 0.001, "{first}");
    // By its hits: nothing until the bar is struck, then the input, dying with the bar.
    let opened = render(&fed("the input by its hits"), CONFIG, &[seconds(1.5)], &struck).left;
    assert!(at(&opened, 0.1, 0.45) < 1e-6, "{}", at(&opened, 0.1, 0.45));
    assert!(at(&opened, 0.52, 0.7) > 1e-4, "{}", at(&opened, 0.52, 0.7));
    assert!(at(&opened, 1.2, 1.5) < 0.5 * at(&opened, 0.52, 0.7));
    // Through its modes: the bar driven at 440 Hz gives out 440 Hz with no strike at all.
    let shaken = render(&fed("the input through its modes"), CONFIG, &[seconds(0.6)], &held).left;
    assert!(at(&shaken, 0.3, 0.6) > 1e-4, "{}", at(&shaken, 0.3, 0.6));
}

#[test]
fn a_preset_sets_what_an_object_is_and_the_patch_forgets_what_it_had() {
    // Rory: presets, with the empty casings of a nine-millimetre bullet and a twelve-gauge
    // shotgun shell among them.
    use calmsynth_engine::ModuleSpec;
    use calmsynth_engine::modules::presets::{PRESET_NAMES, PRESETS};
    use calmsynth_engine::settings::SettingChange;
    let casing = PRESET_NAMES.iter().position(|&name| name == "9 mm casing").unwrap();
    let change = SettingChange::Choice(casing);
    let kit = ObjectKit::new();
    let set = kit.with_setting("object 2 preset", &change).unwrap();
    let rest = |port: usize| set.inputs()[port].rest;
    let at = |field: usize| port::of_object(1, field);
    let p = PRESETS[casing];
    assert_eq!(
        (rest(at(port::SIZE)), rest(at(port::THICKNESS)), rest(at(port::DENSITY))),
        (p.size, p.thickness, p.density)
    );
    let settings = set.settings();
    let said = |name: &str| settings.iter().find(|s| s.name == name).map(|s| format!("{:?}", s.value)).unwrap();
    assert!(said("object 2 material").contains("Choice") && said("object 2 preset").contains(&casing.to_string()));
    // The patch forgets its own rests of what the preset sets, for the kit's to be heard; and
    // nothing of the other objects.
    let forgotten = kit.forgets_rests("object 2 preset", &change);
    assert!(forgotten.contains(&at(port::SIZE)) && forgotten.contains(&at(port::ROUNDNESS)));
    assert!(forgotten.iter().all(|&input| (port::of_object(1, 0)..port::of_object(2, 0)).contains(&input)));
    // Every preset is a thing the kit can make: its shape and material named, its numbers sane.
    for p in PRESETS {
        assert!(p.size > 0.0 && p.thickness > 0.0 && (0.0..=1.0).contains(&p.roundness), "{}", p.name);
    }
}

#[test]
fn what_is_changed_after_a_preset_is_kept_when_the_patch_is_saved_and_loaded() {
    // Andrew Gillespie: the preset was set again as the patch loaded, after what it sets, and a
    // casing made steel was brass again in the file.
    use calmsynth_engine::ModuleSpec;
    use calmsynth_engine::modules::presets::PRESET_NAMES;
    use calmsynth_engine::settings::SettingChange;
    let casing = PRESET_NAMES.iter().position(|&name| name == "9 mm casing").unwrap();
    let kit = ObjectKit::new();
    let mut spec = kit.with_setting("object 1 preset", &SettingChange::Choice(casing)).unwrap();
    // A ball, and steel: each the first of its choices.
    for name in ["object 1 shape", "object 1 material"] {
        spec = spec.with_setting(name, &SettingChange::Choice(0)).unwrap();
    }
    spec = spec.with_setting("object 1 modes", &SettingChange::Whole(5)).unwrap();
    let said = |spec: &dyn ModuleSpec| -> Vec<String> {
        spec.settings()
            .iter()
            .filter(|s| s.name.starts_with("object 1 "))
            .map(|s| format!("{} {:?}", s.name, s.value))
            .collect()
    };
    let before = said(spec.as_ref());
    let mut patch = Document::new();
    let id = patch.add_named(spec, "objects1".into());
    let output = patch.output();
    patch.connect(id.port(0), output.port(0)).unwrap();
    let text = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&patch, None));
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&text).unwrap()).unwrap();
    assert_eq!(said(loaded.spec(id).unwrap().as_ref()), before);
}

#[test]
fn at_no_variation_a_key_played_again_sounds_as_it_did_and_at_full_it_differs() {
    // The same key twice, two seconds apart, its oak bar silent between.
    let twice = |variation: f32| {
        let (patch, _) = patch_of(ObjectKit::new().resting(port::VARIATION, variation));
        let played = [
            pressed(0, 60, 0.8),
            released(seconds(0.2), 60),
            pressed(seconds(2.0), 60, 0.8),
            released(seconds(2.2), 60),
        ];
        let heard = render(&patch, CONFIG, &[seconds(3.0)], &played).left;
        let (first, second) = (&heard[..seconds(0.5)], &heard[seconds(2.0)..seconds(2.5)]);
        let loudest = first.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        let apart = first.iter().zip(second).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        apart / loudest
    };
    let (alike, varied) = (twice(0.0), twice(1.0));
    assert!(alike < 1e-4, "at no variation, {alike} of the loudest apart");
    assert!(varied > 1e-2, "at full, {varied} apart");
}
