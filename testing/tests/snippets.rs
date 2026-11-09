//! The snippets the controller offers beside a formula's box, controller/CalmSynth/snippets.json:
//! every one is a formula the language takes, on one frame and over many; the classic waves
//! among them are the waves they are named for; and every curve goes from the segment's level
//! to the next point's.

use calmsynth_editing::{edit, patch_message, read_table, saw_patch};
use calmsynth_engine::{Document, ModuleId};
use calmsynth_protocol::{Command, FrameMeasure, SecondTable, TableAbout, TableEdit};

/// A snippet: its name, its formula, and the phase formula that goes with it, where it has one.
struct Snippet {
    name: String,
    formula: String,
    phase: Option<String>,
}

/// The snippets of one kind of formula, as the controller reads them.
fn snippets(kind: &str) -> Vec<Snippet> {
    let all: serde_json::Value =
        serde_json::from_str(include_str!("../../controller/CalmSynth/snippets.json")).unwrap();
    let text = |snippet: &serde_json::Value, key: &str| snippet[key].as_str().map(str::to_string);
    all[kind]
        .as_array()
        .unwrap_or_else(|| panic!("no {kind} snippets"))
        .iter()
        .flat_map(|group| {
            // In groups, each named and none empty, in the order the list has them.
            assert!(group["group"].as_str().is_some_and(|name| !name.is_empty()), "a {kind} group's name");
            let snippets = group["snippets"].as_array().expect("a group's snippets");
            assert!(!snippets.is_empty(), "an empty {kind} group");
            snippets
        })
        .map(|snippet| Snippet {
            name: text(snippet, "name").expect("a name"),
            formula: text(snippet, "formula").expect("a formula"),
            phase: text(snippet, "phase"),
        })
        .collect()
}

fn named(kind: &str, name: &str) -> Snippet {
    snippets(kind)
        .into_iter()
        .find(|snippet| snippet.name == name)
        .unwrap_or_else(|| panic!("no {kind} snippet called {name}"))
}

/// The saw patch with a wavetable oscillator in place of its oscillator: one frame, a sine.
fn patch() -> (Document, ModuleId) {
    patch_of("wavetable")
}

/// The saw patch with a module of `kind`, one with a table, in place of its oscillator.
fn patch_of(kind: &str) -> (Document, ModuleId) {
    let mut document = saw_patch();
    let oscillator = patch_message(&document, None, 0, 0)
        .patch
        .modules
        .iter()
        .find(|module| module.kind == "oscillators/basic waves")
        .expect("the saw patch's oscillator")
        .id;
    let made = edit(&mut document, Command::Replace { module: oscillator, module_kind: kind.into() })
        .unwrap()
        .unwrap_or_else(|| panic!("the {kind}"));
    (document, made)
}

/// The snippet run over frames `first` to `last`, as its dialog would ask.
fn run(
    document: &mut Document,
    module: ModuleId,
    about: TableAbout,
    snippet: &Snippet,
    first: u32,
    last: u32,
) -> Result<(), String> {
    edit(
        document,
        Command::EditTable {
            module: module.number(),
            edit: TableEdit::Formula {
                about,
                first,
                last,
                formula: snippet.formula.clone(),
                phase: snippet.phase.clone(),
                // One that reads a second table reads the module's own, as it was.
                with: reads_second(snippet).then(|| SecondTable::Module { module: module.number() }),
            },
        },
    )
    .map(drop)
}

/// Whether a snippet reads a second table, by one of the names for it.
fn reads_second(snippet: &Snippet) -> bool {
    let names = ["wave2", "amp2", "phase2", "w2", "a2", "p2"];
    [Some(&snippet.formula), snippet.phase.as_ref()]
        .into_iter()
        .flatten()
        .any(|text| text.split(|c: char| !c.is_alphanumeric()).any(|word| names.contains(&word)))
}

fn frames(document: &Document, module: ModuleId) -> Vec<FrameMeasure> {
    read_table(document, module, None, 0).unwrap().frames
}

fn close(a: f32, b: f32, within: f32) -> bool {
    (a - b).abs() <= within
}

