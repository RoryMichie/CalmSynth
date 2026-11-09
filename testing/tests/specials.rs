//! Rory's Specials: the sample interleaver's turns, its follower, and its smoothing, polyBLEP and fade;
//! the filter wheel's weights and its silent wraps; the whipcrack's sound at the time, its sweep, and its hold.

use calmsynth_engine::modules::{
    Constant, Delay, FilterWheel, InterleaverSmoothing, Math, MathOperator, Noise, NoiseColour, NoteSignals,
    SampleInterleaver, WheelKind, Whipcrack,
};
use calmsynth_engine::{Document, EngineConfig, Event, Played, Voicing};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

/// A sample interleaver taking steady a and b, its output the patch's.
fn interleaved(a: f32, b: f32, spec: SampleInterleaver) -> Vec<f32> {
    let mut patch = Document::new();
    let a = patch.add(Constant { value: a, ..Constant::default() });
    let b = patch.add(Constant { value: b, ..Constant::default() });
    let interleaver = patch.add(spec);
    let output = patch.output();
    patch.connect(a.port(0), interleaver.port(SampleInterleaver::A)).unwrap();
    patch.connect(b.port(0), interleaver.port(SampleInterleaver::B)).unwrap();
    patch.connect(interleaver.port(0), output.port(0)).unwrap();
    render(&patch, CONFIG, &[960], &[]).left
}

#[test]
fn the_sample_interleaver_turns_after_its_hold() {
    let out = interleaved(0.25, 1.0, SampleInterleaver { hold: 3.0, ..SampleInterleaver::default() });
    assert_eq!(&out[..8], [0.25, 0.25, 0.25, 1.0, 1.0, 1.0, 0.25, 0.25]);
}

#[test]
fn the_sample_interleavers_follower_takes_b_to_as_level() {
    // A silent a takes b to nothing at a follow of 1, to half at a follow of a half.
    let all = interleaved(0.0, 1.0, SampleInterleaver { follow: 1.0, ..SampleInterleaver::default() });
    assert!(all.iter().all(|&s| s == 0.0), "{all:?}");
    let half = interleaved(0.0, 1.0, SampleInterleaver { follow: 0.5, ..SampleInterleaver::default() });
    assert_eq!(&half[..4], [0.0, 0.5, 0.0, 0.5]);
    // A steady a at full, followed past its attack of 24 samples, leaves b nearly as it is.
    let full = interleaved(1.0, 0.5, SampleInterleaver { follow: 1.0, ..SampleInterleaver::default() });
    assert!((full[959] - 0.5).abs() < 1e-3, "{}", full[959]);
}

#[test]
fn the_sample_interleavers_smoothing_is_polyblep_a_sample_late() {
    let out = interleaved(
        0.0,
        1.0,
        SampleInterleaver { hold: 4.0, smoothing: InterleaverSmoothing::PolyBlep, ..SampleInterleaver::default() },
    );
    // Turns between samples 3 and 4 and 7 and 8, heard a sample late: an eighth of each step
    // before it and after.
    assert_eq!(&out[..11], [0.0, 0.0, 0.0, 0.0, 0.125, 0.875, 1.0, 1.0, 0.875, 0.125, 0.0]);
}

#[test]
fn the_sample_interleavers_fade_is_a_raised_cosine_begun_at_the_turn() {
    let fade = |share: f32| SampleInterleaver {
        hold: 4.0,
        fade: share,
        smoothing: InterleaverSmoothing::Fade,
        ..SampleInterleaver::default()
    };
    // Half of a hold of 4 is 2 samples: a quarter of the way, a raised cosine's half, then b.
    let out = interleaved(0.0, 1.0, fade(0.5));
    assert_eq!(&out[..4], [0.0; 4]);
    assert!((out[4] - 0.5).abs() < 1e-6, "{out:?}");
    assert_eq!(&out[5..8], [1.0; 3]);
    assert!((out[8] - 0.5).abs() < 1e-6, "{out:?}");
    assert_eq!(&out[9..12], [0.0; 3]);
    // At 0 it is off's hard turn.
    let hard = SampleInterleaver { hold: 4.0, ..SampleInterleaver::default() };
    assert_eq!(interleaved(0.25, 1.0, fade(0.0)), interleaved(0.25, 1.0, hard));
    // At 1 the swing is a sine at rate / 8, between 0 and 1: (1 - cos(pi n / 4)) / 2 from the
    // first turn.
    let out = interleaved(0.0, 1.0, fade(1.0));
    for n in 0..16 {
        let sine = (1.0 - (std::f32::consts::PI * n as f32 / 4.0).cos()) / 2.0;
        assert!((out[3 + n] - sine).abs() < 1e-5, "{n}: {} against {sine}", out[3 + n]);
    }
    // The same sound on both sides passes unchanged.
    assert!(interleaved(0.7, 0.7, fade(0.6)).iter().all(|&s| (s - 0.7).abs() < 1e-6));
}

