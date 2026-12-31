//! What the effects do: a delay's time, an echo's repeats in dB, ping pong, a chorus and a flanger
//! at the ends of their mix.

use calmsynth_engine::modules::{
    Chorus, Delay, Echo, Flanger, Math, MathOperator, MidSideJoin, MidSideSplit, NoteSignals, Oscillator, Pan, Shape,
};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, Played, Voicing};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

fn pressed(at: usize) -> Event {
    Event { at, played: Played::Pressed { key: 60, velocity: 1.0 } }
}

/// A patch whose `impulse` gives 1 at the sample a key is pressed and nothing else: the note's
/// gate less itself a sample later. Global, so that it is one signal.
fn with_impulse() -> (Document, ModuleId) {
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let later = patch.add(Delay { time: 0.0, longest: 0.01 });
    let difference = patch.add(Math { operator: MathOperator::Difference });
    patch.set_voicing(note, Voicing::Global).unwrap();
    patch.connect(note.port(NoteSignals::GATE), difference.port(0)).unwrap();
    patch.connect(note.port(NoteSignals::GATE), later.port(Delay::AUDIO)).unwrap();
    patch.connect(later.port(0), difference.port(1)).unwrap();
    (patch, difference)
}

#[test]
fn the_impulse_is_one_sample() {
    let (mut patch, impulse) = with_impulse();
    let output = patch.output();
    patch.connect(impulse.port(0), output.port(0)).unwrap();
    let left = render(&patch, CONFIG, &[400], &[pressed(100)]).left;
    assert_eq!(left[100], 1.0);
    assert_eq!(left.iter().filter(|&&s| s != 0.0).count(), 1);
}

#[test]
fn a_delay_is_its_time_late() {
    let (mut patch, impulse) = with_impulse();
    // Half a second is 24000 samples exactly; a time that is not a whole number of samples, as
    // 0.001 seconds is not in single precision, is read between them by the cubic.
    let delay = patch.add(Delay { time: 0.5, longest: 1.0 });
    let output = patch.output();
    patch.connect(impulse.port(0), delay.port(Delay::AUDIO)).unwrap();
    patch.connect(delay.port(0), output.port(0)).unwrap();
    let left = render(&patch, CONFIG, &[24_400], &[pressed(100)]).left;
    assert_eq!(left[24_100], 1.0);
    assert_eq!(left.iter().filter(|&&s| s != 0.0).count(), 1);
}

/// The echoes of an impulse, only the echoes, their loop filters out of the way but for the high
/// cut at 20 kHz; the impulse panned by `pan`.
fn echoes_panned(echo: Echo, samples: usize, pan: f32) -> (Vec<f32>, Vec<f32>) {
    let (mut patch, impulse) = with_impulse();
    let panner = patch.add(Pan { pan });
    let echo = patch.add(Echo { low_cut: 0.0, high_cut: 20_000.0, mix: 1.0, ..echo });
    let output = patch.output();
    patch.connect(impulse.port(0), panner.port(Pan::AUDIO)).unwrap();
    patch.connect(panner.port(0), echo.port(Echo::AUDIO)).unwrap();
    patch.connect(echo.port(0), output.port(0)).unwrap();
    let rendered = render(&patch, CONFIG, &[samples], &[pressed(0)]);
    (rendered.left, rendered.right)
}

fn echoes(echo: Echo, samples: usize) -> (Vec<f32>, Vec<f32>) {
    echoes_panned(echo, samples, 0.0)
}

/// The sum of each repeat's samples, a repeat every `every` samples from the first at `every`.
fn repeats(samples: &[f32], every: usize, count: usize) -> Vec<f32> {
    (1..=count).map(|k| samples[k * every - every / 2..k * every + every / 2].iter().sum()).collect()
}

#[test]
fn each_echo_is_the_feedback_quieter_than_the_one_before() {
    let (left, _) = echoes(Echo { time: 0.01, feedback: -6.0, ..Echo::default() }, 4000);
    // The loop's high cut passes all of a repeat's sum, so each is 6 dB below the last.
    let heard = repeats(&left, 480, 6);
    for pair in heard.windows(2) {
        let decibels = 20.0 * (pair[1] / pair[0]).log10();
        assert!((decibels + 6.0).abs() < 0.01, "{heard:?}");
    }
    assert!((heard[0] - 1.0).abs() < 1e-6, "the first echo is the sound: {}", heard[0]);
}

#[test]
fn crossed_the_echoes_go_from_side_to_side() {
    // The impulse on the left alone: the first echo is on the left, the second on the right,
    // the third on the left again.
    let (left, right) = echoes_panned(Echo { time: 0.01, feedback: 0.0, cross: 1.0, ..Echo::default() }, 2000, -1.0);
    let (l, r) = (repeats(&left, 480, 3), repeats(&right, 480, 3));
    let on = |x: f32| (x - 1.0).abs() < 1e-3;
    let off = |x: f32| x.abs() < 1e-3;
    assert!(on(l[0]) && off(r[0]), "{l:?} {r:?}");
    assert!(off(l[1]) && on(r[1]), "{l:?} {r:?}");
    assert!(on(l[2]) && off(r[2]), "{l:?} {r:?}");
}

#[test]
fn without_saturation_the_feedback_goes_no_higher_than_nothing() {
    let (left, _) = echoes(Echo { time: 0.002, feedback: 12.0, ..Echo::default() }, 48_000);
    assert!(left.iter().all(|s| s.is_finite() && s.abs() <= 1.0 + 1e-3));
    let (saturated, _) = echoes(Echo { time: 0.002, feedback: 6.0, saturate: true, ..Echo::default() }, 48_000);
    assert!(saturated.iter().all(|s| s.is_finite() && s.abs() <= 2.0));
}

/// A saw through `module`, and the saw alone.
fn through(module: impl calmsynth_engine::ModuleSpec + 'static) -> (Vec<f32>, Vec<f32>) {
    let played = [pressed(0)];
    let mut plain = Document::new();
    let saw = plain.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = plain.output();
    plain.connect(saw.port(0), output.port(0)).unwrap();
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let effect = patch.add(module);
    let output = patch.output();
    patch.connect(saw.port(0), effect.port(0)).unwrap();
    patch.connect(effect.port(0), output.port(0)).unwrap();
    (render(&patch, CONFIG, &[4800], &played).left, render(&plain, CONFIG, &[4800], &played).left)
}

/// A sine at middle C, 261.6 Hz, over an offset, through a DC blocker at `frequency`.
fn blocked(frequency: f32, offset: f32) -> Vec<f32> {
    use calmsynth_engine::modules::{Constant, DcBlocker};
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::ratio(1.0).shaped(Shape::Sine));
    let offset = patch.add(Constant { value: offset, ..Constant::default() });
    let blocker = patch.add(DcBlocker { frequency });
    let output = patch.output();
    patch.connect(sine.port(0), blocker.port(DcBlocker::AUDIO)).unwrap();
    patch.connect(offset.port(0), blocker.port(DcBlocker::AUDIO)).unwrap();
    patch.connect(blocker.port(0), output.port(0)).unwrap();
    render(&patch, CONFIG, &[48_000], &[pressed(0)]).left
}

#[test]
fn a_dc_blocker_takes_out_the_offset_and_keeps_the_sound() {
    // At 5 Hz an offset of 0.5 dies away in 32 ms: after half a second, fifteen of those, it is
    // 0.5 e^-15, under a millionth, and the sound is the sine's with no offset at all.
    let played = blocked(5.0, 0.5);
    let tail = &played[24_000..];
    let without = blocked(5.0, 0.0);
    let left = tail.iter().zip(&without[24_000..]).fold(0.0f32, |m, (&a, &b)| m.max((a - b).abs()));
    assert!(left < 1e-5, "{left}");
    // The sine is kept as the filter's own response says, |1 - e^-jw| / |1 - R e^-jw| with
    // R = e^(-2 pi f / rate): at 5 Hz, 0.0016 dB down at middle C; at 100 Hz, 0.6 dB. Its peak
    // over the last half second, of a sine whose amplitude is 1, within a hundredth of a dB.
    let response = |frequency: f64| {
        let w = std::f64::consts::TAU * 261.626 / 48_000.0;
        let r = (-std::f64::consts::TAU * frequency / 48_000.0).exp();
        let top = ((1.0 - w.cos()).powi(2) + w.sin().powi(2)).sqrt();
        let bottom = ((1.0 - r * w.cos()).powi(2) + (r * w.sin()).powi(2)).sqrt();
        top / bottom
    };
    for (frequency, played) in [(5.0, played), (100.0, blocked(100.0, 0.5))] {
        let peak = played[24_000..].iter().fold(0.0f32, |m, &x| m.max(x.abs()));
        let off = 20.0 * (f64::from(peak) / response(frequency)).log10();
        assert!(off.abs() < 0.01, "{frequency} Hz: {off} dB");
    }
    assert!(20.0 * response(100.0).log10() < -0.5);
}

#[test]
fn a_phase_inverter_turns_over_the_sides_it_is_set_to() {
    use calmsynth_engine::modules::PhaseInverter;
    let played = [pressed(0)];
    let plain = {
        let mut patch = Document::new();
        let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
        let output = patch.output();
        patch.connect(saw.port(0), output.port(0)).unwrap();
        render(&patch, CONFIG, &[4800], &played)
    };
    for inverted in [[true, true], [true, false], [false, true]] {
        let mut patch = Document::new();
        let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
        let inverter = patch.add(PhaseInverter { inverted });
        let output = patch.output();
        patch.connect(saw.port(0), inverter.port(PhaseInverter::AUDIO)).unwrap();
        patch.connect(inverter.port(0), output.port(0)).unwrap();
        let turned = render(&patch, CONFIG, &[4800], &played);
        assert!(plain.left.iter().any(|&x| x != 0.0));
        for (side, (heard, was)) in [(&turned.left, &plain.left), (&turned.right, &plain.right)].into_iter().enumerate()
        {
            let sign = if inverted[side] { -1.0 } else { 1.0 };
            assert!(heard.iter().zip(was).all(|(&h, &w)| h == sign * w), "{inverted:?} side {side}");
        }
    }
}

