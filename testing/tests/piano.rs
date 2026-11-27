//! FOR TESTS ONLY.
//!
//! The grand piano kit (engine/src/modules/kits/piano.rs): its halves as the reference has them,
//! the same in any blocks and among shards with its pitch moved; a note in tune, louder and
//! brighter for a harder key, stopped by its damper and held by the pedal; the bass heard first on
//! the left and the treble on the right; the knocks, the direct sound, and the width doing what
//! they say; and the settings. The piano itself is tested in dsp/src/piano.

use calmsynth_engine::modules::PianoKit;
use calmsynth_engine::settings::SettingChange;
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, ModuleSpec, Played};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;
use calmsynth_testing::reference::render_one_sample_at_a_time;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);
const RATE: f64 = 48_000.0;

fn pressed(at: usize, key: u8, velocity: f32) -> Event {
    Event { at, played: Played::Pressed { key, velocity } }
}

fn released(at: usize, key: u8) -> Event {
    Event { at, played: Played::Released { key } }
}

/// The kit straight into the output, with a board of 128 modes, which is quick to make.
fn piano() -> (Document, ModuleId) {
    let mut patch = Document::new();
    let kit = patch.add(PianoKit { modes: 128, ..PianoKit::default() });
    let output = patch.output();
    patch.connect(kit.port(PianoKit::AUDIO), output.port(0)).unwrap();
    (patch, kit)
}

fn played() -> Vec<Event> {
    vec![
        pressed(0, 48, 0.7),
        pressed(300, 67, 0.4),
        released(2000, 48),
        pressed(2500, 96, 0.9),
        pressed(3000, 48, 0.8),
        released(4000, 67),
    ]
}

/// Uneven blocks adding up to 5120 samples.
const UNEVEN: [usize; 12] = [1, 31, 33, 7, 1, 500, 64, 3, 997, 1, 1483, 1999];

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

fn rms(piece: &[f32]) -> f64 {
    (piece.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / piece.len().max(1) as f64).sqrt()
}

#[test]
fn the_piano_is_as_the_reference_has_it() {
    let (patch, _) = piano();
    let engine = render(&patch, CONFIG, &[64; 80], &played());
    let reference = render_one_sample_at_a_time(&patch, CONFIG, 5120, &played());
    assert_same_bits(&engine.left, &reference[0]);
    assert_same_bits(&engine.right, &reference[1]);
    assert!(rms(&engine.left) > 1e-4, "it sounds");
}

/// With an LFO's worth of movement on the pitch and the levels, which a note follows on its own
/// grid of samples, and with the pedal.
#[test]
fn the_piano_is_the_same_in_any_blocks_with_its_inputs_moved() {
    let (mut patch, kit) = piano();
    let lfo = patch.add(calmsynth_engine::modules::Oscillator::hertz(7.0));
    patch.modulate(lfo.port(0), kit.port(PianoKit::PITCH), -0.5, 0.5).unwrap();
    patch.modulate(lfo.port(0), kit.port(PianoKit::LEVEL), -3.0, 3.0).unwrap();
    patch.modulate(lfo.port(0), kit.port(PianoKit::DIRECT), -12.0, 0.0).unwrap();
    let mut played = played();
    played.push(Event { at: 100, played: Played::Pedal { down: true } });
    played.push(Event { at: 4500, played: Played::Pedal { down: false } });
    played.sort_by_key(|event| event.at);
    let whole = render(&patch, CONFIG, &[64; 80], &played).both();
    let cut = render(&patch, CONFIG, &UNEVEN, &played).both();
    assert_same_bits(&whole, &cut);
    let reference = render_one_sample_at_a_time(&patch, CONFIG, 5120, &played);
    assert_same_bits(&whole[..5120], &reference[0]);
}