/// Noise through a filter wheel, the left channel of a second of the A at 440 Hz.
fn wheeled(wheel: FilterWheel) -> Vec<f32> {
    wheeled_both(wheel)[0].clone()
}

/// Noise, the same in both channels, through a filter wheel: each channel of a second of the A.
fn wheeled_both(wheel: FilterWheel) -> [Vec<f32>; 2] {
    let mut patch = Document::new();
    let noise = patch.add(Noise { colour: NoiseColour::White, stereo: false });
    let filters = patch.add(wheel);
    let output = patch.output();
    patch.connect(noise.port(0), filters.port(FilterWheel::AUDIO)).unwrap();
    patch.connect(filters.port(0), output.port(0)).unwrap();
    let played = [Event { at: 0, played: Played::Pressed { key: 69, velocity: 1.0 } }];
    let out = render(&patch, CONFIG, &[48_000], &played);
    assert!(out.left.iter().any(|&s| s != 0.0), "silent");
    [out.left, out.right]
}

#[test]
fn the_filter_wheels_weights_sum_to_one_so_a_wheel_of_notches_at_nothing_passes_the_sound() {
    // Notches at 0 Hz are nothing but the sound: any wheel of them, turning, gives it back, the
    // weights summing to 1 at every place.
    let still = wheeled(FilterWheel { kind: WheelKind::Notch, frequency: 0.0, rate: 0.0, ..FilterWheel::default() });
    for filters in 2..=FilterWheel::MOST_FILTERS {
        let wheel =
            FilterWheel { kind: WheelKind::Notch, frequency: 0.0, filters, rate: 3.0, ..FilterWheel::default() };
        let turning = wheeled(wheel);
        let most = still.iter().zip(&turning).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(most < 1e-5, "{filters} filters: {most}");
    }
}

#[test]
fn the_filter_wheel_wraps_without_a_click() {
    // A wheel of resonant low passes turning fast: no sample steps further from the one before
    // than the sound through the same wheel held still does, each of its 2 filters wrapping 12
    // times a second.
    let wheel =
        FilterWheel { kind: WheelKind::LowPass, frequency: 300.0, span: 2.0, resonance: 0.8, ..FilterWheel::default() };
    let steps = |out: &[f32]| out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    let still = steps(&wheeled(FilterWheel { rate: 0.0, ..wheel }));
    let turning = steps(&wheeled(FilterWheel { rate: 24.0, ..wheel }));
    assert!(turning < 1.5 * still, "turning {turning} against still {still}");
}

#[test]
fn every_kind_of_filter_wheel_turns_finite_and_heard() {
    use WheelKind::*;
    for kind in [LowPass, BandPass, HighPass, Notch, Peak, Comb, NegativeComb, Vowel] {
        for filters in [2, FilterWheel::MOST_FILTERS] {
            let span = if kind == Vowel { 8.0 } else { 4.0 };
            let out =
                wheeled(FilterWheel { kind, filters, span, rate: -3.0, resonance: 1.0, ..FilterWheel::default() });
            let rms = (out.iter().map(|&x| x * x).sum::<f32>() / out.len() as f32).sqrt();
            assert!(out.iter().all(|s| s.is_finite()) && rms > 0.01 && rms < 10.0, "{kind:?} {filters}: {rms}");
        }
    }
}

#[test]
fn the_filter_wheels_rate_spread_turns_each_channel_at_its_own_rate() {
    // A spread of 2 about nothing: the left falls at 1 Hz, the right rises at 1 Hz.
    let spread = wheeled_both(FilterWheel { rate: 0.0, rate_spread: 2.0, ..FilterWheel::default() });
    let falling = wheeled_both(FilterWheel { rate: -1.0, ..FilterWheel::default() });
    let rising = wheeled_both(FilterWheel { rate: 1.0, ..FilterWheel::default() });
    assert_eq!(spread[0], falling[0]);
    assert_eq!(spread[1], rising[1]);
}