#[test]
fn a_chorus_or_flanger_mixed_to_nothing_is_the_sound() {
    let (chorus, saw) = through(Chorus { mix: 0.0, ..Chorus::default() });
    assert_eq!(chorus, saw);
    let (flanger, saw) = through(Flanger { mix: 0.0, ..Flanger::default() });
    assert_eq!(flanger, saw);
}

#[test]
fn a_chorus_with_no_depth_is_its_delay_late() {
    let (chorus, saw) = through(Chorus { mix: 1.0, depth: 0.0, delay: 1.0, copies: 3, ..Chorus::default() });
    for n in 48..4800 {
        assert!((chorus[n] - saw[n - 48]).abs() < 1e-5, "sample {n}");
    }
}

#[test]
fn a_chorus_has_up_to_sixteen_copies() {
    use calmsynth_engine::ModuleSpec;
    use calmsynth_engine::settings::SettingChange;
    for (copies, takes) in [(16, true), (17, false), (0, false)] {
        let taken = Chorus::default().with_setting("copies", &SettingChange::Whole(copies));
        assert_eq!(taken.is_ok(), takes, "{copies} copies");
    }
    // Sixteen with no depth are still the sound its delay late, their mean taken.
    let (sixteen, saw) =
        through(Chorus { mix: 1.0, depth: 0.0, delay: 1.0, copies: Chorus::MOST_COPIES, ..Chorus::default() });
    for n in 48..4800 {
        assert!((sixteen[n] - saw[n - 48]).abs() < 1e-5, "sample {n}");
    }
}

#[test]
fn a_chorus_with_rate_spread_parts_its_copies_and_without_it_plays_as_before() {
    let wet =
        |spread: f32| through(Chorus { rate: 4.0, delay: 2.0, depth: 1.0, mix: 1.0, copies: 7, rate_spread: spread }).0;
    let (still, spread) = (wet(0.0), wet(0.5));
    let unspread = through(Chorus { rate: 4.0, delay: 2.0, depth: 1.0, mix: 1.0, copies: 7, ..Chorus::default() }).0;
    assert_eq!(still, unspread, "no spread is the chorus as it was");
    assert_ne!(still, spread);
    // Each copy's phase parts from the shared one at its own rate, so the spread chorus strays
    // further from the unspread one as the note goes on.
    // The RMS of the difference, as a saw's jumps make even a small one large at a sample.
    let apart = |from: usize| ((from..from + 480).map(|n| (spread[n] - still[n]).powi(2)).sum::<f32>() / 480.0).sqrt();
    assert!(apart(100) * 4.0 < apart(4200), "{} then {}", apart(100), apart(4200));
}

/// A 400 Hz sine through seven copies a millisecond deep, all wet: each copy shifts it by up to
/// 0.4 of a cycle either way, so the copies' mean is as loud as the sine only while every copy
/// reads the same place. Over two seconds at 4 Hz, eight turns of the spread, it never is: the
/// nearest is 0.965 on the left, where rates stepped by the golden ratio gave 0.9986.
#[test]
fn a_spread_chorus_s_copies_do_not_all_come_together() {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(400.0).shaped(Shape::Sine));
    let chorus = patch.add(Chorus { rate: 4.0, delay: 2.0, depth: 1.0, mix: 1.0, copies: 7, rate_spread: 1.0 });
    let output = patch.output();
    patch.connect(sine.port(0), chorus.port(0)).unwrap();
    patch.connect(chorus.port(0), output.port(0)).unwrap();
    let sound = render(&patch, CONFIG, &[96_000], &[pressed(0)]);
    for (name, channel) in [("left", &sound.left), ("right", &sound.right)] {
        // From 50 ms, where the copies have parted from their start; the peak of each two periods.
        let loudest = channel[2400..]
            .chunks(240)
            .map(|periods| periods.iter().fold(0.0f32, |most, s| most.max(s.abs())))
            .fold(0.0f32, f32::max);
        assert!(loudest < 0.98, "{name}: {loudest}");
    }
}

use calmsynth_engine::modules::{Crusher, Distortion, DistortionShape, Oversampling, Phaser, StringResonator, Width};

#[test]
fn a_string_plays_the_note() {
    // Plucked by the impulse at A 440, dark, so that its zero crossings are its fundamental's.
    let (mut patch, impulse) = with_impulse();
    let string = patch.add(StringResonator { top_decay: 0.02, decay: 4.0, ..StringResonator::default() });
    let output = patch.output();
    patch.connect(impulse.port(0), string.port(StringResonator::AUDIO)).unwrap();
    patch.connect(string.port(0), output.port(0)).unwrap();
    let played = [Event { at: 0, played: Played::Pressed { key: 69, velocity: 1.0 } }];
    let left = render(&patch, CONFIG, &[48_000], &played).left;
    let mut crossings = Vec::new();
    for n in 12_000..48_000 {
        let (a, b) = (left[n - 1], left[n]);
        if a < 0.0 && b >= 0.0 {
            crossings.push((n - 1) as f64 + f64::from(a / (a - b)));
        }
    }
    let hertz = 48_000.0 * (crossings.len() - 1) as f64 / (crossings.last().unwrap() - crossings[0]);
    let cents = 1200.0 * (hertz / 440.0).log2();
    assert!(cents.abs() < 0.5, "{hertz} Hz");
}

/// The level of `hertz` in dB over a tenth of a second from `from`, by one bin under a Hann
/// window.
fn level_at(played: &[f32], hertz: f64, from: usize) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (n, &s) in played[from..from + 4800].iter().enumerate() {
        let window = 0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / 4800.0).cos();
        let w = std::f64::consts::TAU * hertz * n as f64 / 48_000.0;
        re += window * f64::from(s) * w.cos();
        im += window * f64::from(s) * w.sin();
    }
    10.0 * (re * re + im * im).log10()
}

/// A string plucked by the impulse at A 220 and let go a second in, with the damper given.
fn damped_string(string: StringResonator) -> Vec<f32> {
    let (mut patch, impulse) = with_impulse();
    let string = patch.add(string);
    let output = patch.output();
    patch.connect(impulse.port(0), string.port(StringResonator::AUDIO)).unwrap();
    patch.connect(string.port(0), output.port(0)).unwrap();
    let played = [
        Event { at: 0, played: Played::Pressed { key: 57, velocity: 1.0 } },
        Event { at: 48_000, played: Played::Released { key: 57 } },
    ];
    render(&patch, CONFIG, &[96_000], &played).left
}

#[test]
fn a_strings_damper_comes_down_with_the_key() {
    let long = StringResonator { decay: 6.0, top_decay: 2.0, ..StringResonator::default() };
    // Over a quarter of a second after the key, the fundamental falls 2.5 dB with no damper,
    // more than 60 dB damped at no point, and damped at the middle likewise while the second
    // partial, still there, falls as with no damper.
    let fall = |played: &[f32], n: f64| level_at(played, 220.0 * n, 48_100) - level_at(played, 220.0 * n, 60_100);
    let free = damped_string(long);
    let whole = damped_string(long.damped(0.1, 0.0));
    let middle = damped_string(long.damped(0.1, 0.5));
    assert!((fall(&free, 1.0) - 2.5).abs() < 1.5, "{}", fall(&free, 1.0));
    assert!(fall(&whole, 1.0) > 60.0, "{}", fall(&whole, 1.0));
    assert!(fall(&whole, 2.0) > 60.0, "{}", fall(&whole, 2.0));
    assert!(fall(&middle, 1.0) > 60.0, "{}", fall(&middle, 1.0));
    assert!((fall(&middle, 2.0) - fall(&free, 2.0)).abs() < 1.5, "{} and {}", fall(&middle, 2.0), fall(&free, 2.0));
    // Before the key is let go, the damper changes nothing, to the bit; off, it is the
    // string as it was.
    calmsynth_testing::assert_same_bits(&free[..48_000], &whole[..48_000]);
    calmsynth_testing::assert_same_bits(&free[..48_000], &middle[..48_000]);
    let off = StringResonator { damper: false, ..long.damped(0.1, 0.5) };
    calmsynth_testing::assert_same_bits(&free, &damped_string(off));
}

/// Two saws a fifth apart, one on each side, and where they meet: the sides differ, so that
/// there is width to take away.
fn two_sides() -> (Document, [ModuleId; 2]) {
    let mut patch = Document::new();
    let left = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let right = patch.add(Oscillator::ratio(1.5).shaped(Shape::Saw));
    let (l, r) = (patch.add(Pan { pan: -1.0 }), patch.add(Pan { pan: 1.0 }));
    patch.connect(left.port(0), l.port(Pan::AUDIO)).unwrap();
    patch.connect(right.port(0), r.port(Pan::AUDIO)).unwrap();
    (patch, [l, r])
}

/// The two sides through `module`, and alone.
fn wide_through(module: impl calmsynth_engine::ModuleSpec + 'static) -> ([Vec<f32>; 2], [Vec<f32>; 2]) {
    let played = [pressed(0)];
    let (mut through, [l, r]) = two_sides();
    let effect = through.add(module);
    let output = through.output();
    through.connect(l.port(0), effect.port(0)).unwrap();
    through.connect(r.port(0), effect.port(0)).unwrap();
    through.connect(effect.port(0), output.port(0)).unwrap();
    let (mut plain, [l, r]) = two_sides();
    let output = plain.output();
    plain.connect(l.port(0), output.port(0)).unwrap();
    plain.connect(r.port(0), output.port(0)).unwrap();
    let a = render(&through, CONFIG, &[4800], &played);
    let b = render(&plain, CONFIG, &[4800], &played);
    ([a.left, a.right], [b.left, b.right])
}

#[test]
fn width_of_nothing_is_mono_and_of_one_is_as_it_was() {
    let ([l, r], _) = wide_through(Width { width: 0.0, mono_below: 0.0 });
    assert!(l.iter().zip(&r).all(|(a, b)| a == b));
    let ([l, r], [pl, pr]) = wide_through(Width { width: 1.0, mono_below: 0.0 });
    assert!(l.iter().zip(&pl).all(|(a, b)| (a - b).abs() < 1e-6));
    assert!(r.iter().zip(&pr).all(|(a, b)| (a - b).abs() < 1e-6));
}