#[test]
fn the_piano_on_eight_shards_is_the_piano_on_one() {
    use calmsynth_render::render_split;
    use calmsynth_testing::Threads;
    let (mut patch, _) = piano();
    patch.set_voices(24).unwrap();
    let mut played = Vec::new();
    for n in 0..8usize {
        let at = n * 2_000;
        for (k, key) in [36u8, 48, 55, 64, 72, 88].iter().enumerate() {
            if (n + k) % 3 != 0 {
                played.push(pressed(at + k * 50, *key, 0.6));
                played.push(released(at + 1_500 + k * 50, *key));
            }
        }
    }
    played.sort_by_key(|event| event.at);
    let blocks = [64usize; 250];
    let one = render_split(&patch, CONFIG, &blocks, &played, 1, &calmsynth_engine::Serial);
    let eight = render_split(&patch, CONFIG, &blocks, &played, 8, &Threads);
    assert_same_bits(&eight.left, &one.left);
    assert_same_bits(&eight.right, &one.right);
    let peak = one.left.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(peak > 0.01 && peak < 2.0, "peak {peak}");
}

/// One key held for `samples`, at `velocity`.
fn note(patch: &Document, key: u8, velocity: f32, samples: usize) -> calmsynth_render::Rendered {
    render(patch, CONFIG, &vec![64; samples / 64], &[pressed(0, key, velocity)])
}

/// A4 is at 440 Hz, and a harder key is louder and brighter: its tenth partial gains more than
/// its first.
#[test]
fn a_note_is_in_tune_and_a_harder_key_is_louder_and_brighter() {
    let (patch, _) = piano();
    let hard = note(&patch, 69, 0.9, 48_000);
    let soft = note(&patch, 69, 0.3, 48_000);
    let piece = &hard.left[4800..43_200];
    let best = (-30..=30)
        .map(|step| 440.0 * 2f64.powf(f64::from(step) * 0.5 / 1200.0))
        .max_by(|a, b| level(piece, *a).total_cmp(&level(piece, *b)))
        .unwrap();
    let cents = 1200.0 * (best / 440.0).log2();
    assert!(cents.abs() < 3.0, "{cents} cents");
    let both = |out: &calmsynth_render::Rendered, hertz: f64| {
        level(&out.left[2400..26_400], hertz) + level(&out.right[2400..26_400], hertz)
    };
    let gain = |hertz: f64| 20.0 * (both(&hard, hertz) / both(&soft, hertz)).log10();
    // The seventh partial of A4, sharp by its stiffness, found near where it should be.
    let seventh = (0..=60)
        .map(|step| 7.0 * 440.0 * 2f64.powf(f64::from(step) / 1200.0))
        .max_by(|a, b| both(&hard, *a).total_cmp(&both(&hard, *b)))
        .unwrap();
    assert!(gain(440.0) > 10.0, "{} dB louder", gain(440.0));
    assert!(gain(seventh) > gain(440.0) + 6.0, "{} dB at the seventh, {} at the first", gain(seventh), gain(440.0));
}

/// A key let go is stopped by its damper; with the pedal down it rings on; and a key above the
/// dampers rings on whatever is done.
#[test]
fn the_dampers_stop_a_note_and_the_pedal_holds_it() {
    let (patch, _) = piano();
    let blocks = vec![64usize; 600];
    let after = |key: u8, pedal: bool| {
        let mut played = vec![pressed(0, key, 0.7), released(12_000, key)];
        if pedal {
            played.insert(0, Event { at: 0, played: Played::Pedal { down: true } });
        }
        let out = render(&patch, CONFIG, &blocks, &played);
        (rms(&out.left[9600..12_000]), rms(&out.left[28_800..38_400]))
    };
    let (before, damped) = after(60, false);
    let (_, held) = after(60, true);
    assert!(damped < 0.01 * before, "{damped} after, {before} before");
    // A note's first sound falls some 20 dB in a second of itself; the pedal keeps what is left.
    assert!(held > 0.05 * before && held > 20.0 * damped, "{held} with the pedal, {damped} without, {before} before");
    let (before, undamped) = after(100, false);
    assert!(undamped > 0.05 * before, "{undamped} above the dampers, {before} before");
}