#[test]
fn every_snippet_is_a_formula_the_table_takes_on_one_frame_and_over_many() {
    for (kind, about, module_kind) in [
        ("harmonics", TableAbout::Harmonics, "wavetable"),
        ("wave", TableAbout::Wave, "wavetable"),
        ("response", TableAbout::Harmonics, "filter table"),
        ("shaper", TableAbout::Wave, "shaper table"),
    ] {
        let all = snippets(kind);
        assert!(!all.is_empty());
        for snippet in &all {
            // On a table of four saws, so that one that changes what is there has something.
            let (mut document, module) = patch_of(module_kind);
            let saw = Snippet { name: "saw".into(), formula: "1 / h".into(), phase: Some("0".into()) };
            run(&mut document, module, TableAbout::Harmonics, &saw, 1, 4).unwrap();
            for (first, last) in [(2, 2), (1, 4), (3, 8)] {
                if let Err(why) = run(&mut document, module, about, snippet, first, last) {
                    panic!("{kind} snippet {}, frames {first} to {last}: {why}", snippet.name);
                }
            }
            // A wave snippet has no phase formula to give.
            assert!(about == TableAbout::Harmonics || snippet.phase.is_none(), "{}", snippet.name);
            // A response or a curve is a number everywhere: none of it is lost to a power of a
            // negative or a root of one.
            let reading = read_table(&document, module, Some(2), 0).unwrap();
            let read = reading.frame.unwrap();
            assert!(
                read.amplitudes.iter().chain(&read.points).all(|v| v.is_finite()),
                "{kind} snippet {}",
                snippet.name
            );
        }
        // A name is what the list says and what typed letters find: each its own.
        for (n, snippet) in all.iter().enumerate() {
            assert!(all[..n].iter().all(|other| other.name != snippet.name), "{}", snippet.name);
        }
    }
}

#[test]
fn the_classic_waves_are_the_waves_they_are_named_for() {
    let made = |kind: &str, about: TableAbout, name: &str| {
        let (mut document, module) = patch();
        run(&mut document, module, about, &named(kind, name), 1, 1).unwrap();
        frames(&document, module)[0]
    };
    let harmonic = |name: &str| made("harmonics", TableAbout::Harmonics, name);

    let sine = harmonic("sine");
    assert_eq!((sine.harmonics, sine.highest), (1, 1));
    assert!(close(sine.peak, 1.0, 1e-4));

    // Full scale but for Gibbs' ripple at the jumps; every harmonic, and the odd ones alone.
    let saw = harmonic("falling saw");
    assert!(close(saw.peak, 1.18, 0.01) && close(saw.brightness, 4.6, 0.1), "{saw:?}");
    assert!(close(saw.odd, 0.75, 0.01), "{saw:?}");
    // The rising saw is the falling one upside down: the same harmonics, each half a cycle on.
    let (mut document, module) = patch();
    run(&mut document, module, TableAbout::Harmonics, &named("harmonics", "rising saw"), 1, 1).unwrap();
    let rising = read_table(&document, module, Some(1), 0).unwrap().frame.unwrap();
    assert_eq!(frames(&document, module)[0], saw);
    assert!(rising.phases.iter().take(64).all(|phase| close(*phase, 0.5, 1e-3)), "{:?}", &rising.phases[..8]);
    // Drawn as waves, they are the same two: the falling saw's harmonics all in sine phase, the
    // rising saw's half a cycle on, each 2 / (pi h) but for what sampling the jump folds back.
    let turn = |a: f32, b: f32| (a - b).rem_euclid(1.0).min((b - a).rem_euclid(1.0));
    for (name, phase) in [("falling saw", 0.0), ("rising saw", 0.5)] {
        let (mut document, module) = patch();
        run(&mut document, module, TableAbout::Wave, &named("wave", name), 1, 1).unwrap();
        let drawn = read_table(&document, module, Some(1), 0).unwrap().frame.unwrap();
        for h in 1..=16 {
            assert!(turn(drawn.phases[h - 1], phase) < 0.01, "{name}, harmonic {h}: {:?}", drawn.phases[h - 1]);
            let expected = 2.0 / (std::f32::consts::PI * h as f32);
            assert!(close(drawn.amplitudes[h - 1], expected, 0.01 * expected), "{name}, harmonic {h}");
        }
    }
    let square = harmonic("square");
    assert!(close(square.peak, 1.18, 0.01) && close(square.brightness, 3.3, 0.1), "{square:?}");
    assert!(close(square.odd, 1.0, 1e-6));

    // No jump, so no ripple: full scale, and nearly all of it the first harmonic.
    let triangle = harmonic("triangle");
    assert!(close(triangle.peak, 1.0, 1e-3) && close(triangle.odd, 1.0, 1e-6), "{triangle:?}");
    assert!(triangle.brightness < 1.1);

    // A quarter wide: every fourth harmonic is missing. Up for a quarter of the cycle and down
    // for the rest, 2 from top to bottom, so a level of the root of three quarters.
    let pulse = harmonic("pulse, a quarter wide");
    assert!(close(pulse.rms, 0.75f32.sqrt(), 0.01), "{pulse:?}");

    // Every harmonic at its top at once, and so one sample at full scale.
    let impulse = harmonic("impulse");
    assert!(close(impulse.peak, 1.0, 1e-3) && impulse.highest == 1024, "{impulse:?}");

    let wave = made("wave", TableAbout::Wave, "sine");
    assert_eq!((wave.harmonics, wave.highest), (1, 1));
    assert!(close(wave.peak, 1.0, 1e-4));
}

