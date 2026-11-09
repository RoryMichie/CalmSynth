//! Oversampled flows (docs/engine/flows.md, section 9): a flow of linear modules at 2x passes
//! sound as the same modules at the host's rate, within what the halfbands do to it; a hard
//! clipper inside one aliases far less than outside; zones, zones within zones, voices per voice
//! and for all, modulations into and out of a zone, a cycle within a zone and one across its edge
//! all play the same bits in any blocks, among shards, and as the reference; a module within one
//! is built at its rate; the setting is saved and loaded, a patch without it loading as the flow
//! around it; and nothing is allocated while a zone plays.

use calmsynth_editing::flows::make_flow;
use calmsynth_engine::gestures;
use calmsynth_engine::modules::{
    Distortion, DistortionShape, Filter, Gain, Oscillator, Oversampling, Shape, SummedVoices,
};
use calmsynth_engine::settings::{SettingChange, SettingValue};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, Played, Serial, Side, Voicing};
use calmsynth_render::{render, render_split};
use calmsynth_testing::reference::render_one_sample_at_a_time;
use calmsynth_testing::{Threads, assert_same_bits};

const RATE: f64 = 48_000.0;
const CONFIG: EngineConfig = EngineConfig::at(RATE);

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

fn released(at: usize, key: u8) -> Event {
    Event { at, played: Played::Released { key } }
}

/// Sets a flow's oversampling, by its option: "as the flow around it", "off", "2x", "4x", "8x".
fn oversample(document: &mut Document, flow: ModuleId, option: &str) {
    let spec = document.spec(flow).unwrap();
    let options = spec
        .settings()
        .into_iter()
        .find_map(|setting| match (setting.name, setting.value) {
            ("oversampling", SettingValue::Choice { options, .. }) => Some(options),
            _ => None,
        })
        .expect("a flow has an oversampling");
    let chosen = options.iter().position(|&each| each == option).expect("an option");
    let changed = spec.with_setting("oversampling", &SettingChange::Choice(chosen)).unwrap();
    document.replace(flow, changed).unwrap();
}

/// The modules made a flow, oversampled by `option`.
fn zone(document: &mut Document, modules: &[ModuleId], option: &str) -> ModuleId {
    let flow = make_flow(document, modules).unwrap();
    oversample(document, flow, option);
    flow
}

/// The level in dB of `frequency` in `samples`, over their second half.
fn level(samples: &[f32], frequency: f64) -> f64 {
    let half = &samples[samples.len() / 2..];
    let (mut re, mut im) = (0.0, 0.0);
    for (k, &s) in half.iter().enumerate() {
        // A Hann window, so that what is near does not leak in.
        let window = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / half.len() as f64).cos();
        let w = std::f64::consts::TAU * frequency * k as f64 / RATE;
        re += f64::from(s) * window * w.cos();
        im += f64::from(s) * window * w.sin();
    }
    20.0 * (4.0 * (re * re + im * im).sqrt() / half.len() as f64).log10()
}

/// A sine at `frequency`, for all voices, through `chain` (made of the document) into the output.
fn sine_through(
    frequency: f64,
    chain: impl Fn(&mut Document) -> (ModuleId, ModuleId, Vec<ModuleId>),
    zoned: Option<&str>,
) -> Vec<f32> {
    let mut document = Document::new();
    let sine = document.add(Oscillator::hertz(frequency));
    let (first, last, within) = chain(&mut document);
    let output = document.output();
    document.connect(sine.port(0), first.port(0)).unwrap();
    document.connect(last.port(0), output.port(0)).unwrap();
    if let Some(option) = zoned {
        zone(&mut document, &within, option);
    }
    render(&document, CONFIG, &[24_000], &[]).left
}