/// The bass is heard first on the left and the treble on the right, with the player's
/// microphones and with the close pair: over a note's first five milliseconds, which is the
/// direct sound alone, the nearer side has the more of it. The hammer's knock comes from where
/// the key is, and the strings' sound from where they cross the bridge.
#[test]
fn the_bass_is_first_heard_on_the_left_and_the_treble_on_the_right() {
    let early = |side: &[f32]| side[..240].iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>();
    for microphones in [0usize, 1] {
        let (mut patch, kit) = piano();
        let spec = patch.spec(kit).unwrap().with_setting("microphones", &SettingChange::Choice(microphones)).unwrap();
        patch.replace(kit, spec).unwrap();
        let bass = note(&patch, 33, 0.7, 4800);
        let treble = note(&patch, 100, 0.7, 4800);
        let (bass_left, bass_right) = (early(&bass.left), early(&bass.right));
        let (treble_left, treble_right) = (early(&treble.left), early(&treble.right));
        assert!(bass_left > 0.0 && treble_right > 0.0);
        assert!(bass_left > 1.5 * bass_right, "microphones {microphones}: bass {bass_left} and {bass_right}");
        assert!(
            treble_right > 1.5 * treble_left,
            "microphones {microphones}: treble {treble_left} and {treble_right}"
        );
    }
}

/// The direct sound, the knock, the key noise, and the pull along the strings are each in the
/// sound at 0 dB and out of it at -60; and the width at 0 makes the two sides one.
#[test]
fn each_level_does_what_it_says() {
    let (patch, kit) = piano();
    // With the pedal down, so that the strings nobody struck are free to ring: with it up, what
    // the top strings add to a bass note is less than a float can show beside the note.
    let note = |patch: &Document, key: u8, velocity: f32, samples: usize| {
        let played = [Event { at: 0, played: Played::Pedal { down: true } }, pressed(0, key, velocity)];
        render(patch, CONFIG, &vec![64; samples / 64], &played)
    };
    let with = note(&patch, 40, 0.9, 9600);
    for port in [
        PianoKit::DIRECT,
        PianoKit::KNOCK,
        PianoKit::KEY_NOISE,
        PianoKit::LONGITUDINAL,
        PianoKit::SYMPATHETIC_LEVEL,
    ] {
        let mut without = patch.clone();
        without.set_rest(kit.port(port), -60.0).unwrap();
        let out = note(&without, 40, 0.9, 9600);
        let differs = with.left.iter().zip(&out.left).map(|(a, b)| f64::from(a - b).abs()).fold(0.0, f64::max);
        let most = with.left.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(differs > 1e-5 * f64::from(most), "port {port}: {differs} of {most}");
        assert!(out.left.iter().all(|s| s.is_finite()));
    }
    let mut mono = patch.clone();
    mono.set_rest(kit.port(PianoKit::WIDTH), 0.0).unwrap();
    let out = note(&mono, 40, 0.9, 9600);
    assert_same_bits(&out.left, &out.right);
    assert!(with.left.iter().zip(&with.right).any(|(l, r)| l != r));
}

/// The strings output is each note's own, and silent when nothing is played; the audio output
/// is silent then too, to the bit.
#[test]
fn nothing_played_is_silence() {
    let (mut patch, kit) = piano();
    let sum = patch.add(calmsynth_engine::modules::SummedVoices { amplitude: 1.0 });
    patch.connect(kit.port(PianoKit::STRINGS), sum.port(0)).unwrap();
    patch.connect(sum.port(0), patch.output().port(0)).unwrap();
    let out = render(&patch, CONFIG, &[64; 40], &[]);
    assert!(out.left.iter().chain(&out.right).all(|&s| s == 0.0));
    let out = note(&patch, 60, 0.7, 4800);
    assert!(rms(&out.left) > 1e-4);
}