#[test]
fn a_snippet_over_the_frames_makes_the_table_its_name_says() {
    // One harmonic to a frame, climbing.
    let (mut document, module) = patch();
    let climbing = named("harmonics", "one harmonic to a frame");
    run(&mut document, module, TableAbout::Harmonics, &climbing, 1, 5).unwrap();
    let highest: Vec<u32> = frames(&document, module).iter().map(|frame| frame.highest).collect();
    assert_eq!(highest, [1, 2, 3, 4, 5]);

    // The first frame, a sine, played from once in the cycle to four times.
    let (mut document, module) = patch();
    let sweep = named("wave", "sync sweep of the first frame, over the frames");
    run(&mut document, module, TableAbout::Wave, &sweep, 1, 4).unwrap();
    let swept = frames(&document, module);
    assert_eq!((swept[0].harmonics, swept[0].highest), (1, 1));
    assert_eq!((swept[3].harmonics, swept[3].highest), (1, 4));
    assert!(swept.iter().all(|frame| close(frame.peak, 1.0, 1e-3)), "{swept:?}");

    // A saw that dulls: each frame less bright than the one before.
    let (mut document, module) = patch();
    let dulling = named("harmonics", "saw dulling to a sine, over the frames");
    run(&mut document, module, TableAbout::Harmonics, &dulling, 1, 8).unwrap();
    let dulled = frames(&document, module);
    assert!(dulled.windows(2).all(|pair| pair[1].brightness < pair[0].brightness), "{dulled:?}");
}

#[test]
fn every_function_snippet_is_a_formula_of_x_that_is_a_number_somewhere() {
    let all = snippets("function");
    assert!(!all.is_empty());
    for snippet in &all {
        let table = calmsynth_wavetables::function(&snippet.formula)
            .unwrap_or_else(|why| panic!("function snippet {}: {}", snippet.name, why.0));
        // Each is a number over 0 to 1, where a key or a velocity brought there plays it.
        let from = table.len() / 2;
        assert!(table[from..].iter().all(|v| v.is_finite()), "{}", snippet.name);
        assert!(snippet.phase.is_none(), "{}", snippet.name);
    }
    for (n, snippet) in all.iter().enumerate() {
        assert!(all[..n].iter().all(|other| other.name != snippet.name), "{}", snippet.name);
    }
    // The ones named for what they reach, measured.
    let at = |name: &str, x: f32| {
        let table = calmsynth_wavetables::function(&named("function", name).formula).unwrap();
        table[((x + 1.0) * 1024.0).round() as usize]
    };
    let close = |a: f32, b: f32| (a - b).abs() < 1e-5 * b.abs().max(1.0);
    assert!(close(at("a piano's inharmonicity over the keyboard, 0.0001 to 0.01", 0.0), 0.0001));
    assert!(close(at("a piano's inharmonicity over the keyboard, 0.0001 to 0.01", 1.0), 0.01));
    assert!(close(at("a piano's decay over the keyboard, 10 seconds to 1", 0.0), 10.0));
    assert!(close(at("a piano's decay over the keyboard, 10 seconds to 1", 1.0), 1.0));
    assert!(close(at("a hundredfold, 1 to 100", 1.0), 100.0));
    assert_eq!(at("a switch at a half", 0.25), 0.0);
    assert_eq!(at("a switch at a half", 0.75), 1.0);
}

