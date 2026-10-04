//! A breath blowing a tube, wired as a player wires it: the breath into the tube, and the tube's
//! back into the breath's back, which closes a cycle. A reed on a closed tube speaks at the note
//! with the odd harmonics; a jet on an open tube at the note with every harmonic; blown harder,
//! each overblows; too softly, neither speaks; the key let go, the tube rings down and the voice
//! is let go; and the whole is the same in blocks of any size and as the reference.

use calmsynth_engine::modules::{Bow, Breath, BreathKind, StringResonator, SummedVoices, Tube, TubeMouth};
use calmsynth_engine::{Document, Engine, EngineConfig, Event, ModuleId, Planner, Played};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;
use calmsynth_testing::reference::render_one_sample_at_a_time;

const RATE: f64 = 48_000.0;

const CONFIG: EngineConfig = EngineConfig { sample_rate: RATE };

fn pressed(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Pressed { key, velocity: 1.0 },
    }
}

fn released(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Released { key },
    }
}

/// A breath into a tube into the summed voices, the tube's back into the breath's back.
fn blown(breath: Breath, tube: Tube) -> (Document, ModuleId, ModuleId) {
    let mut patch = Document::new();
    let breath = patch.add(breath);
    let tube = patch.add(tube);
    let end = patch.add(SummedVoices { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(breath.port(0), tube.port(Tube::AUDIO)).unwrap();
    let closing = patch.connect(tube.port(Tube::BACK), breath.port(Breath::BACK)).unwrap();
    assert!(closing.delayed, "the connection back closes a cycle, and is a sample late");
    patch.connect(tube.port(Tube::SOUND), end.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(end.port(0), output.port(0)).unwrap();
    (patch, breath, tube)
}

fn reed(pressure: f32) -> Breath {
    Breath {
        kind: BreathKind::Reed,
        pressure,
        noise: 0.0,
        ..Breath::default()
    }
}

fn jet(pressure: f32) -> Breath {
    Breath {
        kind: BreathKind::Jet,
        pressure,
        noise: 0.0,
        ..Breath::default()
    }
}

#[test]
fn a_jet_with_no_tube_gives_no_constant_however_many_notes() {
    // Rory, 4 October 2026: a jet into the summed voices alone, a chord of eight, went past full
    // scale, each voice giving where the jet rests on its curve, a constant the chord added up.
    for pressure in [0.7, 1.5] {
        let mut patch = Document::new();
        let breath = patch.add(jet(pressure));
        let end = patch.add(SummedVoices { amplitude: 1.0 });
        let output = patch.output();
        patch.connect(breath.port(0), end.port(SummedVoices::AUDIO)).unwrap();
        patch.connect(end.port(0), output.port(0)).unwrap();
        let played: Vec<Event> = [48u8, 52, 55, 60, 64, 67, 72, 76].iter().map(|&k| pressed(0, k)).collect();
        let level = render(&patch, CONFIG, &[24_000], &played).left;
        let peak = level.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
        // What is left is the stir, 60 dB under full scale a voice, steepened by the jet's curve:
        // eight voices under -26 dB, where they peaked at +6.7.
        assert!(peak < 0.05, "pressure {pressure}: a peak of {peak}");
    }
}

fn open() -> Tube {
    Tube {
        mouth: TubeMouth::Open,
        ..Tube::default()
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

/// The loudest frequency within 40 cents of `near`.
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

/// The strongest frequency in `piece` from 50 Hz to 5 kHz, a sixth of a semitone at a time.
fn strongest(piece: &[f32]) -> f64 {
    let mut best = (0.0, 50.0);
    let mut hertz = 50.0f64;
    while hertz < 5000.0 {
        let size = level(piece, hertz);
        if size > best.0 {
            best = (size, hertz);
        }
        hertz *= 2f64.powf(1.0 / 72.0);
    }
    peak(piece, best.1)
}

/// The A below middle C, 220 Hz, held for a second; the last half of it.
fn held(patch: &Document) -> Vec<f32> {
    render(patch, CONFIG, &[48_000], &[pressed(0, 57)]).left
}

#[test]
fn a_reed_on_a_closed_tube_speaks_at_the_note_with_the_odd_harmonics() {
    let (patch, ..) = blown(reed(0.7), Tube::default());
    let heard = held(&patch);
    let piece = &heard[24_000..];
    let loud = piece.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(loud > 0.05, "it does not speak: {loud}");
    let note = strongest(piece);
    let off = cents(note, 220.0);
    assert!(off.abs() < 15.0, "{note} Hz, {off} cents from the note");
    let (second, third) = (level(piece, 2.0 * note), level(piece, 3.0 * note));
    assert!(third > 4.0 * second, "second {second}, third {third}");
    // Blown too softly it is silent, and blown far harder it does not play the note.
    let (soft, ..) = blown(reed(0.2), Tube::default());
    let quiet = held(&soft)[24_000..].iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(quiet < 0.01, "{quiet}");
    let (hard, ..) = blown(reed(1.8), Tube::default());
    let overblown = held(&hard);
    let piece = &overblown[24_000..];
    assert!(piece.iter().all(|s| s.is_finite()));
    let strongest = strongest(piece);
    assert!(cents(strongest, 220.0).abs() > 100.0, "blown hard it still plays the note, {strongest} Hz");
}

#[test]
fn a_jet_on_an_open_tube_speaks_at_the_note_with_every_harmonic_and_overblows_the_octave() {
    let (patch, ..) = blown(jet(0.7), open());
    let heard = held(&patch);
    let piece = &heard[24_000..];
    let loud = piece.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(loud > 0.05, "it does not speak: {loud}");
    let note = strongest(piece);
    let off = cents(note, 220.0);
    assert!(off.abs() < 20.0, "{note} Hz, {off} cents from the note");
    // An open tube has every harmonic, though this jet gives little of the even ones: the
    // second is about 37 dB under the first, where the third is strong.
    let (first, second, third) = (level(piece, note), level(piece, 2.0 * note), level(piece, 3.0 * note));
    assert!(second > 0.003 * first, "first {first}, second {second}");
    assert!(third > 0.1 * first, "first {first}, third {third}");
    // With a shorter jet, the tube plays the octave; blown too hard, the jet chokes.
    let (short, ..) = blown(Breath { jet: 0.3, ..jet(0.8) }, open());
    let octave = held(&short);
    let piece = &octave[24_000..];
    let strongest_heard = strongest(piece);
    assert!(cents(strongest_heard, 440.0).abs() < 30.0, "a short jet: {strongest_heard} Hz");
    let (hard, ..) = blown(jet(1.6), open());
    let choked = held(&hard);
    let piece = &choked[24_000..];
    assert!(piece.iter().all(|s| s.is_finite()));
    let loud = piece.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(loud < 0.15, "blown too hard it still plays, {loud}");
}

/// A bow on a string into the summed voices, the string's output back to the bow.
fn bowed(bow: Bow, string: StringResonator) -> Document {
    let mut patch = Document::new();
    let bow = patch.add(bow);
    let string = patch.add(string);
    let end = patch.add(SummedVoices { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(bow.port(0), string.port(StringResonator::AUDIO)).unwrap();
    let closing = patch.connect(string.port(0), bow.port(Bow::STRING)).unwrap();
    assert!(closing.delayed);
    patch.connect(string.port(0), end.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(end.port(0), output.port(0)).unwrap();
    patch
}

/// A bow on a string sustains the note at its pitch across three octaves, with its harmonics;
/// bowed too fast it slips and falls silent; and lifted, the string rings down and the voice is
/// let go.
#[test]
fn a_bow_sustains_the_string_at_its_note_and_slips_when_too_fast() {
    let string = || StringResonator {
        decay: 4.0,
        top_decay: 2.0,
        ..StringResonator::default()
    };
    for (key, hertz) in [(45u8, 110.0f64), (57, 220.0), (69, 440.0)] {
        let patch = bowed(Bow::default(), string());
        let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, key)]).left;
        let piece = &heard[24_000..];
        let loud = piece.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(loud > 0.3, "{hertz} Hz: {loud}");
        let note = strongest(piece);
        assert!(cents(note, hertz).abs() < 5.0, "{hertz} Hz: {note}");
        assert!(level(piece, 2.0 * note) > 0.05 * level(piece, note), "{hertz} Hz: no second harmonic");
        // Still as loud in the second half of the second as in the first: it sustains.
        let (early, late) = (level(&heard[12_000..24_000], note), level(&heard[36_000..], note));
        assert!(late > 0.5 * early, "{hertz} Hz: {early} then {late}");
    }
    let patch = bowed(Bow { velocity: 2.0, ..Bow::default() }, string());
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]).left;
    let loud = heard[24_000..].iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(loud < 0.05, "bowed too fast it still sings, {loud}");
    // Lifted, the string rings down over its decay and is let go; it is the same in blocks of
    // any size and as the reference.
    let patch = bowed(Bow::default(), StringResonator { decay: 0.3, top_decay: 0.3, ..StringResonator::default() });
    let played = [pressed(0, 57), released(9600, 57)];
    let whole = render(&patch, CONFIG, &[12_000], &played).both();
    let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 700, 11_203], &played).both();
    assert_same_bits(&whole, &cut);
    let reference = render_one_sample_at_a_time(&patch, CONFIG, 12_000, &played).concat();
    assert_same_bits(&whole, &reference);
    let (counts, sound) = {
        let mut engine = Engine::new();
        engine.install(Planner::new(CONFIG).plan(&patch));
        let (mut left, mut right) = (vec![0.0f32; 480], vec![0.0f32; 480]);
        let (mut counts, mut sound) = (Vec::new(), Vec::new());
        for block in 0..100 {
            let events: Vec<Event> = match block {
                0 => vec![pressed(0, 57)],
                20 => vec![released(0, 57)],
                _ => Vec::new(),
            };
            engine.process(&events, &mut left, &mut right);
            counts.push(engine.sounding());
            sound.extend_from_slice(&left);
        }
        (counts, sound)
    };
    assert_eq!((counts[19], counts[30], counts[99]), (1, 1, 0));
    assert!(sound[47_520..].iter().all(|&s| s == 0.0));
}

#[test]
#[ignore = "prints what a bow does at each velocity and force, for voicing it"]
fn print_the_bow() {
    for (key, hertz) in [(45u8, 110.0f64), (57, 220.0), (69, 440.0), (81, 880.0)] {
        for force in [0.3f32, 0.5] {
            for velocity in [0.35f32, 0.5, 0.7] {
                let string = StringResonator {
                    decay: 4.0,
                    top_decay: 2.0,
                    ..StringResonator::default()
                };
                let patch = bowed(Bow { velocity, force }, string);
                let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, key)]).left;
                let piece = &heard[24_000..];
                let loud = piece.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                let note = strongest(piece);
                println!(
                    "{hertz} Hz force {force} velocity {velocity}: peak {loud:.3}, strongest {note:.1} Hz ({:+.0} cents), harmonics {:.3} {:.3} {:.3}",
                    cents(note, hertz),
                    level(piece, note),
                    level(piece, 2.0 * note),
                    level(piece, 3.0 * note)
                );
            }
        }
    }
}