/// With the pedal down, a note sets the strings of other keys ringing: once it is over, what
/// rings on has more in it with the sympathetic strings than without, and what it has is at the
/// pitches of the note's partials. With the pedal up it is the top of the keyboard alone, far
/// quieter.
#[test]
fn the_strings_nobody_struck_ring_under_the_pedal() {
    let ring = |sympathetic: bool, pedal: bool| {
        let mut patch = Document::new();
        let kit = patch.add(PianoKit { modes: 128, sympathetic, ..PianoKit::default() });
        patch.connect(kit.port(PianoKit::AUDIO), patch.output().port(0)).unwrap();
        // A short hard C4: struck, and its key let go while the pedal is still down, so that its
        // own strings ring on either way; what differs is the rest of the piano.
        let mut played = vec![pressed(0, 60, 0.9), released(4800, 60)];
        if pedal {
            played.insert(0, Event { at: 0, played: Played::Pedal { down: true } });
        }
        let out = render(&patch, CONFIG, &vec![64; 1500], &played);
        assert!(out.left.iter().chain(&out.right).all(|s| s.is_finite()));
        out
    };
    let (with, without) = (ring(true, true), ring(false, true));
    // What the other strings add: the two renderings' difference, over the second second.
    let added: Vec<f32> = with.left.iter().zip(&without.left).map(|(a, b)| a - b).collect();
    let (halo, note) = (rms(&added[48_000..96_000]), rms(&without.left[48_000..96_000]));
    assert!(halo > 0.02 * note && halo < 2.0 * note, "halo {halo} beside the note's {note}");
    // C5, an octave up, is one of them: C4's second partial rings its first.
    let c5 = 440.0 * 2f64.powf(3.0 / 12.0);
    let near = (-20..=20)
        .map(|step| level(&added[48_000..96_000], c5 * 2f64.powf(f64::from(step) / 1200.0)))
        .fold(0.0, f64::max);
    let off = level(&added[48_000..96_000], c5 * 2f64.powf(0.5 / 12.0));
    assert!(near > 5.0 * off, "{near} at C5, {off} beside it");
    // The pedal up: the dampers hold all but the top strings, which no partial of C4 is near.
    let (up_with, up_without) = (ring(true, false), ring(false, false));
    let added_up: Vec<f32> = up_with.left.iter().zip(&up_without.left).map(|(a, b)| a - b).collect();
    assert!(rms(&added_up[..4800]) < 0.5 * rms(&added[..4800]) + 1e-9);
}

/// Every setting is offered, set, and read back; and what cannot be is refused.
#[test]
fn the_settings_are_set_and_read_back() {
    let kit = PianoKit::default();
    let names: Vec<&str> = kit.settings().iter().map(|setting| setting.name).collect();
    for name in [
        "microphones",
        "auto gain",
        "piano",
        "unison detune",
        "string stiffness",
        "string loss",
        "string top loss",
        "unison unevenness",
        "stretch tuning",
        "sympathetic",
        "dampers to",
        "bridge mobility",
        "bridge across",
        "bridge stiffens from",
        "bridge evenness",
        "soundboard modes",
        "soundboard size",
        "soundboard stiffness",
        "soundboard ribs",
        "soundboard mass",
        "soundboard loss",
        "soundboard low cut",
        "soundboard air loss",
        "soundboard evenness",
        "microphone spread",
    ] {
        assert!(names.contains(&name), "{name}");
    }
    let changed = kit
        .with_setting("microphones", &SettingChange::Choice(3))
        .unwrap()
        .with_setting("unison detune", &SettingChange::Number(2.5))
        .unwrap()
        .with_setting("stretch tuning", &SettingChange::Switch(false))
        .unwrap()
        .with_setting("dampers to", &SettingChange::Whole(72))
        .unwrap()
        .with_setting("soundboard modes", &SettingChange::Whole(64))
        .unwrap()
        .with_setting("piano", &SettingChange::Whole(7))
        .unwrap()
        .with_setting("bridge stiffens from", &SettingChange::Number(1234.0))
        .unwrap();
    let said = format!("{:?}", changed.settings());
    for part in ["chosen: 3", "2.5", "Switch(false)", "value: 72", "value: 64", "value: 7,", "1234"] {
        assert!(said.contains(part), "{part} in {said}");
    }
    assert!(kit.with_setting("soundboard modes", &SettingChange::Whole(5000)).is_err());
    assert!(kit.with_setting("unison detune", &SettingChange::Number(-1.0)).is_err());
    assert!(kit.with_setting("soundboard size", &SettingChange::Number(3.0)).is_err());
    assert!(kit.with_setting("microphones", &SettingChange::Choice(9)).is_err());
    assert!(kit.with_setting("lid", &SettingChange::Switch(true)).is_err());
}