#[test]
fn every_curve_snippet_goes_from_the_segments_level_to_the_next_points() {
    let all = snippets("curve");
    assert!(!all.is_empty());
    for snippet in &all {
        let table = calmsynth_wavetables::curve(&snippet.formula)
            .unwrap_or_else(|why| panic!("curve snippet {}: {}", snippet.name, why.0));
        let (first, last) = (table[0], table[table.len() - 1]);
        assert!(close(first, 0.0, 1e-6) && close(last, 1.0, 1e-6), "{}: {first} to {last}", snippet.name);
        assert!(snippet.phase.is_none(), "{}", snippet.name);
    }
}

/// A resonator's snippets are formulas of n that give a number for every mode there can be;
/// every ratio puts the first mode at the pitch and none below nothing, and the bar and the
/// marimba's bar are where their names say.
#[test]
fn every_mode_snippet_is_a_number_for_every_mode_and_the_first_mode_is_at_the_pitch() {
    let most = calmsynth_dsp::modal::MOST_MODES;
    for kind in ["ratios", "levels"] {
        let all = snippets(kind);
        assert!(!all.is_empty());
        for (n, snippet) in all.iter().enumerate() {
            let table = calmsynth_wavetables::modes(&snippet.formula, most)
                .unwrap_or_else(|why| panic!("{kind} snippet {}: {}", snippet.name, why.0));
            assert_eq!(table.len(), most);
            if kind == "ratios" {
                assert!(close(table[0], 1.0, 0.04), "{}: the first mode at {}", snippet.name, table[0]);
                assert!(table.iter().all(|&ratio| ratio > 0.0), "{}", snippet.name);
            }
            assert!(snippet.phase.is_none(), "{}", snippet.name);
            assert!(all[..n].iter().all(|other| other.name != snippet.name), "{}", snippet.name);
        }
    }
    let ratios = |name: &str| calmsynth_wavetables::modes(&named("ratios", name).formula, 4).unwrap();
    assert_eq!(ratios("a marimba's bar, tuned to 1, 4, and 10")[..3], [1.0, 4.0, 10.0]);
    let bar = ratios("nearly a free bar");
    for (heard, wanted) in bar.iter().zip([1.0, 2.7565, 5.4039, 8.9330]) {
        assert!(close(*heard, wanted, 0.08), "{bar:?}");
    }
}

/// A filter table's response snippet made on frames `first` to `last` of a new filter table, and
/// each frame's gain at every harmonic, harmonic h at index h - 1, r being h / 24.
fn responses(name: &str, first: u32, last: u32) -> Vec<Vec<f32>> {
    let (mut document, module) = patch_of("filter table");
    run(&mut document, module, TableAbout::Harmonics, &named("response", name), first, last).unwrap();
    (first..=last)
        .map(|frame| {
            let mut gains = read_table(&document, module, Some(frame), 0).unwrap().frame.unwrap().amplitudes;
            gains.resize(1024, 0.0);
            gains
        })
        .collect()
}

fn db(gain: f32) -> f32 {
    20.0 * gain.max(1e-6).log10()
}

