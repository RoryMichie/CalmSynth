//! Rory's Specials: the sample interleaver's turns, its follower, and its smoothing, polyBLEP and fade;
//! the filter wheel's weights and its silent wraps; the whipcrack's sound at the time, its sweep, and its hold;
//! the filter clasp open and closed, and its downsampler's folds on the harmonics; the Ultracomb's level,
//! its width, and its combs by cycles of the note; the spectral waves' lateness, its pan wave's power, its
//! water's level, window and inputs, and
//! its flanger's notches by harmonics.

use calmsynth_engine::modules::{
    ClaspSlope, ClaspWiring, CombMotion, CombPattern, CombSigns, Constant, Delay, FilterClasp, FilterWheel, Harmonics,
    InterleaverSmoothing, Math, MathOperator, Noise, NoiseColour, NoteSignals, Oversampler, Render, SampleInterleaver,
    SpectralWaves, Ultracomb, WavesComb, WavesMode, WheelKind, Whipcrack,
};
use calmsynth_engine::settings::SettingChange;
use calmsynth_engine::{Document, EngineConfig, Event, ModuleSpec, Played, Voicing};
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

/// A saw of every harmonic below 20 kHz on `key`, through a filter clasp where one is given, its
/// oversampler's choice where that is: the left channel of a second and a half.
fn clasped(clasp: Option<FilterClasp>, key: u8, oversampling: Option<usize>) -> Vec<f32> {
    let mut patch = Document::new();
    let source = patch.add(Harmonics::default());
    let renderer = patch.add(Render::default());
    let output = patch.output();
    patch.connect(source.port(0), renderer.port(Render::PARTIALS)).unwrap();
    match clasp {
        Some(clasp) => {
            let clasp = patch.add(clasp);
            patch.connect(renderer.port(0), clasp.port(FilterClasp::AUDIO)).unwrap();
            patch.connect(clasp.port(0), output.port(0)).unwrap();
            if let Some(chosen) = oversampling {
                let over = patch.add(Oversampler::default());
                let spec = patch.spec(over).unwrap();
                patch
                    .replace(over, spec.with_setting("oversampling", &SettingChange::Choice(chosen)).unwrap())
                    .unwrap();
                patch.govern(over, clasp).unwrap();
            }
        }
        None => {
            patch.connect(renderer.port(0), output.port(0)).unwrap();
        }
    }
    let played = [Event { at: 0, played: Played::Pressed { key, velocity: 1.0 } }];
    render(&patch, CONFIG, &[72_000], &played).left
}

/// The level of each of the first `count` harmonics of `pitch`, a whole number of hertz, over the
/// last second of a sound, which is whole cycles of each.
fn harmonics_of(sound: &[f32], pitch: f64, count: usize) -> Vec<f64> {
    let last = &sound[sound.len() - 48_000..];
    (1..=count)
        .map(|h| {
            let w = std::f64::consts::TAU * h as f64 * pitch / 48_000.0;
            let (mut c, mut s) = (0.0, 0.0);
            for (n, &y) in last.iter().enumerate() {
                c += f64::from(y) * (w * n as f64).cos();
                s += f64::from(y) * (w * n as f64).sin();
            }
            2.0 * c.hypot(s) / last.len() as f64
        })
        .collect()
}

/// How much of the power of the last second of a sound is off the harmonics of `pitch`, in dB
/// against the whole.
fn off_harmonics(sound: &[f32], pitch: f64) -> f64 {
    let last = &sound[sound.len() - 48_000..];
    let mean = last.iter().map(|&y| f64::from(y)).sum::<f64>() / last.len() as f64;
    let whole = last.iter().map(|&y| (f64::from(y) - mean).powi(2)).sum::<f64>() / last.len() as f64;
    let on: f64 = harmonics_of(sound, pitch, (23_999.0 / pitch) as usize).iter().map(|level| level * level / 2.0).sum();
    10.0 * ((whole - on).max(1e-12) / whole).log10()
}

