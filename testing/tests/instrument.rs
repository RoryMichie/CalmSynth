//! Instruments built from parts (Rory's idea, 2 October 2026): what a resonator rings at when a
//! mallet strikes it, by its kind, its places, its decays, and its damper; what a mallet's blow
//! is, soft and hard, bouncing, and triggered; that a part rings on after its key and then lets
//! its voice go, and that a voice let go is stilled; and the string's places and unison.

use calmsynth_engine::modules::{
    Gain, Mallet, Oscillator, Pickup, Resonator, ResonatorKind, Shape, StringResonator,
};
use calmsynth_engine::settings::{FormulaAbout, SettingValue};
use calmsynth_engine::{
    Document, Engine, EngineConfig, Event, ModuleId, ModuleSpec, Planner, Played, Side,
};
use calmsynth_patchfile::{from_text, load, save, to_text};
use calmsynth_protocol as protocol;
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const RATE: f64 = 48_000.0;

const CONFIG: EngineConfig = EngineConfig { sample_rate: RATE };

fn pressed(at: usize, key: u8, velocity: f32) -> Event {
    Event {
        at,
        played: Played::Pressed { key, velocity },
    }
}

fn released(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Released { key },
    }
}

/// A mallet into a part into the output, each note its own voice.
fn struck(mallet: Mallet, part: impl ModuleSpec + 'static) -> (Document, ModuleId, ModuleId) {
    let mut patch = Document::new();
    let mallet = patch.add(mallet);
    let part = patch.add(part);
    let output = patch.output();
    patch.connect(mallet.port(0), part.port(0)).unwrap();
    patch.connect(part.port(0), output.port(0)).unwrap();
    (patch, mallet, part)
}

