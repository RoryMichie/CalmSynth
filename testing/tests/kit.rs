//! The instrument kit (engine/src/modules/kits/instrument.rs): the same bits as the reference with and
//! without its soundboard; and, as a survey, what it plays beside the piano built from parts.

use calmsynth_engine::modules::InstrumentKit;
use calmsynth_engine::settings::SettingChange;
use std::sync::Arc;

use calmsynth_engine::{Document, EngineConfig, Event, ModuleSpec, Played};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;
use calmsynth_testing::reference::render_one_sample_at_a_time;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 0.7 } }
}

fn released(at: usize, key: u8) -> Event {
    Event { at, played: Played::Released { key } }
}

/// The piano kit straight into the output, with or without its board.
fn kit_patch(body: &str) -> Document {
    kit_patch_and_id(body).0
}

/// The same, with the kit's id.
fn kit_patch_and_id(body: &str) -> (Document, calmsynth_engine::ModuleId) {
    let mut patch = Document::new();
    let kit = patch.add(InstrumentKit::piano());
    let output = patch.output();
    patch.connect(kit.port(InstrumentKit::AUDIO), output.port(0)).unwrap();
    let chosen = ["plate", "none", "board"].iter().position(|&b| b == body).unwrap();
    let spec = InstrumentKit::piano().with_setting("body", &SettingChange::Choice(chosen)).unwrap();
    patch.replace(kit, spec).unwrap();
    (patch, kit)
}

/// The piano kit heard through a board of so many modes alone, its strings silent, with the
/// board's width and the spacing as given.
fn board_patch(modes: i64, width: f32, spacing: f32) -> Document {
    let (mut patch, kit) = kit_patch_and_id("board");
    // The sympathetic strings are alike on both sides and would narrow what is measured.
    let spec = patch
        .spec(kit)
        .unwrap()
        .with_setting("soundboard modes", &SettingChange::Whole(modes))
        .unwrap()
        .with_setting("sympathetic", &SettingChange::Switch(false))
        .unwrap();
    patch.replace(kit, spec).unwrap();
    patch.set_rest(kit.port(InstrumentKit::STRINGS_LEVEL), -60.0).unwrap();
    patch.set_rest(kit.port(InstrumentKit::BOARD_LEVEL), 0.0).unwrap();
    patch.set_rest(kit.port(InstrumentKit::BOARD_WIDTH), width).unwrap();
    patch.set_rest(kit.port(InstrumentKit::SPACING), spacing).unwrap();
    patch
}

/// The correlation of two sides, -1 to 1.
fn correlation(left: &[f32], right: &[f32]) -> f32 {
    let (mut lr, mut ll, mut rr) = (0.0f64, 0.0f64, 0.0f64);
    for (&l, &r) in left.iter().zip(right) {
        lr += f64::from(l) * f64::from(r);
        ll += f64::from(l) * f64::from(l);
        rr += f64::from(r) * f64::from(r);
    }
    (lr / (ll * rr).sqrt().max(1e-30)) as f32
}

/// The same in blocks of 64 and in uneven blocks, some of a sample.
fn same_in_any_blocks(patch: &Document) {
    let whole = render(patch, CONFIG, &[64; 80], &played()).both();
    let cut = render(patch, CONFIG, &UNEVEN, &played()).both();
    assert_same_bits(&whole, &cut);
}

/// Uneven blocks adding up to 5120 samples.
const UNEVEN: [usize; 12] = [1, 31, 33, 7, 1, 500, 64, 3, 997, 1, 1483, 1999];

#[test]
fn the_kit_through_its_board_is_the_same_in_any_blocks() {
    same_in_any_blocks(&board_patch(256, 1.0, 0.0));
}

#[test]
fn a_spaced_kit_is_the_same_in_any_blocks() {
    let (mut patch, kit) = kit_patch_and_id("plate");
    patch.set_rest(kit.port(InstrumentKit::SPACING), 0.0015).unwrap();
    same_in_any_blocks(&patch);
}

/// The spacing puts a bass note's right side later than its left by the spacing's share of the
/// key's distance from the middle, and a note in the middle not at all.
#[test]
fn the_spacing_puts_the_far_side_late() {
    let (mut patch, kit) = kit_patch_and_id("none");
    // The sympathetic strings are alike on both sides and would blur the lag.
    let spec = patch.spec(kit).unwrap().with_setting("sympathetic", &SettingChange::Switch(false)).unwrap();
    patch.replace(kit, spec).unwrap();
    patch.set_rest(kit.port(InstrumentKit::SPACING), 0.001).unwrap();
    patch.set_rest(kit.port(InstrumentKit::WIDTH), 0.0).unwrap();
    patch.set_rest(kit.port(InstrumentKit::KNOCK), -60.0).unwrap();
    let lag_of = |key: u8| {
        let played = [Event { at: 0, played: Played::Pressed { key, velocity: 0.7 } }];
        let out = render(&patch, CONFIG, &[64; 40], &played);
        // The lag that lines the right side up with the left best, over the first 2560 samples.
        let (left, right) = (&out.left[..2560], &out.right[..2560]);
        (0..96usize)
            .max_by(|&a, &b| {
                let score = |lag: usize| left[..2560 - lag].iter().zip(&right[lag..]).map(|(l, r)| l * r).sum::<f32>();
                score(a).partial_cmp(&score(b)).unwrap()
            })
            .unwrap()
    };
    // A0 is 1 ms, 48 samples, late on the right; the middle key, 64.5, has no key, and 64 is
    // half a sample late.
    assert_eq!(lag_of(21), 48);
    assert!(lag_of(64) <= 1);
}

/// Through the board alone, with its width at 1, a high note's sides are far apart and a low
/// note's alike; with its width at 0 every note is alike on both sides.
#[test]
fn the_board_hears_the_treble_apart_and_the_bass_alike() {
    let ringing = |patch: &Document, key: u8| {
        let played = [Event { at: 0, played: Played::Pressed { key, velocity: 0.7 } }];
        let out = render(patch, CONFIG, &[64; 400], &played);
        correlation(&out.left[2400..], &out.right[2400..])
    };
    // One note's sides correlate by the phases its few partials happen to draw, so an octave
    // of keys is taken: the mean over C2 to B2, and over C6 to B6.
    let octave = |patch: &Document, from: u8| (from..from + 12).map(|key| ringing(patch, key)).sum::<f32>() / 12.0;
    let wide = board_patch(768, 1.0, 0.0);
    let (low, high) = (octave(&wide, 36), octave(&wide, 84));
    // Measured at 0.48 and 0.01: a bass note's partials reach well above 150 Hz, where the
    // sides begin to part.
    assert!(
        low > 0.35 && low > high + 0.3,
        "through the wide board: the second octave correlates {low:.2}, the sixth {high:.2}"
    );
    assert!(high < 0.3, "the sixth octave through the wide board: correlation {high:.2}");
    let narrow = board_patch(768, 0.0, 0.0);
    let (low, high) = (ringing(&narrow, 36), ringing(&narrow, 96));
    assert!(low > 0.999 && high > 0.999, "through the narrow board: {low:.3}, {high:.3}");
}

/// Through the board alone the keys stay about as even as the evening leaves them: every sixth
/// key from C2 to C7 within 6 dB of their mean, by the evening's own measure.
#[test]
fn the_keys_are_even_through_the_board_alone() {
    let patch = board_patch(768, 1.0, 0.0);
    let mut blends = Vec::new();
    for key in (36..=96).step_by(6) {
        let played = [Event { at: 0, played: Played::Pressed { key, velocity: 0.7 } }];
        let out = render(&patch, CONFIG, &[64; 300], &played).left;
        let piece = &out[..19_200];
        let peak = piece.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let rms = (piece.iter().map(|s| s * s).sum::<f32>() / piece.len() as f32).sqrt();
        blends.push(0.5 * (20.0 * peak.log10() + 20.0 * rms.log10()));
    }
    let mean = blends.iter().sum::<f32>() / blends.len() as f32;
    for (blend, key) in blends.iter().zip((36..=96).step_by(6)) {
        assert!(
            (blend - mean).abs() < 6.0,
            "key {key} through the board: {blend:.1} dB, the mean {mean:.1}; all {blends:?}"
        );
    }
}

fn played() -> Vec<Event> {
    vec![pressed(0, 48), pressed(300, 67), released(2000, 48), pressed(2500, 96), released(4000, 67)]
}

#[test]
fn the_kit_without_its_board_is_as_the_reference_has_it() {
    let patch = kit_patch("none");
    let engine = render(&patch, CONFIG, &[64; 80], &played());
    let reference = render_one_sample_at_a_time(&patch, CONFIG, 5120, &played());
    assert_same_bits(&engine.left, &reference[0]);
}

