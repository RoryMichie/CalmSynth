//! The probe: its sound goes through untouched, and it tells what it heard, when its settings
//! say, the same whatever the host's blocks and however the voices are split.

use calmsynth_engine::modules::{Gain, NoteSignals, Oscillator, Probe, ProbeReads, ProbeWhen, Shape};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, Played, Reading, Serial, Voicing};
use calmsynth_render::{render, render_split};
use calmsynth_testing::{Threads, assert_same_bits};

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

/// A probe of `probe`'s settings on the note's `port`, per voice, feeding the output.
fn on_the_note(port: usize, probe: Probe) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let probe = patch.add(probe);
    let output = patch.output();
    patch.connect(note.port(port), probe.port(Probe::AUDIO)).unwrap();
    patch.connect(probe.port(0), output.port(0)).unwrap();
    (patch, probe)
}

/// A probe of `probe`'s settings on a 100 Hz sine, for all voices, feeding the output.
fn on_a_sine(probe: Probe) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(100.0).shaped(Shape::Sine));
    let probe = patch.add(probe);
    let output = patch.output();
    patch.connect(sine.port(0), probe.port(Probe::AUDIO)).unwrap();
    patch.connect(probe.port(0), output.port(0)).unwrap();
    (patch, probe)
}

fn times(readings: &[Reading]) -> Vec<u64> {
    readings.iter().map(|reading| reading.time).collect()
}

#[test]
fn its_sound_goes_through_untouched() {
    let (probed, _) = on_a_sine(Probe::default());
    let mut plain = Document::new();
    let sine = plain.add(Oscillator::hertz(100.0).shaped(Shape::Sine));
    let output = plain.output();
    plain.connect(sine.port(0), output.port(0)).unwrap();
    let played = [pressed(0, 60)];
    let probed = render(&probed, CONFIG, &[4000], &played);
    let plain = render(&plain, CONFIG, &[4000], &played);
    assert_same_bits(&probed.left, &plain.left);
    assert_same_bits(&probed.right, &plain.right);
}

#[test]
fn once_it_tells_at_its_windup_after_the_note() {
    let probe = Probe {
        windup: 0.01,
        ..Probe::default()
    };
    let (patch, module) = on_the_note(NoteSignals::KEY, probe);
    let rendered = render(&patch, CONFIG, &[4000], &[pressed(100, 72)]);
    // 480 samples after the note, and never again.
    assert_eq!(times(&rendered.readings), [580]);
    let reading = rendered.readings[0];
    assert_eq!(reading.module, module);
    assert_eq!(reading.report.voice, Some(0));
    assert_eq!((reading.report.reads, reading.report.values), ("value", 1));
    assert_eq!((reading.report.left[0], reading.report.right[0]), (3.0, 3.0));
}

#[test]
fn every_interval_it_sums_up_the_interval_before() {
    // The gate, 1 while held: its mean over each 100 samples is 1 while the key is held, and
    // a half over the window the key comes up in the middle of.
    let probe = Probe {
        reads: ProbeReads::Mean,
        when: ProbeWhen::Every,
        windup: 200.0 / 48_000.0,
        interval: 100.0 / 48_000.0,
        ..Probe::default()
    };
    let (patch, _) = on_the_note(NoteSignals::GATE, probe);
    let rendered = render(&patch, CONFIG, &[1000], &[pressed(0, 60), released(351, 60)]);
    let told: Vec<(u64, f32)> = rendered
        .readings
        .iter()
        .map(|reading| (reading.time, reading.report.left[0]))
        .collect();
    // The voice ends with its key, at the next chunk after 351, 352; its last telling is 300.
    assert_eq!(told, [(200, 1.0), (300, 1.0)]);
    let (patch, _) = on_the_note(NoteSignals::GATE, probe);
    let rendered = render(&patch, CONFIG, &[1000], &[pressed(0, 60), released(250, 60)]);
    // Held: 200 is the sum of 101 to 200; up to 250 held and 251 to 256 not, with the voice
    // gone at the chunk after the key, 256, no telling at 300.
    assert_eq!(times(&rendered.readings), [200]);
}