#[test]
fn the_filter_clasp_takes_out_the_band_between_its_ends_and_closes_on_its_midpoint() {
    // The A at 440 Hz: its harmonics are at 440, 880, and on to 19,800.
    let dry = harmonics_of(&clasped(None, 69, None), 440.0, 45);
    let db = |heard: &[f64], harmonic: usize| 20.0 * (heard[harmonic - 1] / dry[harmonic - 1]).log10();
    let through = |clasp: FilterClasp| harmonics_of(&clasped(Some(clasp), 69, None), 440.0, 45);
    // Open, a low pass at 100 Hz beside a high pass at 3000: the first harmonics are well down
    // and the top is as it was.
    let open = through(FilterClasp::default());
    assert!(db(&open, 1) < -20.0 && db(&open, 2) < -15.0, "{} {}", db(&open, 1), db(&open, 2));
    assert!(db(&open, 30).abs() < 0.5, "{}", db(&open, 30));
    // Clasped at 880 Hz, a section each: a notch there, the second harmonic gone and the rest
    // by the notch's skirts.
    let notch = through(FilterClasp { midpoint: 880.0, morph: 1.0, ..FilterClasp::default() });
    assert!(db(&notch, 2) < -50.0, "{}", db(&notch, 2));
    assert!(db(&notch, 1) > -6.0 && db(&notch, 30).abs() < 0.5, "{} {}", db(&notch, 1), db(&notch, 30));
    // One-poles, and two sections each at a Q of 0.7071: the sound, every harmonic at its level.
    for slope in [ClaspSlope::Six, ClaspSlope::TwentyFour] {
        let whole = through(FilterClasp { midpoint: 880.0, morph: 1.0, slope, ..FilterClasp::default() });
        for harmonic in [1, 2, 3, 10, 30] {
            assert!(db(&whole, harmonic).abs() < 0.05, "{slope:?} {harmonic}: {}", db(&whole, harmonic));
        }
    }
    // In a row and clasped it is a band pass ringing at the midpoint: Q^2 there, 9 at a Q of 3.
    let ringing = through(FilterClasp {
        midpoint: 880.0,
        morph: 1.0,
        q: 3.0,
        wiring: ClaspWiring::InARow,
        ..FilterClasp::default()
    });
    assert!((db(&ringing, 2) - 20.0 * 9f64.log10()).abs() < 0.1, "{}", db(&ringing, 2));
    assert!(db(&ringing, 1) < 0.0 && db(&ringing, 20) < -40.0, "{} {}", db(&ringing, 1), db(&ringing, 20));
    // Halfway, each cutoff is halfway in ratios: ends at 220 and 3520 about 880 are at 440 and
    // 1760, as a clasp open at those is.
    let halfway =
        FilterClasp { low_pass: 220.0, high_pass: 3520.0, midpoint: 880.0, morph: 0.5, ..FilterClasp::default() };
    let there = FilterClasp { low_pass: 440.0, high_pass: 1760.0, midpoint: 880.0, ..FilterClasp::default() };
    let (halfway, there) = (through(halfway), through(there));
    for harmonic in [1, 2, 4, 10] {
        assert!((db(&halfway, harmonic) - db(&there, harmonic)).abs() < 0.01, "{harmonic}");
    }
}

#[test]
fn the_filter_clasps_downsampler_lands_what_folds_on_the_notes_harmonics_at_a_whole_multiple() {
    let held = |start: f32, end: f32, morph: f32| FilterClasp {
        downsampler: true,
        start,
        end,
        morph,
        ..FilterClasp::default()
    };
    let off = |clasp: FilterClasp, oversampling| off_harmonics(&clasped(Some(clasp), 69, oversampling), 440.0);
    // Eight samples a cycle of the A at 440 Hz, the band from 100 to 3000 Hz taken out before:
    // what was above 1760 Hz has folded, and the sound is harmonics of 440 still.
    // What is off them is 28 dB under the whole, the cubic's error on the top of the saw.
    let whole = off(held(8.0, 8.0, 0.0), None);
    assert!(whole < -22.0, "{whole} dB");
    // Between two whole multiples it is not: 4 dB under.
    let between = off(held(8.5, 8.5, 0.0), None);
    assert!(between > -10.0, "{between} dB");
    // Whole multiples on, 8.4 is 8.
    let rounded = FilterClasp { whole: true, ..held(8.4, 8.4, 0.0) };
    assert_eq!(clasped(Some(rounded), 69, None), clasped(Some(held(8.0, 8.0, 0.0)), 69, None));
    // The multiple goes from its start to its end by the morph, in ratios, as the cutoffs do:
    // halfway from 2 to 32 is 8, and the filters there are those of ends halfway.
    let halfway = FilterClasp { low_pass: 220.0, high_pass: 3520.0, midpoint: 880.0, ..held(2.0, 32.0, 0.5) };
    let there = FilterClasp { low_pass: 440.0, high_pass: 1760.0, midpoint: 880.0, ..held(8.0, 8.0, 0.0) };
    let (halfway, there) = (clasped(Some(halfway), 69, None), clasped(Some(there), 69, None));
    let apart = halfway.iter().zip(&there).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(apart < 1e-3, "{apart}");
    // Its key tracking off, the multiples are of its frequency: at 440 Hz, the A's own.
    let fixed = FilterClasp { follows: false, frequency: 440.0, ..held(8.0, 8.0, 0.0) };
    assert_eq!(clasped(Some(fixed), 69, None), clasped(Some(held(8.0, 8.0, 0.0)), 69, None));
    // The A an octave up is then held at 4 times its own pitch, whole still.
    let octave = off_harmonics(&clasped(Some(fixed), 81, None), 880.0);
    assert!(octave < -22.0, "{octave} dB");
    // Run at four times the rate by an oversampler, the cubic reads the top of the sound well:
    // 55 dB under, where it was 28.
    let over = off(held(8.0, 8.0, 0.0), Some(1));
    assert!(over < -45.0, "{over} dB oversampled, {whole} dB not");
}