/// A hard mallet, which rings every mode a test listens for.
fn hard() -> Mallet {
    Mallet {
        hardness: 16_000.0,
        ..Mallet::default()
    }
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

fn cents(heard: f64, wanted: f64) -> f64 {
    1200.0 * (heard / wanted).log2()
}

fn decibels(a: f64, b: f64) -> f64 {
    20.0 * (a / b).log10()
}

/// The A below middle C, 220 Hz, struck at full velocity and held.
fn a_220(patch: &Document, samples: usize) -> Vec<f32> {
    render(patch, CONFIG, &[samples], &[pressed(0, 57, 1.0)]).left
}

#[test]
fn a_struck_bar_rings_at_a_bars_modes_and_a_tine_at_a_tines() {
    for (kind, ratios) in [
        (ResonatorKind::Bar, [1.0, 2.7565, 5.4039, 8.9330]),
        (ResonatorKind::Tine, [1.0, 6.2669, 17.5475, 34.3861]),
        (ResonatorKind::ClosedTube, [1.0, 3.0, 5.0, 7.0]),
    ] {
        // Struck and heard where every mode moves: a bar's two ends, a tine's tip, a closed
        // tube's closed end.
        let mut part = Resonator::new(kind, 8);
        (part.decay, part.top_decay) = (4.0, 4.0);
        (part.strike, part.pickup) = match kind {
            ResonatorKind::Bar => (0.0, 1.0),
            ResonatorKind::Tine => (1.0, 1.0),
            _ => (0.0, 0.0),
        };
        let (patch, ..) = struck(hard(), part);
        let heard = a_220(&patch, 48_000);
        let piece = &heard[2400..45_600];
        for ratio in ratios {
            let wanted = 220.0 * ratio;
            let off = cents(peak(piece, wanted), wanted);
            assert!(off.abs() < 1.0, "{kind:?} mode at {ratio}: {off} cents out");
        }
        // A blow of full scale half a millisecond long rings a mode at a quarter.
        let lowest = level(&heard[480..5280], 220.0);
        assert!((0.2..0.27).contains(&lowest), "{kind:?}: the lowest mode at {lowest}");
        // Between the modes there is next to nothing: the tube has no second harmonic.
        if kind == ResonatorKind::ClosedTube {
            assert!(decibels(level(piece, 440.0), level(piece, 220.0)) < -60.0);
        }
    }
}

#[test]
fn a_struck_membrane_and_plate_ring_at_theirs() {
    let mut skin = Resonator::new(ResonatorKind::Membrane, 12);
    (skin.decay, skin.top_decay, skin.strike, skin.pickup) = (4.0, 4.0, 0.37, 0.61);
    let (patch, ..) = struck(hard(), skin);
    let heard = a_220(&patch, 48_000);
    for ratio in [1.0, 1.5933, 2.1355, 2.2954, 2.6531, 2.9173] {
        let wanted = 220.0 * ratio;
        let off = cents(peak(&heard[2400..45_600], wanted), wanted);
        assert!(off.abs() < 1.5, "membrane mode at {ratio}: {off} cents out");
    }
    // Struck at its centre, a skin gives only the modes with no line across it: the second
    // mode, at 1.59, is all but gone, and the fourth, at 2.30, is there.
    let mut centred = Resonator::new(ResonatorKind::Membrane, 12);
    (centred.decay, centred.top_decay, centred.strike, centred.pickup) = (4.0, 4.0, 0.0, 0.3);
    let (patch, ..) = struck(hard(), centred);
    let heard = a_220(&patch, 48_000);
    let piece = &heard[2400..45_600];
    assert!(decibels(level(piece, 220.0 * 1.5933), level(piece, 220.0)) < -50.0);
    assert!(decibels(level(piece, 220.0 * 2.2954), level(piece, 220.0)) > -20.0);

    let plate = Resonator::new(ResonatorKind::Plate, 12)
        .with_setting("aspect", &calmsynth_engine::settings::SettingChange::Number(2.0))
        .unwrap();
    let mut patch = Document::new();
    let mallet = patch.add(hard());
    let part = patch.add_named(plate, "plate".into());
    let output = patch.output();
    patch.connect(mallet.port(0), part.port(0)).unwrap();
    patch.connect(part.port(0), output.port(0)).unwrap();
    for (port, value) in [(Resonator::DECAY, 4.0), (Resonator::TOP_DECAY, 4.0), (Resonator::STRIKE_POINT, 0.23)] {
        patch.set_rest(part.port(port), value).unwrap();
    }
    let heard = a_220(&patch, 48_000);
    // Twice as long as wide: m^2 + n^2 / 4 over the lowest, 1.25.
    for ratio in [1.0, 2.0 / 1.25, 3.25 / 1.25, 4.25 / 1.25] {
        let wanted = 220.0 * ratio;
        let off = cents(peak(&heard[2400..45_600], wanted), wanted);
        assert!(off.abs() < 1.0, "plate mode at {ratio}: {off} cents out");
    }
}

#[test]
fn a_string_struck_a_seventh_of_the_way_along_has_no_seventh_partial() {
    let mut string = Resonator::new(ResonatorKind::String, 12);
    (string.decay, string.top_decay, string.strike, string.pickup) = (4.0, 4.0, 1.0 / 7.0, 0.11);
    let (patch, ..) = struck(hard(), string);
    let heard = a_220(&patch, 48_000);
    let piece = &heard[2400..45_600];
    let partial = |n: f64| level(piece, 220.0 * n);
    assert!(decibels(partial(7.0), partial(6.0)) < -60.0, "{}", decibels(partial(7.0), partial(6.0)));
    assert!(decibels(partial(7.0), partial(8.0)) < -60.0);
    // Stiff, its partials are a stiff string's, the lowest where it was.
    let mut stiff = Resonator::new(ResonatorKind::String, 12);
    (stiff.decay, stiff.top_decay, stiff.inharmonicity) = (4.0, 4.0, 0.002);
    let (patch, ..) = struck(hard(), stiff);
    let heard = a_220(&patch, 48_000);
    for n in [1.0f64, 2.0, 5.0, 9.0] {
        let wanted = 220.0 * n * ((1.0 + 0.002 * n * n) / 1.002).sqrt();
        let off = cents(peak(&heard[2400..45_600], wanted), wanted);
        assert!(off.abs() < 1.0, "partial {n}: {off} cents out");
    }
}

/// The lowest mode falls 60 dB in the decay, the mode at 4 kHz in the top decay, and those
/// between by the loss that grows with the square of the frequency.
#[test]
fn it_falls_in_its_decay_and_its_highs_in_its_top_decay() {
    let mut string = Resonator::new(ResonatorKind::String, 40).fixed(125.0);
    (string.decay, string.top_decay, string.strike, string.pickup) = (2.0, 0.25, 0.11, 0.23);
    let (patch, ..) = struck(hard(), string);
    let heard = a_220(&patch, 48_000);
    let fall = |hertz: f64, from: usize, to: usize, window: usize| {
        decibels(level(&heard[from..from + window], hertz), level(&heard[to..to + window], hertz))
    };
    // Half a second apart: 15 dB of the 60 in 2 seconds.
    let lowest = fall(125.0, 4800, 28_800, 9600);
    assert!((lowest - 15.0).abs() < 0.5, "the lowest fell {lowest} dB in half a second");
    // A twentieth of a second apart: 12 dB at 4 kHz, of the 60 in a quarter of a second.
    let top = fall(4000.0, 960, 3360, 1920);
    assert!((top - 12.0).abs() < 1.0, "4 kHz fell {top} dB in a twentieth of a second");
    // At 2 kHz, 1 / 2 + (4 - 1 / 2) (2000^2 - 125^2) / (4000^2 - 125^2) falls a second.
    let between = fall(2000.0, 960, 3360, 1920);
    let wanted = 60.0 * 0.05 * (0.5 + 3.5 * (2000.0f64.powi(2) - 125.0f64.powi(2)) / (4000.0f64.powi(2) - 125.0f64.powi(2)));
    assert!((between - wanted).abs() < 0.7, "2 kHz fell {between} dB, not {wanted}");
}

/// A part that does not follow the keyboard is a body: the same whatever key is played.
#[test]
fn a_part_at_a_frequency_of_its_own_ignores_the_keyboard() {
    let (patch, ..) = struck(hard(), Resonator::new(ResonatorKind::Bar, 4).fixed(300.0));
    for key in [40, 57, 80] {
        let heard = render(&patch, CONFIG, &[24_000], &[pressed(0, key, 1.0)]).left;
        let off = cents(peak(&heard[2400..21_600], 300.0), 300.0);
        assert!(off.abs() < 1.0, "key {key}: {off} cents from 300 Hz");
    }
}

/// How many voices sound after each block of a hundredth of a second, and the sound.
fn sounding(patch: &Document, played: &[Event], blocks: usize) -> (Vec<usize>, Vec<f32>) {
    let mut engine = Engine::new();
    engine.install(Planner::new(CONFIG).plan(patch));
    let (mut counts, mut sound) = (Vec::new(), Vec::new());
    let (mut left, mut right) = (vec![0.0f32; 480], vec![0.0f32; 480]);
    for block in 0..blocks {
        let events: Vec<Event> = played
            .iter()
            .filter(|event| event.at / 480 == block)
            .map(|event| Event { at: event.at % 480, played: event.played })
            .collect();
        engine.process(&events, &mut left, &mut right);
        counts.push(engine.sounding());
        sound.extend_from_slice(&left);
    }
    (counts, sound)
}

/// A key tapped: the part rings on with its key up, and its voice is let go once it has died
/// away, 90 dB down, which a decay of half a second reaches within three quarters of one.
#[test]
fn a_part_rings_on_after_its_key_and_then_lets_its_voice_go() {
    let tap = [pressed(0, 57, 1.0), released(240, 57)];
    let mut bar = Resonator::new(ResonatorKind::Bar, 6);
    (bar.decay, bar.top_decay) = (0.5, 0.5);
    let string = StringResonator {
        decay: 0.5,
        top_decay: 0.5,
        ..StringResonator::default()
    };
    let parts: [(&str, Document); 2] = [("resonator", struck(hard(), bar).0), ("string", struck(hard(), string).0)];
    for (name, patch) in &parts {
        let (counts, sound) = sounding(patch, &tap, 200);
        // After a fifth of a second it rings still, and is heard.
        assert_eq!(counts[20], 1, "{name}");
        assert!(sound[9600..10_080].iter().any(|s| s.abs() > 1e-3), "{name}");
        // After a second it has been let go, and is silent to the bit.
        assert_eq!(counts[100], 0, "{name}");
        assert!(sound[48_000..].iter().all(|&s| s == 0.0), "{name}");
        // It was let go between 84 dB down and 90, and not cut off before.
        let last = counts.iter().rposition(|&count| count == 1).unwrap();
        assert!((60..=76).contains(&last), "{name} let go after {last} hundredths of a second");
    }
}

/// Sound that never stops going into a part does not hold its voice for good: one and a half
/// of its decay after its key.
#[test]
fn a_part_fed_without_end_lets_its_voice_go_all_the_same() {
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let mut bar = Resonator::new(ResonatorKind::Bar, 6);
    (bar.decay, bar.top_decay) = (0.2, 0.2);
    let part = patch.add(bar);
    let output = patch.output();
    patch.connect(saw.port(0), part.port(0)).unwrap();
    patch.connect(part.port(0), output.port(0)).unwrap();
    let (counts, _) = sounding(&patch, &[pressed(0, 57, 1.0), released(4800, 57)], 80);
    assert_eq!(counts[30], 1);
    let last = counts.iter().rposition(|&count| count == 1).unwrap();
    assert!((38..=42).contains(&last), "let go after {last} hundredths of a second");
}

/// A voice taken while it rings is let go once it has faded, and stilled then: the note that
/// next has the voice sounds as it would had the one before never been played, to the bit.
#[test]
fn a_voice_let_go_is_stilled_so_its_next_note_begins_clean() {
    let mut bar = Resonator::new(ResonatorKind::Bar, 6);
    (bar.decay, bar.top_decay) = (4.0, 4.0);
    let string = StringResonator {
        decay: 4.0,
        top_decay: 4.0,
        unison: 2,
        strike: 0.2,
        pickup: 0.3,
        ..StringResonator::default()
    };
    for mut patch in [struck(hard(), bar).0, struck(hard(), string).0] {
        patch.set_voices(1).unwrap();
        patch.set_old_notes(Some(calmsynth_engine::polyphony::OldNotes::FadeOut));
        // One voice, fading its old notes: the second note takes the first's, which fades and
        // is let go; the third
        // takes the second's, and is given the voice the first had.
        let after = [pressed(2400, 72, 1.0), pressed(24_000, 64, 1.0)];
        let with_first: Vec<Event> = std::iter::once(pressed(0, 60, 1.0)).chain(after).collect();
        let heard = render(&patch, CONFIG, &[48_000], &with_first).left;
        let clean = render(&patch, CONFIG, &[48_000], &after).left;
        assert!(heard[1000..2400].iter().any(|s| s.abs() > 1e-2));
        assert_same_bits(&heard[4800..], &clean[4800..]);
    }
}

/// A felt hammer into a string struck 0.12 of the way along, the string's struck output fed
/// back to the hammer, so that the hammer feels it; `give` says how much.
fn felt_piano(give: f32, stiffness: f32) -> Document {
    let mut patch = Document::new();
    let hammer = patch.add(Mallet { hardness: 3000.0, give, ..Mallet::default() }.felt());
    let string = patch.add(StringResonator {
        strike: 0.12,
        decay: 2.0,
        top_decay: 1.0,
        inharmonicity: stiffness,
        ..StringResonator::default()
    });
    let output = patch.output();
    patch.connect(hammer.port(0), string.port(StringResonator::AUDIO)).unwrap();
    patch.connect(string.port(0), output.port(0)).unwrap();
    let back = patch.connect(string.port(StringResonator::STRUCK), hammer.port(Mallet::STRING)).unwrap();
    patch.set_delayed(back.id, true).unwrap();
    patch
}

#[test]
fn a_felt_hammer_thrown_off_by_the_string_strikes_brighter_at_the_top() {
    // C7, where the near end's wave comes back several times in one contact.
    let played = [pressed(0, 96, 1.0)];
    let (still, felt) = (felt_piano(0.0, 0.0), felt_piano(1.5, 0.0));
    let still_sound = render(&still, CONFIG, &[24_000], &played).left;
    let felt_sound = render(&felt, CONFIG, &[24_000], &played).left;
    assert!(felt_sound.iter().all(|s| s.is_finite()));
    let piece = |sound: &[f32]| sound[1000..13_000].to_vec();
    let (still_piece, felt_piece) = (piece(&still_sound), piece(&felt_sound));
    let hertz = 2093.0;
    let second = |piece: &[f32]| decibels(level(piece, peak(piece, 2.0 * hertz)), level(piece, peak(piece, hertz)));
    assert!(second(&felt_piece) > second(&still_piece) + 3.0, "{} against {}", second(&felt_piece), second(&still_piece));
    // The cycle is held to the reference, bit for bit, in blocks of any size.
    let reference = calmsynth_testing::reference::render_one_sample_at_a_time(&felt, CONFIG, 4032, &played).concat();
    let engine = render(&felt, CONFIG, &[64; 63], &played).both();
    assert_same_bits(&engine, &reference);
    let cut = render(&felt, CONFIG, &[1, 31, 32, 33, 700, 3235], &played).both();
    assert_same_bits(&engine, &cut);
}

#[test]
fn a_damper_stills_what_moves_under_it_and_leaves_the_rest_ringing() {
    let mut string = Resonator::new(ResonatorKind::String, 16).damped(0.05, 0.5);
    (string.decay, string.top_decay, string.strike, string.pickup) = (4.0, 4.0, 0.2, 0.2);
    let (patch, ..) = struck(hard(), string);
    let played = [pressed(0, 57, 1.0), released(9600, 57)];
    let heard = render(&patch, CONFIG, &[48_000], &played).left;
    let (held, let_go) = (&heard[4800..9600], &heard[19_200..24_000]);
    // Held, the first partial and the second both ring.
    assert!(decibels(level(held, 220.0), level(held, 440.0)).abs() < 12.0);
    // Let go, the damper at the middle stills the first, which moves most there, in a
    // twentieth of a second; the second is still at the middle and rings on.
    assert!(decibels(level(let_go, 220.0), level(let_go, 440.0)) < -60.0);
    assert!(decibels(level(let_go, 440.0), level(held, 440.0)) > -6.0);
    // With no damper the key coming up changes nothing.
    let mut undamped = Resonator::new(ResonatorKind::String, 16);
    (undamped.decay, undamped.top_decay, undamped.strike, undamped.pickup) = (4.0, 4.0, 0.2, 0.2);
    let (patch, ..) = struck(hard(), undamped);
    assert_same_bits(
        &render(&patch, CONFIG, &[48_000], &played).left,
        &render(&patch, CONFIG, &[48_000], &played[..1]).left,
    );
}

fn set_setting(patch: &mut Document, module: ModuleId, setting: &str, value: protocol::SettingChange) -> Result<(), String> {
    calmsynth_editing::edit(
        patch,
        protocol::Command::SetSetting {
            module: module.number(),
            setting: setting.into(),
            value,
        },
    )
    .map(drop)
}

/// The formula kind, set as a controller sets it: modes where a formula of n puts them, each as
/// loud as another formula says; refused in words where it cannot be read; saved and loaded.
#[test]
fn a_formula_puts_the_modes_and_sets_their_levels() {
    let mut part = Resonator::new(ResonatorKind::Bar, 6);
    (part.decay, part.top_decay) = (4.0, 4.0);
    let (mut patch, _, module) = struck(hard(), part);
    let formula = |text: &str| protocol::SettingChange::Formula { text: text.into() };
    set_setting(&mut patch, module, "kind", protocol::SettingChange::Choice { chosen: 6 }).unwrap();
    // With none typed, the whole multiples, each as it is.
    let heard = a_220(&patch, 24_000);
    for n in [1.0, 2.0, 3.0] {
        assert!(level(&heard[2400..21_600], 220.0 * n) > 0.15, "multiple {n}");
    }
    set_setting(&mut patch, module, "ratio formula", formula("n ^ 1.5")).unwrap();
    set_setting(&mut patch, module, "level formula", formula("n != 2")).unwrap();
    let heard = a_220(&patch, 24_000);
    let piece = &heard[2400..21_600];
    for n in [1.0f64, 3.0, 4.0] {
        let wanted = 220.0 * n.powf(1.5);
        assert!(cents(peak(piece, wanted), wanted).abs() < 1.0, "mode {n}");
        assert!(level(piece, wanted) > 0.15, "mode {n}");
    }
    assert!(level(piece, 220.0 * 2f64.powf(1.5)) < 1e-3);
    assert_eq!(
        set_setting(&mut patch, module, "ratio formula", formula("t")).unwrap_err(),
        "there is no t in a formula about modes; it has n, and the numbers pi, tau, and e"
    );
    assert_eq!(
        set_setting(&mut patch, module, "level formula", formula("sqrt(3 - n)")).unwrap_err(),
        "the formula is not a number at n = 4"
    );
    let settings = patch.module(module).unwrap().settings();
    let value = |name: &str| settings.iter().find(|s| s.name == name).unwrap().value.clone();
    assert_eq!(
        value("ratio formula"),
        SettingValue::Formula { text: "n ^ 1.5".into(), about: FormulaAbout::ModeRatio }
    );
    assert_eq!(
        value("level formula"),
        SettingValue::Formula { text: "n != 2".into(), about: FormulaAbout::ModeLevel }
    );
    let saved = save(&patch, None);
    let loaded = load(&from_text(&to_text(&saved)).unwrap()).unwrap();
    assert_eq!(save(&loaded, None), saved);
    assert_same_bits(&a_220(&loaded, 24_000), &heard);
}

/// The two sides alike are worked once; with a different blow on each they ring apart.
#[test]
fn the_two_sides_ring_together_or_apart() {
    let mut bar = Resonator::new(ResonatorKind::Bar, 8);
    (bar.decay, bar.top_decay, bar.strike, bar.pickup) = (4.0, 4.0, 0.0, 1.0);
    let (patch, ..) = struck(hard(), bar.clone());
    let alike = render(&patch, CONFIG, &[9600], &[pressed(0, 57, 1.0)]);
    assert_same_bits(&alike.left, &alike.right);

    let mut patch = Document::new();
    let (bright, dull) = (patch.add(hard()), patch.add(Mallet { hardness: 300.0, ..Mallet::default() }));
    let part = patch.add(bar);
    let output = patch.output();
    patch.connect_side(bright.port(0), part.port(0), Side::Left).unwrap();
    patch.connect_side(dull.port(0), part.port(0), Side::Right).unwrap();
    patch.connect(part.port(0), output.port(0)).unwrap();
    let apart = render(&patch, CONFIG, &[9600], &[pressed(0, 57, 1.0)]);
    // The left is what the hard mallet alone gives; the right has less of the fourth mode.
    assert_same_bits(&apart.left, &alike.left);
    let fourth = 220.0 * 8.9330;
    assert!(decibels(level(&apart.right[480..9600], fourth), level(&apart.left[480..9600], fourth)) < -20.0);
}

// ── The mallet ──

/// A mallet alone into the output.
fn mallet_alone(mallet: Mallet) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let module = patch.add(mallet);
    let output = patch.output();
    patch.connect(module.port(0), output.port(0)).unwrap();
    (patch, module)
}

