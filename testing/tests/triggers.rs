//! A source begun again by its trigger input, in place of by notes: a sample waiting for an
//! envelope's end and holding its voice to its own; an oscillator restarted at the very sample its
//! trigger opens; nothing but the trigger restarting it; and every kind that can be so begun the
//! same in any blocks and as the reference has it.

use std::sync::Arc;

use calmsynth_engine::modules::{
    Envelope, EnvelopeCurves, EnvelopeMode, FmKit, Mseg, Oscillator, Retrigger, SampleAndHold,
    Sampler, Shape, WavetableOscillator,
};
use calmsynth_engine::samples::{SampleAudio, SampleReference};
use calmsynth_engine::settings::SettingChange;
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, Played};
use calmsynth_render::render;
use calmsynth_testing::test_table;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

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

/// A sampler of 4800 frames of a 1 kHz sine at its root key, begun by every note or by every
/// trigger, added to `patch`.
fn sampler(patch: &mut Document, by_trigger: bool) -> ModuleId {
    let sine: Vec<f32> = (0..4800)
        .map(|n| libm::sin(2.0 * core::f64::consts::PI * 1000.0 * n as f64 / 48_000.0) as f32)
        .collect();
    let audio = Arc::new(SampleAudio::new(vec![sine], 48_000.0, Some(69), None));
    let reference = SampleReference {
        name: "sine.wav".into(),
        ..SampleReference::default()
    };
    let module = patch.add(Sampler::playing(audio, reference));
    let chosen = if by_trigger { 2 } else { 0 };
    let changed = patch.module(module).unwrap().with_setting("retrigger", &SettingChange::Choice(chosen)).unwrap();
    patch.replace(module, changed).unwrap();
    module
}

#[test]
fn a_sample_begun_by_an_envelope_s_end_waits_for_it_and_holds_its_voice_to_its_own_end() {
    // A release of 0.05 s timed, from sample 2400, ends at 4799; the sample begins there, plays
    // its 4800 frames as a note begun then plays them, and the voice sounds until they end.
    let mut patch = Document::new();
    let envelope = patch.add(Envelope {
        attack: 0.0,
        decay: 0.0,
        sustain: 1.0,
        release: 0.05,
        hold: 0.0,
        retrigger: Retrigger::EveryNote,
        mode: EnvelopeMode::Gated,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::default(),
    });
    let module = sampler(&mut patch, true);
    let output = patch.output();
    patch.connect(envelope.port(Envelope::END), module.port(Sampler::TRIGGER)).unwrap();
    patch.connect(module.port(Sampler::AUDIO), output.port(0)).unwrap();
    let heard = render(&patch, CONFIG, &[12_000], &[pressed(0, 69), released(2400, 69)]).left;
    assert!(heard[..4799].iter().all(|&s| s == 0.0));

    let mut alone = Document::new();
    let played = sampler(&mut alone, false);
    let output = alone.output();
    alone.connect(played.port(Sampler::AUDIO), output.port(0)).unwrap();
    let held = render(&alone, CONFIG, &[12_000], &[pressed(4799, 69)]).left;
    calmsynth_testing::assert_same_bits(&heard[4799..9500], &held[4799..9500]);
    assert!(heard[4799..9500].iter().any(|&s| s.abs() > 0.5));
    assert!(heard[9700..].iter().all(|&s| s == 0.0));
}

#[test]
fn an_oscillator_begins_again_at_the_very_sample_its_trigger_opens() {
    // A saw restarted by a square at 37 Hz: at each sample the square rises past a half, the saw
    // gives what it gave at the note's first sample, and at the next its second.
    let square = || Oscillator::hertz(37.0).shaped(Shape::Square);
    let mut patch = Document::new();
    let saw = patch.add(Oscillator {
        retrigger: Retrigger::Trigger,
        ..Oscillator::ratio(1.0).shaped(Shape::Saw)
    });
    let trigger = patch.add(square());
    let output = patch.output();
    patch.connect(trigger.port(0), saw.port(Oscillator::TRIGGER)).unwrap();
    patch.connect(saw.port(0), output.port(0)).unwrap();
    let heard = render(&patch, CONFIG, &[9600], &[pressed(0, 57)]).left;

    let mut alone = Document::new();
    let trigger = alone.add(square());
    let output = alone.output();
    alone.connect(trigger.port(0), output.port(0)).unwrap();
    let opening = render(&alone, CONFIG, &[9600], &[]).left;
    let opens: Vec<usize> = (1..9600).filter(|&n| opening[n - 1] < 0.5 && opening[n] >= 0.5).collect();
    assert!(opens.len() >= 6, "{opens:?}");
    for &n in &opens {
        assert_eq!(heard[n].to_bits(), heard[0].to_bits(), "at {n}");
        assert_eq!(heard[n + 1].to_bits(), heard[1].to_bits(), "after {n}");
    }
}

#[test]
fn with_nothing_at_its_trigger_no_note_restarts_it() {
    // Begun by its trigger, with none connected, an oscillator runs on through every note as a
    // free-running one does.
    let played = |retrigger| {
        let mut patch = Document::new();
        let saw = patch.add(Oscillator { retrigger, ..Oscillator::ratio(1.0).shaped(Shape::Saw) });
        let output = patch.output();
        patch.connect(saw.port(0), output.port(0)).unwrap();
        let notes = [pressed(0, 57), released(1000, 57), pressed(1500, 57), released(3000, 57), pressed(3001, 60)];
        render(&patch, CONFIG, &[4800], &notes).both()
    };
    calmsynth_testing::assert_same_bits(&played(Retrigger::Trigger), &played(Retrigger::Never));
}

#[test]
fn every_kind_begun_by_its_trigger_is_the_same_in_any_blocks_and_as_the_reference_has_it() {
    let mut patch = Document::new();
    let trigger = patch.add(Oscillator::hertz(53.0).shaped(Shape::Square));
    let output = patch.output();
    let wavetable = patch.add(WavetableOscillator {
        retrigger: Retrigger::Trigger,
        random_phase: 0.5,
        ..WavetableOscillator::ratio(test_table(), 1.0).copies(3)
    });
    let saw = patch.add(Oscillator { retrigger: Retrigger::Trigger, ..Oscillator::ratio(1.5).shaped(Shape::Saw) });
    let mseg = patch.add(Mseg { retrigger: Retrigger::Trigger, ..Mseg::triangle() });
    let hold = patch.add(SampleAndHold { retrigger: Retrigger::Trigger, ..SampleAndHold::hertz(300.0) });
    let kit = patch.add(FmKit { retrigger: Retrigger::Trigger, ..FmKit::stack(2) });
    let sample = sampler(&mut patch, true);
    for (module, port) in [
        (wavetable, WavetableOscillator::TRIGGER),
        (saw, Oscillator::TRIGGER),
        (mseg, Mseg::TRIGGER),
        (hold, SampleAndHold::TRIGGER),
        (kit, FmKit::TRIGGER),
        (sample, Sampler::TRIGGER),
    ] {
        patch.connect(trigger.port(0), module.port(port)).unwrap();
        patch.connect(module.port(0), output.port(0)).unwrap();
    }
    let notes = [pressed(0, 57), pressed(700, 64), released(2000, 57), pressed(2500, 60)];
    let whole = render(&patch, CONFIG, &[4800], &notes).both();
    let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 700, 4003], &notes).both();
    calmsynth_testing::assert_same_bits(&whole, &cut);
    let reference = calmsynth_testing::reference::render_one_sample_at_a_time(&patch, CONFIG, 4800, &notes).concat();
    calmsynth_testing::assert_same_bits(&whole, &reference);
}