#[test]
fn a_zone_of_linear_modules_passes_sound_as_the_modules_at_the_host_rate() {
    // A gain and a low pass at 5 kHz, which a sine below it passes nearly whole.
    let chain = |document: &mut Document| {
        let gain = document.add(Gain { amplitude: 0.5 });
        let filter = document.add(Filter::low_pass(5000.0));
        document.connect(gain.port(0), filter.port(Filter::AUDIO)).unwrap();
        (gain, filter, vec![gain, filter])
    };
    for frequency in [220.0, 1000.0, 3000.0] {
        let alone = sine_through(frequency, chain, None);
        for option in ["2x", "4x", "8x"] {
            let zoned = sine_through(frequency, chain, Some(option));
            assert_ne!(zoned, alone, "the zone is not passed by");
            let (a, z) = (level(&alone, frequency), level(&zoned, frequency));
            // Below the cutoff; beyond it the filter's response at the higher rate differs, as
            // the bilinear transform warps it less there. The halfbands are within 0.01 dB below
            // 20 kHz.
            assert!((a - z).abs() < 0.05, "{option} at {frequency} Hz: {a} dB alone, {z} dB zoned");
        }
    }
    // And through nothing but a gain, at every rate, to within the halfbands: the same level, a
    // few samples late.
    let gain = |document: &mut Document| {
        let gain = document.add(Gain { amplitude: 0.5 });
        (gain, gain, vec![gain])
    };
    for frequency in [100.0, 5000.0, 18_000.0] {
        let alone = sine_through(frequency, gain, None);
        let zoned = sine_through(frequency, gain, Some("2x"));
        let (a, z) = (level(&alone, frequency), level(&zoned, frequency));
        assert!((a - z).abs() < 0.02, "{frequency} Hz: {a} dB alone, {z} dB zoned");
        // Late by a few samples, no more: the best match within 16 samples is close.
        let best = (0..16)
            .map(|late| {
                let n = alone.len() - 16;
                (0..n).map(|k| (zoned[k + late] - alone[k]).abs()).fold(0.0f32, f32::max)
            })
            .fold(f32::INFINITY, f32::min);
        if frequency < 1000.0 {
            assert!(best < 0.01, "{frequency} Hz: {best} at best");
        }
    }
}

#[test]
fn a_hard_clip_within_a_zone_aliases_far_less_than_outside() {
    // A sine at 7 kHz clipped hard: its harmonics above 24 kHz fold back. The 5th, 35 kHz,
    // folds to 13 kHz, and the 7th, 49 kHz, to 1 kHz, where no harmonic belongs.
    let clip = |document: &mut Document| {
        let clipper = document.add(Distortion {
            shape: DistortionShape::Hard,
            drive: 18.0,
            bias: 0.0,
            mix: 1.0,
            oversampling: Oversampling::One,
            amount: 0.0,
        });
        (clipper, clipper, vec![clipper])
    };
    let alone = sine_through(7000.0, clip, None);
    let zoned = sine_through(7000.0, clip, Some("4x"));
    for folded in [1000.0, 13_000.0] {
        let (a, z) = (level(&alone, folded), level(&zoned, folded));
        assert!(z < a - 12.0, "{folded} Hz folded: {a} dB alone, {z} dB zoned");
    }
    // The note is where it was. (Its third, at 21 kHz, is 3 dB louder within the zone: outside,
    // the clipper's antiderivative averages over half a sample, sin(pi f / fs) / (pi f / fs), 3
    // dB down at 21 kHz of 48.)
    let (a, z) = (level(&alone, 7000.0), level(&zoned, 7000.0));
    assert!((a - z).abs() < 0.5, "7 kHz: {a} dB alone, {z} dB zoned");
}