#[test]
fn a_mean_counts_the_first_window_as_far_back_as_the_note() {
    // A windup shorter than the interval: the window is from the note.
    let probe = Probe {
        reads: ProbeReads::Range,
        windup: 50.0 / 48_000.0,
        interval: 1.0,
        ..Probe::default()
    };
    let (patch, _) = on_a_sine(probe);
    let rendered = render(&patch, CONFIG, &[200], &[pressed(0, 60)]);
    let reading = rendered.readings[0];
    assert_eq!((reading.time, reading.report.values), (50, 2));
    // A 100 Hz sine from its start rises for 120 samples: 0 at the first, and its fiftieth
    // sample the highest yet.
    let [low, high] = reading.report.left;
    assert_eq!(low, 0.0);
    let expected = (2.0 * std::f64::consts::PI * 100.0 * 50.0 / 48_000.0).sin() as f32;
    assert!((high - expected).abs() < 1e-5, "{high} against {expected}");
}

#[test]
fn peak_and_rms_of_a_sine() {
    for (reads, expected) in [(ProbeReads::Peak, 1.0), (ProbeReads::Rms, 0.5f32.sqrt())] {
        let probe = Probe {
            reads,
            windup: 0.1,
            interval: 0.05,
            ..Probe::default()
        };
        let (patch, _) = on_a_sine(probe);
        let rendered = render(&patch, CONFIG, &[48_000], &[pressed(0, 60)]);
        let told = rendered.readings[0].report.left[0];
        assert!((told - expected).abs() < 1e-3, "{reads:?}: {told} against {expected}");
    }
}

#[test]
fn a_summary_over_what_is_not_finite_is_not_a_number() {
    // The gate through two gains of 1e30: infinite while the key is held.
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let first = patch.add(Gain { amplitude: 1e30 });
    let second = patch.add(Gain { amplitude: 1e30 });
    let output = patch.output();
    patch.connect(note.port(NoteSignals::GATE), first.port(Gain::AUDIO)).unwrap();
    patch.connect(first.port(0), second.port(Gain::AUDIO)).unwrap();
    let mut told = Vec::new();
    for reads in [ProbeReads::Peak, ProbeReads::Value] {
        let mut patch = patch.clone();
        let probe = patch.add(Probe {
            reads,
            windup: 0.001,
            ..Probe::default()
        });
        patch.connect(second.port(0), probe.port(Probe::AUDIO)).unwrap();
        patch.connect(probe.port(0), output.port(0)).unwrap();
        // The gains are found unsound and say so; the probe's reading is the one wanted.
        let rendered = render(&patch, CONFIG, &[100], &[pressed(0, 60)]);
        let reading = rendered
            .readings
            .iter()
            .find(|reading| reading.module == probe && reading.report.reads != calmsynth_engine::UNSOUND)
            .unwrap();
        told.push(reading.report.left[0]);
    }
    assert!(told[0].is_nan(), "a peak over infinities: {}", told[0]);
    assert_eq!(told[1], f32::INFINITY, "the value is what it was");
}

#[test]
fn at_a_trigger_from_its_windup_on() {
    // A square of 1000 Hz rises every 48 samples; the probe hears triggers from 100 on.
    let mut patch = Document::new();
    let square = patch.add(Oscillator::hertz(1000.0).shaped(Shape::Square));
    let note = patch.add(NoteSignals::default());
    let probe = patch.add(Probe {
        when: ProbeWhen::Trigger,
        windup: 100.0 / 48_000.0,
        ..Probe::default()
    });
    let output = patch.output();
    patch.connect(note.port(NoteSignals::KEY), probe.port(Probe::AUDIO)).unwrap();
    patch.connect(square.port(0), probe.port(Probe::TRIGGER)).unwrap();
    patch.connect(probe.port(0), output.port(0)).unwrap();
    let rendered = render(&patch, CONFIG, &[300], &[pressed(0, 69)]);
    let told = times(&rendered.readings);
    assert!(told.len() >= 4, "{told:?}");
    assert!(told[0] >= 100, "{told:?}");
    assert!(told.windows(2).all(|pair| pair[1] - pair[0] == 48), "{told:?}");
}