/// Where each blow begins in `sound`, and its area in seconds of full scale.
fn blows(sound: &[f32]) -> Vec<(usize, f64)> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < sound.len() {
        if sound[at] != 0.0 {
            let end = (at..sound.len()).find(|&n| sound[n] == 0.0).unwrap_or(sound.len());
            let area = sound[at..end].iter().map(|&s| f64::from(s)).sum::<f64>() / RATE;
            found.push((at, area));
            at = end;
        }
        at += 1;
    }
    found
}

#[test]
fn a_mallet_gives_one_blow_a_note_softer_and_longer_for_a_softer_note() {
    let (patch, _) = mallet_alone(Mallet::default());
    let hardest = render(&patch, CONFIG, &[4800], &[pressed(100, 60, 1.0)]);
    assert_same_bits(&hardest.left, &hardest.right);
    // In touch for a millisecond, full scale at its peak, half a millisecond of full scale in
    // all, and nothing before or after.
    let found = blows(&hardest.left);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, 100);
    assert_eq!(hardest.left.iter().filter(|&&s| s != 0.0).count(), 48);
    let peak = hardest.left.iter().fold(0.0f32, |m, &s| m.max(s));
    assert!((peak - 1.0).abs() < 0.01, "{peak}");
    assert!((found[0].1 - 0.0005).abs() < 1e-5, "{}", found[0].1);
    // At half velocity: 6 dB softer by a dynamics of 12, and half an octave less hard by a
    // stiffening of 1, so in touch for 48 times the square root of 2 samples.
    let softer = render(&patch, CONFIG, &[4800], &[pressed(100, 60, 0.5)]).left;
    let found = blows(&softer);
    assert_eq!(softer.iter().filter(|&&s| s != 0.0).count(), 68);
    let wanted = 0.0005 * 10f64.powf(-6.0 / 20.0);
    assert!((found[0].1 / wanted - 1.0).abs() < 0.02, "{} and not {wanted}", found[0].1);
    // With neither, every note is struck alike.
    let (patch, _) = mallet_alone(Mallet { dynamics: 0.0, stiffening: 0.0, ..Mallet::default() });
    let soft = render(&patch, CONFIG, &[4800], &[pressed(100, 60, 0.2)]).left;
    assert_same_bits(&soft, &hardest.left);
}

