//! The probe: its sound goes through untouched, and it tells what it heard, when its settings
//! say, the same whatever the host's blocks and however the voices are split.

use calmsynth_engine::modules::{Gain, NoteSignals, Oscillator, Probe, ProbeReads, ProbeWhen, Shape};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, Played, Reading, Serial, Voicing};
use calmsynth_render::{render, render_split};
use calmsynth_testing::{Threads, assert_same_bits};

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

fn released(at: usize, key: u8) -> Event {
    Event { at, played: Played::Released { key } }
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
    let probe = Probe { windup: 0.01, ..Probe::default() };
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
    let told: Vec<(u64, f32)> =
        rendered.readings.iter().map(|reading| (reading.time, reading.report.left[0])).collect();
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
    let probe = Probe { reads: ProbeReads::Range, windup: 50.0 / 48_000.0, interval: 1.0, ..Probe::default() };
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
        let probe = Probe { reads, windup: 0.1, interval: 0.05, ..Probe::default() };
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
        let probe = patch.add(Probe { reads, windup: 0.001, ..Probe::default() });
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
    let probe = patch.add(Probe { when: ProbeWhen::Trigger, windup: 100.0 / 48_000.0, ..Probe::default() });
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
    let probe = Probe { windup: 0.001, ..Probe::default() };
    let (patch, _) = on_the_note(NoteSignals::KEY, probe);
    let latest = render(&patch, CONFIG, &[200], &played).readings;
    assert_eq!(latest.len(), 1);
    assert_eq!((latest[0].report.voice, latest[0].report.left[0]), (Some(2), -2.0));
    let (patch, _) = on_the_note(NoteSignals::KEY, Probe { every_voice: true, ..probe });
    let every = render(&patch, CONFIG, &[200], &played).readings;
    let told: Vec<(Option<usize>, f32)> =
        every.iter().map(|reading| (reading.report.voice, reading.report.left[0])).collect();
    assert_eq!(told, [(Some(0), -9.0), (Some(1), -5.0), (Some(2), -2.0)]);
}

#[test]
fn a_global_probe_has_no_voice_and_says_nothing_while_no_voice_sounds() {
    let probe = Probe { when: ProbeWhen::Every, windup: 0.0, interval: 100.0 / 48_000.0, ..Probe::default() };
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
    let played = [pressed(0, 60), pressed(333, 64), pressed(700, 67), released(2000, 64), pressed(2500, 71)];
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

/// A beat at 120 a minute, in samples, and a sixteenth.
const BEAT: usize = 24_000;
const STEP: usize = BEAT / 4;

/// Readings in the order of their times, then their voices.
fn ordered(readings: &[Reading]) -> Vec<Reading> {
    let mut sorted = readings.to_vec();
    sorted.sort_by_key(|reading| (reading.time, reading.report.voice));
    sorted
}

/// The same readings whatever the blocks and however the channels are split.
fn told_everywhere(patch: &Document, played: &[Event], length: usize) -> Vec<Reading> {
    let whole = ordered(&render(patch, CONFIG, &[length], played).readings);
    let blocks = [1, 31, 64, 7, 513, 128, 1, 1, 1000, length - 1777];
    assert_eq!(ordered(&render(patch, CONFIG, &blocks, played).readings), whole);
    for tasks in [2, 3] {
        assert_eq!(ordered(&render_split(patch, CONFIG, &[length], played, tasks, &Threads).readings), whole);
        assert_eq!(ordered(&render_split(patch, CONFIG, &blocks, played, tasks, &Serial).readings), whole);
    }
    whole
}

/// A step sequencer of steps with no gap between them, its pitch probed and its gate into the
/// probe's trigger.
fn on_a_sequencer(probe: Probe) -> (Document, ModuleId) {
    use calmsynth_engine::modules::StepSequencer;
    let mut patch = Document::new();
    let sequencer = patch.add(StepSequencer::default());
    patch.set_rest(sequencer.port(StepSequencer::GATE_LENGTH), 1.0).unwrap();
    let probe = patch.add(probe);
    let output = patch.output();
    patch.connect(sequencer.port(StepSequencer::PITCH), probe.port(Probe::AUDIO)).unwrap();
    patch.connect(sequencer.port(StepSequencer::GATE), probe.port(Probe::TRIGGER)).unwrap();
    patch.connect(probe.port(0), output.port(0)).unwrap();
    (patch, probe)
}

#[test]
fn a_source_s_gate_into_the_trigger_is_heard_note_by_note_with_no_gap_between() {
    // At trigger: a reading at each step's first sample, of that step's pitch, its note the
    // source's latest; the key that starts the sequencer is pressed once.
    let probe = Probe { reads: ProbeReads::Value, when: ProbeWhen::Trigger, windup: 0.0, ..Probe::default() };
    let (patch, _) = on_a_sequencer(probe);
    let readings = told_everywhere(&patch, &[pressed(0, 60)], 5 * STEP - 10);
    assert_eq!(times(&readings), [0, STEP as u64, 2 * STEP as u64, 3 * STEP as u64, 4 * STEP as u64]);
    let values: Vec<f32> = readings.iter().map(|reading| reading.report.left[0]).collect();
    assert_eq!(values, [-9.0, -6.0, -2.0, 3.0, -9.0]);
    // Once, the windup counts from each new number, as from a note.
    let probe = Probe { reads: ProbeReads::Value, when: ProbeWhen::Once, windup: 0.01, ..Probe::default() };
    let (patch, _) = on_a_sequencer(probe);
    let readings = told_everywhere(&patch, &[pressed(0, 60)], 3 * STEP);
    let windup = 480;
    assert_eq!(times(&readings), [windup, STEP as u64 + windup, 2 * STEP as u64 + windup]);
}

#[test]
fn among_a_source_s_channels_the_latest_note_is_the_one_begun_last_by_its_own_gate() {
    use calmsynth_engine::modules::{PolySequencer, SequencedNote};
    // A long note on the first channel from beat 0, and a short one on the second from beat 1:
    // the second is the latest from its first sample, after its end too, until the first
    // channel begins again.
    let sequencer = PolySequencer {
        notes: vec![SequencedNote::new(0.0, 2.0, 0), SequencedNote::new(1.0, 0.5, 7)].into(),
        loop_length: 4.0,
        ..PolySequencer::default()
    };
    let mut patch = Document::new();
    let module = patch.add(sequencer);
    let probe = patch.add(Probe {
        reads: ProbeReads::Value,
        when: ProbeWhen::Every,
        windup: 0.0,
        interval: 0.125,
        every_voice: false,
    });
    let output = patch.output();
    patch.connect(module.port(PolySequencer::PITCH), probe.port(Probe::AUDIO)).unwrap();
    patch.connect(probe.port(0), output.port(0)).unwrap();
    let readings = told_everywhere(&patch, &[pressed(0, 60)], 4 * BEAT - 100);
    let told: Vec<(u64, Option<usize>, f32)> =
        readings.iter().map(|reading| (reading.time, reading.report.voice, reading.report.left[0])).collect();
    let quarter = BEAT as u64 / 4;
    for &(time, voice, value) in &told {
        if time < BEAT as u64 {
            assert_eq!((voice, value), (Some(0), -9.0), "at {time}");
        } else {
            assert_eq!((voice, value), (Some(1), -2.0), "at {time}");
        }
    }
    // Every quarter beat, one reading: the latest channel's alone.
    assert_eq!(times(&readings), (0..16).map(|k| k * quarter).collect::<Vec<_>>());
}