#[test]
fn the_kit_with_its_board_is_as_the_reference_has_it() {
    let patch = kit_patch("plate");
    let engine = render(&patch, CONFIG, &[64; 80], &played());
    let reference = render_one_sample_at_a_time(&patch, CONFIG, 5120, &played());
    assert_same_bits(&engine.left, &reference[0]);
}

/// A survey: one note at C4 at 0.7, the kit's strings alone against the piano built from parts.
/// `cargo test -p calmsynth-testing --test kit survey -- --ignored --nocapture`
#[test]
#[ignore]
fn survey_the_kit_beside_the_parts() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../patches/piano.calmsynth")).unwrap();
    let parts = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&text).unwrap()).unwrap();
    let kit = kit_patch("none");
    for key in [36u8, 48, 60, 72, 84] {
        let played = [pressed(0, key), released(24_000, key)];
        let a = render(&parts, CONFIG, &[64; 750], &played).left;
        let b = render(&kit, CONFIG, &[64; 750], &played).left;
        let peak = |x: &[f32]| x.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let rms = |x: &[f32]| 20.0 * (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt().log10();
        println!(
            "key {key}: parts peak {:.3} rms {:.1} dB; kit peak {:.3} rms {:.1} dB",
            peak(&a),
            rms(&a[..24_000]),
            peak(&b),
            rms(&b[..24_000])
        );
    }
}

/// A survey: the kit's strings at C4 beside a mallet and a string module given the very numbers
/// the kit has at C4, so that the two should differ by the kit's evening of the keys alone,
/// -5.2 dB; and each of the kit's inputs moved alone, for which breaks the reference.
/// `cargo test -p calmsynth-testing --test kit bisect -- --ignored --nocapture`
#[test]
#[ignore]
fn survey_bisect() {
    use calmsynth_engine::modules::{Mallet, Oscillator, StringResonator};
    let mut parts = Document::new();
    let hammer = parts.add(
        Mallet { hardness: 1038.0, dynamics: 14.0, stiffening: 1.5, noise: 0.03, give: 0.845, ..Mallet::default() }
            .felt(),
    );
    let strings = parts.add(
        StringResonator {
            unison: 3,
            detune: 0.025,
            strike: 0.0866,
            inharmonicity: 0.00088,
            decay: 4.04,
            top_decay: 0.70,
            ..StringResonator::default()
        }
        .damped(0.12, 0.0),
    );
    let output = parts.output();
    parts.connect(hammer.port(0), strings.port(StringResonator::AUDIO)).unwrap();
    parts.connect(strings.port(0), output.port(0)).unwrap();
    parts.connect(strings.port(StringResonator::STRUCK), hammer.port(Mallet::STRING)).unwrap();
    let kit = kit_patch("none");
    let one_note = [pressed(0, 60), released(24_000, 60)];
    let a = render(&parts, CONFIG, &[64; 750], &one_note).left;
    let b = render(&kit, CONFIG, &[64; 750], &one_note).left;
    let peak = |x: &[f32]| x.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    println!(
        "C4: parts peak {:.4}; kit peak {:.4}; ratio {:.3} (evened would be 0.550)",
        peak(&a),
        peak(&b),
        peak(&b) / peak(&a)
    );
    let first = |x: &[f32]| x.iter().position(|s| s.abs() > 1e-4);
    println!("first sound: parts {:?}, kit {:?}", first(&a), first(&b));

    // Each input moved alone.
    let spec = InstrumentKit::piano();
    for port in 0..spec.inputs().len() {
        let mut patch = Document::new();
        let kit = patch.add(InstrumentKit::piano());
        let mover = patch.add(Oscillator::hertz(3.0));
        patch.connect(mover.port(0), kit.port(port)).unwrap();
        let output = patch.output();
        patch.connect(kit.port(InstrumentKit::AUDIO), output.port(0)).unwrap();
        patch.connect(kit.port(InstrumentKit::STRINGS), output.port(0)).unwrap();
        let played = played();
        let engine = render(&patch, CONFIG, &[64; 64], &played).left;
        let reference = render_one_sample_at_a_time(&patch, CONFIG, 4096, &played);
        let differs = engine.iter().zip(&reference[0]).position(|(a, b)| a.to_bits() != b.to_bits());
        println!(
            "input {port} {}: {}",
            spec.inputs()[port].name,
            match differs {
                Some(at) => format!("differs at {at}"),
                None => "same".into(),
            }
        );
    }
}

/// The kit evens its own keys by measuring itself: every preset, played a key at a time at a
/// velocity of 0.7, comes to within 4 dB of the same level on every third key from C2 to C7 that
/// it speaks on, by the measure the evening uses, and the presets are within 4 dB of one
/// another. Before, each had a level set by hand, the marimba fell 17 dB from C2 to C7, and the
/// piano's table was pasted from a survey.
#[test]
fn every_preset_is_as_loud_on_every_key_and_as_the_others() {
    use calmsynth_engine::modules::Instrument;
    let mut means = Vec::new();
    for instrument in
        [Instrument::Piano, Instrument::Marimba, Instrument::Flute, Instrument::PanFlute, Instrument::BowedString]
    {
        let strikes = matches!(instrument, Instrument::Piano | Instrument::Marimba);
        let mut patch = Document::new();
        patch.set_voices(1).unwrap();
        let mut kit = InstrumentKit::of(instrument);
        // The bank is not in what the evening measures.
        kit.sympathetic = false;
        let kit = patch.add(kit);
        let output = patch.output();
        patch.connect(kit.port(InstrumentKit::AUDIO), output.port(0)).unwrap();
        let mut blends = Vec::new();
        for key in (36..=96).step_by(6) {
            let played = [Event { at: 0, played: Played::Pressed { key, velocity: 0.7 } }];
            // The first 0.4 s of a strike, and 0.6 s to 1 s of a held exciter, once settled.
            let out = render(&patch, CONFIG, &[64; 750], &played).left;
            let piece = if strikes { &out[..19_200] } else { &out[28_800..48_000] };
            let peak = piece.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            let rms = (piece.iter().map(|s| s * s).sum::<f32>() / piece.len() as f32).sqrt();
            blends.push(0.5 * (20.0 * peak.log10() + 20.0 * rms.log10()));
        }
        let mean = blends.iter().sum::<f32>() / blends.len() as f32;
        for (blend, key) in blends.iter().zip((36..=96).step_by(6)) {
            assert!((blend - mean).abs() < 4.0, "{instrument:?} at key {key}: {blend:.1} dB, its mean {mean:.1}");
        }
        means.push((instrument, mean));
    }
    let (least, most) = means.iter().fold((f32::MAX, f32::MIN), |(l, m), &(_, x)| (l.min(x), m.max(x)));
    assert!(most - least < 4.0, "the presets' levels: {means:?}");
}

/// A survey of the piano's evenness as the evening leaves it: every third key's blend of peak
/// and RMS over its first 0.4 s at 0.7, with the sympathetic strings off, and the evening's own
/// dB for it. `cargo test -p calmsynth-testing --test kit survey_evenness -- --ignored --nocapture`
#[test]
#[ignore]
fn survey_evenness() {
    let mut patch = Document::new();
    patch.set_voices(1).unwrap();
    let mut kit = InstrumentKit::piano();
    kit.sympathetic = false;
    let kit = patch.add(kit);
    let output = patch.output();
    patch.connect(kit.port(InstrumentKit::AUDIO), output.port(0)).unwrap();
    for key in (21..=108).step_by(3) {
        let played = [Event { at: 0, played: Played::Pressed { key, velocity: 0.7 } }];
        let out = render(&patch, CONFIG, &[64; 300], &played).left;
        let piece = &out[..19_200];
        let peak = piece.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let rms = (piece.iter().map(|s| s * s).sum::<f32>() / piece.len() as f32).sqrt();
        println!(
            "key {key}: peak {:.1} dB, rms {:.1} dB, blend {:.1}",
            20.0 * peak.log10(),
            20.0 * rms.log10(),
            0.5 * (20.0 * peak.log10() + 20.0 * rms.log10())
        );
    }
}