/// A patch with a zone, a zone within it, voices per voice and for all, modulations into and
/// out of the zone, a cycle within the zone, and one across its edge.
fn busy() -> Document {
    let mut document = Document::new();
    let saw = document.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let sum = document.add(SummedVoices { amplitude: 0.3 });
    let output = document.output();
    // Within the zone: a filter per voice, a clipper, and a loop of two gains, the second
    // feeding the first a sample late; and in a zone within it, at 4x, another clipper.
    let filter = document.add(Filter::low_pass(3000.0));
    let clipper = document.add(Distortion {
        shape: DistortionShape::Soft,
        drive: 12.0,
        bias: 0.0,
        mix: 1.0,
        oversampling: Oversampling::One,
        amount: 0.0,
    });
    let inner = document.add(Distortion {
        shape: DistortionShape::Hard,
        drive: 6.0,
        bias: 0.0,
        mix: 1.0,
        oversampling: Oversampling::Two,
        amount: 0.0,
    });
    let first = document.add(Gain { amplitude: 1.0 });
    let second = document.add(Gain { amplitude: 0.4 });
    // For all voices, within the zone: a slow sine modulating a gain outside it.
    let lfo = document.add(Oscillator::hertz(3.0));
    // Outside: a gain the zone's loop goes through and back, and an LFO on the filter's cutoff.
    let outside = document.add(Gain { amplitude: 0.3 });
    let wobble = document.add(Oscillator::hertz(5.0));
    let level = document.add(Gain { amplitude: 1.0 });
    document.connect(saw.port(0), filter.port(Filter::AUDIO)).unwrap();
    document.connect(filter.port(0), clipper.port(Distortion::AUDIO)).unwrap();
    document.connect(clipper.port(0), inner.port(Distortion::AUDIO)).unwrap();
    document.connect(inner.port(0), first.port(Gain::AUDIO)).unwrap();
    document.connect(first.port(0), second.port(Gain::AUDIO)).unwrap();
    let back = document.connect(second.port(0), first.port(Gain::AUDIO)).unwrap();
    assert!(back.delayed, "the loop within the zone is a sample late");
    document.connect(first.port(0), outside.port(Gain::AUDIO)).unwrap();
    let across = document.connect(outside.port(0), first.port(Gain::AUDIO)).unwrap();
    assert!(across.delayed, "the loop across the zone's edge is a sample late");
    document.connect(second.port(0), level.port(Gain::AUDIO)).unwrap();
    document.connect(level.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    document.connect(sum.port(0), output.port(0)).unwrap();
    gestures::connect(&mut document, wobble.port(0), filter.port(Filter::CUTOFF)).unwrap();
    gestures::connect(&mut document, lfo.port(0), level.port(Gain::AMPLITUDE)).unwrap();
    // Within the zone, phase by phase: a stereo sine to the clipper's drive, which has one
    // channel, by a modulation of its own; and the clipper to the right of the second gain alone.
    let shake = document.add(Oscillator::hertz(7.0));
    gestures::connect(&mut document, shake.port(0), clipper.port(Distortion::DRIVE)).unwrap();
    document.connect_side(clipper.port(0), second.port(Gain::AUDIO), Side::Right).unwrap();
    let shaking = document
        .connections()
        .find(|(_, c)| c.from == shake.port(0))
        .map(|(_, c)| c.to.module)
        .expect("the modulation");
    let flow = zone(&mut document, &[filter, clipper, inner, first, second, lfo, shake, shaking], "2x");
    let within = make_flow(&mut document, &[inner]).unwrap();
    oversample(&mut document, within, "4x");
    assert_eq!(document.flow(within), Some(flow));
    assert_eq!(document.zone_factor(inner), 4);
    assert_eq!(document.zone_factor(filter), 2);
    assert_eq!(document.zone_factor(outside), 1);
    assert_eq!(document.voicing(lfo), Some(Voicing::Global));
    document
}

fn playing() -> Vec<Event> {
    vec![pressed(0, 48), pressed(700, 55), released(3000, 48), pressed(4100, 60), released(6000, 55)]
}

#[test]
fn zones_play_the_same_bits_in_any_blocks_among_shards_and_as_the_reference() {
    let document = busy();
    let played = playing();
    let samples = 8000;
    let whole = render(&document, CONFIG, &[samples], &played).both();
    assert!(whole.iter().any(|&x| x != 0.0));
    assert!(whole.iter().all(|x| x.is_finite()));
    for block in [1, 7, 32, 33, 100, 4096] {
        let blocks: Vec<usize> = (0..samples.div_ceil(block)).map(|n| block.min(samples - n * block)).collect();
        assert_same_bits(&render(&document, CONFIG, &blocks, &played).both(), &whole);
        for tasks in [2, 5] {
            assert_same_bits(&render_split(&document, CONFIG, &blocks, &played, tasks, &Threads).both(), &whole);
            assert_same_bits(&render_split(&document, CONFIG, &blocks, &played, tasks, &Serial).both(), &whole);
        }
    }
    let [left, right] = render_one_sample_at_a_time(&document, CONFIG, samples, &played);
    let reference: Vec<f32> = left.into_iter().chain(right).collect();
    assert_same_bits(&whole, &reference);
}

#[test]
fn a_zone_turned_off_plays_as_no_zone_to_the_bit() {
    let mut document = busy();
    let played = playing();
    let flows: Vec<ModuleId> =
        document.modules().filter(|(_, spec)| spec.name() == "flows/flow").map(|(id, _)| id).collect();
    for &flow in &flows {
        oversample(&mut document, flow, "off");
    }
    assert!(document.with_zones().is_none());
    let off = render(&document, CONFIG, &[6000], &played).both();
    for &flow in &flows {
        oversample(&mut document, flow, "as the flow around it");
    }
    assert_same_bits(&render(&document, CONFIG, &[6000], &played).both(), &off);
    // And differs with them on.
    oversample(&mut document, flows[0], "2x");
    assert_ne!(render(&document, CONFIG, &[6000], &played).both(), off);
}

#[test]
fn a_flow_within_a_zone_may_turn_it_off_and_a_crossing_stands_at_each_edge() {
    let document = busy();
    let zoned = document.with_zones().expect("a zone");
    let crossings = zoned.modules().filter(|(_, spec)| spec.name() == calmsynth_engine::zones::CROSSING).count();
    // In: the saw into the filter, the wobble's modulation into its cutoff, the outside gain
    // back into the loop; between the zones: the clipper into the inner and the inner out; out:
    // the first gain to the outside, the second to the level, and the LFO to its modulation.
    assert_eq!(crossings, 8);
    // Every connection of the document is still there, by its name, and more.
    for (id, connection) in document.connections() {
        let played = zoned.connection(id).expect("kept");
        assert_eq!(played.to, connection.to);
        assert_eq!(played.delayed, connection.delayed);
    }
}

#[test]
fn a_module_within_a_zone_is_built_at_its_rate() {
    // A sine at a fixed 1 kHz within a 4x zone is the same sine, at the same pitch, out of it.
    let mut document = Document::new();
    let sine = document.add(Oscillator::hertz(1000.0));
    let output = document.output();
    document.connect(sine.port(0), output.port(0)).unwrap();
    let alone = render(&document, CONFIG, &[24_000], &[]).left;
    zone(&mut document, &[sine], "4x");
    let zoned = render(&document, CONFIG, &[24_000], &[]).left;
    assert!((level(&alone, 1000.0) - level(&zoned, 1000.0)).abs() < 0.02);
    assert!(level(&zoned, 250.0) < -80.0, "not a quarter of the pitch");
}

#[test]
fn the_oversampling_is_saved_and_loaded_and_a_patch_without_it_is_as_the_flow_around_it() {
    let document = busy();
    let saved = calmsynth_patchfile::save(&document, None);
    let loaded = calmsynth_patchfile::load(&saved).unwrap();
    let factors = |document: &Document| {
        let mut factors: Vec<(String, usize)> = document
            .modules()
            .map(|(id, _)| (document.name(id).unwrap().to_string(), document.zone_factor(id)))
            .collect();
        factors.sort();
        factors
    };
    assert_eq!(factors(&loaded), factors(&document));
    let played = playing();
    assert_same_bits(
        &render(&loaded, CONFIG, &[4000], &played).both(),
        &render(&document, CONFIG, &[4000], &played).both(),
    );
    // A flow saved before there was oversampling has none in its settings.
    let mut value: serde_json::Value = serde_json::to_value(&saved).unwrap();
    let mut taken = 0;
    for module in value["modules"].as_array_mut().unwrap() {
        if module["kind"] == "flows/flow" {
            assert!(module["settings"].as_object_mut().unwrap().remove("oversampling").is_some());
            taken += 1;
        }
    }
    assert_eq!(taken, 2);
    let old = calmsynth_patchfile::load(&serde_json::from_value(value).unwrap()).unwrap();
    assert!(old.with_zones().is_none(), "every flow as the flow around it, and so off");
    for (id, spec) in old.modules().filter(|(_, spec)| spec.name() == "flows/flow") {
        assert_eq!(spec.oversamples_within(), None, "{}", old.name(id).unwrap());
    }
}

#[test]
fn nothing_is_allocated_while_a_zone_plays() {
    use calmsynth_engine::{Engine, Planner};
    let document = busy();
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    let handover = planner.plan(&document);
    let (mut left, mut right) = (vec![0.0f32; 512], vec![0.0f32; 512]);
    let (retired, installing) = calmsynth_testing::allocation::measure(|| engine.install(handover));
    assert!(retired.is_none());
    assert_eq!(installing, calmsynth_testing::allocation::Counted::NOTHING, "installing");
    let played = [pressed(0, 48), pressed(100, 55)];
    let (_, counted) = calmsynth_testing::allocation::measure(|| {
        for block in 0..20 {
            let events: &[Event] = if block == 0 { &played } else { &[] };
            engine.process(events, &mut left, &mut right);
        }
    });
    assert_eq!(counted, calmsynth_testing::allocation::Counted::NOTHING);
    assert!(left.iter().any(|&x| x != 0.0));
}

/// The kind `name`, its own "oversampling" set to `own` where it has one.
fn kind(name: &str, own: Option<&str>) -> std::sync::Arc<dyn calmsynth_engine::ModuleSpec> {
    let made = (calmsynth_engine::kinds::by_key(name).unwrap_or_else(|| panic!("no kind {name}")).make)();
    let Some(own) = own else { return made };
    let options = made
        .settings()
        .into_iter()
        .find_map(|setting| match (setting.name, setting.value) {
            ("oversampling", SettingValue::Choice { options, .. }) => Some(options),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{name} has no oversampling"));
    let chosen = options.iter().position(|&option| option == own).expect("an option");
    made.with_setting("oversampling", &SettingChange::Choice(chosen)).unwrap()
}

/// A note through the kind alone, from a saw into each of its inputs for sound,
/// its first output into the voice sum; within a zone of `zoned` where it says.
fn alone(spec: std::sync::Arc<dyn calmsynth_engine::ModuleSpec>, zoned: Option<&str>) -> (Document, Vec<f32>) {
    let mut document = Document::new();
    let saw = document.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let sum = document.add(SummedVoices { amplitude: 0.5 });
    let output = document.output();
    let audio: Vec<usize> =
        spec.inputs().iter().enumerate().filter(|(_, input)| input.audio).map(|(port, _)| port).collect();
    let made = document.add_named(spec, "it".into());
    for port in audio {
        document.connect(saw.port(0), made.port(port)).unwrap();
    }
    document.connect(made.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    document.connect(sum.port(0), output.port(0)).unwrap();
    if let Some(option) = zoned {
        zone(&mut document, &[made], option);
    }
    let played = [pressed(0, 45), pressed(1500, 52), released(5000, 45)];
    let both = render(&document, CONFIG, &[7000], &played).both();
    // The second note's voice another shard's, seeded as it is whole.
    assert_same_bits(&render_split(&document, CONFIG, &[7000], &played, 2, &Serial).both(), &both);
    (document, both)
}

#[test]
fn a_module_that_oversamples_itself_alone_within_a_zone_at_its_factor_is_the_same_bits_as_outside() {
    // Within a zone at its factor it raises and lowers nothing itself, and runs once a sample at
    // the zone's rate; the zone's edges raise and lower it by the same halfbands it would have
    // used. So nothing differs, to the bit: which also shows it skips its own, as running twice
    // over at the zone's rate would play it an octave off, or raise and lower it twice.
    let surge = [
        "classic oscillator",
        "wavetable oscillator XT",
        "sine oscillator",
        "FM2 oscillator",
        "FM3 oscillator",
        "S&H noise oscillator",
        "twist oscillator",
        "string oscillator",
        "modern oscillator",
        "window oscillator",
        "alias oscillator",
        "waveshaper",
        "filter XT",
        "legacy ladder",
        "vintage ladder",
        "comb XT",
        "sample and hold XT",
        "OB-Xd 12 dB filter",
        "tri-pole filter",
        "cutoff warp filter",
        "fast SVF filter",
        "cascade SVF filter",
        "combinator",
        "noise XT",
    ];
    for name in surge {
        let (_, outside) = alone(kind(name, None), None);
        let (document, within) = alone(kind(name, None), Some("2x"));
        assert!(document.with_zones().is_some());
        assert!(outside.iter().any(|&x| x != 0.0), "{name} is heard");
        assert_same_bits(&within, &outside);
    }
    // Ours, at their own factor, within a zone at it. (Not the code module, whose formula needs
    // compiling first; testing/tests/code.rs holds its oversampling.)
    for (name, own, zoned) in [
        ("distortion", "2 times", "2x"),
        ("distortion", "4 times", "4x"),
        ("pickup", "4 times", "4x"),
        ("shaper table", "2 times", "2x"),
    ] {
        let (_, outside) = alone(kind(name, Some(own)), None);
        let (_, within) = alone(kind(name, Some(own)), Some(zoned));
        assert!(outside.iter().any(|&x| x != 0.0), "{name} is heard");
        assert_same_bits(&within, &outside);
    }
    // The filter block halves its two sides together before it raises them, where within a zone
    // they come raised: the same arithmetic in another order, so the same sound, not the same bits.
    let (_, outside) = alone(kind("filter block", None), None);
    let (_, within) = alone(kind("filter block", None), Some("2x"));
    assert!(outside.iter().any(|&x| x != 0.0), "the filter block is heard");
    for harmonic in [110.0, 220.0] {
        let (a, z) = (level(&outside[..5000], harmonic), level(&within[..5000], harmonic));
        assert!((a - z).abs() < 0.05, "filter block at {harmonic} Hz: {a} dB outside, {z} dB within");
    }
    // The tape oversamples its hysteresis alone; its wow, flutter, and head loss run at the
    // rate it is built at, within a zone the zone's, so it is the same sound and not the same
    // bits: the note at the same level.
    let (_, outside) = alone(kind("tape", Some("2 times")), None);
    let (_, within) = alone(kind("tape", Some("2 times")), Some("2x"));
    let (outside, within) = (&outside[..5000], &within[..5000]);
    for harmonic in [110.0, 220.0] {
        let (a, z) = (level(outside, harmonic), level(within, harmonic));
        assert!((a - z).abs() < 0.5, "tape at {harmonic} Hz: {a} dB outside, {z} dB within");
    }
}

#[test]
fn a_surge_oscillator_into_an_sxt_filter_within_a_zone_plays_once_at_twice_the_rate() {
    // As a Surge scene runs: the oscillator straight into the filter at twice the rate, lowered
    // once where it leaves, where outside each lowers and raises again between them.
    let chain = |zoned: Option<&str>| {
        let mut document = Document::new();
        let oscillator = document.add_named(kind("classic oscillator", None), "osc".into());
        let filter = document.add_named(kind("filter XT", None), "filter".into());
        let sum = document.add(SummedVoices { amplitude: 0.5 });
        let output = document.output();
        document.connect(oscillator.port(0), filter.port(0)).unwrap();
        document.connect(filter.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
        document.connect(sum.port(0), output.port(0)).unwrap();
        if let Some(option) = zoned {
            zone(&mut document, &[oscillator, filter], option);
        }
        document
    };
    let played = [pressed(0, 45), pressed(2000, 57), released(9000, 45)];
    let samples = 12_000;
    let outside = render(&chain(None), CONFIG, &[samples], &played).left;
    let document = chain(Some("2x"));
    let whole = render(&document, CONFIG, &[samples], &played).both();
    let within = &whole[..samples];
    assert_ne!(within, &outside[..], "not passed by");
    // The same sound, the halfbands between them gone: the note, an A at 110 Hz, its level.
    for harmonic in [110.0, 220.0, 330.0] {
        let (a, z) = (level(&outside[..9000], harmonic), level(&within[..9000], harmonic));
        assert!((a - z).abs() < 0.1, "{harmonic} Hz: {a} dB outside, {z} dB within");
    }
    // The same bits in any blocks, among shards, and as the reference.
    for block in [1, 7, 32, 33, 4096] {
        let blocks: Vec<usize> = (0..samples.div_ceil(block)).map(|n| block.min(samples - n * block)).collect();
        assert_same_bits(&render(&document, CONFIG, &blocks, &played).both(), &whole);
        assert_same_bits(&render_split(&document, CONFIG, &blocks, &played, 3, &Serial).both(), &whole);
    }
    let [left, right] = render_one_sample_at_a_time(&document, CONFIG, samples, &played);
    assert_same_bits(&whole, &[left, right].concat());
}