#[test]
fn the_filter_clasp_is_late_only_by_its_downsampler() {
    assert_eq!(FilterClasp::default().latency(&CONFIG), 0);
    assert_eq!(FilterClasp { downsampler: true, ..FilterClasp::default() }.latency(&CONFIG), 2);
    // Its downsampler's inputs are used only with it on, its frequency only with its key tracking
    // off, and its Q not by the one-poles.
    let used = |clasp: FilterClasp, name: &str| clasp.inputs().iter().find(|input| input.name == name).unwrap().used;
    assert!(!used(FilterClasp::default(), "downsampler start"));
    let on = FilterClasp { downsampler: true, ..FilterClasp::default() };
    assert!(used(on, "downsampler start") && used(on, "downsampler offset") && !used(on, "downsampler frequency"));
    assert!(used(FilterClasp { follows: false, ..on }, "downsampler frequency"));
    assert!(used(on, "Q") && !used(FilterClasp { slope: ClaspSlope::Six, ..on }, "Q"));
}

/// A saw of every harmonic through a module, a key held for a second and a half: both channels,
/// and how late the rendering says it is.
fn sawn(spec: impl ModuleSpec + 'static, key: u8) -> ([Vec<f32>; 2], usize) {
    let mut patch = Document::new();
    let source = patch.add(Harmonics::default());
    let renderer = patch.add(Render::default());
    let module = patch.add(spec);
    let output = patch.output();
    patch.connect(source.port(0), renderer.port(Render::PARTIALS)).unwrap();
    patch.connect(renderer.port(0), module.port(0)).unwrap();
    patch.connect(module.port(0), output.port(0)).unwrap();
    let played = [Event { at: 0, played: Played::Pressed { key, velocity: 1.0 } }];
    let made = render(&patch, CONFIG, &[72_000], &played);
    ([made.left, made.right], made.latency)
}

/// The power of the last second of a sound, in dB.
fn power_of(sound: &[f32]) -> f64 {
    let last = &sound[sound.len() - 48_000..];
    10.0 * (last.iter().map(|&y| f64::from(y).powi(2)).sum::<f64>() / last.len() as f64).log10()
}

#[test]
fn the_ultracomb_is_as_loud_as_the_sound_it_combs_and_its_width_parts_the_channels() {
    // C1, 32.7 Hz: every harmonic above the split at 90 Hz is combed at 32 delays within 30 ms.
    let dry = power_of(&clasped(None, 24, None));
    for (pattern, signs) in [
        (CombPattern::Scattered, CombSigns::Alternating),
        (CombPattern::Scattered, CombSigns::Same),
        (CombPattern::Geometric, CombSigns::Alternating),
    ] {
        for taps in [32.0, 8.0, 2.5] {
            let ([left, right], late) = sawn(Ultracomb { pattern, signs, taps, ..Ultracomb::default() }, 24);
            assert_eq!(late, 0);
            for side in [&left, &right] {
                let change = power_of(side) - dry;
                assert!(change.abs() < 2.0, "{pattern:?}, {signs:?}, {taps} taps: {change} dB");
            }
            assert_ne!(left, right, "{pattern:?}, {signs:?}, {taps} taps");
        }
    }
    let ([left, right], _) = sawn(Ultracomb { width: 0.0, ..Ultracomb::default() }, 24);
    assert_eq!(left, right);
    // Mixed to nothing with no split, the sound itself.
    let ([left, _], _) = sawn(Ultracomb { mix: 0.0, from: 0.0, ..Ultracomb::default() }, 24);
    assert_eq!(left, clasped(None, 24, None));
}