/// A survey of the kit's loudness: one note alike whatever the patch's voices; the same note
/// after a note of another register on the same voice; chords of so many notes; and a run of
/// the same note among others, each peak.
/// `cargo test -p calmsynth-testing --test kit loudness -- --ignored --nocapture`
#[test]
#[ignore]
fn survey_loudness() {
    let peak = |x: &[f32]| x.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let rms = |x: &[f32]| 20.0 * (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt().log10();
    let note = |at: usize, key: u8, held: usize| [pressed(at, key), released(at + held, key)];
    for voices in [1usize, 4, 24] {
        let mut patch = kit_patch("plate");
        patch.set_voices(voices).unwrap();
        let out = render(&patch, CONFIG, &[64; 750], &note(0, 60, 24_000)).left;
        println!("voices {voices}: C4 alone peak {:.4}, rms {:.1} dB", peak(&out), rms(&out[..24_000]));
    }
    // The same voice, another register before.
    let mut patch = kit_patch("plate");
    patch.set_voices(1).unwrap();
    let mut played = note(0, 24, 4_000).to_vec();
    played.extend(note(48_000, 60, 24_000));
    let out = render(&patch, CONFIG, &[64; 1200], &played).left;
    println!("C4 after C1 on the one voice: peak {:.4}, rms {:.1} dB", peak(&out[48_000..]), rms(&out[48_000..72_000]));
    let mut played = note(0, 96, 4_000).to_vec();
    played.extend(note(48_000, 60, 24_000));
    let out = render(&patch, CONFIG, &[64; 1200], &played).left;
    println!("C4 after C7 on the one voice: peak {:.4}, rms {:.1} dB", peak(&out[48_000..]), rms(&out[48_000..72_000]));
    // Chords.
    for count in [1usize, 2, 4, 8] {
        let patch = kit_patch("plate");
        let keys = [60u8, 64, 67, 72, 48, 52, 55, 76];
        let mut played: Vec<Event> = keys[..count].iter().flat_map(|&key| note(0, key, 24_000)).collect();
        played.sort_by_key(|event| event.at);
        let out = render(&patch, CONFIG, &[64; 750], &played).left;
        println!("chord of {count}: peak {:.4}, rms {:.1} dB", peak(&out), rms(&out[..24_000]));
    }
    // A run: C4 twenty times, with other notes between, on four voices.
    let mut patch = kit_patch("plate");
    patch.set_voices(4).unwrap();
    let mut played = Vec::new();
    for n in 0..20 {
        let at = n * 6_000;
        played.extend(note(at, 60, 2_000));
        played.extend(note(at + 3_000, [36u8, 84, 48, 72][n % 4], 2_000));
    }
    played.sort_by_key(|event| event.at);
    let out = render(&patch, CONFIG, &[64; 1875], &played).left;
    let peaks: Vec<String> = (0..20).map(|n| format!("{:.3}", peak(&out[n * 6_000..n * 6_000 + 3_000]))).collect();
    println!("C4 run peaks: {}", peaks.join(" "));
}

/// Under the plugin's conditions: 24 voices split among eight shards, run truly side by side, a
/// phrase of chords and runs with the pedal, and a plan made again half way; the same bits as
/// one shard.
#[test]
fn the_kit_on_eight_shards_is_the_kit_on_one() {
    use calmsynth_render::render_split;
    use calmsynth_testing::Threads;
    let mut patch = kit_patch("plate");
    patch.set_voices(24).unwrap();
    let mut played = Vec::new();
    for n in 0..12usize {
        let at = n * 2_000;
        for (k, key) in [48u8, 55, 64, 67, 72, 76].iter().enumerate() {
            if (n + k) % 3 != 0 {
                played.push(pressed(at + k * 50, *key));
                played.push(released(at + 1_500 + k * 50, *key));
            }
        }
    }
    played.push(Event { at: 100, played: Played::Pedal { down: true } });
    played.push(Event { at: 14_000, played: Played::Pedal { down: false } });
    played.sort_by_key(|event| event.at);
    let samples = 26_000;
    let one =
        render_split(&patch, CONFIG, &[64; 26_000 / 64 + 1][..samples / 64], &played, 1, &calmsynth_engine::Serial);
    let eight = render_split(&patch, CONFIG, &[64; 26_000 / 64 + 1][..samples / 64], &played, 8, &Threads);
    assert_same_bits(&eight.left, &one.left);
    let peak = one.left.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(peak > 0.05 && peak < 1.5, "peak {peak}");
}

/// A survey: the kit's whole output connected into the summed voices, as an insert in the
/// controller would wire it: one note against three.
/// `cargo test -p calmsynth-testing --test kit into_the_sum -- --ignored --nocapture`
#[test]
#[ignore]
fn survey_into_the_sum() {
    use calmsynth_engine::modules::SummedVoices;
    let peak = |x: &[f32]| x.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    for into_sum in [false, true] {
        let mut patch = Document::new();
        let kit = patch.add(InstrumentKit::piano());
        let sum = patch.add(SummedVoices { amplitude: 1.0 });
        let output = patch.output();
        if into_sum {
            patch.connect(kit.port(InstrumentKit::AUDIO), sum.port(SummedVoices::AUDIO)).unwrap();
            patch.connect(sum.port(0), output.port(0)).unwrap();
        } else {
            patch.connect(kit.port(InstrumentKit::AUDIO), output.port(0)).unwrap();
        }
        for count in [1usize, 3] {
            let keys = [60u8, 64, 67];
            let mut played: Vec<Event> =
                keys[..count].iter().flat_map(|&key| [pressed(0, key), released(24_000, key)]).collect();
            played.sort_by_key(|event| event.at);
            let out = render(&patch, CONFIG, &[64; 750], &played).left;
            println!(
                "{}: {count} note(s) peak {:.3}",
                if into_sum { "into the sum" } else { "to the output" },
                peak(&out)
            );
        }
    }
}

/// A part of modes: the marimba, a bar under a round mallet, is as the reference has it, with and
/// without a board, and a tine, a membrane, and a plate too; and a marimba's note rings and
/// lets its voice go.
#[test]
fn a_kit_of_modes_is_the_same_in_any_blocks_and_sounds() {
    use calmsynth_engine::modules::Instrument;
    for (part, body) in
        [(1usize, "none"), (1, "plate"), (2, "none"), (3, "none"), (4, "none"), (5, "none"), (6, "none")]
    {
        let mut patch = Document::new();
        let mut kit = InstrumentKit::of(Instrument::Marimba);
        kit.part_modes = 12;
        let kit = kit
            .with_setting("part", &SettingChange::Choice(part))
            .unwrap()
            .with_setting("body", &SettingChange::Choice(["plate", "none"].iter().position(|&b| b == body).unwrap()))
            .unwrap();
        let module = patch.add_named(kit, "kit".into());
        let output = patch.output();
        patch.connect(module.port(InstrumentKit::AUDIO), output.port(0)).unwrap();
        let engine = render(&patch, CONFIG, &[64; 80], &played());
        same_in_any_blocks(&patch);
        let peak = engine.left.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        // Sound, and a number: a membrane under the marimba's mallet and level peaks at 5.
        assert!(peak > 0.001 && peak < 50.0, "part {part} with {body}: peak {peak}");
    }
}

/// The exciters that act while the key is held, and the pluck: each on its instrument's part is
/// the same in any blocks; and the clarinet, the flute, and the bowed string speak at the note,
/// within a quarter tone, loud enough to hear, as the parts patches they come from do.
#[test]
fn the_blown_bowed_and_plucked_kits_are_the_same_in_any_blocks_and_speak() {
    use calmsynth_engine::modules::{Exciter, Instrument};
    fn level(piece: &[f32], hertz: f64) -> f64 {
        let (mut re, mut im, mut weight) = (0.0, 0.0, 0.0);
        let n = piece.len() as f64;
        for (k, &sample) in piece.iter().enumerate() {
            let window = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n).cos();
            let w = std::f64::consts::TAU * hertz * k as f64 / 48_000.0;
            re += window * f64::from(sample) * w.cos();
            im += window * f64::from(sample) * w.sin();
            weight += window;
        }
        2.0 * (re * re + im * im).sqrt() / weight
    }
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
    for (instrument, exciter, speaks) in [
        (Instrument::Clarinet, None, true),
        (Instrument::Flute, None, true),
        (Instrument::PanFlute, None, true),
        (Instrument::BowedString, None, true),
        (Instrument::Piano, Some(Exciter::Pluck), false),
    ] {
        let mut patch = Document::new();
        let mut kit = InstrumentKit::of(instrument);
        if let Some(exciter) = exciter {
            kit.exciter = exciter;
        }
        let module = patch.add_named(Arc::new(kit), "kit".into());
        let output = patch.output();
        patch.connect(module.port(InstrumentKit::AUDIO), output.port(0)).unwrap();
        same_in_any_blocks(&patch);
        if !speaks {
            continue;
        }
        // A3 held for a second: the second half of it sounding at the note.
        let one_note = [pressed(0, 57), released(48_000, 57)];
        let out = render(&patch, CONFIG, &[64; 750], &one_note).left;
        let piece = &out[24_000..48_000];
        let loud = piece.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(loud > 0.02, "{instrument:?} does not speak: {loud}");
        let heard = peak(piece, 220.0);
        let cents = 1200.0 * (heard / 220.0).log2();
        assert!(cents.abs() < 50.0, "{instrument:?}: {cents} cents out at A3");
        // The clarinet, the flutes, and the bowed string over their keyboards; the clarinet spoke
        // from C3 to C5 alone until its decay and bell were pairs. The flutes and the bowed string: each C in tune within 15 cents
        // and in its own register, no harmonic more than 12 dB over the first. The listening
        // set of 3 October found the flute 15 to 44 cents flat and the bowed string on its
        // twelfth at C3, its octave at C4, and two octaves up at E5.
        let keys: &[u8] = match instrument {
            Instrument::Flute | Instrument::PanFlute => &[48, 60, 72, 84, 96],
            Instrument::Clarinet => &[33, 36, 48, 60, 72, 84, 96],
            Instrument::BowedString => &[36, 48, 60, 72, 76, 84],
            _ => &[],
        };
        // By the strings output, the part before its body: the bowed string's body passes
        // little under its lowest mode, so its lowest notes are heard by their harmonics.
        let mut patch = Document::new();
        let module = patch.add_named(Arc::new(InstrumentKit::of(instrument)), "kit".into());
        let output = patch.output();
        patch.connect(module.port(InstrumentKit::STRINGS), output.port(0)).unwrap();
        for &key in keys {
            let hertz = 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0);
            let one_note = [pressed(0, key), released(48_000, key)];
            let out = render(&patch, CONFIG, &[64; 750], &one_note).left;
            let piece = &out[24_000..48_000];
            let heard = peak(piece, hertz);
            let cents = 1200.0 * (heard / hertz).log2();
            assert!(cents.abs() < 15.0, "{instrument:?}: {cents} cents out at key {key}");
            let first = level(piece, heard);
            for harmonic in 2..=12 {
                let at = heard * f64::from(harmonic);
                if at > 20_000.0 {
                    break;
                }
                let over = 20.0 * (level(piece, at) / first).log10();
                assert!(over < 12.0, "{instrument:?} at key {key}: harmonic {harmonic} is {over} dB over the first");
            }
        }
    }
}