/// The two sides split into mid and side and joined again, with `between` wired from the split's
/// outputs to the join's inputs: `between(patch, split, join)`.
fn split_and_joined(between: impl FnOnce(&mut Document, ModuleId, ModuleId)) -> ([Vec<f32>; 2], [Vec<f32>; 2]) {
    let played = [pressed(0)];
    let (mut through, [l, r]) = two_sides();
    let split = through.add(MidSideSplit);
    let join = through.add(MidSideJoin);
    let output = through.output();
    through.connect(l.port(0), split.port(MidSideSplit::AUDIO)).unwrap();
    through.connect(r.port(0), split.port(MidSideSplit::AUDIO)).unwrap();
    between(&mut through, split, join);
    through.connect(join.port(0), output.port(0)).unwrap();
    let (mut plain, [l, r]) = two_sides();
    let output = plain.output();
    plain.connect(l.port(0), output.port(0)).unwrap();
    plain.connect(r.port(0), output.port(0)).unwrap();
    let a = render(&through, CONFIG, &[4800], &played);
    let b = render(&plain, CONFIG, &[4800], &played);
    ([a.left, a.right], [b.left, b.right])
}

#[test]
fn split_and_joined_is_the_sound_again() {
    let ([l, r], [pl, pr]) = split_and_joined(|patch, split, join| {
        patch.connect(split.port(MidSideSplit::MID), join.port(MidSideJoin::MID)).unwrap();
        patch.connect(split.port(MidSideSplit::SIDE), join.port(MidSideJoin::SIDE)).unwrap();
    });
    assert!(l.iter().zip(&pl).all(|(a, b)| (a - b).abs() < 1e-6));
    assert!(r.iter().zip(&pr).all(|(a, b)| (a - b).abs() < 1e-6));
    assert!(l.iter().any(|&s| s.abs() > 0.1));
}

#[test]
fn the_mid_alone_is_in_the_middle_and_the_side_alone_has_no_middle() {
    let ([l, r], [pl, pr]) = split_and_joined(|patch, split, join| {
        patch.connect(split.port(MidSideSplit::MID), join.port(MidSideJoin::MID)).unwrap();
    });
    assert!(l.iter().zip(&r).all(|(a, b)| a == b));
    assert!(l.iter().zip(pl.iter().zip(&pr)).all(|(m, (a, b))| (m - 0.5 * (a + b)).abs() < 1e-6));
    let ([l, r], [pl, pr]) = split_and_joined(|patch, split, join| {
        patch.connect(split.port(MidSideSplit::SIDE), join.port(MidSideJoin::SIDE)).unwrap();
    });
    assert!(l.iter().zip(&r).all(|(a, b)| *a == -b));
    assert!(l.iter().zip(pl.iter().zip(&pr)).all(|(s, (a, b))| (s - 0.5 * (a - b)).abs() < 1e-6));
}

#[test]
fn a_mono_sound_has_no_side() {
    // One saw into the split: the sides are the same, so the side is exactly nothing and the mid
    // exactly the saw.
    let played = [pressed(0)];
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let split = patch.add(MidSideSplit);
    let output = patch.output();
    patch.connect(saw.port(0), split.port(MidSideSplit::AUDIO)).unwrap();
    patch.connect(split.port(MidSideSplit::SIDE), output.port(0)).unwrap();
    let side = render(&patch, CONFIG, &[4800], &played);
    assert!(side.left.iter().chain(&side.right).all(|&s| s == 0.0));
    let mut mid = Document::new();
    let saw = mid.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let split = mid.add(MidSideSplit);
    let output = mid.output();
    mid.connect(saw.port(0), split.port(MidSideSplit::AUDIO)).unwrap();
    mid.connect(split.port(MidSideSplit::MID), output.port(0)).unwrap();
    let mut alone = Document::new();
    let saw = alone.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = alone.output();
    alone.connect(saw.port(0), output.port(0)).unwrap();
    let (mid, alone) = (render(&mid, CONFIG, &[4800], &played), render(&alone, CONFIG, &[4800], &played));
    calmsynth_testing::assert_same_bits(&mid.left, &alone.left);
    calmsynth_testing::assert_same_bits(&mid.right, &alone.right);
}

#[test]
fn below_its_frequency_the_bass_is_mono() {
    // A mono below far above the saws: the sides differ by little.
    let ([l, r], [pl, pr]) = wide_through(Width { width: 1.0, mono_below: 20_000.0 });
    let side =
        |a: &[f32], b: &[f32]| a[2400..].iter().zip(&b[2400..]).map(|(x, y)| f64::from(x - y).powi(2)).sum::<f64>();
    assert!(side(&l, &r) < side(&pl, &pr) * 0.05);
}

#[test]
fn one_bit_is_three_steps_and_nothing_mixed_is_the_sound() {
    let (crushed, _) = through(Crusher { bits: 1.0, mix: 1.0 });
    assert!(crushed.iter().all(|&s| s == -1.0 || s == 0.0 || s == 1.0));
    let (dry, saw) = through(Crusher { bits: 1.0, mix: 0.0 });
    assert_eq!(dry, saw);
    // Without oversampling; with it, the dry sound passes the halfbands too.
    let (dry, saw) = through(Distortion {
        shape: DistortionShape::Fold,
        drive: 14.0,
        bias: 0.0,
        mix: 0.0,
        oversampling: Oversampling::One,
        amount: 0.5,
    });
    assert_eq!(dry, saw);
    let (dry, saw) = through(Phaser { mix: 0.0, ..Phaser::default() });
    assert_eq!(dry, saw);
}

#[test]
fn a_phaser_fed_back_hard_stays_finite_and_moves() {
    let (phased, saw) = through(Phaser { feedback: 0.95, stages: 12, rate: 5.0, ..Phaser::default() });
    assert!(phased.iter().all(|s| s.is_finite() && s.abs() < 20.0));
    assert!(phased.iter().zip(&saw).any(|(a, b)| (a - b).abs() > 0.01));
}

use calmsynth_engine::modules::{Compressor, EqBand, EqResponse, Follower, Formant, Gain};

/// The note's gate, a steady 1 while the key is held, at `level`, through `module`: the sound and
/// what each output gives.
fn steady_through(level: f32, module: impl calmsynth_engine::ModuleSpec + 'static, port: usize) -> Vec<f32> {
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let gain = patch.add(Gain { amplitude: level });
    let effect = patch.add(module);
    let output = patch.output();
    patch.connect(note.port(NoteSignals::GATE), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(0), effect.port(0)).unwrap();
    patch.connect(effect.port(port), output.port(0)).unwrap();
    render(&patch, CONFIG, &[24_000], &[pressed(0)]).left
}

#[test]
fn a_compressor_holds_a_steady_sound_to_its_curve() {
    // 0.5 is -6.02 dB; above -18 dB by 4 to 1, hard, it comes out 11.98 / 4 above -18.
    let compressor = Compressor { knee: 0.0, ..Compressor::default() };
    let x = 20.0 * 0.5f32.log10();
    let expected = -18.0 + (x + 18.0) / 4.0;
    assert!((calmsynth_engine::modules::compressed(x, -18.0, 4.0, 0.0) - expected).abs() < 1e-5);
    let out = steady_through(0.5, compressor, 0);
    let heard = 20.0 * out[23_999].log10();
    assert!((heard - expected).abs() < 0.01, "{heard} dB, not {expected}");
    let reduction = steady_through(0.5, compressor, Compressor::REDUCTION);
    assert!((reduction[23_999] - (x - expected)).abs() < 0.01, "{}", reduction[23_999]);
    // Its attack, 3 ms, is a time constant: 144 samples in it has gone 1 - 1/e of the way, 63
    // percent, and ln 1000 times as long in, 60 dB of it, all but a thousandth.
    let gone = 1.0 - (-1.0f32).exp();
    assert!((reduction[143] / (x - expected) - gone).abs() < 0.002, "{}", reduction[143]);
    assert!((reduction[994] / (x - expected) - 0.999).abs() < 0.0005, "{}", reduction[994]);
}

#[test]
fn a_compressor_raises_a_quiet_sound_to_its_upward_curve_and_no_further_than_its_limit() {
    use calmsynth_engine::modules::raised;
    // 0.01 is -40 dB; under -30 dB by 4 to 1, hard, it is raised by three quarters of 10 dB.
    let compressor = Compressor { knee: 0.0, upward_threshold: -30.0, upward_ratio: 4.0, ..Compressor::default() };
    assert!((raised(-40.0, -30.0, 4.0, 0.0, 24.0) - 7.5).abs() < 1e-5);
    let heard = 20.0 * steady_through(0.01, compressor, 0)[23_999].log10();
    assert!((heard - -32.5).abs() < 0.01, "{heard} dB, not -32.5");
    let reduction = steady_through(0.01, compressor, Compressor::REDUCTION);
    assert!((reduction[23_999] - -7.5).abs() < 0.01, "{}", reduction[23_999]);
    // -80 dB would be raised by 37.5; the limit holds it to 24.
    let heard = 20.0 * steady_through(1e-4, compressor, 0)[23_999].log10();
    assert!((heard - -56.0).abs() < 0.01, "{heard} dB, not -56");
    // The knee meets both lines, and an upward ratio of 1, where it rests, does nothing.
    let (t, r, k) = (-30.0, 4.0, 6.0);
    assert!((raised(t + k / 2.0, t, r, k, 24.0)).abs() < 1e-6);
    assert!((raised(t - k / 2.0, t, r, k, 24.0) - 0.75 * k / 2.0).abs() < 1e-5);
    assert_eq!(raised(-100.0, t, 1.0, k, 24.0), 0.0);
    assert_eq!(
        steady_through(0.01, Compressor::default(), 0),
        steady_through(0.01, Compressor { upward_threshold: 0.0, ..Compressor::default() }, 0)
    );
}

#[test]
fn a_follower_rises_63_percent_of_the_way_in_its_attack() {
    let level = steady_through(1.0, Follower { attack: 0.01, release: 0.1 }, 0);
    // A time constant of 480 samples: the 480th has 1 / e of the way left, and the one ln 1000
    // times as far on, 1 / 1000 of it, 60 dB.
    assert!((level[479] - (1.0 - (-1.0f32).exp())).abs() < 1e-3, "{}", level[479]);
    assert!((level[3315] - 0.999).abs() < 1e-4, "{}", level[3315]);
    assert!(level.iter().all(|&l| (0.0..=1.0).contains(&l)));
}