#[test]
fn per_voice_it_tells_of_the_latest_note_or_of_every_voice() {
    let played = [pressed(0, 60), pressed(0, 64), pressed(0, 67)];
    let probe = Probe {
        windup: 0.001,
        ..Probe::default()
    };
    let (patch, _) = on_the_note(NoteSignals::KEY, probe);
    let latest = render(&patch, CONFIG, &[200], &played).readings;
    assert_eq!(latest.len(), 1);
    assert_eq!((latest[0].report.voice, latest[0].report.left[0]), (Some(2), -2.0));
    let (patch, _) = on_the_note(
        NoteSignals::KEY,
        Probe {
            every_voice: true,
            ..probe
        },
    );
    let every = render(&patch, CONFIG, &[200], &played).readings;
    let told: Vec<(Option<usize>, f32)> = every
        .iter()
        .map(|reading| (reading.report.voice, reading.report.left[0]))
        .collect();
    assert_eq!(told, [(Some(0), -9.0), (Some(1), -5.0), (Some(2), -2.0)]);
}

#[test]
fn a_global_probe_has_no_voice_and_says_nothing_while_no_voice_sounds() {
    let probe = Probe {
        when: ProbeWhen::Every,
        windup: 0.0,
        interval: 100.0 / 48_000.0,
        ..Probe::default()
    };
    let (mut patch, module) = on_a_sine(probe);
    patch.set_voicing(module, Voicing::Global).unwrap();
    // A key held from 1000 to 1500: the voice sounds from 1000 to the chunk after 1500.
    let rendered = render(&patch, CONFIG, &[3000], &[pressed(1000, 60), released(1500, 60)]);
    assert!(rendered.readings.iter().all(|reading| reading.report.voice.is_none()));
    // Its clock starts again at the key: 1000, 1100, and so on while the voice sounds.
    assert_eq!(times(&rendered.readings), [1000, 1100, 1200, 1300, 1400, 1500]);
}

#[test]
fn it_tells_the_same_whatever_the_blocks_and_however_the_voices_are_split() {
    let probe = Probe {
        reads: ProbeReads::Rms,
        when: ProbeWhen::Every,
        windup: 0.002,
        interval: 0.003,
        every_voice: true,
        ..Probe::default()
    };
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let probe = patch.add(probe);
    let output = patch.output();
    patch.connect(saw.port(0), probe.port(Probe::AUDIO)).unwrap();
    patch.connect(probe.port(0), output.port(0)).unwrap();
    let played = [
        pressed(0, 60),
        pressed(333, 64),
        pressed(700, 67),
        released(2000, 64),
        pressed(2500, 71),
    ];
    let whole = render(&patch, CONFIG, &[6000], &played);
    assert!(whole.readings.len() > 10);
    let ordered = |readings: &[Reading]| {
        let mut sorted = readings.to_vec();
        sorted.sort_by_key(|reading| (reading.time, reading.report.voice));
        sorted
    };
    let whole = ordered(&whole.readings);
    let blocks = [1, 31, 64, 7, 513, 128, 1, 1, 1000, 4253];
    assert_eq!(ordered(&render(&patch, CONFIG, &blocks, &played).readings), whole);
    for tasks in [2, 3, 8] {
        let split = render_split(&patch, CONFIG, &[6000], &played, tasks, &Threads);
        assert_eq!(ordered(&split.readings), whole, "{tasks} tasks");
        let serial = render_split(&patch, CONFIG, &blocks, &played, tasks, &Serial);
        assert_eq!(ordered(&serial.readings), whole, "{tasks} tasks, in turn");
    }
}