/// The felt hammer on the piano's strings, the hammer and the strings as two bodies: the top of
/// the keyboard is even from key to key, and a key is louder by a steady step for each step of
/// velocity. The listening set of 3 October found, with the hammer feeling the string a sample
/// late and taking its speed for where it was, peaks from -13.5 dB at D6 to 0.6 over full scale
/// at C8 at one velocity, 10 dB between neighbours, and C6 rising 25 dB from a velocity of 0.4 to
/// 0.85.
#[test]
fn the_felt_hammer_is_even_over_the_top_keys_and_over_velocity() {
    let kit = kit_patch("none");
    let peak_of = |key: u8, velocity: f32| {
        let played = [
            Event { at: 0, played: Played::Pressed { key, velocity } },
            Event { at: 12_000, played: Played::Released { key } },
        ];
        let out = render(&kit, CONFIG, &[64; 250], &played).left;
        20.0 * out.iter().fold(0.0f32, |m, s| m.max(s.abs())).log10()
    };
    let top: Vec<f32> = (84..=108).map(|key| peak_of(key, 0.7)).collect();
    for (pair, key) in top.windows(2).zip(84..) {
        let step = (pair[1] - pair[0]).abs();
        assert!(step < 3.0, "keys {key} and {}: {:.1} and {:.1} dB", key + 1, pair[0], pair[1]);
    }
    let (least, most) = top.iter().fold((f32::MAX, f32::MIN), |(l, m), &p| (l.min(p), m.max(p)));
    assert!(most - least < 6.0, "the top two octaves' peaks run from {least:.1} to {most:.1} dB");
    assert!(most < 0.0, "a key is over full scale at {most:.1} dB");
    for key in [36u8, 60, 84, 96] {
        let levels: Vec<f32> = [0.1, 0.25, 0.4, 0.55, 0.7, 0.85, 1.0].iter().map(|&v| peak_of(key, v)).collect();
        for pair in levels.windows(2) {
            let step = pair[1] - pair[0];
            assert!((1.0..7.0).contains(&step), "key {key}: a step of velocity is {step:.1} dB, of {levels:?}");
        }
    }
}

/// The sympathetic strings: with C4 held under the pedal, the G5 string, which C4's third partial
/// drives, rings in the output more with the bank than without; and the bank's kit is as the
/// reference has it with the pedal in play.
#[test]
fn the_sympathetic_strings_ring_under_the_pedal() {
    fn level(piece: &[f32], hertz: f64) -> f64 {
        let (mut re, mut im, mut weight) = (0.0, 0.0, 0.0);
        let n = piece.len() as f64;
        for (k, &sample) in piece.iter().enumerate() {
            let window = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n).cos();
            let w = std::f64::consts::TAU * hertz * k as f64 / 48_000.0;
            re += window * f64::from(sample) * w.cos();
            im += window * f64::from(sample) * w.sin();
            weight += window;
        }
        2.0 * (re * re + im * im).sqrt() / weight
    }
    let played = vec![
        Event { at: 0, played: Played::Pedal { down: true } },
        pressed(10, 60),
        released(30_000, 60),
        Event { at: 40_000, played: Played::Pedal { down: false } },
    ];
    let mut levels = Vec::new();
    for on in [true, false] {
        let mut patch = Document::new();
        let mut kit = InstrumentKit::piano();
        kit.body = calmsynth_engine::modules::KitBody::None;
        // The bank 14.5 dB over the strings, where the piano has it level with them: at the
        // piano's own level the note's third partial, ringing as long as it does, hides what
        // the bank adds at G5.
        kit.rests.sympathetic_level = 14.5;
        let kit = kit.with_setting("sympathetic", &SettingChange::Switch(on)).unwrap();
        let module = patch.add_named(kit, "kit".into());
        let output = patch.output();
        patch.connect(module.port(InstrumentKit::AUDIO), output.port(0)).unwrap();
        let out = render(&patch, CONFIG, &[64; 750], &played).left;
        // The second half second of the held note, at G5's fundamental.
        levels.push(20.0 * level(&out[24_000..48_000], 783.99).log10());
        if on {
            let reference = render_one_sample_at_a_time(&patch, CONFIG, 48_000, &played);
            assert_same_bits(&out, &reference[0]);
        }
    }
    assert!(levels[0] > levels[1] + 1.0, "with the bank {:.1} dB, without {:.1}", levels[0], levels[1]);
}

/// A kit saved before 3 October 2026's renaming loads as it was: its "instrument" is its preset,
/// its soundboard's "modes", "aspect", and inputs are found under the soundboard's name, and
/// where they rested they rest.
#[test]
fn a_kit_saved_with_the_names_it_had_loads_as_it_was() {
    use calmsynth_engine::modules::Instrument;
    let mut patch = Document::new();
    let kit = patch.add(InstrumentKit::of(Instrument::BowedString));
    let output = patch.output();
    patch.connect(kit.port(InstrumentKit::AUDIO), output.port(0)).unwrap();
    let now = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&patch, None));
    let mut then = now.clone();
    for (is, was) in [
        ("\"preset\"", "\"instrument\""),
        ("\"soundboard modes\"", "\"modes\""),
        ("\"soundboard aspect\"", "\"aspect\""),
        ("\"soundboard frequency\"", "\"frequency\""),
        ("\"soundboard decay\"", "\"decay\""),
        ("\"soundboard top decay\"", "\"top decay\""),
        ("\"soundboard strike point\"", "\"strike point\""),
        ("\"soundboard pickup point\"", "\"pickup point\""),
        ("\"soundboard strings level\"", "\"strings level\""),
        ("\"soundboard level\"", "\"level\""),
    ] {
        assert!(then.contains(is), "the saved kit has no {is}");
        then = then.replace(is, was);
    }
    assert_ne!(then, now);
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&then).unwrap()).unwrap();
    let again = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&loaded, None));
    assert_eq!(again, now);
}