#[test]
fn an_eq_band_of_no_gain_is_the_sound() {
    for band in [EqResponse::Bell, EqResponse::LowShelf, EqResponse::HighShelf] {
        let (eq, saw) = through(EqBand { band, frequency: 800.0, gain: 0.0, q: 2.0 });
        assert!(eq.iter().zip(&saw).all(|(a, b)| (a - b).abs() < 1e-5), "{band:?}");
    }
}

#[test]
fn a_formant_filter_is_loudest_at_its_first_formant() {
    // Sines through the vowel a: at its first formant, 650 Hz, and between formants.
    let through_sine = |hertz: f64| {
        let mut patch = Document::new();
        let sine = patch.add(Oscillator::hertz(hertz).shaped(Shape::Sine));
        let formant = patch.add(Formant { vowel: 0.0, shift: 0.0 });
        let output = patch.output();
        patch.connect(sine.port(0), formant.port(0)).unwrap();
        patch.connect(formant.port(0), output.port(0)).unwrap();
        let left = render(&patch, CONFIG, &[24_000], &[pressed(0)]).left;
        left[12_000..].iter().fold(0.0f32, |most, s| most.max(s.abs()))
    };
    let at = through_sine(650.0);
    let between = through_sine(1800.0);
    assert!((at - 1.0).abs() < 0.05, "{at}");
    assert!(between < at * 0.1, "{between}");
}

use calmsynth_engine::modules::{Comb, PitchShifter, StaticPhaser, Vocoder};

#[test]
fn a_comb_repeats_a_period_apart_falling_as_its_decay_says() {
    // At A 440, a period is 48000 / 440 samples; an impulse through a comb all wet.
    for negative in [false, true] {
        let (mut patch, impulse) = with_impulse();
        let comb = patch.add(Comb { decay: 0.1, mix: 1.0, negative, ..Comb::default() });
        let output = patch.output();
        patch.connect(impulse.port(0), comb.port(Comb::AUDIO)).unwrap();
        patch.connect(comb.port(0), output.port(0)).unwrap();
        let played = [Event { at: 0, played: Played::Pressed { key: 69, velocity: 1.0 } }];
        let left = render(&patch, CONFIG, &[2000], &played).left;
        let period = 48_000.0 / 440.0;
        let repeat = |k: usize| -> f32 {
            let centre = (k as f64 * period).round() as usize;
            left[centre - 20..centre + 20].iter().sum()
        };
        let gain = 10f32.powf(-3.0 * period as f32 / (48_000.0 * 0.1));
        let expected = if negative { -gain } else { gain };
        for k in 1..6 {
            let ratio = repeat(k + 1) / repeat(k);
            assert!((ratio - expected).abs() < 0.01, "negative {negative}: {ratio} against {expected}");
        }
        assert!((repeat(1) - 1.0).abs() < 1e-3, "{}", repeat(1));
    }
}

/// What an impulse at key 69 through `comb`, all wet, gives over `samples`.
fn comb_heard(comb: Comb, samples: usize) -> Vec<f32> {
    let (mut patch, impulse) = with_impulse();
    let comb = patch.add(Comb { mix: 1.0, ..comb });
    let output = patch.output();
    patch.connect(impulse.port(0), comb.port(Comb::AUDIO)).unwrap();
    patch.connect(comb.port(0), output.port(0)).unwrap();
    let played = [Event { at: 0, played: Played::Pressed { key: 69, velocity: 1.0 } }];
    render(&patch, CONFIG, &[samples], &played).left
}

#[test]
fn a_comb_as_a_flange_is_half_the_sound_then_half_its_echo_falling_by_the_feedback() {
    // 0.5 / (1 + g) * (1 + s z^-D) / (1 - s g z^-D): the sound at 0.5 / (1 + g), the first
    // echo at s / 2, and each after it s g times the last.
    for negative in [false, true] {
        let left = comb_heard(Comb { decay: 0.1, negative, flange: true, ..Comb::default() }, 2000);
        let period = 48_000.0 / 440.0;
        let repeat = |k: usize| -> f32 {
            let centre = (k as f64 * period).round() as usize;
            left[centre.saturating_sub(20)..centre + 20].iter().sum()
        };
        let gain = 10f32.powf(-3.0 * period as f32 / (48_000.0 * 0.1));
        let sign = if negative { -1.0 } else { 1.0 };
        assert!((repeat(0) - 0.5 / (1.0 + gain)).abs() < 1e-3, "{}", repeat(0));
        assert!((repeat(1) - 0.5 * sign).abs() < 1e-3, "{}", repeat(1));
        for k in 1..6 {
            let ratio = repeat(k + 1) / repeat(k);
            assert!((ratio - sign * gain).abs() < 0.01, "negative {negative}: {ratio} against {}", sign * gain);
        }
    }
}

#[test]
fn a_comb_without_key_tracking_rings_at_its_frequency() {
    let left = comb_heard(Comb { decay: 0.1, tracking: false, frequency: 300.0, ..Comb::default() }, 2000);
    // The loudest sample after the impulse is the first echo, 160 samples on at 300 Hz.
    let loudest = (1..400).max_by(|&a, &b| left[a].abs().total_cmp(&left[b].abs())).unwrap();
    assert_eq!(loudest, 160);
}

/// How loud a sine at `hertz` comes through `phaser`, all wet, at key 69, once settled.
fn through_static_phaser(phaser: StaticPhaser, hertz: f64) -> f32 {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(hertz).shaped(Shape::Sine));
    let phaser = patch.add(StaticPhaser { mix: 1.0, ..phaser });
    let output = patch.output();
    patch.connect(sine.port(0), phaser.port(0)).unwrap();
    patch.connect(phaser.port(0), output.port(0)).unwrap();
    let played = [Event { at: 0, played: Played::Pressed { key: 69, velocity: 1.0 } }];
    let left = render(&patch, CONFIG, &[24_000], &played).left;
    left[12_000..].iter().fold(0.0f32, |most, s| most.max(s.abs()))
}

#[test]
fn a_static_phaser_of_two_stages_notches_its_pitch_or_rings_there() {
    // Positive, a notch at the pitch whatever the feedback; negative, 1 / (1 - g^2) there.
    for feedback in [0.0, 0.5, 0.9] {
        let phaser = StaticPhaser { feedback, ..StaticPhaser::default() };
        let notched = through_static_phaser(phaser, 440.0);
        assert!(notched < 0.01, "feedback {feedback}: {notched}");
        let rung = through_static_phaser(StaticPhaser { negative: true, ..phaser }, 440.0);
        let expected = 1.0 / (1.0 - feedback * feedback);
        assert!((rung / expected - 1.0).abs() < 0.02, "feedback {feedback}: {rung} against {expected}");
    }
    // Without key tracking, at its frequency.
    let phaser = StaticPhaser { tracking: false, frequency: 1000.0, ..StaticPhaser::default() };
    assert!(through_static_phaser(phaser, 1000.0) < 0.01);
    assert!(through_static_phaser(phaser, 440.0) > 0.3);
}

#[test]
fn a_static_phaser_fed_back_hardest_through_every_stage_stays_finite() {
    for negative in [false, true] {
        let phaser =
            StaticPhaser { feedback: 1.0, stages: StaticPhaser::MOST_STAGES, negative, ..StaticPhaser::default() };
        for hertz in [30.0, 440.0, 15_000.0] {
            let heard = through_static_phaser(phaser, hertz);
            assert!(heard.is_finite() && heard < 200.0, "{hertz} Hz: {heard}");
        }
    }
}

#[test]
fn a_pitch_shifter_an_octave_up_is_mostly_the_octave() {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(440.0).shaped(Shape::Sine));
    let shifter = patch.add(PitchShifter { shift: 12.0, window: 40.0, mix: 1.0 });
    let output = patch.output();
    patch.connect(sine.port(0), shifter.port(0)).unwrap();
    patch.connect(shifter.port(0), output.port(0)).unwrap();
    let left = render(&patch, CONFIG, &[48_000], &[pressed(0)]).left;
    let bin = |f: f64| {
        let (mut re, mut im) = (0.0, 0.0);
        for (k, &s) in left[24_000..].iter().enumerate() {
            let w = std::f64::consts::TAU * f * k as f64 / 48_000.0;
            re += f64::from(s) * w.cos();
            im += f64::from(s) * w.sin();
        }
        (re * re + im * im).sqrt()
    };
    // The crossfade between taps spreads a steady tone into sidebands the window's rate apart,
    // so the energy of a band about each frequency, in bins 2 Hz apart over the half second.
    let band = |centre: f64| (-40..=40).map(|k| bin(centre + 2.0 * f64::from(k)).powi(2)).sum::<f64>();
    let (octave, unison) = (band(880.0), band(440.0));
    assert!(octave > 100.0 * unison, "{octave} {unison}");
}

#[test]
fn a_vocoder_is_silent_where_its_modulator_is() {
    let render_with = |modulated: bool, bands: usize| {
        let mut patch = Document::new();
        let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
        let vocoder = patch.add(Vocoder { bands, ..Vocoder::default() });
        let output = patch.output();
        patch.connect(saw.port(0), vocoder.port(Vocoder::CARRIER)).unwrap();
        if modulated {
            let noise = patch.add(Oscillator::ratio(1.5).shaped(Shape::Square));
            patch.connect(noise.port(0), vocoder.port(Vocoder::MODULATOR)).unwrap();
        }
        patch.connect(vocoder.port(0), output.port(0)).unwrap();
        render(&patch, CONFIG, &[9600], &[pressed(0)]).left
    };
    let silent = render_with(false, 16);
    assert!(silent.iter().all(|&s| s == 0.0));
    let spoken = render_with(true, 16);
    let loudest = spoken[4800..].iter().fold(0.0f32, |most, s| most.max(s.abs()));
    assert!(loudest > 0.05 && loudest < 2.0, "{loudest}");
    // With the most bands, each about 0.006 of an octave, the saw's harmonics and the square's,
    // at odd multiples of one and a half times the note, share almost none: it is quieter, and
    // still finite and sounding.
    let silent = render_with(false, Vocoder::MOST_BANDS);
    assert!(silent.iter().all(|&s| s == 0.0));
    let spoken = render_with(true, Vocoder::MOST_BANDS);
    assert!(spoken.iter().all(|s| s.is_finite()));
    let loudest = spoken[4800..].iter().fold(0.0f32, |most, s| most.max(s.abs()));
    assert!(loudest > 1e-4 && loudest < 2.0, "{loudest}");
}