#[test]
fn the_ultracombs_even_combs_by_cycles_of_the_note_pick_a_harmonic_whatever_the_key() {
    // Eight combs of one sign from an eighth of a cycle of the note to a whole one, still: an
    // eighth of a cycle apart, so a comb whose teeth are on the note's 8th harmonic and its
    // multiples, each sqrt(8) of the sound, 9 dB, and next to nothing of the harmonics between.
    let picks = Ultracomb {
        pattern: CombPattern::Even,
        motion: CombMotion::Still,
        signs: CombSigns::Same,
        tracking: true,
        taps: 8.0,
        shortest_cycles: 0.125,
        longest_cycles: 1.0,
        from: 0.0,
        ..Ultracomb::default()
    };
    for key in [45, 57] {
        let pitch = 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0);
        let dry = harmonics_of(&clasped(None, key, None), pitch, 16);
        let ([left, _], _) = sawn(picks, key);
        let combed = harmonics_of(&left, pitch, 16);
        let change = |h: usize| 20.0 * (combed[h - 1] / dry[h - 1]).log10();
        assert!(
            (change(8) - 9.03).abs() < 0.5 && (change(16) - 9.03).abs() < 1.0,
            "key {key}: {} {}",
            change(8),
            change(16)
        );
        for h in [1, 2, 3, 4, 5, 6, 7, 9, 10, 11, 12] {
            assert!(change(h) < -18.0, "key {key}, harmonic {h}: {}", change(h));
        }
    }
    // Its times are in cycles only with key tracking, the harmonic pattern has no shortest, and
    // a still one neither depth nor rate.
    let used = |comb: Ultracomb, name: &str| comb.inputs().iter().find(|input| input.name == name).unwrap().used;
    let plain = Ultracomb::default();
    assert!(used(plain, "shortest") && used(plain, "longest") && !used(plain, "longest cycles"));
    assert!(used(picks, "shortest cycles") && used(picks, "longest cycles") && !used(picks, "longest"));
    assert!(!used(picks, "depth") && !used(picks, "rate") && used(plain, "depth") && used(plain, "rate"));
    let harmonic = Ultracomb { pattern: CombPattern::Harmonic, ..plain };
    assert!(!used(harmonic, "shortest") && used(harmonic, "longest"));
    assert!(!used(Ultracomb { tracking: true, ..harmonic }, "shortest cycles"));
}

#[test]
fn the_spectral_waves_are_late_by_their_window_and_a_hop_and_the_pan_wave_keeps_the_sounds_power() {
    assert_eq!(SpectralWaves::default().latency(&CONFIG), 2048 + 256 - 1);
    assert_eq!(SpectralWaves { bits: 9, ..SpectralWaves::default() }.latency(&CONFIG), 512 + 64 - 1);
    assert_eq!(SpectralWaves { overlap: 4, ..SpectralWaves::default() }.latency(&CONFIG), 2048 + 512 - 1);
    // C2: the pan wave takes from one channel what it gives the other.
    let dry = power_of(&clasped(None, 36, None));
    let ([left, right], late) = sawn(SpectralWaves::default(), 36);
    assert_eq!(late, 2303);
    let both = 10.0 * ((10f64.powf(power_of(&left) / 10.0) + 10f64.powf(power_of(&right) / 10.0)) / 2.0).log10();
    assert!((both - dry).abs() < 0.3, "{} dB", both - dry);
    assert_ne!(left, right);
    // Every mode's sound is finite and heard, and nothing louder than the sound by more than
    // its copies can add to.
    for mode in [WavesMode::Shimmer, WavesMode::Phaser, WavesMode::Flanger, WavesMode::Chorus] {
        let ([left, right], _) = sawn(SpectralWaves { mode, ..SpectralWaves::default() }, 36);
        for side in [&left, &right] {
            assert!(side.iter().all(|y| y.is_finite()), "{mode:?}");
            let change = power_of(side) - dry;
            assert!(change > -8.0 && change < 4.0, "{mode:?}: {change} dB");
        }
    }
    // A mode's inputs are used in that mode alone; the flanger's delay is in milliseconds, or
    // with key tracking in cycles; and the chorus alone has voices.
    let used = |waves: SpectralWaves, name: &str| waves.inputs().iter().find(|input| input.name == name).unwrap().used;
    let pan = SpectralWaves::default();
    assert!(used(pan, "pan wave rate") && !used(pan, "phaser rate") && used(pan, "offset") && used(pan, "from"));
    let flanger = SpectralWaves { mode: WavesMode::Flanger, ..pan };
    assert!(used(flanger, "flanger delay") && !used(flanger, "flanger cycles") && !used(flanger, "pan wave rate"));
    let tracked = SpectralWaves { tracking: true, ..flanger };
    assert!(!used(tracked, "flanger delay") && used(tracked, "flanger cycles"));
    assert_eq!(pan.unused_settings(), ["voices"]);
    assert_eq!(SpectralWaves { mode: WavesMode::Chorus, ..pan }.unused_settings(), ["key tracking"]);
}