/// The kit offers the settings of the part and the body it has and no others (Rory, 4 October
/// 2026): strings and their keys for strings, a mouth for a bore, modes for a part of modes, the
/// soundboard's for a soundboard, the sympathetic strings' where they are on. One not offered may
/// still be set, as a patch file sets them in any order.
#[test]
fn the_kit_offers_the_settings_of_what_it_has() {
    use calmsynth_engine::modules::Instrument;
    let offered = |instrument| -> Vec<&'static str> {
        InstrumentKit::of(instrument).settings().iter().map(|setting| setting.name).collect()
    };
    assert_eq!(
        offered(Instrument::Piano),
        [
            "preset",
            "exciter",
            "part",
            "strings",
            "two strings from",
            "three strings from",
            "dampers to",
            "body",
            "soundboard modes",
            "tubes",
            "sympathetic",
            "sympathetic modes",
        ]
    );
    // The bowed string's body is a plate, which has an aspect.
    assert!(offered(Instrument::BowedString).contains(&"soundboard aspect"));
    assert_eq!(
        offered(Instrument::Marimba),
        ["preset", "exciter", "part", "part modes", "dampers to", "body", "tubes", "sympathetic"]
    );
    assert_eq!(
        offered(Instrument::Clarinet),
        ["preset", "exciter", "part", "mouth", "dampers to", "body", "tubes", "sympathetic"]
    );
    assert_eq!(
        offered(Instrument::BowedString),
        [
            "preset",
            "exciter",
            "part",
            "strings",
            "dampers to",
            "body",
            "soundboard modes",
            "soundboard aspect",
            "tubes",
            "sympathetic",
        ]
    );
    // A plate as the part has its aspect; and what is not offered is still set.
    let plate = InstrumentKit::marimba().with_setting("part", &SettingChange::Choice(4)).unwrap();
    assert!(plate.settings().iter().any(|setting| setting.name == "part aspect"));
    assert!(InstrumentKit::marimba().with_setting("strings", &SettingChange::Whole(2)).is_ok());
    assert!(InstrumentKit::marimba().with_setting("mouth", &SettingChange::Choice(1)).is_ok());
}