#[test]
fn the_responses_are_the_filters_they_are_named_for() {
    let one = |name: &str| responses(name, 1, 1).remove(0);
    let at = |gains: &[f32], h: usize| db(gains[h - 1]);
    let near = |heard: f32, wanted: f32| (heard - wanted).abs() < 0.3;

    // Butterworth: -3 dB at the cutoff, then 12 dB an octave for each two poles.
    let low = one("low pass, 24 dB an octave");
    assert!(near(at(&low, 24), -3.0) && near(at(&low, 6), 0.0) && near(at(&low, 96), -48.2), "{}", at(&low, 96));
    let high = one("high pass, 12 dB an octave");
    assert!(near(at(&high, 24), -3.0) && near(at(&high, 6), -24.1) && near(at(&high, 96), 0.0));
    // Q 4: the peak at the cutoff is 12 dB.
    assert!(near(at(&one("low pass with a peak of 12 dB"), 24), 12.0));
    let narrow = one("band pass, narrow");
    assert!(near(at(&narrow, 24), 0.0) && at(&narrow, 48) < -20.0 && at(&narrow, 12) < -20.0);
    assert!(at(&one("notch"), 24) < -100.0);
    let bell = one("bell, 12 dB up at the cutoff, an octave wide");
    assert!(near(at(&bell, 24), 12.0) && near(at(&bell, 34), 6.0));

    // Teeth on every whole r at 0 dB, the troughs between at -19 dB.
    let comb = one("comb, teeth on the harmonics");
    for tooth in [24, 48, 72, 96] {
        assert!(near(at(&comb, tooth), 0.0) && near(at(&comb, tooth + 12), -19.1), "{tooth}");
    }
    // Only the odd ones.
    let odd = one("comb, odd harmonics only, hollow");
    assert!(near(at(&odd, 24), 0.0) && near(at(&odd, 72), 0.0) && near(at(&odd, 48), -19.1));
    // A free bar's modes, 1, 2.76, 5.40: the teeth there, and the troughs between.
    let bar = one("comb, teeth at a free bar's modes");
    for (tooth, trough) in [(24, 44), (66, 94), (130, 170)] {
        assert!(at(&bar, tooth) > -1.0 && at(&bar, trough) < -15.0, "{tooth}: {}", at(&bar, tooth));
    }

    // Mirrored, a low pass's gain at r is the high pass's at 1 / r.
    let (mut document, module) = patch_of("filter table");
    run(&mut document, module, TableAbout::Harmonics, &named("response", "low pass, 24 dB an octave"), 1, 1).unwrap();
    run(
        &mut document,
        module,
        TableAbout::Harmonics,
        &named("response", "mirrored about the cutoff, so a low pass becomes a high pass"),
        1,
        1,
    )
    .unwrap();
    let mirrored = read_table(&document, module, Some(1), 0).unwrap().frame.unwrap().amplitudes;
    assert!(near(db(mirrored[12 - 1]), at(&low, 48)) && near(db(mirrored[96 - 1]), at(&low, 6)));

    // Ah's first formant, 730 hertz at a cutoff of a kilohertz: r 0.73, harmonic 17.5.
    let ah = one("vowel ah, with the cutoff at 1 kilohertz");
    assert!(at(&ah, 18) > at(&ah, 10) + 6.0 && at(&ah, 18) > at(&ah, 36) + 6.0);
}