#[test]
fn the_water_keeps_a_saw_as_loud_as_it_came_in_and_its_inputs_follow_the_mode() {
    // C1 through the water as it is made, at a window of 8192: sixteen paths within 12 ms, each
    // octave's power kept, so the whole is as loud as the saw.
    let water = SpectralWaves { mode: WavesMode::Water, bits: 13, ..SpectralWaves::default() };
    assert_eq!(water.latency(&CONFIG), 8192 + 1024 - 1);
    let dry = power_of(&sawn(SpectralWaves { mix: 0.0, ..water }, 24).0[0]);
    let ([left, right], _) = sawn(water, 24);
    for side in [&left, &right] {
        let change = power_of(side) - dry;
        assert!(change.abs() < 1.0, "{change} dB");
    }
    assert!(left.iter().zip(&right).any(|(l, r)| (l - r).abs() > 0.01));
    // Chosen at a window under 4096 it is given one of 8192, and at a longer one keeps it.
    let bits_of = |waves: SpectralWaves| {
        let chosen = waves.with_setting("mode", &SettingChange::Choice(5)).unwrap();
        chosen.latency(&CONFIG) * 8 / 9 + 1
    };
    assert_eq!(bits_of(SpectralWaves::default()), 8192);
    assert_eq!(bits_of(SpectralWaves { bits: 12, ..SpectralWaves::default() }), 4096);
    assert_eq!(bits_of(SpectralWaves { bits: 14, ..SpectralWaves::default() }), 16_384);
    // Every mode's inputs follow the mode, each called by what it is, and none is in a
    // category; what every mode has follows nothing.
    for input in water.own_inputs() {
        assert_eq!(input.category, "", "{}", input.name);
        let own = ["pan wave ", "shimmer ", "phaser ", "flanger ", "chorus ", "water "]
            .iter()
            .find_map(|mode| input.name.strip_prefix(mode));
        match own {
            Some(label) => assert_eq!((input.follows, input.label), ("mode", label), "{}", input.name),
            None => assert_eq!((input.follows, input.label), ("", ""), "{}", input.name),
        }
    }
    let used = |waves: SpectralWaves, name: &str| waves.inputs().iter().find(|input| input.name == name).unwrap().used;
    assert!(used(water, "water spread") && !used(water, "water cycles") && used(water, "water keep power"));
    assert!(!used(water, "pan wave rate") && !used(SpectralWaves::default(), "water rate"));
    let tracked = SpectralWaves { tracking: true, ..water };
    assert!(!used(tracked, "water spread") && used(tracked, "water cycles"));
    assert_eq!(water.unused_settings(), ["voices"]);
}

#[test]
fn the_spectral_flanger_by_cycles_of_the_note_takes_out_every_other_harmonic() {
    // Half a cycle of the note, still, at full depth: the copy is half a cycle late, so the odd
    // harmonics, turned half round, are taken out, and the even ones are as they were: the
    // sound an octave up, whatever the key.
    let halved = SpectralWaves {
        mode: WavesMode::Flanger,
        tracking: true,
        from: 0.0,
        flanger: WavesComb { rate: 0.0, cycles: 0.5, feedback: 0.0, stereo: 0.0, ..SpectralWaves::default().flanger },
        ..SpectralWaves::default()
    };
    for key in [45, 57] {
        let pitch = 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0);
        let dry = harmonics_of(&clasped(None, key, None), pitch, 8);
        let ([left, _], _) = sawn(halved, key);
        let waved = harmonics_of(&left, pitch, 8);
        let change = |h: usize| 20.0 * (waved[h - 1] / dry[h - 1]).log10();
        // The lowest least, 29 dB at 110 Hz, where a bin of 23 Hz is a fifth of the way to
        // the next harmonic.
        for h in [1, 3, 5, 7] {
            assert!(change(h) < -25.0, "key {key}, harmonic {h}: {}", change(h));
        }
        for h in [2, 4, 6, 8] {
            assert!(change(h).abs() < 0.5, "key {key}, harmonic {h}: {}", change(h));
        }
    }
}