/// Each bounce half the one before in strength and in the time to the next, and less hard.
#[test]
fn a_mallet_let_fall_bounces_as_a_ball_does() {
    let (patch, _) = mallet_alone(Mallet {
        bounce_time: 0.1,
        bounciness: 0.5,
        ..Mallet::default()
    });
    let heard = render(&patch, CONFIG, &[14_400], &[pressed(100, 60, 1.0)]).left;
    let found = blows(&heard);
    let starts: Vec<usize> = found.iter().map(|blow| blow.0).collect();
    assert_eq!(starts, [100, 4900, 7300, 8500, 9100, 9400, 9550]);
    for pair in found.windows(2) {
        assert!((pair[1].1 / pair[0].1 - 0.5).abs() < 0.02, "{:?}", pair);
    }
    // A softer note falls from lower: the first bounce comes sooner.
    let softer = render(&patch, CONFIG, &[14_400], &[pressed(100, 60, 0.5)]).left;
    assert_eq!(blows(&softer)[1].0, 2500);
    // A key tapped, the mallet goes on bouncing, and its voice is kept until it has done.
    let (counts, sound) = sounding(&patch, &[pressed(0, 60, 1.0), released(240, 60)], 30);
    assert_eq!(blows(&sound).len(), 7);
    // The last blow is over 9546 samples in, within the twentieth block.
    assert_eq!((counts[10], counts[18], counts[20]), (1, 1, 0));
}