#[test]
#[ignore = "prints what a jet does at each pressure and travel, for voicing it"]
fn print_the_jet() {
    for share in [0.3f32, 0.55] {
        for pressure in [0.5f32, 0.55, 0.6, 0.7, 0.8, 0.85, 0.9] {
            let (patch, ..) = blown(Breath { jet: share, ..jet(pressure) }, open());
            let heard = held(&patch);
            let piece = &heard[24_000..];
            let loud = piece.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            let note = strongest(piece);
            println!(
                "jet {share} pressure {pressure}: peak {loud:.3}, strongest {note:.1} Hz ({:+.0} cents of 220), 440 {:.3} 660 {:.3}",
                cents(note, 220.0),
                level(piece, 440.0),
                level(piece, 660.0)
            );
        }
    }
}

#[test]
fn the_tube_rings_down_after_the_breath_and_the_voice_is_let_go() {
    let (patch, ..) = blown(reed(0.7), Tube::default());
    let mut engine = Engine::new();
    engine.install(Planner::new(CONFIG).plan(&patch));
    let (mut left, mut right) = (vec![0.0f32; 480], vec![0.0f32; 480]);
    let mut counts = Vec::new();
    let mut sound = Vec::new();
    for block in 0..100 {
        let events: Vec<Event> = match block {
            0 => vec![pressed(0, 57)],
            50 => vec![released(0, 57)],
            _ => Vec::new(),
        };
        engine.process(&events, &mut left, &mut right);
        counts.push(engine.sounding());
        sound.extend_from_slice(&left);
    }
    // Held, it sounds; let go, it is quieter within a tenth of a second and gone within half.
    assert_eq!(counts[49], 1);
    let while_held = sound[20_000..24_000].iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let just_after = sound[28_800..30_000].iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(just_after < 0.3 * while_held, "{while_held} held, {just_after} a tenth of a second after");
    assert_eq!(counts[99], 0);
    assert!(sound[47_520..].iter().all(|&s| s == 0.0));
}

#[test]
fn the_loop_is_the_same_in_blocks_of_any_size_and_as_the_reference() {
    for (breath, tube) in [(reed(0.7), Tube::default()), (jet(0.7), open())] {
        let mut patch = blown(breath, tube).0;
        // With the pressure moved, so that the breath's noise and the jet's travel both move.
        let played = [pressed(0, 57), pressed(2000, 64), released(9000, 57)];
        patch.set_voices(4).unwrap();
        let whole = render(&patch, CONFIG, &[12_000], &played).both();
        let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 700, 11_203], &played).both();
        assert_same_bits(&whole, &cut);
        let reference = render_one_sample_at_a_time(&patch, CONFIG, 12_000, &played).concat();
        assert_same_bits(&whole, &reference);
    }
}