/// The sympathetic strings follow the strings' decay as it is moved, before the patch is built
/// again (Rory, 4 October 2026): with the pedal down and a note let ring, the decay pair set
/// short while it plays, by a rest as a knob gives it, takes the bank's ring away, where it
/// rang on as the preset had it; and the engine has it as the reference does, to the bit.
#[test]
fn the_sympathetic_strings_follow_a_decay_moved_while_playing() {
    let build = || {
        let mut patch = Document::new();
        let mut kit = InstrumentKit::piano();
        kit.body = calmsynth_engine::modules::KitBody::None;
        // Heard well over the strings, so that what is left when they are short is the bank's.
        kit.rests.sympathetic_level = 12.0;
        let module = patch.add_named(Arc::new(kit), "kit".into());
        let output = patch.output();
        patch.connect(module.port(InstrumentKit::AUDIO), output.port(0)).unwrap();
        (patch, module)
    };
    let (patch, module) = build();
    let rest =
        |at: usize, port: usize, value: f32| Event { at, played: Played::Rest { input: module.port(port), value } };
    let ringing = vec![Event { at: 0, played: Played::Pedal { down: true } }, pressed(10, 60), released(4_000, 60)];
    let mut shortened = ringing.clone();
    shortened.extend([rest(8_000, InstrumentKit::BASS_DECAY, 0.2), rest(8_000, InstrumentKit::TREBLE_DECAY, 0.05)]);
    let rms = |x: &[f32]| (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt();
    let rang = render(&patch, CONFIG, &[64; 750], &ringing).left;
    let cut = render(&patch, CONFIG, &[64; 750], &shortened).left;
    // The same until the decay is moved, and then far quieter: the strings and the bank both.
    assert_same_bits(&rang[..8_000], &cut[..8_000]);
    let (still, gone) = (rms(&rang[40_000..48_000]), rms(&cut[40_000..48_000]));
    assert!(gone < 0.01 * still, "ringing on {still}, with the decay moved {gone}");
    let reference = render_one_sample_at_a_time(&patch, CONFIG, 20_000, &shortened);
    assert_same_bits(&cut[..20_000], &reference[0]);
    // And a kit whose patch has the decay short from the start is built so: the bank is the
    // patch's and not the preset's.
    let (mut short, module) = build();
    short.set_rest(module.port(InstrumentKit::BASS_DECAY), 0.2).unwrap();
    short.set_rest(module.port(InstrumentKit::TREBLE_DECAY), 0.05).unwrap();
    let from_the_start = render(&short, CONFIG, &[64; 750], &ringing).left;
    assert!(rms(&from_the_start[40_000..48_000]) < 0.01 * still);
}

/// A kit saved before its sympathetic level was in dB beside its strings sounds as it did: a
/// file of format 3 with the level at -50, as the piano had it, loads at -5.5.
#[test]
fn a_kit_saved_with_its_old_sympathetic_level_sounds_as_it_did() {
    let mut patch = Document::new();
    let kit = patch.add(InstrumentKit::piano());
    let output = patch.output();
    patch.connect(kit.port(InstrumentKit::AUDIO), output.port(0)).unwrap();
    patch.set_rest(kit.port(InstrumentKit::SYMPATHETIC_LEVEL), -50.0).unwrap();
    // As a file of format 3 has it, the kit by its name then.
    let mut saved = calmsynth_patchfile::save(&patch, None);
    saved.calmsynth = 3;
    for module in saved.modules.iter_mut().filter(|module| module.kind == "kits/instrument") {
        module.kind = "instrument kit".into();
    }
    let loaded = calmsynth_patchfile::load(&saved).unwrap();
    let (id, _) = loaded.modules().find(|(_, spec)| spec.name() == "kits/instrument").unwrap();
    assert_eq!(loaded.rest(id.port(InstrumentKit::SYMPATHETIC_LEVEL)), Some(-5.5));
}

/// The kit with its voice output through a gain into the voice sum, and the gain made per voice,
/// as an EQ that follows the key is: each note on its own before the voices are summed.
fn voice_patch(body: &str, sympathetic: bool) -> Document {
    use calmsynth_engine::modules::{Gain, SummedVoices};
    let (mut patch, kit) = kit_patch_and_id(body);
    let spec = patch.spec(kit).unwrap().with_setting("sympathetic", &SettingChange::Switch(sympathetic)).unwrap();
    patch.replace(kit, spec).unwrap();
    let output = patch.output();
    for connection in patch.connections().map(|(id, _)| id).collect::<Vec<_>>() {
        patch.disconnect(connection).unwrap();
    }
    let gain = patch.add(Gain { amplitude: 0.5 });
    patch.set_voicing(gain, calmsynth_engine::Voicing::PerVoice).unwrap();
    let sum = patch.add(SummedVoices { amplitude: 1.0 });
    patch.connect(kit.port(InstrumentKit::VOICE), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(Gain::AUDIO), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    patch
}

/// The voice output, each voice's own, summed over the voices is the strings output, which the
/// whole half sums: a chord through it is the kit's strings, not one copy of them per voice.
#[test]
fn the_voice_output_summed_is_the_strings_output() {
    use calmsynth_engine::modules::SummedVoices;
    let (mut strings, kit) = kit_patch_and_id("none");
    let output = strings.output();
    for connection in strings.connections().map(|(id, _)| id).collect::<Vec<_>>() {
        strings.disconnect(connection).unwrap();
    }
    strings.connect(kit.port(InstrumentKit::STRINGS), output.port(0)).unwrap();
    let mut voices = strings.clone();
    for connection in voices.connections().map(|(id, _)| id).collect::<Vec<_>>() {
        voices.disconnect(connection).unwrap();
    }
    let sum = voices.add(SummedVoices { amplitude: 1.0 });
    voices.connect(kit.port(InstrumentKit::VOICE), sum.port(SummedVoices::AUDIO)).unwrap();
    voices.connect(sum.port(0), output.port(0)).unwrap();
    let a = render(&strings, CONFIG, &[64; 80], &played());
    let b = render(&voices, CONFIG, &[64; 80], &played());
    let worst = a.both().iter().zip(b.both().iter()).fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
    assert!(worst < 1e-6, "the voices summed differ from the strings by {worst}");
    assert!(a.left.iter().any(|s| s.abs() > 0.01), "the kit sounds");
}

/// The audio output is the strings, at the strings level, and the body: the board and the
/// sympathetic strings.
#[test]
fn the_audio_output_is_the_strings_and_the_body() {
    let (mut patch, kit) = kit_patch_and_id("plate");
    patch.set_rest(kit.port(InstrumentKit::STRINGS_LEVEL), 0.0).unwrap();
    let output = patch.output();
    let heard = |port: usize| {
        let mut patch = patch.clone();
        for connection in patch.connections().map(|(id, _)| id).collect::<Vec<_>>() {
            patch.disconnect(connection).unwrap();
        }
        patch.connect(kit.port(port), output.port(0)).unwrap();
        render(&patch, CONFIG, &[64; 80], &played()).both()
    };
    let (audio, strings, body) =
        (heard(InstrumentKit::AUDIO), heard(InstrumentKit::STRINGS), heard(InstrumentKit::BODY));
    let worst = (0..audio.len()).fold(0.0f32, |m, at| m.max((audio[at] - strings[at] - body[at]).abs()));
    assert!(worst < 1e-6, "audio differs from strings and body by {worst}");
    assert!(body.iter().any(|s| s.abs() > 1e-4), "the body sounds");
}

/// The matched grand's wiring, done by the voice output: a per-voice module after the kit hears
/// its own note, so a chord through a gain on each voice is the strings through one gain, where
/// through the audio output every voice heard every note and a chord of n was the piano n times
/// over; and the engine is as the reference has it. (A chord is not compared with its notes
/// played alone: each voice draws its noise from a stream of its own number.)
#[test]
fn a_per_voice_module_after_the_voice_output_hears_its_own_note() {
    use calmsynth_engine::modules::Gain;
    let per_voice = voice_patch("none", false);
    let (mut once, kit) = kit_patch_and_id("none");
    let spec = once.spec(kit).unwrap().with_setting("sympathetic", &SettingChange::Switch(false)).unwrap();
    once.replace(kit, spec).unwrap();
    let output = once.output();
    for connection in once.connections().map(|(id, _)| id).collect::<Vec<_>>() {
        once.disconnect(connection).unwrap();
    }
    let gain = once.add(Gain { amplitude: 0.5 });
    once.connect(kit.port(InstrumentKit::STRINGS), gain.port(Gain::AUDIO)).unwrap();
    once.connect(gain.port(Gain::AUDIO), output.port(0)).unwrap();
    let mut chord: Vec<Event> =
        [48u8, 55, 64, 72].iter().flat_map(|&key| [pressed(0, key), released(4000, key)]).collect();
    chord.sort_by_key(|event| event.at);
    let a = render(&per_voice, CONFIG, &[64; 80], &chord).both();
    let b = render(&once, CONFIG, &[64; 80], &chord).both();
    let worst = a.iter().zip(&b).fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
    assert!(worst < 1e-6, "a gain on each voice differs from one on the strings by {worst}");
    assert!(b.iter().any(|s| s.abs() > 0.01), "the kit sounds");
    let engine = render(&per_voice, CONFIG, &[64; 80], &played());
    let reference = render_one_sample_at_a_time(&per_voice, CONFIG, 5120, &played());
    assert_same_bits(&engine.left, &reference[0]);
    assert_same_bits(&engine.right, &reference[1]);
}

/// A kit whose rests are not the preset's is evened at them, by the planner and by the
/// reference alike, so it is as the reference has it: the bass stiffness at 0, where a pair is a
/// straight line, and a hair above the preset's. Found by any_patch_matches_the_reference.
#[test]
fn a_kit_off_its_presets_rests_is_as_the_reference_has_it() {
    let played = [pressed(0, 57)];
    for stiffness in [0.0, 0.0001] {
        let (mut patch, kit) = kit_patch_and_id("none");
        patch.set_rest(kit.port(InstrumentKit::BASS_STIFFNESS), stiffness).unwrap();
        let engine = render(&patch, CONFIG, &[64; 7], &played);
        let reference = render_one_sample_at_a_time(&patch, CONFIG, 448, &played);
        assert_same_bits(&engine.left, &reference[0]);
        assert_same_bits(&engine.right, &reference[1]);
    }
}

/// The level pair is the player's tilt on top of the evening: resting the bass level at -12 dB
/// and the treble at 6 brings A0 down by 12 dB and C8 up by 6, the kit evened as at 0 dB.
#[test]
fn the_level_pair_tilts_the_kit_over_the_evening() {
    use calmsynth_engine::modules::Instrument;
    let peak_at = |bass: f32, treble: f32, key: u8| {
        let mut patch = Document::new();
        patch.set_voices(1).unwrap();
        let kit = patch.add(InstrumentKit::of(Instrument::Marimba));
        let output = patch.output();
        patch.connect(kit.port(InstrumentKit::AUDIO), output.port(0)).unwrap();
        patch.set_rest(kit.port(InstrumentKit::BASS_LEVEL), bass).unwrap();
        patch.set_rest(kit.port(InstrumentKit::TREBLE_LEVEL), treble).unwrap();
        let played = [Event { at: 0, played: Played::Pressed { key, velocity: 0.7 } }];
        let out = render(&patch, CONFIG, &[64; 150], &played).left;
        20.0 * out.iter().fold(0.0f32, |m, s| m.max(s.abs())).log10()
    };
    let bass = peak_at(-12.0, 6.0, 21) - peak_at(0.0, 0.0, 21);
    let treble = peak_at(-12.0, 6.0, 108) - peak_at(0.0, 0.0, 108);
    assert!((bass + 12.0).abs() < 0.01, "A0 moved {bass} dB");
    assert!((treble - 6.0).abs() < 0.01, "C8 moved {treble} dB");
}

/// The blown kits played legato in mono with no glide: a fourth taken without letting go, either
/// way, is never louder than the note before it by more than a decibel and a half in any 2.5 ms,
/// two keys' levels being up to a decibel apart (the flute's G3 to C4 is 1.0). With the bore
/// read at once at the new note's trip, the returning wave stepped and the reed made a click of
/// it, 10 dB over the note.
#[test]
fn a_blown_kit_leaps_legato_without_a_click() {
    use calmsynth_engine::modules::Instrument;
    use calmsynth_engine::polyphony::{Glide, Polyphony};
    for instrument in [Instrument::Clarinet, Instrument::Flute, Instrument::PanFlute] {
        for (from, to) in [(60u8, 65u8), (65, 60), (55, 60), (48, 53), (72, 77)] {
            let mut patch = Document::new();
            patch.set_polyphony(Polyphony::MonoGlide).unwrap();
            patch.set_glide(Glide { time: 0.0, ..Glide::default() }).unwrap();
            let kit = patch.add(InstrumentKit::of(instrument));
            let output = patch.output();
            patch.connect(kit.port(InstrumentKit::AUDIO), output.port(0)).unwrap();
            let played = [pressed(0, from), pressed(48_000, to), released(50_000, from)];
            let out = render(&patch, CONFIG, &[64; 1125], &played).left;
            let peak = |a: usize, b: usize| 20.0 * out[a..b].iter().fold(0.0f32, |m, s| m.max(s.abs())).log10();
            let before = peak(36_000, 48_000);
            let most = (0..200).map(|k| peak(48_000 + k * 120, 48_120 + k * 120)).fold(f32::MIN, f32::max);
            assert!(most - before < 1.5, "{instrument:?} {from} to {to}: {:.1} dB over the note", most - before);
        }
    }
}

/// The pitch of `piece` near `hertz`, by McLeod's normalised square difference: the first peak
/// within nine tenths of the highest, over lags from a third of the period to two and a half.
fn pitch_near(piece: &[f32], hertz: f64) -> f64 {
    let period = 48_000.0 / hertz;
    let (low, high) = ((period / 3.0) as usize, ((period * 2.5) as usize).min(piece.len() / 2));
    let nsdf: Vec<f64> = (0..=high)
        .map(|lag| {
            let (mut r, mut m) = (0.0f64, 0.0f64);
            for k in 0..piece.len() - lag {
                let (a, b) = (f64::from(piece[k]), f64::from(piece[k + lag]));
                r += a * b;
                m += a * a + b * b;
            }
            if m > 0.0 { 2.0 * r / m } else { 0.0 }
        })
        .collect();
    let peaks: Vec<usize> =
        (low.max(1)..high).filter(|&k| nsdf[k] > nsdf[k - 1] && nsdf[k] >= nsdf[k + 1] && nsdf[k] > 0.0).collect();
    let best = peaks.iter().map(|&k| nsdf[k]).fold(0.0, f64::max);
    let Some(&k) = peaks.iter().find(|&&k| nsdf[k] >= 0.9 * best) else { return 0.0 };
    // A parabola through the peak.
    let (a, b, c) = (nsdf[k - 1], nsdf[k], nsdf[k + 1]);
    let shift = 0.5 * (a - c) / (a - 2.0 * b + c);
    48_000.0 / (k as f64 + if shift.is_finite() { shift } else { 0.0 })
}

/// A kit alone into the output, and its id.
fn kit_alone(kit: Arc<dyn ModuleSpec>) -> (Document, calmsynth_engine::ModuleId) {
    let mut patch = Document::new();
    let module = patch.add_named(kit, "kit".into());
    let output = patch.output();
    patch.connect(module.port(InstrumentKit::AUDIO), output.port(0)).unwrap();
    (patch, module)
}

/// A patch held on `key` for as many tenths of a second as `tenths` reaches: in each of
/// `tenths`, the pitch in cents from the key's, by the partials, and the RMS in dB.
fn held_tenths(patch: &Document, key: u8, tenths: std::ops::Range<usize>) -> Vec<(f64, f32)> {
    let hertz = 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0);
    let out = render(patch, CONFIG, &vec![64; tenths.end * 75], &[pressed(0, key)]).left;
    tenths
        .map(|tenth| {
            let piece = &out[tenth * 4800..(tenth + 1) * 4800];
            let rms = (piece.iter().map(|s| s * s).sum::<f32>() / piece.len() as f32).sqrt();
            (1200.0 * (pitch_near(piece, hertz) / hertz).log2(), 20.0 * rms.log10())
        })
        .collect()
}

/// A jet on a bore closed at the mouth, and on a closed tube of modes, holds its note: from 0.3
/// s on, every tenth of a second at the note and within 3 dB of the others. The
/// closed bore spoke 1200 to 1560 cents flat, its trip taken as a whole period; the tube of
/// modes found no pitch below C sharp 2 and hopped between the note, the twelfth, and a sixth
/// above up to C sharp 4, what it gave back heard as a bore's. Below C3 a jet on a closed bore
/// overblows to the twelfth, and up to G sharp 3 begins there for a tenth or two, as the
/// flute's open bore does; a tube of modes ringing 0.3 s is broad enough below C3 to sit up to
/// 20 cents sharp.
#[test]
fn a_jet_on_a_closed_bore_or_a_closed_tube_holds_its_note() {
    use calmsynth_engine::modules::Instrument;
    let flute = |name: &str, chosen: usize| {
        InstrumentKit::of(Instrument::Flute).with_setting(name, &SettingChange::Choice(chosen)).unwrap()
    };
    for (what, kit, lowest) in [("closed bore", flute("mouth", 0), 48u8), ("closed tube", flute("part", 6), 28)] {
        for key in (lowest..=100).step_by(6) {
            let tenths = held_tenths(&kit_alone(Arc::clone(&kit)).0, key, 3..10);
            let within = if key < 48 { 30.0 } else { 10.0 };
            let mean = tenths.iter().map(|&(_, db)| db).sum::<f32>() / tenths.len() as f32;
            for (tenth, &(cents, db)) in tenths.iter().enumerate() {
                let at = tenth + 3;
                assert!(cents.abs() < within, "{what}, key {key}, tenth {at}: {cents:.0} cents from the note");
                assert!(
                    (db - mean).abs() < 3.0,
                    "{what}, key {key}, tenth {at}: {db:.1} dB where the mean is {mean:.1}"
                );
            }
        }
    }
}

/// A bow on a bar holds every key, in tune and as loud as the others, from 1 s to 2 s: the
/// bowed string with its part a bar from F sharp 3, and the marimba bowed at the speed and force of
/// 0.15 and 0.5, a pair the bowed string plays, from F sharp 1. The bow met the bar on the
/// modal bank's own scale, whose admittance does not rise with the note: a bar ringing 0.3 s in
/// the treble died under it, from C4 up 60 to 170 dB down, and the evening, measured while the
/// bass still built, raised it too far.
#[test]
fn a_bow_on_a_bar_holds_every_key_evenly() {
    use calmsynth_engine::modules::Instrument;
    let set = |instrument, name: &str, chosen: usize| {
        InstrumentKit::of(instrument).with_setting(name, &SettingChange::Choice(chosen)).unwrap()
    };
    let string_bar = kit_alone(set(Instrument::BowedString, "part", 1)).0;
    let (mut marimba, kit) = kit_alone(set(Instrument::Marimba, "exciter", 3));
    marimba.set_rest(kit.port(InstrumentKit::VELOCITY), 0.15).unwrap();
    marimba.set_rest(kit.port(InstrumentKit::FORCE), 0.5).unwrap();
    for (what, patch, lowest) in [("bowed string bar", &string_bar, 54u8), ("bowed marimba", &marimba, 34)] {
        let mut means = Vec::new();
        for key in (lowest..=100).step_by(6) {
            let tenths = held_tenths(patch, key, 10..20);
            let mean = tenths.iter().map(|&(_, db)| db).sum::<f32>() / tenths.len() as f32;
            for (tenth, &(cents, db)) in tenths.iter().enumerate() {
                let at = tenth + 10;
                assert!(cents.abs() < 10.0, "{what}, key {key}, tenth {at}: {cents:.0} cents from the note");
                assert!(
                    (db - mean).abs() < 2.0,
                    "{what}, key {key}, tenth {at}: {db:.1} dB where the mean is {mean:.1}"
                );
            }
            means.push((key, mean));
        }
        let all = means.iter().map(|&(_, db)| db).sum::<f32>() / means.len() as f32;
        for &(key, mean) in &means {
            assert!((mean - all).abs() < 6.0, "{what}, key {key}: {mean:.1} dB where the keys' mean is {all:.1}");
        }
    }
}

/// A survey of a kit held on every key from E1 to E7 for two seconds: in each tenth of a second,
/// its pitch in cents from the key's and its RMS in dB, by the audio output. KIT chooses the kit:
/// bowed (the bowed string, the default), bowed bar (the marimba bowed), bowed string bar, jet tube
/// (the flute on a closed tube of modes), jet closed bore, or clarinet; SPEED, FORCE, DECAY, and
/// TOP rest the bow's velocity and force and the treble decay and top decay elsewhere.
/// `KIT="bowed bar" cargo test --release -p calmsynth-testing --test kit survey_held -- --ignored --nocapture`
#[test]
#[ignore]
fn survey_held() {
    use calmsynth_engine::modules::Instrument;
    let which = std::env::var("KIT").unwrap_or_else(|_| "bowed".into());
    let set = |instrument, name: &str, chosen: usize| {
        InstrumentKit::of(instrument).with_setting(name, &SettingChange::Choice(chosen)).unwrap()
    };
    let kit: Arc<dyn ModuleSpec> = match which.as_str() {
        "bowed" => Arc::new(InstrumentKit::of(Instrument::BowedString)),
        "bowed bar" => set(Instrument::Marimba, "exciter", 3),
        "bowed string bar" => set(Instrument::BowedString, "part", 1),
        "jet tube" => set(Instrument::Flute, "part", 6),
        "jet closed bore" => set(Instrument::Flute, "mouth", 0),
        "clarinet" => Arc::new(InstrumentKit::of(Instrument::Clarinet)),
        "flute" => Arc::new(InstrumentKit::of(Instrument::Flute)),
        _ => panic!("which kit"),
    };
    let mut patch = Document::new();
    let module = patch.add_named(kit, "kit".into());
    let output = patch.output();
    patch.connect(module.port(InstrumentKit::AUDIO), output.port(0)).unwrap();
    for (name, port) in [
        ("SPEED", InstrumentKit::VELOCITY),
        ("FORCE", InstrumentKit::FORCE),
        ("DECAY", InstrumentKit::TREBLE_DECAY),
        ("TOP", InstrumentKit::TREBLE_TOP_DECAY),
    ] {
        if let Ok(value) = std::env::var(name) {
            patch.set_rest(module.port(port), value.parse().unwrap()).unwrap();
        }
    }
    let env = |name: &str, otherwise: usize| std::env::var(name).map_or(otherwise, |v| v.parse().unwrap());
    let (from, to, piece_len) = (env("FROM", 28), env("TO", 100), env("PIECE", 4800));
    for key in (from as u8..=to as u8).step_by(1) {
        let hertz = 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0);
        let played = [pressed(0, key), released(96_000, key)];
        let out = render(&patch, CONFIG, &[64; 1500], &played).left;
        let mut line = format!("{key:3}");
        for tenth in 0..96_000 / piece_len {
            let piece = &out[tenth * piece_len..(tenth + 1) * piece_len];
            let rms = (piece.iter().map(|s| s * s).sum::<f32>() / piece.len() as f32).sqrt();
            let cents = 1200.0 * (pitch_near(piece, hertz) / hertz).log2();
            line += &format!(" {:5.0}/{:3.0}", if cents.is_finite() { cents } else { 9999.0 }, 20.0 * rms.log10());
        }
        println!("{line}");
    }
}