#[test]
fn a_gate_at_its_trigger_strikes_too_and_noise_makes_no_two_blows_alike() {
    let mut patch = Document::new();
    let mallet = patch.add(Mallet { noise: 0.5, ..Mallet::default() });
    let clock = patch.add(Oscillator::hertz(10.0).shaped(Shape::Square));
    let output = patch.output();
    patch.connect(clock.port(0), mallet.port(Mallet::TRIGGER)).unwrap();
    patch.connect(mallet.port(0), output.port(0)).unwrap();
    let heard = render(&patch, CONFIG, &[21_600], &[pressed(0, 60, 1.0)]).left;
    let found = blows(&heard);
    // The note's own blow, at once, and one each time the square opens after.
    assert_eq!(found.len(), 5, "{found:?}");
    for (blow, wanted) in found.iter().zip([0, 4800, 9600, 14_400, 19_200]) {
        assert!(blow.0.abs_diff(wanted) <= 2, "{found:?}");
    }
    let (first, second) = (found[1].0, found[2].0);
    assert!((0..48).any(|n| heard[first + n] != heard[second + n]));
}

// ── The pickup ──

/// A sine at 100 Hz of so much amplitude through a pickup: what comes out at 100 Hz and at 200.
fn picked_up(amplitude: f32, distance: f32, offset: f32) -> (f64, f64) {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(100.0));
    let quiet = patch.add(Gain { amplitude });
    let pickup = patch.add(Pickup {
        distance,
        offset,
        ..Pickup::default()
    });
    let output = patch.output();
    patch.connect(sine.port(0), quiet.port(Gain::AUDIO)).unwrap();
    patch.connect(quiet.port(0), pickup.port(Pickup::AUDIO)).unwrap();
    patch.connect(pickup.port(0), output.port(0)).unwrap();
    let heard = render(&patch, CONFIG, &[24_000], &[pressed(0, 57, 1.0)]).left;
    (level(&heard[4800..24_000], 100.0), level(&heard[4800..24_000], 200.0))
}