#[test]
fn the_filter_wheels_stereo_offset_is_the_right_channels_position() {
    let offset = wheeled_both(FilterWheel { stereo_offset: 0.3, ..FilterWheel::default() });
    let moved = wheeled_both(FilterWheel { position: 0.3, ..FilterWheel::default() });
    let plain = wheeled_both(FilterWheel::default());
    assert_eq!(offset[0], plain[0]);
    assert_eq!(offset[1], moved[1]);
}

#[test]
fn tempo_sync_moves_the_filter_wheels_rates_and_not_its_frequency() {
    use calmsynth_engine::{ModuleSpec, Pace};
    let inputs = FilterWheel::default().inputs();
    let pace = |name: &str| inputs.iter().find(|input| input.name == name).unwrap().pace();
    assert_eq!(pace("frequency"), Pace::Free);
    assert_eq!(pace("rate"), Pace::Rate);
    assert_eq!(pace("rate spread"), Pace::Rate);
}

/// An impulse, 1 at sample 100, through a whipcrack with its levels set, its output the patch's.
fn cracked(spec: Whipcrack, sweep: f32, dry: f32, frames: usize) -> Vec<f32> {
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let later = patch.add(Delay { time: 0.0, longest: 0.01 });
    let difference = patch.add(Math { operator: MathOperator::Difference });
    patch.set_voicing(note, Voicing::Global).unwrap();
    patch.connect(note.port(NoteSignals::GATE), difference.port(0)).unwrap();
    patch.connect(note.port(NoteSignals::GATE), later.port(Delay::AUDIO)).unwrap();
    patch.connect(later.port(0), difference.port(1)).unwrap();
    let crack = patch.add(spec);
    let output = patch.output();
    patch.connect(difference.port(0), crack.port(Whipcrack::AUDIO)).unwrap();
    patch.connect(crack.port(0), output.port(0)).unwrap();
    patch.set_rest(crack.port(Whipcrack::SWEEP), sweep).unwrap();
    patch.set_rest(crack.port(Whipcrack::DRY), dry).unwrap();
    let pressed = Event { at: 100, played: Played::Pressed { key: 60, velocity: 1.0 } };
    render(&patch, CONFIG, &[frames], &[pressed]).left
}

#[test]
fn the_whipcracks_sound_lands_at_the_time_and_nothing_is_late_or_early() {
    // 0.1 s: 4800 samples after the impulse, and nothing else.
    let heard = cracked(Whipcrack::with(0.1, 40.0, 12_000.0, 2.0), -1000.0, 0.0, 9600);
    for (n, &s) in heard.iter().enumerate() {
        let expected = if n == 4900 { 1.0 } else { 0.0 };
        assert!((s - expected).abs() < 1e-6, "{s} at {n}");
    }
}

#[test]
fn the_whipcracks_sweep_keeps_the_energy_and_comes_after_the_sound_goes_in_and_by_the_time() {
    let heard = cracked(Whipcrack::with(0.1, 40.0, 12_000.0, 2.0), 0.0, -1000.0, 9600);
    assert!(heard[..100].iter().all(|&s| s == 0.0));
    let energy = |s: &[f32]| s.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>();
    let all = energy(&heard);
    assert!((all - 1.0).abs() < 0.03, "{all}");
    // A lead of 0.025 s and the curve of 2 still within the fade after the time: nearly all of it
    // between the impulse and the time and the lead after it.
    assert!(energy(&heard[100..100 + 4800 + 1200]) / all > 0.999);
}

#[test]
fn a_source_giving_on_after_its_key_lets_the_whipcracks_voice_go() {
    // Noise with no envelope, which gives on as long as it is asked: once its key is up the
    // whipcrack listens for one response's length more, rings out, and lets the voice go.
    let mut patch = Document::new();
    let noise = patch.add(Noise { colour: NoiseColour::White, stereo: false });
    let crack = patch.add(Whipcrack::with(0.05, 40.0, 12_000.0, 2.0));
    let output = patch.output();
    patch.connect(noise.port(0), crack.port(Whipcrack::AUDIO)).unwrap();
    patch.connect(crack.port(0), output.port(0)).unwrap();
    let played = [
        Event { at: 0, played: Played::Pressed { key: 60, velocity: 1.0 } },
        Event { at: 2400, played: Played::Released { key: 60 } },
    ];
    let heard = render(&patch, CONFIG, &[48_000], &played).left;
    assert!(heard[2400..4800].iter().any(|&s| s != 0.0));
    assert!(heard[24_000..].iter().all(|&s| s == 0.0), "the voice is let go");
}