/// The strings' other way of moving carries a note on once its strings together have been drawn
/// off: C6 a second after the blow, its strings in tune and its prompt decay short, is at least 12 dB louder with the
/// after-sound at -20 dB than with none; and the kit with it is the same in any blocks.
#[test]
fn the_after_sound_carries_the_note_on() {
    let (mut patch, kit) = kit_patch_and_id("none");
    let spec = patch.spec(kit).unwrap().with_setting("sympathetic", &SettingChange::Switch(false)).unwrap();
    patch.replace(kit, spec).unwrap();
    patch.set_rest(kit.port(InstrumentKit::TREBLE_PROMPT_DECAY), 0.15).unwrap();
    // In tune, so that nothing of the strings' own rings on.
    patch.set_rest(kit.port(InstrumentKit::DETUNE), 0.0).unwrap();
    let played = [pressed(0, 84), released(96_000, 84)];
    let late = |patch: &Document| {
        let out = render(patch, CONFIG, &[64; 1500], &played).left;
        let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let window = &out[43_200..52_800];
        let rms = (window.iter().map(|s| s * s).sum::<f32>() / window.len() as f32).sqrt();
        20.0 * (rms / peak).log10()
    };
    let without = late(&patch);
    patch.set_rest(kit.port(InstrumentKit::AFTER_SOUND), -20.0).unwrap();
    let with = late(&patch);
    assert!(with - without > 12.0, "a second on, {with:.1} dB with the after-sound and {without:.1} without");
    same_in_any_blocks(&patch);
}

