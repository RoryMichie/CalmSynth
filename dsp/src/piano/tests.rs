//! The piano's parts together.

use super::bank::{Bank, Hearing, bus_of};
use super::board::{Board, Design};
use super::scale::Scale;
use super::strings::{Blow, Making, NoteModes, Voice};

const RATE: f64 = 48_000.0;

fn blow(speed: f32) -> Blow {
    Blow { speed, hardness: 1.0, mass: 1.0, exponent: 1.0, strike: 1.0, sustain: 1.0, ratio: 1.0 }
}

/// Key `key` struck at `speed`, as the bridge's force for `samples` samples, with the hammer's.
fn struck(key: u8, speed: f32, samples: usize) -> (Vec<f32>, Vec<f32>) {
    let board = Board::new(Design::grand(256));
    let scale = Scale::new(true, &Default::default());
    let note = NoteModes::new(key, scale.key(key), &board, &Making::default());
    let mut voice = Voice::new(RATE);
    voice.strike(key, &note, &blow(speed));
    let (mut bridge, mut hammer) = (Vec::with_capacity(samples), Vec::with_capacity(samples));
    for _ in 0..samples {
        let forces = voice.next(&note);
        bridge.push(forces.bridge);
        hammer.push(forces.hammer);
    }
    (bridge, hammer)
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

/// The hammer gives the strings what it loses: the force over the blow is its mass times its
/// change of speed, it lasts a few milliseconds in the middle of the keyboard, and a softer blow
/// is longer.
#[test]
fn a_blow_is_the_hammers_momentum_and_longer_when_soft() {
    let scale = Scale::new(true, &Default::default());
    let lasts = |hammer: &[f32]| {
        let first = hammer.iter().position(|&f| f > 0.0).unwrap();
        let end = hammer[first..].iter().position(|&f| f == 0.0).unwrap();
        end as f64 / RATE
    };
    for key in [36u8, 60, 84, 100] {
        let (_, loud) = struck(key, 4.0, 4800);
        let (_, soft) = struck(key, 0.5, 4800);
        assert!(loud.iter().all(|f| f.is_finite() && *f >= 0.0));
        let (long, short) = (lasts(&soft), lasts(&loud));
        assert!(long > short, "key {key}: {long} s soft, {short} s loud");
        assert!((0.0002..=0.01).contains(&short), "key {key}: {short} s");
        // No more than the hammer coming to rest and going back as fast: 2 m v for each string.
        let k = scale.key(key);
        let given: f64 = loud.iter().map(|&f| f64::from(f)).sum::<f64>() / RATE;
        let most = 2.0 * k.hammer_mass * 4.0 * k.strings as f64;
        assert!(given > 0.4 * most && given <= most * 1.001, "key {key}: {given} of {most}");
    }
}

/// A note's partials are where the scale has them, the fundamental within a few cents of the
/// tuning (the bridge moves it a little) and the tenth sharp by its stiffness.
#[test]
fn a_notes_partials_are_the_scales() {
    let scale = Scale::new(true, &Default::default());
    for key in [33u8, 60, 72] {
        let (bridge, _) = struck(key, 2.0, 96_000);
        let k = scale.key(key);
        for n in [1usize, 2, 5, 10] {
            let wanted = k.hertz * k.ratio(n);
            let piece = &bridge[2400..2400 + 24_000];
            let best = (-40..=40)
                .map(|step| wanted * 2f64.powf(f64::from(step) * 0.5 / 1200.0))
                .max_by(|a, b| level(piece, *a).total_cmp(&level(piece, *b)))
                .unwrap();
            let cents = 1200.0 * (best / wanted).log2();
            assert!(cents.abs() < 12.0, "key {key} partial {n}: {cents} cents");
            assert!(level(piece, best) > 1e-5, "key {key} partial {n} is not there");
        }
    }
}

/// Three strings on one bridge ring together, which the bridge takes quickly, and against one
/// another, which it hardly takes: over the middle of the keyboard the first partial's quickest
/// mode falls several times as fast as its slowest. And a note where it is so falls further in
/// its first second than in its fifth, and is still there after ten.
#[test]
fn a_note_of_three_strings_has_two_decays() {
    let board = Board::new(Design::grand(256));
    let scale = Scale::new(true, &Default::default());
    let (mut sum, mut most, mut most_key) = (0.0, 0.0, 60u8);
    for key in 48u8..=84 {
        let note = NoteModes::new(key, scale.key(key), &board, &Making::default());
        let falls: Vec<f64> = note.partial(0).iter().map(|mode| mode.1).collect();
        let quickest = falls.iter().fold(0.0f64, |m, f| m.max(*f));
        let slowest = falls.iter().fold(f64::INFINITY, |m, f| m.min(*f));
        assert!(slowest > 0.0 && falls.len() == 6, "key {key}");
        sum += (quickest / slowest).log2();
        // The most two-staged of those that do not fall too fast to follow.
        if quickest / slowest > most && quickest < 3.0 {
            (most, most_key) = (quickest / slowest, key);
        }
    }
    let mean = (sum / 37.0f64).exp2();
    assert!(mean > 3.0, "{mean} times on average");
    let (bridge, _) = struck(most_key, 2.0, 11 * 48_000);
    let hertz = scale.key(most_key).hertz;
    let at = |second: f64| {
        let from = (second * RATE) as usize;
        20.0 * level(&bridge[from..from + 24_000], hertz).log10()
    };
    let (first, later) = (at(0.1) - at(1.1), at(4.0) - at(5.0));
    assert!(first > later + 2.0, "key {most_key}: {first} dB in the first second, {later} in the fifth");
    assert!(at(0.1) - at(10.0) < 80.0, "key {most_key}: gone in ten seconds");
}

/// A harder blow is brighter: the tenth partial gains more than the first.
#[test]
fn a_harder_blow_is_brighter() {
    let scale = Scale::new(true, &Default::default());
    let k = scale.key(48);
    let (soft, _) = struck(48, 0.5, 48_000);
    let (hard, _) = struck(48, 4.0, 48_000);
    let gain = |n: usize| {
        let hertz = k.hertz * k.ratio(n);
        20.0 * (level(&hard[2400..26_400], hertz) / level(&soft[2400..26_400], hertz)).log10()
    };
    assert!(gain(12) > gain(1) + 6.0, "{} dB at the twelfth, {} at the first", gain(12), gain(1));
    // And louder by about the speed below: eight times, 18 dB.
    assert!((12.0..=24.0).contains(&gain(1)), "{} dB at the first", gain(1));
}

/// Struck hard, a bass string's swing stretches it, and the bridge is pulled along the string
/// at twice the partials' frequencies; struck a tenth as hard, a hundredth as much.
#[test]
fn a_hard_blow_pulls_the_bridge_along_the_string() {
    let board = Board::new(Design::grand(256));
    let scale = Scale::new(true, &Default::default());
    let note = NoteModes::new(31, scale.key(31), &board, &Making::default());
    let pulled = |speed: f32| {
        let mut voice = Voice::new(RATE);
        voice.strike(31, &note, &blow(speed));
        let along: Vec<f32> = (0..24_000).map(|_| voice.next(&note).along).collect();
        assert!(along.iter().all(|f| f.is_finite()));
        along[2400..].iter().map(|&f| f64::from(f) * f64::from(f)).sum::<f64>().sqrt()
    };
    let (hard, soft) = (pulled(4.0), pulled(0.4));
    assert!(hard > 0.0);
    let ratio = hard / soft;
    assert!((30.0..=400.0).contains(&ratio), "{ratio}");
}

/// The dampers still a note: a tenth of a second after they fall it is far quieter than a note
/// left to ring.
#[test]
fn the_dampers_still_a_note() {
    let board = Board::new(Design::grand(256));
    let scale = Scale::new(true, &Default::default());
    let note = NoteModes::new(55, scale.key(55), &board, &Making::default());
    let ring = |damped: bool| {
        let mut voice = Voice::new(RATE);
        voice.strike(55, &note, &blow(2.0));
        for _ in 0..24_000 {
            voice.next(&note);
        }
        if damped {
            voice.damp(&note, 0.1, 0.3, 0.05);
        }
        let after: Vec<f32> = (0..14_400).map(|_| voice.next(&note).bridge).collect();
        after[9600..].iter().map(|&f| f64::from(f) * f64::from(f)).sum::<f64>().sqrt()
    };
    assert!(ring(true) < 0.03 * ring(false), "{} damped, {} not", ring(true), ring(false));
}

/// The board heard by a pair of microphones over its two sides hears a treble key, whose
/// strings cross the bridge on the right, louder and sooner on the right, and is silent again
/// after.
#[test]
fn the_board_is_heard_where_the_key_is() {
    let design = Design::grand(384);
    let board = Board::new(design);
    let pair = [
        super::board::Microphone::all_round([0.25 * design.width, 0.3 * design.depth, 0.4]),
        super::board::Microphone::all_round([0.85 * design.width, 0.3 * design.depth, 0.4]),
    ];
    let hearing = Hearing::new(&board, &pair);
    let mut bank = Bank::new(&board, &hearing, &pair, None, RATE);
    let (first, second, share) = bus_of(100.0);
    // A click of force at the key's place on the bridge.
    let samples = 9600;
    let mut forces = vec![vec![0.0f32; samples]; super::bank::BUSES];
    for at in 0..8 {
        forces[first][at] = 1.0 - share;
        forces[second][at] = share;
    }
    let (mut left, mut right) = (vec![0.0f32; samples], vec![0.0f32; samples]);
    let buses: [&[f32]; super::bank::BUSES] = std::array::from_fn(|bus| forces[bus].as_slice());
    let direct = vec![1.0f32; samples];
    bank.run(buses, &direct, &mut left, &mut right);
    assert!(left.iter().chain(&right).all(|p| p.is_finite()));
    let power = |side: &[f32], from: usize, to: usize| side[from..to].iter().map(|&p| f64::from(p * p)).sum::<f64>();
    // The first five milliseconds, which is the sound's way straight there.
    let (early_left, early_right) = (power(&left, 0, 240), power(&right, 0, 240));
    assert!(early_right > 2.0 * early_left, "{early_right} on the right, {early_left} on the left");
    // And when each first hears a hundredth of its most: the right before the left.
    let onset = |side: &[f32]| {
        let most = side.iter().fold(0.0f32, |m, p| m.max(p.abs()));
        side.iter().position(|p| p.abs() > 0.1 * most).unwrap()
    };
    assert!(onset(&right) < onset(&left), "{} on the right, {} on the left", onset(&right), onset(&left));
    // A steady force gives no pressure once the board has settled.
    let mut bank = Bank::new(&board, &hearing, &pair, None, RATE);
    let steady = vec![1.0f32; 96_000];
    let nothing = vec![0.0f32; 96_000];
    let buses: [&[f32]; super::bank::BUSES] = std::array::from_fn(|bus| if bus == first { steady.as_slice() } else { nothing.as_slice() });
    let (mut left, mut right) = (vec![0.0f32; 96_000], vec![0.0f32; 96_000]);
    bank.run(buses, &steady, &mut left, &mut right);
    let first_most = left[..4800].iter().fold(0.0f32, |m, p| m.max(p.abs()));
    let last_most = left[91_200..].iter().fold(0.0f32, |m, p| m.max(p.abs()));
    assert!(last_most < 1e-3 * first_most, "{last_most} left of {first_most}");
}

/// A survey, not a test: for keys across the piano, what the scale and the board come to.
/// `cargo test -p calmsynth-dsp piano::tests::survey -- --ignored --nocapture`
#[test]
#[ignore]
fn survey() {
    let board = Board::new(Design::grand(512));
    let scale = Scale::new(true, &Default::default());
    println!("key  hertz  strings partials  B        T(N)  Z    contact(ms) peak(N)  dB/s 0-1s  dB/s 3-5s  dB/s p8");
    for key in (21u8..=108).step_by(3) {
        let k = scale.key(key);
        let note = NoteModes::new(key, k, &board, &Making::default());
        let mut voice = Voice::new(RATE);
        voice.strike(key, &note, &blow(2.0));
        let samples = 6 * 48_000;
        let (mut bridge, mut hammer) = (Vec::with_capacity(samples), Vec::with_capacity(samples));
        for _ in 0..samples {
            let forces = voice.next(&note);
            bridge.push(forces.bridge);
            hammer.push(forces.hammer);
        }
        let contact = hammer.iter().filter(|&&f| f > 0.0).count() as f64 / RATE * 1000.0;
        let peak = hammer.iter().fold(0.0f32, |m, f| m.max(*f));
        let at = |second: f64, hertz: f64| {
            let from = (second * RATE) as usize;
            20.0 * level(&bridge[from..from + 24_000], hertz).log10()
        };
        let first = at(0.05, k.hertz) - at(1.05, k.hertz);
        let later = (at(3.0, k.hertz) - at(5.0, k.hertz)) / 2.0;
        let eighth = if note.partials >= 8 { at(0.05, k.hertz * k.ratio(8)) - at(1.05, k.hertz * k.ratio(8)) } else { f64::NAN };
        println!(
            "{key:3}  {:7.1} {}       {:3}     {:.2e} {:5.0} {:4.1} {:6.2}      {:6.1}  {:7.1}    {:7.1}    {:7.1}",
            k.hertz, k.strings, note.partials, k.inharmonicity, k.tension, k.impedance, contact, peak, first, later, eighth
        );
    }
}

/// A survey: for keys across the piano, how fast each of the first three partials' quickest
/// mode falls, in dB a second, beside a Yamaha C5's, recorded close (the Salamander grand), over
/// its first half second: C2 1, 22, 57; C4 24, 20, 22; C6 22 to 25, 29 to 35, 41; C7 33, 40, 57.
#[test]
#[ignore]
fn survey_modes() {
    let board = Board::new(Design::grand(512));
    let scale = Scale::new(true, &Default::default());
    println!("key   quickest mode of partials 1, 2, 3 (dB/s)    slowest of partial 1    Re Y at partial 1");
    for key in (21u8..=108).step_by(3) {
        let k = scale.key(key);
        let note = NoteModes::new(key, k, &board, &Making::default());
        let quickest = |n: usize| {
            if n >= note.partials { return f64::NAN; }
            note.partial(n).iter().fold(0.0f64, |m, mode| m.max(mode.1)) * 8.686
        };
        let slowest = note.partial(0).iter().fold(f64::INFINITY, |m, mode| m.min(mode.1)) * 8.686;
        let y = board.seen(f64::from(key), k.hertz);
        println!("{key:3}   {:6.1} {:6.1} {:6.1}                          {:5.1}                  {:.2e}", quickest(0), quickest(1), quickest(2), slowest, y.re);
    }
}

/// A survey: where the brightness is. For a few keys at 1.5 m/s, the hammer's force and the
/// force given to the plate, each as its level in bands an octave wide, in dB beside the
/// loudest band.
#[test]
#[ignore]
fn survey_bands() {
    let board = Board::new(Design::grand(512));
    let scale = Scale::new(true, &Default::default());
    let bands = [62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];
    let in_bands = |signal: &[f32]| -> Vec<f64> {
        let mut out = Vec::new();
        for &centre in &bands {
            // Goertzel-like sums at 24 frequencies across the octave.
            let mut power = 0.0;
            for step in 0..24 {
                let hertz = centre * 2f64.powf((step as f64 + 0.5) / 24.0 - 0.5);
                let (mut re, mut im) = (0.0, 0.0);
                for (k, &x) in signal.iter().enumerate() {
                    let w = std::f64::consts::TAU * hertz * k as f64 / RATE;
                    re += f64::from(x) * w.cos();
                    im += f64::from(x) * w.sin();
                }
                power += re * re + im * im;
            }
            out.push(power);
        }
        let most = out.iter().cloned().fold(0.0, f64::max);
        out.iter().map(|p| 10.0 * (p / most).log10()).collect()
    };
    println!("bands: 62 125 250 500 1k 2k 4k 8k");
    for key in [36u8, 60, 84] {
        let note = NoteModes::new(key, scale.key(key), &board, &Making::default());
        let mut voice = Voice::new(RATE);
        voice.strike(key, &note, &blow(1.5));
        let (mut bridge, mut hammer) = (Vec::new(), Vec::new());
        for _ in 0..9600 {
            let forces = voice.next(&note);
            bridge.push(forces.bridge);
            hammer.push(forces.hammer);
        }
        let show = |levels: Vec<f64>| levels.iter().map(|l| format!("{l:5.0}")).collect::<Vec<_>>().join(" ");
        println!("key {key} hammer: {}", show(in_bands(&hammer)));
        println!("key {key} bridge: {}", show(in_bands(&bridge)));
    }
}

/// A survey: one key's first two partials, mode by mode.
#[test]
#[ignore]
fn survey_one_key() {
    let board = Board::new(Design::grand(512));
    let scale = Scale::new(true, &Default::default());
    for key in [84u8, 96] {
        let k = scale.key(key);
        let note = NoteModes::new(key, k, &board, &Making::default());
        for n in 0..2 {
            let hertz = k.hertz * k.ratio(n + 1);
            let y = board.seen(f64::from(key), hertz);
            println!("key {key} partial {}: {hertz:.1} Hz, Y {:.2e} {:+.2e}i, coupling {:.2} /s, own {:.2} /s", n + 1, y.re, y.im, 2.0 * k.hertz * k.impedance * y.re, k.loss + k.top_loss * (std::f64::consts::TAU * hertz).powi(2));
            for (hz, fall) in note.partial(n) {
                println!("    {hz:.2} Hz ({:+.2} cents) falls {:.1} dB/s", 1200.0 * (hz / hertz).log2(), fall * 8.686);
            }
        }
    }
}