use calmsynth_engine::modules::{Noise, NoiseColour};

/// The vocoder's depth and gate. Noise under a 1 kHz sine: at a depth of 1 it is louder about
/// 1 kHz than about 6 kHz, at 2 more so, and at 0, the modulator let go of, as loud at both. A sine at -20 dB
/// as its own carrier is heard under a gate of -30 dB and silent to the bit under one of -10 dB.
#[test]
fn a_vocoder_has_a_depth_and_a_gate() {
    let noise_under_a_sine = |depth: f32| {
        let mut patch = Document::new();
        let noise = patch.add(Noise { colour: NoiseColour::White, stereo: false });
        let sine = patch.add(Oscillator::hertz(1000.0).shaped(Shape::Sine));
        let vocoder = patch.add(Vocoder { depth, ..Vocoder::default() });
        let output = patch.output();
        patch.connect(noise.port(0), vocoder.port(Vocoder::CARRIER)).unwrap();
        patch.connect(sine.port(0), vocoder.port(Vocoder::MODULATOR)).unwrap();
        patch.connect(vocoder.port(0), output.port(0)).unwrap();
        render(&patch, CONFIG, &[24_000], &[pressed(0)]).left
    };
    // The mean power of forty bins, 10 Hz apart, from `hertz`, in dB.
    let about = |played: &[f32], hertz: f64| {
        let power: f64 =
            (0..40).map(|bin| 10f64.powf(level_at(played, hertz + 10.0 * f64::from(bin), 9600) / 10.0)).sum();
        10.0 * (power / 40.0).log10()
    };
    // A band is one band pass, 6 dB an octave either side, so the sine is in its neighbours too.
    let shaped = noise_under_a_sine(1.0);
    let tilt = about(&shaped, 900.0) - about(&shaped, 6000.0);
    assert!(tilt > 8.0, "{tilt} dB");
    let through = noise_under_a_sine(0.0);
    let tilt = about(&through, 900.0) - about(&through, 6000.0);
    assert!(tilt.abs() < 6.0, "{tilt} dB");
    // Squared, it is further down where the sine is not: 18 dB where it was 11.
    let squared = noise_under_a_sine(2.0);
    let further = about(&squared, 900.0) - about(&squared, 6000.0);
    println!("depth 1: {} dB, depth 0: {tilt} dB, depth 2: {further} dB", about(&shaped, 900.0) - about(&shaped, 6000.0));
    assert!(further > about(&shaped, 900.0) - about(&shaped, 6000.0) + 5.0, "{further} dB");
    assert!(squared.iter().all(|s| s.is_finite()));

    let gated = |gate: f32| {
        let mut patch = Document::new();
        let sine = patch.add(Oscillator::hertz(1000.0).shaped(Shape::Sine));
        let gain = patch.add(Gain { amplitude: 0.1 });
        let vocoder = patch.add(Vocoder { gate, ..Vocoder::default() });
        let output = patch.output();
        patch.connect(sine.port(0), gain.port(0)).unwrap();
        patch.connect(gain.port(0), vocoder.port(Vocoder::CARRIER)).unwrap();
        patch.connect(gain.port(0), vocoder.port(Vocoder::MODULATOR)).unwrap();
        patch.connect(vocoder.port(0), output.port(0)).unwrap();
        render(&patch, CONFIG, &[9600], &[pressed(0)]).left
    };
    let loudest = |played: &[f32]| played[4800..].iter().fold(0.0f32, |most, s| most.max(s.abs()));
    let open = gated(-30.0);
    assert!(loudest(&open) > 0.003, "{}", loudest(&open));
    // With no gate the bands either side, which the sine is in more quietly, are heard too.
    let none = gated(Vocoder::NO_GATE);
    assert!(loudest(&none) > loudest(&open), "{} {}", loudest(&none), loudest(&open));
    let shut = gated(-10.0);
    assert!(shut.iter().all(|&s| s == 0.0));
}

/// The vocoder's width. Noise through 64 bands at a depth of 0, the carrier through the bands as it
/// is: as loud within 3 dB at a width of 4, the bands overlapping fourfold and what they add up to
/// taken out, as at 1. Under a 1 kHz sine at a depth of 1, wider bands spread the sine's place
/// further: less louder about 1 kHz than about 6 kHz than at a width of 1.
#[test]
fn a_vocoder_has_a_width() {
    let noise_under_a_sine = |depth: f32, width: f32| {
        let mut patch = Document::new();
        let noise = patch.add(Noise { colour: NoiseColour::White, stereo: false });
        let sine = patch.add(Oscillator::hertz(1000.0).shaped(Shape::Sine));
        let vocoder = patch.add(Vocoder { bands: 64, depth, width, ..Vocoder::default() });
        let output = patch.output();
        patch.connect(noise.port(0), vocoder.port(Vocoder::CARRIER)).unwrap();
        patch.connect(sine.port(0), vocoder.port(Vocoder::MODULATOR)).unwrap();
        patch.connect(vocoder.port(0), output.port(0)).unwrap();
        render(&patch, CONFIG, &[24_000], &[pressed(0)]).left
    };
    let rms = |played: &[f32]| (played[4800..].iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / 19_200.0).sqrt();
    let about = |played: &[f32], hertz: f64| {
        let power: f64 =
            (0..40).map(|bin| 10f64.powf(level_at(played, hertz + 10.0 * f64::from(bin), 9600) / 10.0)).sum();
        10.0 * (power / 40.0).log10()
    };
    let (narrow, wide) = (noise_under_a_sine(0.0, 1.0), noise_under_a_sine(0.0, 4.0));
    assert!(wide.iter().all(|s| s.is_finite()));
    let louder = 20.0 * (rms(&wide) / rms(&narrow)).log10();
    println!("width 4 against 1, the carrier through: {louder} dB");
    assert!(louder.abs() < 3.0, "{louder} dB");
    let (narrow, wide) = (noise_under_a_sine(1.0, 1.0), noise_under_a_sine(1.0, 4.0));
    let tilt = |played: &[f32]| about(played, 900.0) - about(played, 6000.0);
    println!("tilt at a width of 1: {} dB, at 4: {} dB", tilt(&narrow), tilt(&wide));
    assert!(tilt(&wide) < tilt(&narrow) - 3.0, "{} {}", tilt(&wide), tilt(&narrow));
}

/// The vocoder's steepness and hold. Noise through 16 bands at a depth of 0 is as loud within 3 dB,
/// from 300 Hz to 3 kHz, at every steepness as at 1. Under a 1 kHz sine at a depth of 1, 16 bands at a steepness of 4
/// are far further down about 6 kHz than at 1. Held from the start, no band's level rises: silence.
#[test]
fn a_vocoder_has_a_steepness_and_a_hold() {
    let noise_under_a_sine = |depth: f32, steepness: usize, hold: f32| {
        let mut patch = Document::new();
        let noise = patch.add(Noise { colour: NoiseColour::White, stereo: false });
        let sine = patch.add(Oscillator::hertz(1000.0).shaped(Shape::Sine));
        let vocoder = patch.add(Vocoder { depth, steepness, hold, ..Vocoder::default() });
        let output = patch.output();
        patch.connect(noise.port(0), vocoder.port(Vocoder::CARRIER)).unwrap();
        patch.connect(sine.port(0), vocoder.port(Vocoder::MODULATOR)).unwrap();
        patch.connect(vocoder.port(0), output.port(0)).unwrap();
        render(&patch, CONFIG, &[24_000], &[pressed(0)]).left
    };
    let about = |played: &[f32], hertz: f64| {
        let power: f64 =
            (0..40).map(|bin| 10f64.powf(level_at(played, hertz + 10.0 * f64::from(bin), 9600) / 10.0)).sum();
        10.0 * (power / 40.0).log10()
    };
    let one = noise_under_a_sine(0.0, 1, 0.0);
    for steepness in 2..=4 {
        let steep = noise_under_a_sine(0.0, steepness, 0.0);
        assert!(steep.iter().all(|s| s.is_finite()));
        // Within the bands, 300 Hz to 3 kHz: outside them the steeper bands rightly pass less.
        let within = |played: &[f32]| (0..7).map(|at| about(played, 300.0 + 400.0 * f64::from(at))).sum::<f64>() / 7.0;
        let louder = within(&steep) - within(&one);
        println!("steepness {steepness} against 1, the carrier through: {louder} dB");
        assert!(louder.abs() < 3.0, "{steepness}: {louder} dB");
    }
    let tilt = |played: &[f32]| about(played, 900.0) - about(played, 6000.0);
    let (gentle, steep) = (noise_under_a_sine(1.0, 1, 0.0), noise_under_a_sine(1.0, 4, 0.0));
    println!("tilt at a steepness of 1: {} dB, at 4: {} dB", tilt(&gentle), tilt(&steep));
    assert!(tilt(&steep) > tilt(&gentle) + 20.0, "{} {}", tilt(&steep), tilt(&gentle));
    let held = noise_under_a_sine(1.0, 1, 1.0);
    assert!(held.iter().all(|&s| s == 0.0));
}

/// What of a 3700 Hz sine through a distortion driven four times over folds back: all its energy
/// over the second half second but that of its harmonics and offset, by Parseval. 3700 Hz, as no
/// harmonic of it falls within the halfbands' transition band, 23 to 25 kHz, where a little
/// passes and folds to just below 24 kHz, unheard; the 8th harmonic of 3013 Hz, 24104 Hz, did,
/// and made the lopsided shape, the one with even harmonics, look 60 dB worse than it is.
fn folded_back(shape: DistortionShape, oversampling: Oversampling) -> f64 {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(3700.0).shaped(Shape::Sine));
    let distortion = patch.add(Distortion {
        shape,
        // Four times over, in dB.
        drive: 12.0412,
        bias: 0.2,
        mix: 1.0,
        oversampling,
        amount: 0.5,
    });
    let output = patch.output();
    patch.connect(sine.port(0), distortion.port(0)).unwrap();
    patch.connect(distortion.port(0), output.port(0)).unwrap();
    let left = render(&patch, CONFIG, &[96_000], &[pressed(0)]).left;
    let second: Vec<f64> = left[48_000..].iter().map(|&s| f64::from(s)).collect();
    let n = second.len() as f64;
    let bin = |f: f64| {
        let (mut re, mut im) = (0.0, 0.0);
        for (k, &s) in second.iter().enumerate() {
            let w = std::f64::consts::TAU * f * k as f64 / 48_000.0;
            re += s * w.cos();
            im += s * w.sin();
        }
        re * re + im * im
    };
    let total: f64 = second.iter().map(|s| s * s).sum();
    let mut harmonics = bin(0.0) / n;
    let mut k = 1.0;
    while k * 3700.0 < 24_000.0 {
        harmonics += 2.0 * bin(k * 3700.0) / n;
        k += 1.0;
    }
    (total - harmonics).max(1e-30)
}