/// The uneven bridge: struck in tune with a prompt decay of half a second and nothing else to
/// carry them, C4's first six partials fall from 50 to 300 ms within 3 dB of one another with
/// the bridge even, and at 0.8 at least two are 8 dB apart; at the piano's own prompt decays the
/// fundamental stays within 1 cent of the even bridge's on every C and G from C2 to C7 (at half a
/// second throughout, C2 and C3 are 3 cents flat, where untuned for the bridge C2 was 20); and the
/// kit with it and the after-sound is the same in any blocks.
#[test]
fn the_uneven_bridge_draws_each_partial_off_at_its_own_rate_and_keeps_the_tuning() {
    fn level(piece: &[f32], hertz: f64) -> f64 {
        let (mut re, mut im, mut weight) = (0.0, 0.0, 0.0);
        let n = piece.len() as f64;
        for (k, &sample) in piece.iter().enumerate() {
            let window = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n).cos();
            let w = std::f64::consts::TAU * hertz * k as f64 / 48_000.0;
            re += window * f64::from(sample) * w.cos();
            im += window * f64::from(sample) * w.sin();
            weight += window;
        }
        2.0 * (re * re + im * im).sqrt() / weight
    }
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
    let (mut patch, kit) = kit_patch_and_id("none");
    let spec = patch.spec(kit).unwrap().with_setting("sympathetic", &SettingChange::Switch(false)).unwrap();
    patch.replace(kit, spec).unwrap();
    patch.set_rest(kit.port(InstrumentKit::DETUNE), 0.0).unwrap();
    patch.set_rest(kit.port(InstrumentKit::BASS_PROMPT_DECAY), 0.5).unwrap();
    patch.set_rest(kit.port(InstrumentKit::TREBLE_PROMPT_DECAY), 0.5).unwrap();
    let falls = |patch: &Document| -> Vec<f64> {
        let played = [pressed(0, 60), released(24_000, 60)];
        let out = render(patch, CONFIG, &[64; 300], &played).left;
        let (early, late) = (&out[2_400..4_800], &out[14_400..16_800]);
        let first = peak(early, 261.6);
        (1..=6)
            .map(|n| {
                let hertz = peak(early, first * f64::from(n));
                20.0 * (level(late, hertz) / level(early, hertz)).log10()
            })
            .collect()
    };
    let apart = |falls: &[f64]| {
        let (least, most) = falls.iter().fold((f64::MAX, f64::MIN), |(l, m), &f| (l.min(f), m.max(f)));
        most - least
    };
    let even = falls(&patch);
    assert!(apart(&even) < 3.0, "the even bridge's partials fall {even:.1?} dB");
    let pitches = |patch: &Document| -> Vec<f64> {
        [36u8, 43, 48, 55, 60, 67, 72, 79, 84, 91, 96]
            .iter()
            .map(|&key| {
                let hertz = 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0);
                let played = [pressed(0, key), released(24_000, key)];
                let out = render(patch, CONFIG, &[64; 300], &played).left;
                peak(&out[1_200..9_600], hertz)
            })
            .collect()
    };
    let mut tuned = patch.clone();
    let rests = InstrumentKit::piano().rests;
    tuned.set_rest(kit.port(InstrumentKit::BASS_PROMPT_DECAY), rests.prompt_decay.0).unwrap();
    tuned.set_rest(kit.port(InstrumentKit::TREBLE_PROMPT_DECAY), rests.prompt_decay.1).unwrap();
    let in_tune = pitches(&tuned);
    tuned.set_rest(kit.port(InstrumentKit::BRIDGE_UNEVENNESS), 0.8).unwrap();
    let off: Vec<f64> =
        in_tune.iter().zip(pitches(&tuned)).map(|(even, uneven)| 1200.0 * (uneven / even).log2()).collect();
    for (cents, key) in off.iter().zip([36, 43, 48, 55, 60, 67, 72, 79, 84, 91, 96]) {
        assert!(cents.abs() < 1.0, "key {key}: {cents:.2} cents from the even bridge's, of {off:.2?}");
    }
    patch.set_rest(kit.port(InstrumentKit::BRIDGE_UNEVENNESS), 0.8).unwrap();
    let uneven = falls(&patch);
    assert!(apart(&uneven) > 8.0, "the uneven bridge's partials fall {uneven:.1?} dB");
    patch.set_rest(kit.port(InstrumentKit::AFTER_SOUND), -20.0).unwrap();
    same_in_any_blocks(&patch);
}

/// The damper pressing at a point: C4 let go after a quarter of a second, the fifth partial,
/// which has a still point at 0.2, is at least 15 dB louder 150 ms on with the damper there than
/// with it nowhere, and the fundamental is within 6 dB of the nowhere damper's; and the kit with
/// it is the same in any blocks.
#[test]
fn a_damper_at_a_point_lets_the_partials_still_there_ring_on() {
    fn level(piece: &[f32], hertz: f64) -> f64 {
        let (mut re, mut im, mut weight) = (0.0, 0.0, 0.0);
        let n = piece.len() as f64;
        for (k, &sample) in piece.iter().enumerate() {
            let window = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n).cos();
            let w = std::f64::consts::TAU * hertz * k as f64 / 48_000.0;
            re += window * f64::from(sample) * w.cos();
            im += window * f64::from(sample) * w.sin();
            weight += window;
        }
        2.0 * (re * re + im * im).sqrt() / weight
    }
    let (mut patch, kit) = kit_patch_and_id("none");
    let spec = patch.spec(kit).unwrap().with_setting("sympathetic", &SettingChange::Switch(false)).unwrap();
    patch.replace(kit, spec).unwrap();
    patch.set_rest(kit.port(InstrumentKit::DETUNE), 0.0).unwrap();
    let played = [pressed(0, 60), released(12_000, 60)];
    // The fifth partial where it is, sharp of five times the note by the strings' stiffness.
    let fifth_at = |early: &[f32]| {
        (-100..=100)
            .map(|c| 261.63 * 5.0 * 2f64.powf(f64::from(c) / 1200.0))
            .max_by(|a, b| level(early, *a).total_cmp(&level(early, *b)))
            .unwrap()
    };
    let heard = |patch: &Document| {
        let out = render(patch, CONFIG, &[64; 400], &played).left;
        let fifth = fifth_at(&out[2_400..9_600]);
        let late = &out[19_200..21_600];
        (20.0 * level(late, 261.63).log10(), 20.0 * level(late, fifth).log10())
    };
    let (first_nowhere, fifth_nowhere) = heard(&patch);
    patch.set_rest(kit.port(InstrumentKit::DAMPER_POINT), 0.2).unwrap();
    let (first_there, fifth_there) = heard(&patch);
    assert!(
        fifth_there - fifth_nowhere > 15.0,
        "the fifth partial: {fifth_there:.1} dB with the damper at 0.2, {fifth_nowhere:.1} with it nowhere"
    );
    assert!(
        (first_there - first_nowhere).abs() < 6.0,
        "the fundamental: {first_there:.1} dB with the damper at 0.2, {first_nowhere:.1} with it nowhere"
    );
    same_in_any_blocks(&patch);
}