/// Each number the piano is made from changes the piano: a note with it moved is not the note
/// with it as it was, and is still sound. And each of the hammer's inputs changes a note.
#[test]
fn every_setting_and_every_hammer_input_changes_the_sound() {
    let plain = {
        let (patch, _) = piano();
        note(&patch, 52, 0.8, 9600)
    };
    let differs = |out: &calmsynth_render::Rendered, what: &str| {
        assert!(out.left.iter().chain(&out.right).all(|s| s.is_finite()), "{what}");
        assert!(rms(&out.left) > 1e-5, "{what} is silent");
        let apart = plain.left.iter().zip(&out.left).map(|(a, b)| f64::from(a - b).abs()).fold(0.0, f64::max);
        let most = plain.left.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(apart > 1e-4 * f64::from(most), "{what}: {apart} of {most}");
    };
    for (name, value) in [
        ("unison detune", 4.0),
        ("string stiffness", 3.0),
        ("string loss", 8.0),
        ("string top loss", 8.0),
        ("unison unevenness", 5.0),
        ("bridge mobility", 3.0),
        ("bridge across", 0.8),
        ("bridge stiffens from", 200.0),
        ("bridge evenness", 0.0),
        ("soundboard size", 0.6),
        ("soundboard stiffness", 3.0),
        ("soundboard ribs", 0.2),
        ("soundboard mass", 2.5),
        ("soundboard loss", 4.0),
        ("soundboard low cut", 400.0),
        ("soundboard air loss", 3.0),
        ("soundboard evenness", 0.0),
        ("microphone spread", 0.0),
    ] {
        let (mut patch, kit) = piano();
        let spec = patch.spec(kit).unwrap().with_setting(name, &SettingChange::Number(value)).unwrap();
        patch.replace(kit, spec).unwrap();
        differs(&note(&patch, 52, 0.8, 9600), name);
    }
    let (mut patch, kit) = piano();
    let spec = patch.spec(kit).unwrap().with_setting("piano", &SettingChange::Whole(2)).unwrap();
    patch.replace(kit, spec).unwrap();
    differs(&note(&patch, 52, 0.8, 9600), "piano");
    for (port, value) in [
        (PianoKit::BASS_HARDNESS, 3.0),
        (PianoKit::TREBLE_HARDNESS, 3.0),
        (PianoKit::BASS_HAMMER_MASS, 2.0),
        (PianoKit::FELT_EXPONENT, 1.3),
        (PianoKit::BASS_STRIKE_POINT, 2.0),
        (PianoKit::BASS_SUSTAIN, 0.3),
        (PianoKit::BASS_LEVEL, -9.0),
        (PianoKit::TREBLE_LEVEL, -9.0),
        (PianoKit::KNOCK_TONE, 2000.0),
    ] {
        let (mut patch, kit) = piano();
        patch.set_rest(kit.port(port), value).unwrap();
        differs(&note(&patch, 52, 0.8, 9600), &format!("input {port}"));
    }
    // The bass level leaves the top key alone, and the treble level the bottom one.
    let (mut patch, kit) = piano();
    let top = note(&patch, 108, 0.8, 4800);
    patch.set_rest(kit.port(PianoKit::BASS_LEVEL), -12.0).unwrap();
    assert_same_bits(&note(&patch, 108, 0.8, 4800).left, &top.left);
}