#[test]
fn oversampling_a_distortion_folds_back_far_less() {
    for shape in [DistortionShape::Soft, DistortionShape::Hard, DistortionShape::Fold, DistortionShape::Lopsided] {
        let plain = folded_back(shape, Oversampling::One);
        let four = folded_back(shape, Oversampling::Four);
        let decibels = 10.0 * (four / plain).log10();
        // Measured 30 September 2026: soft 87.4 dB less, hard 48.9 (68.8 at 8 times), fold 86.3,
        // lopsided 87.1.
        let most = if shape == DistortionShape::Hard { -45.0 } else { -80.0 };
        assert!(decibels < most, "{shape:?}: {decibels} dB");
    }
}

use calmsynth_engine::modules::Disperser;

/// A second's impulse response of `disperser`, the impulse at the first sample.
fn dispersed(disperser: Disperser) -> Vec<f32> {
    let (mut patch, impulse) = with_impulse();
    let effect = patch.add(disperser);
    let output = patch.output();
    patch.connect(impulse.port(0), effect.port(Disperser::AUDIO)).unwrap();
    patch.connect(effect.port(0), output.port(0)).unwrap();
    render(&patch, CONFIG, &[48_000], &[pressed(0)]).left
}

/// The response at w, from 0 to pi, by the transform of an impulse response.
fn response_at(heard: &[f32], w: f64) -> (f64, f64) {
    heard.iter().enumerate().fold((0.0, 0.0), |(re, im), (n, &y)| {
        let (s, c) = (w * n as f64).sin_cos();
        (re + f64::from(y) * c, im - f64::from(y) * s)
    })
}

#[test]
fn a_disperser_keeps_every_level_and_delays_its_frequency_by_four_q_a_stage() {
    for (stages, frequency, q) in [(8, 500.0f32, 1.0f32), (64, 2000.0, 0.5), (1, 100.0, 4.0)] {
        let heard = dispersed(Disperser { stages, frequency, q, mix: 1.0 });
        for f in [40.0f64, 100.0, 500.0, 2000.0, 9000.0, 18_000.0] {
            let (re, im) = response_at(&heard, std::f64::consts::TAU * f / 48_000.0);
            let level = (re * re + im * im).sqrt();
            assert!((level - 1.0).abs() < 1e-3, "{stages} at {frequency} Hz: {f} Hz is {level}");
        }
        // The group delay at the frequency, each stage's 4 Q / sin(w0) samples, by the phase a
        // little either side.
        let w0 = std::f64::consts::TAU * f64::from(frequency) / 48_000.0;
        let dw = 1e-5;
        let phase = |w: f64| {
            let (re, im) = response_at(&heard, w);
            im.atan2(re)
        };
        let mut turned = phase(w0 + dw) - phase(w0 - dw);
        turned -= std::f64::consts::TAU * (turned / std::f64::consts::TAU).round();
        let delay = -turned / (2.0 * dw);
        let expected = stages as f64 * 4.0 * f64::from(q) / w0.sin();
        assert!((delay / expected - 1.0).abs() < 2e-3, "{stages} at {frequency} Hz: {delay} samples, not {expected}");
    }
}

#[test]
fn a_disperser_mixed_to_nothing_is_the_sound() {
    let (dry, saw) = through(Disperser { mix: 0.0, ..Disperser::default() });
    assert_eq!(dry, saw);
    let (dispersed, saw) = through(Disperser::default());
    assert!(dispersed.iter().zip(&saw).any(|(a, b)| (a - b).abs() > 0.01));
}

use calmsynth_engine::modules::{Multiband, Split};

fn exact_multiband() -> Multiband {
    Multiband { split: Split::Exact, ..Multiband::three() }
}

#[test]
fn a_multiband_compressor_of_no_depth_adds_up_to_the_sound() {
    let (heard, saw) = through(Multiband { depth: 0.0, ..exact_multiband() });
    assert!(heard.iter().zip(&saw).all(|(a, b)| (a - b).abs() < 1e-5));
    let (heard, saw) = through(exact_multiband());
    assert!(heard.iter().zip(&saw).any(|(a, b)| (a - b).abs() > 0.01));
}

/// A steady 200 Hz sine of amplitude `level` through `module`: the amplitude that comes out, in
/// dB, over the last tenth of a second of half a second.
fn sine_through_db(level: f32, module: impl calmsynth_engine::ModuleSpec + 'static) -> f32 {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(200.0).shaped(Shape::Sine));
    let gain = patch.add(Gain { amplitude: level });
    let effect = patch.add(module);
    let output = patch.output();
    patch.connect(sine.port(0), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(0), effect.port(0)).unwrap();
    patch.connect(effect.port(0), output.port(0)).unwrap();
    let left = render(&patch, CONFIG, &[24_000], &[pressed(0)]).left;
    let tail = &left[19_200..];
    let mean_square = tail.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>() / tail.len() as f64;
    (10.0 * (2.0 * mean_square).log10()) as f32
}

/// A steady sine of `hertz` at an amplitude of `level` through `module`, with a sine of `key_hertz`
/// at `key_level` into its input `sidechain`: the amplitude that comes out, in dB, over the last
/// tenth of a second of half a second.
fn keyed_db(
    level: f32,
    hertz: f64,
    key_hertz: f64,
    key_level: f32,
    sidechain: usize,
    module: impl calmsynth_engine::ModuleSpec + 'static,
) -> f32 {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(hertz).shaped(Shape::Sine));
    let gain = patch.add(Gain { amplitude: level });
    let key = patch.add(Oscillator::hertz(key_hertz).shaped(Shape::Sine));
    let key_gain = patch.add(Gain { amplitude: key_level });
    let effect = patch.add(module);
    let output = patch.output();
    patch.connect(sine.port(0), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(0), effect.port(0)).unwrap();
    patch.connect(key.port(0), key_gain.port(Gain::AUDIO)).unwrap();
    patch.connect(key_gain.port(0), effect.port(sidechain)).unwrap();
    patch.connect(effect.port(0), output.port(0)).unwrap();
    let left = render(&patch, CONFIG, &[24_000], &[pressed(0)]).left;
    let tail = &left[19_200..];
    let mean_square = tail.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>() / tail.len() as f64;
    (10.0 * (2.0 * mean_square).log10()) as f32
}

#[test]
fn a_multiband_compressors_sidechain_turns_down_the_band_it_is_loud_in() {
    // No upward compression, so that only what the sidechain does is heard.
    let keyed = || Multiband { sidechain: true, upward: 0.0, ..Multiband::three() };
    let quiet = keyed_db(0.05, 200.0, 200.0, 0.0, Multiband::SIDECHAIN, keyed());
    let loud = keyed_db(0.05, 200.0, 200.0, 1.0, Multiband::SIDECHAIN, keyed());
    let elsewhere = keyed_db(0.05, 200.0, 8000.0, 1.0, Multiband::SIDECHAIN, keyed());
    assert!(loud < quiet - 12.0, "a loud sidechain in its band: {loud} against {quiet}");
    assert!((elsewhere - quiet).abs() < 1.0, "a loud sidechain in another band: {elsewhere} against {quiet}");
    // With the sidechain off, what is at its input is nothing to it.
    let off = || Multiband { upward: 0.0, ..Multiband::three() };
    let ignored = keyed_db(0.05, 200.0, 200.0, 1.0, Multiband::SIDECHAIN, off());
    assert!((ignored - keyed_db(0.05, 200.0, 200.0, 0.0, Multiband::SIDECHAIN, off())).abs() < 0.01);
    // A quiet band is still brought up by its own level, and not by a silent sidechain's: by
    // the same with the sidechain on as with it off, and by less than the whole upward limit.
    let on = keyed_db(0.001, 200.0, 200.0, 0.0, Multiband::SIDECHAIN, Multiband { sidechain: true, ..Multiband::three() });
    let plain = keyed_db(0.001, 200.0, 200.0, 0.0, Multiband::SIDECHAIN, Multiband::three());
    let flat = keyed_db(0.001, 200.0, 200.0, 0.0, Multiband::SIDECHAIN, keyed());
    assert!(on > flat + 3.0, "raised: {on} against {flat}");
    assert!((on - plain).abs() < 0.5, "as with no sidechain: {on} against {plain}");
}

#[test]
fn a_three_band_compressors_sidechain_turns_down_the_band_it_is_loud_in() {
    use calmsynth_engine::modules::ThreeBandCompressor;
    let keyed = || ThreeBandCompressor { sidechain: true, ..ThreeBandCompressor::default() };
    let port = ThreeBandCompressor::SIDECHAIN;
    let quiet = keyed_db(0.05, 1000.0, 1000.0, 0.0, port, keyed());
    let loud = keyed_db(0.05, 1000.0, 1000.0, 1.0, port, keyed());
    let elsewhere = keyed_db(0.05, 1000.0, 40.0, 1.0, port, keyed());
    assert!(loud < quiet - 6.0, "a loud sidechain in its band: {loud} against {quiet}");
    assert!((elsewhere - quiet).abs() < 1.0, "a loud sidechain in another band: {elsewhere} against {quiet}");
    let off = keyed_db(0.05, 1000.0, 1000.0, 1.0, port, ThreeBandCompressor::default());
    assert!((off - keyed_db(0.05, 1000.0, 1000.0, 0.0, port, ThreeBandCompressor::default())).abs() < 0.01);
}

