//! The filter table: the default low pass at, under, and over its cutoff; a flat table in linear
//! phase is the sound exactly its latency late, dry and wet together; auto gain.

use calmsynth_dsp::wavetable::Wavetable;
use calmsynth_engine::modules::{FilterTable, FilterTablePhase, Oscillator, Shape};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, ModuleSpec, Played};
use calmsynth_render::render;
use std::sync::Arc;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

fn pressed(at: usize) -> Event {
    Event { at, played: Played::Pressed { key: 60, velocity: 1.0 } }
}

/// `source` into `filter`, into the output.
fn patched(source: impl ModuleSpec + 'static, filter: FilterTable) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let source = patch.add(source);
    let module = patch.add(filter);
    let output = patch.output();
    patch.connect(source.port(0), module.port(FilterTable::AUDIO)).unwrap();
    patch.connect(module.port(0), output.port(0)).unwrap();
    (patch, module)
}

/// A new filter table changed by `set`; its responses are its own, made with its table.
fn with(set: impl FnOnce(&mut FilterTable)) -> FilterTable {
    let mut filter = FilterTable::default();
    set(&mut filter);
    filter
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

/// A sine at `hertz` through `filter`, its level in dB against the sine alone, measured once
/// it has settled.
fn gain_at(hertz: f64, filter: FilterTable) -> f32 {
    let sine = || Oscillator::hertz(hertz).shaped(Shape::Sine);
    let mut plain = Document::new();
    let alone = plain.add(sine());
    let output = plain.output();
    plain.connect(alone.port(0), output.port(0)).unwrap();
    let (patch, _) = patched(sine(), filter);
    let heard = |patch: &Document| rms(&render(patch, CONFIG, &[24_000], &[pressed(0)]).left[12_000..]);
    20.0 * (heard(&patch) / heard(&plain)).log10()
}

#[test]
fn the_default_low_pass_passes_under_its_cutoff_and_falls_above() {
    // Two 2-pole low passes at Q 0.71: -6 dB at the cutoff, 24 dB an octave above.
    let filter = || with(|f| f.cutoff = 1000.0);
    let under = gain_at(250.0, filter());
    let at = gain_at(1000.0, filter());
    let over = gain_at(4000.0, filter());
    assert!(under.abs() < 0.5, "{under}");
    assert!((at + 6.0).abs() < 0.7, "{at}");
    assert!((over + 48.2).abs() < 2.0, "{over}");
    // Key tracking at 1 for middle C, 261.6 Hz: the cutoff 261.6 / 440 of itself, 595 Hz, so
    // 1000 Hz is r = 1.68 above it, 1 / (1 + r^4), -19.5 dB.
    let tracked = gain_at(1000.0, with(|f| (f.cutoff, f.tracking) = (1000.0, 1.0)));
    assert!((tracked + 19.5).abs() < 1.0, "{tracked}");
}

#[test]
fn a_flat_table_in_linear_phase_is_the_sound_its_latency_late() {
    let flat = Arc::new(Wavetable::from_harmonics(1, |_, _| 1.0));
    for mix in [1.0, 0.5] {
        let mut filter = FilterTable::new(Arc::clone(&flat), "flat".into());
        (filter.phase, filter.mix) = (FilterTablePhase::Linear, mix);
        let late = filter.latency(&CONFIG);
        assert_eq!(late, 32 + 1024);
        let saw = || Oscillator::ratio(1.0).shaped(Shape::Saw);
        let (patch, _) = patched(saw(), filter);
        let mut plain = Document::new();
        let alone = plain.add(saw());
        let output = plain.output();
        plain.connect(alone.port(0), output.port(0)).unwrap();
        let heard = render(&patch, CONFIG, &[8000], &[pressed(0)]).left;
        let sound = render(&plain, CONFIG, &[8000], &[pressed(0)]).left;
        for n in late..8000 {
            assert!(
                (heard[n] - sound[n - late]).abs() < 2e-3,
                "mix {mix} at {n}: {} for {}",
                heard[n],
                sound[n - late]
            );
        }
    }
}

#[test]
fn every_phase_mode_says_its_latency() {
    for (phase, late) in [
        (FilterTablePhase::Minimum, 32),
        (FilterTablePhase::Linear, 1056),
        (FilterTablePhase::Original, 1056),
        (FilterTablePhase::Raw, 32),
    ] {
        assert_eq!(with(|f| f.phase = phase).latency(&CONFIG), late, "{phase:?}");
    }
}

#[test]
fn auto_gain_brings_a_darkened_saw_back_up() {
    let level = |auto_gain| {
        let filter = with(|f| (f.cutoff, f.auto_gain) = (300.0, auto_gain));
        let (patch, _) = patched(Oscillator::ratio(1.0).shaped(Shape::Saw), filter);
        rms(&render(&patch, CONFIG, &[24_000], &[pressed(0)]).left[12_000..])
    };
    let mut plain = Document::new();
    let saw = plain.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = plain.output();
    plain.connect(saw.port(0), output.port(0)).unwrap();
    let dry = rms(&render(&plain, CONFIG, &[24_000], &[pressed(0)]).left[12_000..]);
    let off = 20.0 * (level(false) / dry).log10();
    let on = 20.0 * (level(true) / dry).log10();
    assert!(off < -3.0, "{off}");
    // Matched by weighted loudness, so the plain level is near but not exact.
    assert!(on.abs() < 3.0, "{on}");
}

#[test]
fn a_scan_moves_through_the_frames_by_itself_and_holds_at_the_last() {
    // A flat frame, then one 40 dB down everywhere, scanned in a second: a sine heard through
    // it is at full level at the start, halfway down in dB halfway through, and 40 dB down from
    // a second on; with no scan it stays.
    let table = Arc::new(Wavetable::from_harmonics(2, |frame, _| if frame == 0 { 1.0 } else { 0.01 }));
    let level = |scan: f32, from: usize| {
        let filter = with(|f| {
            *f = FilterTable::new(Arc::clone(&table), "two".into());
            f.cutoff = 1000.0;
            f.scan = scan;
        });
        let (patch, _) = patched(Oscillator::hertz(500.0).shaped(Shape::Sine), filter);
        let heard = render(&patch, CONFIG, &[96_000], &[pressed(0)]);
        20.0 * rms(&heard.left[from..from + 1200]).log10()
    };
    let start = level(1.0, 480);
    let middle = level(1.0, 23_400);
    let late = level(1.0, 72_000);
    let still = level(0.0, 72_000);
    assert!((start - still).abs() < 1.5, "at the start {start} dB, unscanned {still} dB");
    assert!((middle - still + 20.0).abs() < 1.5, "halfway {middle} dB, unscanned {still} dB");
    assert!((late - still + 40.0).abs() < 1.5, "after the scan {late} dB, unscanned {still} dB");
}