/// With the tuning stretched, the top of the keyboard is sharp of equal temperament and the
/// bottom flat; with it off, a key is where equal temperament has it.
#[test]
fn stretched_the_top_is_sharp() {
    let pitch_of = |stretched: bool, key: u8, equal: f64| {
        let mut patch = Document::new();
        let kit = patch.add(PianoKit { modes: 128, stretched, ..PianoKit::default() });
        let output = patch.output();
        patch.connect(kit.port(PianoKit::AUDIO), output.port(0)).unwrap();
        let out = note(&patch, key, 0.7, 24_000);
        let piece = &out.left[1200..20_400];
        let best = (-120..=120)
            .map(|step| equal * 2f64.powf(f64::from(step) * 0.5 / 1200.0))
            .max_by(|a, b| level(piece, *a).total_cmp(&level(piece, *b)))
            .unwrap();
        1200.0 * (best / equal).log2()
    };
    let c7 = 440.0 * 2f64.powf(27.0 / 12.0);
    let (stretched, equal) = (pitch_of(true, 96, c7), pitch_of(false, 96, c7));
    assert!(equal.abs() < 4.0, "{equal} cents in equal temperament");
    assert!(stretched > equal + 4.0 && stretched < 50.0, "{stretched} cents stretched");
}

/// With its auto gain on, the piano is about as loud whatever it is made from, and as loud as
/// the piano first made for a hammer thrown faster or heavier; with it off, each is as loud as
/// its physics has it, many dB apart. And the piano first made is 6 dB under what it measures.
#[test]
fn the_auto_gain_keeps_the_piano_as_loud_whatever_it_is_made_from() {
    let kit = PianoKit { modes: 128, ..PianoKit::default() };
    assert!((PianoKit::default().auto_gain() / 0.5).log2().abs() < 0.05, "{}", PianoKit::default().auto_gain());
    assert_eq!(PianoKit { auto_gain: false, ..kit }.auto_gain(), 1.0);
    // How loud a chord is, in dB, for a piano with these settings and this hammer speed.
    let loud = |auto: bool, settings: &[(&str, SettingChange)], speed: f32| {
        let (mut patch, at) = piano();
        let mut spec = patch.spec(at).unwrap().with_setting("auto gain", &SettingChange::Switch(auto)).unwrap();
        for (name, change) in settings {
            spec = spec.with_setting(name, change).unwrap();
        }
        patch.replace(at, spec).unwrap();
        patch.set_rest(at.port(PianoKit::HAMMER_SPEED), speed).unwrap();
        let mut sum = 0.0;
        for key in [45, 57, 69, 81] {
            let out = note(&patch, key, 0.8, 24_000);
            sum += f64::from(rms(&out.left)).powi(2) + f64::from(rms(&out.right)).powi(2);
        }
        10.0 * sum.log10()
    };
    let pianos: [&[(&str, SettingChange)]; 5] = [
        &[("microphones", SettingChange::Choice(2))],
        &[("soundboard size", SettingChange::Number(0.5))],
        &[("soundboard loss", SettingChange::Number(0.2))],
        &[("bridge mobility", SettingChange::Number(8.0))],
        &[("soundboard mass", SettingChange::Number(3.0)), ("bridge mobility", SettingChange::Number(0.2))],
    ];
    let (plain_on, plain_off) = (loud(true, &[], 5.0), loud(false, &[], 5.0));
    assert!((plain_off - plain_on - 6.0).abs() < 0.5, "{plain_on} beside {plain_off}");
    let mut most_off = 0.0f64;
    for settings in pianos {
        let (on, off) = (loud(true, settings, 5.0), loud(false, settings, 5.0));
        assert!((on - plain_on).abs() < 4.0, "{settings:?}: {on} beside {plain_on}");
        most_off = most_off.max((off - plain_off).abs());
    }
    assert!(most_off > 8.0, "{most_off}");
    for speed in [2.0, 10.0] {
        let (on, off) = (loud(true, &[], speed), loud(false, &[], speed));
        assert!((on - plain_on).abs() < 2.0, "at {speed}: {on} beside {plain_on}");
        assert!((off - plain_off).abs() > 5.0, "at {speed}: {off} beside {plain_off}");
    }
}