#[test]
fn the_responses_over_the_frames_move_as_their_names_say() {
    // Steeper each frame: the gain two octaves up falls further.
    let steepening = responses("low pass steepening from 6 to 48 dB an octave, over the frames", 1, 8);
    let falls: Vec<f32> = steepening.iter().map(|gains| db(gains[96 - 1])).collect();
    assert!(falls.windows(2).all(|pair| pair[1] < pair[0]), "{falls:?}");
    assert!((falls[0] + 12.3).abs() < 0.5 && (falls[7] + 96.3).abs() < 1.0, "{falls:?}");

    // Each frame's loudest harmonic, climbing.
    let loudest = |gains: &Vec<f32>| (0..gains.len()).max_by(|&a, &b| gains[a].total_cmp(&gains[b])).unwrap() + 1;
    let band = responses("band pass sweeping up four octaves, over the frames", 1, 5);
    assert_eq!(band.iter().map(loudest).collect::<Vec<_>>(), [6, 12, 24, 48, 96]);

    // The vowels: ee's first formant, 270 hertz, at r 0.27, is the third frame's loudest.
    let vowels = responses("vowels ah, eh, ee, oh, oo, with the cutoff at 1 kilohertz, over the frames", 1, 5);
    let firsts: Vec<usize> = vowels.iter().map(loudest).collect();
    assert_eq!(firsts, [18, 13, 6, 14, 7], "{firsts:?}");

    // A comb's teeth sharpening: the trough deeper each frame, the teeth staying at 0 dB.
    let comb = responses("comb feedback rising, over the frames", 1, 4);
    let troughs: Vec<f32> = comb.iter().map(|gains| db(gains[36 - 1])).collect();
    assert!(troughs.windows(2).all(|pair| pair[1] < pair[0]), "{troughs:?}");
    assert!(comb.iter().all(|gains| db(gains[48 - 1]).abs() < 0.3));
}

/// A shaper table's snippet made on frames `first` to `last` of a new shaper table, and each
/// frame's output at inputs from -1 to 1 in steps of an eighth.
fn curves(name: &str, first: u32, last: u32) -> Vec<Vec<f32>> {
    let (mut document, module) = patch_of("shaper table");
    run(&mut document, module, TableAbout::Wave, &named("shaper", name), first, last).unwrap();
    (first..=last).map(|frame| read_table(&document, module, Some(frame), 0).unwrap().frame.unwrap().points).collect()
}

#[test]
fn the_shapers_are_the_curves_they_are_named_for() {
    let one = |name: &str| curves(name, 1, 1).remove(0);
    // Point 8 is the input 0, point 12 a half, point 16 full scale.
    let straight = one("straight through");
    assert!((straight[12] - 0.5).abs() < 1e-3 && straight[8].abs() < 1e-3);

    // Every symmetric clipper goes through nothing and reaches full scale; the soft ones above
    // the straight line between.
    for name in ["soft clip", "soft clip, cubic, the gentlest", "arctangent, a rounder knee", "a long gentle knee"] {
        let curve = one(name);
        assert!(curve[8].abs() < 1e-3 && (curve[16] - 1.0).abs() < 0.02, "{name}: {curve:?}");
        assert!(curve[12] > 0.5 && (curve[4] + curve[12]).abs() < 1e-3, "{name}: {curve:?}");
    }

    // Full-wave: the same up as down, so a sine comes out twice as often.
    let rectified = one("full-wave rectified, an octave up");
    assert!((rectified[4] - rectified[12]).abs() < 1e-3 && (rectified[8] + 1.0).abs() < 1e-3);

    // The triangle fold is the input up to full scale, then folds back: 3 * 0.5 = 1.5 is 0.5.
    let folded = one("triangle fold, three times over");
    assert!((folded[9] - 0.375).abs() < 0.01 && (folded[12] - 0.5).abs() < 0.01, "{folded:?}");

    // Chebyshev's third: T3(0.5) = cos(3 * 60 degrees) = -1.
    let third = one("Chebyshev: a sine in, its third harmonic out");
    assert!((third[12] + 1.0).abs() < 0.01 && (third[8]).abs() < 0.01, "{third:?}");

    let crushed = one("crushed to 17 levels");
    assert!(crushed.iter().all(|v| (v * 8.0 - (v * 8.0).round()).abs() < 1e-3), "{crushed:?}");
}

#[test]
fn the_chebyshev_frames_turn_a_sine_into_each_harmonic_in_turn() {
    // T_n(cos theta) = cos(n theta): at the input cos(60 degrees), a half, frame n gives
    // cos(n * 60 degrees).
    let frames = curves("Chebyshev: frame n gives a sine's nth harmonic, over the frames", 1, 6);
    for (n, curve) in frames.iter().enumerate() {
        let wanted = ((n + 1) as f32 * std::f32::consts::FRAC_PI_3).cos();
        assert!((curve[12] - wanted).abs() < 0.01, "frame {}: {} for {wanted}", n + 1, curve[12]);
    }
}