#[test]
fn a_multiband_compressor_holds_a_steady_band_to_the_compressors_curves() {
    // Two exact bands split at 20 kHz, the second neither compressing nor raised: a 200 Hz sine
    // is all but all in the first, 40 dB down in the second, and its amplitude is read whole.
    let mut multiband = Multiband { knee: 0.0, ..exact_multiband() };
    multiband.bands.truncate(2);
    multiband.bands[1].from = 20_000.0;
    multiband.bands[1].ratio = 1.0;
    multiband.bands[1].upward_ratio = 1.0;
    multiband.bands[1].gain = 0.0;
    let band = &mut multiband.bands[0];
    (band.threshold, band.ratio, band.upward_threshold, band.upward_ratio, band.gain) = (-18.0, 4.0, -30.0, 4.0, 0.0);
    let x = 20.0 * 0.5f32.log10();
    let expected = -18.0 + (x + 18.0) / 4.0;
    let heard = sine_through_db(0.5, multiband.clone());
    assert!((heard - expected).abs() < 0.1, "{heard} dB, not {expected}");
    // -40 dB, 10 under the upward threshold, raised by three quarters of it.
    let heard = sine_through_db(0.01, multiband.clone());
    assert!((heard - -32.5).abs() < 0.1, "{heard} dB, not -32.5");
    // Half the downward and half the upward are half of each change.
    let halves = Multiband { downward: 0.5, upward: 0.5, ..multiband.clone() };
    let heard = sine_through_db(0.5, halves.clone());
    assert!((heard - (x + (expected - x) / 2.0)).abs() < 0.1, "{heard} dB");
    let heard = sine_through_db(0.01, halves);
    assert!((heard - (-40.0 + 7.5 / 2.0)).abs() < 0.1, "{heard} dB");
    // The band's gain, the input gain, and the output gain: 6 dB in comes out 1.5 dB louder,
    // and 3 dB of the band's gain and 2 of the output's are added after.
    multiband.input_gain = 6.0;
    multiband.output_gain = 2.0;
    multiband.bands[0].gain = 3.0;
    let expected = -18.0 + (x + 6.0 + 18.0) / 4.0 + 5.0;
    let heard = sine_through_db(0.5, multiband);
    assert!((heard - expected).abs() < 0.1, "{heard} dB, not {expected}");
}

#[test]
fn a_multiband_compressor_follows_a_note_out_of_silence_as_ott_does() {
    // At its rests, a 1 kHz sine at -30 dB out of silence: raised more for its first few
    // milliseconds, while its level is rising, and then less, as OTT is (measured, in
    // engine/src/modules/effects/multiband_compressor.rs).
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(1000.0).shaped(Shape::Sine));
    let gain = patch.add(Gain { amplitude: 10f32.powf(-1.5) });
    let effect = patch.add(Multiband::three());
    let output = patch.output();
    patch.connect(sine.port(0), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(0), effect.port(0)).unwrap();
    patch.connect(effect.port(0), output.port(0)).unwrap();
    let left = render(&patch, CONFIG, &[24_000], &[pressed(0)]).left;
    let peak = |from: usize, to: usize| left[from..to].iter().fold(0.0f32, |p, s| p.max(s.abs()));
    let (onset, settled) = (peak(48, 240), peak(19_200, 24_000));
    let edge = 20.0 * (onset / settled).log10();
    assert!(edge > 1.5 && edge < 6.0, "{edge} dB");
}

#[test]
fn a_multiband_compressors_bands_come_and_go_at_the_end_of_its_ports() {
    use calmsynth_engine::ModuleSpec;
    use calmsynth_engine::settings::SettingChange;
    let three = Multiband::three();
    let five = three.with_setting("bands", &SettingChange::Whole(5)).unwrap();
    let (before, after) = (three.own_inputs(), five.own_inputs());
    assert!(before.iter().zip(&after).all(|(a, b)| a.name == b.name && a.rest == b.rest));
    assert_eq!(after.len(), Multiband::band(5));
    for band in 1..5 {
        assert_eq!(after[Multiband::band(band)].name, format!("band {} from", band + 1));
        assert_eq!(after[Multiband::threshold(band)].name, format!("band {} threshold", band + 1));
    }
    assert_eq!(after[Multiband::threshold(0)].name, "band 1 threshold");
    // Each new band begins two octaves above the last, and they rise.
    let froms: Vec<f32> = (1..5).map(|band| after[Multiband::band(band)].rest).collect();
    assert_eq!(froms, [88.0, 2500.0, 10_000.0, 20_000.0]);
    let two = five.with_setting("bands", &SettingChange::Whole(2)).unwrap();
    assert_eq!(two.own_inputs().len(), Multiband::band(2));
}

use calmsynth_engine::modules::{Erosion, ErosionMode, Texture, TextureMode};

/// A 1 kHz sine through `erosion`, with a sine of `modulator` hertz connected to its modulator
/// input where one is given: both channels.
fn eroded(erosion: Erosion, modulator: Option<f64>) -> [Vec<f32>; 2] {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(1000.0).shaped(Shape::Sine));
    let effect = patch.add(erosion);
    let output = patch.output();
    patch.connect(sine.port(0), effect.port(Erosion::AUDIO)).unwrap();
    if let Some(hertz) = modulator {
        let by = patch.add(Oscillator::hertz(hertz).shaped(Shape::Sine));
        patch.connect(by.port(0), effect.port(Erosion::MODULATOR)).unwrap();
    }
    patch.connect(effect.port(0), output.port(0)).unwrap();
    let played = render(&patch, CONFIG, &[24_000], &[pressed(0)]);
    [played.left, played.right]
}

/// The Bessel function of the first kind J_n(x), by its series.
fn bessel(n: u32, x: f64) -> f64 {
    let factorial = |k: u32| (1..=k).map(f64::from).product::<f64>();
    (0..20u32)
        .map(|m| (-1.0f64).powi(m as i32) / (factorial(m) * factorial(m + n)) * (x / 2.0).powi((2 * m + n) as i32))
        .sum()
}

#[test]
fn erosion_by_a_sine_makes_the_sidebands_bessel_gives() {
    // A delay moved 0.2 ms either way at 300 Hz is phase modulation of a 1 kHz sine by
    // beta = 2 pi 1000 * 0.0002: the carrier at J0, and sidebands 300 Hz apart at J1 and J2.
    let sine = Erosion { mode: ErosionMode::Sine, frequency: 300.0, amount: 0.2, ..Erosion::default() };
    let [plain, _] = eroded(Erosion { mix: 0.0, ..sine }, None);
    let [heard, _] = eroded(sine, None);
    let beta = std::f64::consts::TAU * 1000.0 * 0.0002;
    let whole = level_at(&plain, 1000.0, 9600);
    for (hertz, order) in [(1000.0, 0), (1300.0, 1), (700.0, 1), (1600.0, 2), (400.0, 2)] {
        let expected = 20.0 * bessel(order, beta).abs().log10();
        let level = level_at(&heard, hertz, 9600) - whole;
        assert!((level - expected).abs() < 0.1, "{hertz} Hz is {level} dB, not {expected}");
    }
}

#[test]
fn erosion_at_its_ends_and_in_each_mode() {
    // Mixed to nothing it is the sound, and with no amount the sound a sample late.
    let (heard, saw) = through(Erosion { mix: 0.0, ..Erosion::default() });
    assert_eq!(heard, saw);
    let (heard, saw) = through(Erosion { amount: 0.0, ..Erosion::default() });
    assert_eq!(heard[0], 0.0);
    assert_eq!(heard[1..], saw[..saw.len() - 1]);
    // A sine connected in the input mode is the sine mode.
    let sine = Erosion { mode: ErosionMode::Sine, frequency: 300.0, amount: 0.2, ..Erosion::default() };
    let [own, _] = eroded(sine, None);
    let [connected, _] = eroded(Erosion { mode: ErosionMode::Input, ..sine }, Some(300.0));
    let apart = own.iter().zip(&connected).fold(0.0f32, |most, (a, b)| most.max((a - b).abs()));
    assert!(apart < 0.01, "{apart}");
    // And with nothing connected, the input mode is the sound, twice the amount and a sample late.
    let [alone, _] = eroded(Erosion { mode: ErosionMode::Input, amount: 0.25, ..sine }, None);
    let [plain, _] = eroded(Erosion { mix: 0.0, ..sine }, None);
    assert!(alone[25..].iter().zip(&plain).all(|(a, b)| (a - b).abs() < 1e-4));
    // Rough is not smooth.
    let [rough, _] = eroded(Erosion { rough: true, ..sine }, None);
    assert!(rough.iter().zip(&own).any(|(a, b)| (a - b).abs() > 1e-4));
    assert!(rough.iter().all(|s| s.is_finite() && s.abs() < 1.1));
    // Noise moves both channels alike, wide noise each its own way, and both change the sound.
    let [left, right] = eroded(Erosion::default(), None);
    assert_eq!(left, right);
    assert!(left.iter().zip(&plain).any(|(a, b)| (a - b).abs() > 0.01));
    let [left, right] = eroded(Erosion { mode: ErosionMode::WideNoise, ..Erosion::default() }, None);
    assert!(left.iter().zip(&right).any(|(a, b)| (a - b).abs() > 0.01));
    assert!(left.iter().chain(&right).all(|s| s.is_finite() && s.abs() < 1.1));
}

/// The note's gate at `level` into `texture`, whose texture is a steady 1 from its input, with
/// no cuts and at 0 dB: the texture output, which is then the envelope itself.
fn envelope_of(level: f32, texture: Texture) -> Vec<f32> {
    use calmsynth_engine::modules::Constant;
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let gain = patch.add(Gain { amplitude: level });
    let one = patch.add(Constant { value: 1.0, ..Constant::default() });
    let effect = patch.add(Texture { input: true, low_cut: 0.0, high_cut: 24_000.0, texture_level: 0.0, ..texture });
    let output = patch.output();
    patch.connect(note.port(NoteSignals::GATE), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(0), effect.port(Texture::AUDIO)).unwrap();
    patch.connect(one.port(0), effect.port(Texture::TEXTURE_INPUT)).unwrap();
    patch.connect(effect.port(Texture::TEXTURE), output.port(0)).unwrap();
    render(&patch, CONFIG, &[24_000], &[pressed(0)]).left
}