/// A quiet sound resting where the pickup's slope is steepest, the distance over the square
/// root of 3 to the side, comes out as loud as it went in, near or far; a sound swinging across
/// the pickup's middle comes out an octave up; and the nearer the pickup, the more of the
/// octave there is in a sound to the side.
#[test]
fn a_pickup_passes_a_quiet_sound_bends_a_loud_one_and_doubles_one_before_it() {
    for distance in [1.0f32, 0.25, 0.05] {
        let (own, _) = picked_up(0.001, distance, distance / 3f32.sqrt());
        assert!((own / 0.001 - 1.0).abs() < 0.03, "at {distance}: {} times as loud", own / 0.001);
    }
    let (own, octave) = picked_up(0.25, 0.25, 0.0);
    assert!(own < 1e-4 && octave > 0.02, "before it: {own} at its pitch, {octave} an octave up");
    let (_, far) = picked_up(0.25, 1.0, 0.3);
    let (_, near) = picked_up(0.25, 0.25, 0.075);
    assert!(near > 2.5 * far, "an octave up: {far} far off and {near} near");
    // A pickup at no distance, or at what is no number, gives numbers.
    let (own, octave) = picked_up(0.5, 0.0, f32::NAN);
    assert!(own.is_finite() && octave.is_finite());
}

// ── The string ──

#[test]
fn a_string_struck_in_the_middle_has_no_even_partials_and_is_as_it_was_with_no_places() {
    let string = |strike: f32, pickup: f32| StringResonator {
        decay: 4.0,
        top_decay: 2.0,
        strike,
        pickup,
        ..StringResonator::default()
    };
    let (patch, ..) = struck(hard(), string(0.5, 0.0));
    let heard = a_220(&patch, 48_000);
    let piece = &heard[4800..43_200];
    let partial = |n: f64| level(piece, 220.0 * n);
    assert!(decibels(partial(2.0), partial(1.0)) < -40.0, "{}", decibels(partial(2.0), partial(1.0)));
    assert!(decibels(partial(4.0), partial(3.0)) < -40.0);
    // Heard a third of the way along, every third partial is missing.
    let (patch, ..) = struck(hard(), string(0.0, 1.0 / 3.0));
    let heard = a_220(&patch, 48_000);
    let piece = &heard[4800..43_200];
    assert!(decibels(level(piece, 660.0), level(piece, 440.0)) < -40.0);
    // Two strings a detune of nothing apart are one string.
    let one = a_220(&struck(hard(), string(0.3, 0.2)).0, 9600);
    let two = a_220(&struck(hard(), StringResonator { unison: 2, detune: 0.0, ..string(0.3, 0.2) }).0, 9600);
    for (n, (a, b)) in one.iter().zip(&two).enumerate() {
        assert!((a - b).abs() < 1e-6, "sample {n}: {a} and {b}");
    }
}

/// Two strings a tenth of a semitone either side of the note beat 220 (2^(0.1 / 12) -
/// 2^(-0.1 / 12)) = 2.54 times a second: quietest 0.197 seconds in, and loud again at 0.394.
#[test]
fn the_strings_of_a_unison_beat() {
    let string = StringResonator {
        decay: 8.0,
        top_decay: 8.0,
        unison: 2,
        detune: 0.1,
        ..StringResonator::default()
    };
    let (patch, ..) = struck(hard(), string);
    let heard = a_220(&patch, 24_000);
    let around = |seconds: f64| {
        let middle = (seconds * RATE) as usize;
        level(&heard[middle - 1200..middle + 1200], 220.0)
    };
    assert!(around(0.197) < 0.15 * around(0.394), "{} and {}", around(0.197), around(0.394));
    assert!(around(0.03) > 0.8 * around(0.394));
}