#[test]
fn a_texture_follows_ducks_marks_attacks_and_gates() {
    let texture = Texture { attack: 0.01, release: 0.1, ..Texture::default() };
    let near = |heard: f32, expected: f32| (heard - expected).abs() < 3e-3;
    // Follow: 63 percent of the way in its attack, then the sound's own level.
    let follow = envelope_of(1.0, texture);
    assert!(near(follow[479], 1.0 - (-1.0f32).exp()), "{}", follow[479]);
    assert!(near(follow[23_999], 1.0), "{}", follow[23_999]);
    // The sensitivity is a gain before the curve, and the curve a power.
    let half = envelope_of(0.5, texture);
    assert!(near(half[23_999], 0.5), "{}", half[23_999]);
    let squared = envelope_of(0.5, Texture { curve: 2.0, ..texture });
    assert!(near(squared[23_999], 0.25), "{}", squared[23_999]);
    let raised = envelope_of(0.5, Texture { sensitivity: 6.0206, curve: 2.0, ..texture });
    assert!(near(raised[23_999], 1.0), "{}", raised[23_999]);
    // Duck: 1 less the follower, and never below nothing.
    let duck = envelope_of(0.5, Texture { mode: TextureMode::Duck, ..texture });
    assert!(duck[0] > 0.99, "{}", duck[0]);
    assert!(near(duck[23_999], 0.5), "{}", duck[23_999]);
    let ducked = envelope_of(2.0, Texture { mode: TextureMode::Duck, ..texture });
    assert!(near(ducked[23_999], 0.0) && ducked.iter().all(|&e| e >= -0.05));
    // Transient: a burst on the attack that has gone in a few releases.
    let burst = envelope_of(1.0, Texture { mode: TextureMode::Transient, attack: 0.001, release: 0.05, ..texture });
    let most = burst.iter().fold(0.0f32, |most, &e| most.max(e));
    assert!(most > 0.8 && most <= 1.0, "{most}");
    assert!(burst[..960].iter().any(|&e| e == most), "the burst is not at the attack");
    assert!(burst[23_999] < 1e-3, "{}", burst[23_999]);
    // Gate: wide open over its threshold of -30 dB, and shut under it.
    let gate = Texture { mode: TextureMode::Gate, ..texture };
    let open = envelope_of(0.1, gate);
    assert!(near(open[23_999], 1.0), "{}", open[23_999]);
    assert!(envelope_of(0.01, gate).iter().all(|&e| e == 0.0));
}

#[test]
fn a_texture_of_noise_is_silent_until_the_sound_comes_and_its_dry_is_the_sound() {
    let rendered = |port: usize| {
        let mut patch = Document::new();
        let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
        let effect = patch.add(Texture::default());
        let output = patch.output();
        patch.connect(saw.port(0), effect.port(Texture::AUDIO)).unwrap();
        patch.connect(effect.port(port), output.port(0)).unwrap();
        let played = render(&patch, CONFIG, &[9600], &[pressed(4800)]);
        [played.left, played.right]
    };
    let [alone, alone_right] = rendered(Texture::TEXTURE);
    let [mixed, _] = rendered(0);
    assert!(alone[..4800].iter().all(|&s| s == 0.0));
    let loudest = alone[4800..].iter().fold(0.0f32, |most, s| most.max(s.abs()));
    assert!(loudest > 0.05 && loudest < 1.0, "{loudest}");
    // Each channel has noise of its own.
    assert!(alone.iter().zip(&alone_right).any(|(a, b)| (a - b).abs() > 0.01));
    // The audio output less the texture is the saw: within 1, and not the texture's noise.
    let dry: Vec<f32> = mixed.iter().zip(&alone).map(|(m, a)| m - a).collect();
    let (_, saw) = through(Texture { texture_level: -200.0, ..Texture::default() });
    assert!(dry[4800..].iter().zip(&saw).all(|(a, b)| (a - b).abs() < 1e-5));
}

/// The 1 kHz sine through `erosion` in its feedback mode.
fn fed_back(erosion: Erosion) -> Vec<f32> {
    eroded(Erosion { mode: ErosionMode::Feedback, ..erosion }, None)[0].clone()
}

#[test]
fn erosion_by_itself_fed_back_and_in_steps() {
    let base = Erosion { frequency: 300.0, amount: 0.2, ..Erosion::default() };
    let [plain, _] = eroded(Erosion { mix: 0.0, ..base }, None);
    // The self mode is the input mode with the sound connected to the modulator too.
    let [own, own_right] = eroded(Erosion { mode: ErosionMode::Own, ..base }, None);
    let [connected, _] = eroded(Erosion { mode: ErosionMode::Input, ..base }, Some(1000.0));
    assert_eq!(own, connected);
    assert_eq!(own, own_right);
    for mode in [ErosionMode::Own, ErosionMode::Feedback, ErosionMode::Steps] {
        let erosion = Erosion { mode, ..base };
        let [left, right] = eroded(erosion, None);
        // It changes the sound, stays within it, and moves both channels of a mono sound alike.
        assert!(left.iter().zip(&plain).any(|(a, b)| (a - b).abs() > 0.01), "{mode:?} does nothing");
        assert!(left.iter().all(|s| s.is_finite() && s.abs() < 1.1), "{mode:?}");
        assert_eq!(left, right, "{mode:?}");
        // And is the same in any blocks.
        let mut patch = Document::new();
        let sine = patch.add(Oscillator::hertz(1000.0).shaped(Shape::Sine));
        let effect = patch.add(erosion);
        let output = patch.output();
        patch.connect(sine.port(0), effect.port(Erosion::AUDIO)).unwrap();
        patch.connect(effect.port(0), output.port(0)).unwrap();
        let blocks = [1, 7, 64, 333, 1024, 22_571];
        assert_eq!(render(&patch, CONFIG, &blocks, &[pressed(0)]).left, left, "{mode:?}");
    }
    // The drive is a gain on a modulator that is sound, and nothing to one that is not.
    let driven = |mode| eroded(Erosion { mode, drive: 12.0, ..base }, None)[0].clone();
    assert_eq!(driven(ErosionMode::Sine), eroded(Erosion { mode: ErosionMode::Sine, ..base }, None)[0]);
    assert_eq!(driven(ErosionMode::Steps), eroded(Erosion { mode: ErosionMode::Steps, ..base }, None)[0]);
    assert!(driven(ErosionMode::Feedback).iter().zip(&fed_back(base)).any(|(a, b)| (a - b).abs() > 0.01));
    // Two sines an octave apart at an eighth each, as after a voice sum, fed back: dull at
    // 2.5 ms, its fortieth harmonic 50 dB or more under its first, and driven 12 dB, or at
    // 10 ms, bright to the top.
    let pair = |erosion: Erosion| {
        let mut patch = Document::new();
        let effect = patch.add(erosion);
        let output = patch.output();
        for hertz in [200.0, 400.0] {
            let sine = patch.add(Oscillator::hertz(hertz).shaped(Shape::Sine));
            let gain = patch.add(Gain { amplitude: 0.125 });
            patch.connect(sine.port(0), gain.port(Gain::AUDIO)).unwrap();
            patch.connect(gain.port(0), effect.port(Erosion::AUDIO)).unwrap();
        }
        patch.connect(effect.port(0), output.port(0)).unwrap();
        render(&patch, CONFIG, &[24_000], &[pressed(0)]).left
    };
    let top = |played: &[f32]| level_at(played, 8000.0, 9600) - level_at(played, 200.0, 9600);
    let fed = Erosion { mode: ErosionMode::Feedback, amount: 2.5, ..base };
    let (tame, driven) = (top(&pair(fed)), top(&pair(Erosion { drive: 12.0, ..fed })));
    let far = top(&pair(Erosion { amount: 10.0, ..fed }));
    assert!(tame < -50.0 && driven > -30.0 && far > -30.0, "{tame} dB, {driven} dB, {far} dB");
    // Feedback with enough amount is no longer the note: far more of it is away from 1 kHz.
    let [fed, _] = eroded(Erosion { mode: ErosionMode::Feedback, amount: 1.0, ..base }, None);
    let away = |played: &[f32]| level_at(played, 1000.0, 9600) - level_at(played, 3000.0, 9600);
    assert!(away(&plain) > 60.0 && away(&fed) < 50.0, "{} dB, {} dB", away(&plain), away(&fed));
}

#[test]
fn a_texture_in_bands_is_where_the_sound_is() {
    // Noise under a 1 kHz sine: in eight bands it is about 1 kHz, and whole it is everywhere.
    let texture_of = |bands: usize| {
        let mut patch = Document::new();
        let sine = patch.add(Oscillator::hertz(1000.0).shaped(Shape::Sine));
        let effect =
            patch.add(Texture { bands, low_cut: 20.0, attack: 0.001, texture_level: 0.0, ..Texture::default() });
        let output = patch.output();
        patch.connect(sine.port(0), effect.port(Texture::AUDIO)).unwrap();
        patch.connect(effect.port(Texture::TEXTURE), output.port(0)).unwrap();
        render(&patch, CONFIG, &[24_000], &[pressed(0)]).left
    };
    // The mean power of forty bins, 10 Hz apart, from `hertz`, in dB.
    let about = |played: &[f32], hertz: f64| {
        let power: f64 =
            (0..40).map(|bin| 10f64.powf(level_at(played, hertz + 10.0 * f64::from(bin), 9600) / 10.0)).sum();
        10.0 * (power / 40.0).log10()
    };
    let split = texture_of(8);
    let tilt = about(&split, 1200.0) - about(&split, 8000.0);
    assert!(tilt > 20.0, "{tilt} dB");
    assert!(split.iter().all(|s| s.is_finite() && s.abs() < 2.0));
    // At the most bands, each a ninth of an octave, it is nearer the sine still, and finite.
    let most = texture_of(Texture::MOST_BANDS);
    let tilt = about(&most, 1000.0) - about(&most, 8000.0);
    assert!(tilt > 30.0, "{tilt} dB");
    assert!(most.iter().all(|s| s.is_finite() && s.abs() < 2.0));
    let whole = texture_of(1);
    let tilt = about(&whole, 1200.0) - about(&whole, 8000.0);
    assert!(tilt.abs() < 6.0, "{tilt} dB");
    // About the sine it is nearly as loud as the whole texture is there, within 6 dB.
    let apart = about(&split, 1200.0) - about(&whole, 1200.0);
    assert!(apart.abs() < 6.0, "{apart} dB");
}
