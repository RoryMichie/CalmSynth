//! The audio side never allocates or frees, and a module takes the memory it declares.

use calmsynth_engine::modules::{
    Envelope, EnvelopeCurves, EnvelopeMode, Gain, Macro, Modulation, NoteSignals, Oscillator, Oversampling, Pan,
    Retrigger, Split, Splitter, SummedVoices, WavetableOscillator,
};
use calmsynth_engine::{Document, Engine, EngineConfig, ModuleSpec, Numbering, Planner};
use calmsynth_testing::allocation::{Counted, measure};
use calmsynth_testing::{TestOnlyDelay, patches};
use proptest::prelude::*;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

#[test]
fn the_counting_allocator_counts() {
    // Kept from the optimizer, which may otherwise take an allocation it can see through away.
    let (boxed, counted) = measure(|| std::hint::black_box(Box::new([0u8; 100])));
    assert_eq!(counted, Counted { allocations: 1, frees: 0, bytes: 100 });
    let ((), counted) = measure(|| drop(std::hint::black_box(boxed)));
    assert_eq!(counted, Counted { allocations: 0, frees: 1, bytes: 0 });
}

/// A code module with a smoothed input, a history, a delay line, and two outputs, compiled and
/// oversampled 4 times.
fn code_compiled() -> std::sync::Arc<dyn ModuleSpec> {
    use calmsynth_engine::settings::{SettingChange, SettingValue};
    let mut spec: std::sync::Arc<dyn ModuleSpec> =
        std::sync::Arc::new(calmsynth_engine::modules::CodeModule::default());
    for (name, change) in [
        ("variables", SettingChange::Whole(5)),
        ("variable 5 type", SettingChange::Choice(5)),
        ("variable 5 length", SettingChange::Whole(7)),
        ("variable 1 type", SettingChange::Choice(4)),
        ("variable 2 type", SettingChange::Choice(1)),
        ("variable 2 history", SettingChange::Whole(3)),
        ("variable 3 type", SettingChange::Choice(2)),
        ("variable 3 history", SettingChange::Whole(500)),
        ("variable 4 kind", SettingChange::Choice(2)),
        ("oversampling", SettingChange::Choice(2)),
        ("window", SettingChange::Choice(0)),
        ("spectrum", SettingChange::Code { text: "mag = mag * 0.5 + mags[bin + 1] * 0".into(), compiled: None }),
        (
            "code",
            SettingChange::Code {
                text: "v3 = x\ny = v3[n - 100.5] + y[n-3]\nv4 = x\nv5[x] = x".into(),
                compiled: None,
            },
        ),
    ] {
        spec = spec.with_setting(name, &change).unwrap();
    }
    let spec = calmsynth_patchfile::compiled(spec);
    let problem = spec.settings().into_iter().find_map(|s| match s.value {
        SettingValue::Code { problem, .. } => problem,
        _ => None,
    });
    assert_eq!(problem, None);
    spec
}

#[test]
fn a_module_takes_the_memory_it_declares() {
    let envelope = Envelope {
        attack: 0.01,
        decay: 0.1,
        sustain: 0.5,
        release: 0.1,
        retrigger: Retrigger::EveryNote,
        mode: EnvelopeMode::Gated,
        hold: 0.0,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::EXPONENTIAL,
    };
    let empty = Document::new();
    let modulation = Modulation { lowest: -1.0, highest: 1.0, minimum: 0.0, maximum: 0.5 };
    let wavetable = WavetableOscillator::ratio(calmsynth_testing::test_table(), 1.0);
    let unison = WavetableOscillator::ratio(calmsynth_testing::test_table(), 1.0).copies(7);
    let a_macro = Macro::new(2);
    let linear_phase = Splitter::new(5).summed(Split::LinearPhase);
    let linkwitz_riley = Splitter::new(12).summed(Split::LinkwitzRiley);
    // Convolvers whose responses end in each part of the convolution, one at another rate.
    let response = |frames: usize, rate: f64| {
        let audio = calmsynth_engine::samples::SampleAudio::new(vec![vec![0.5; frames]; 2], rate, None, None);
        calmsynth_engine::modules::Convolver::with(std::sync::Arc::new(audio), Default::default())
    };
    let (short_room, long_room) = (response(1000, 48_000.0), response(20_000, 44_100.0));
    let dx7 = calmsynth_engine::modules::FmKit::dx7();
    let specs: [&dyn ModuleSpec; 21] = [
        &dx7,
        &NoteSignals::default(),
        &a_macro,
        &modulation,
        &wavetable,
        &unison,
        &Oscillator::hertz(440.0),
        &Oscillator::ratio(1.0),
        &Gain { amplitude: 0.5 },
        &Pan { pan: 0.5 },
        &SummedVoices { amplitude: 0.5 },
        &envelope,
        &TestOnlyDelay { samples: 0 },
        &TestOnlyDelay { samples: 33 },
        &TestOnlyDelay { samples: 5000 },
        &linear_phase,
        &linkwitz_riley,
        &short_room,
        &long_room,
        empty.module(empty.output()).unwrap(),
        empty.module(empty.output()).unwrap(),
    ];
    // Every kind in the list as it is inserted, so that a new kind is held to this too; and
    // code compiled, of every kind of memory, oversampled.
    let mut listed: Vec<_> = calmsynth_engine::kinds::kinds().iter().map(|kind| (kind.make)()).collect();
    listed.push(code_compiled());
    // And on bands, its spectrum's code of a band's names.
    let banded = code_compiled()
        .with_setting("sections", &calmsynth_engine::settings::SettingChange::Choice(1))
        .and_then(|spec| {
            spec.with_setting(
                "spectrum",
                &calmsynth_engine::settings::SettingChange::Code {
                    text: "mag = mag * 0.5 + mags[band + 1] * 0".into(),
                    compiled: None,
                },
            )
        })
        .unwrap();
    let banded = calmsynth_patchfile::compiled(banded);
    assert!(banded.latency(&CONFIG) > 0, "the banded spectrum compiles");
    listed.push(banded);
    // Wavetable oscillators oversampled, with a remap's points, at each factor.
    for (copies, oversampling) in [(1, Oversampling::Two), (7, Oversampling::Four), (16, Oversampling::Eight)] {
        listed.push(std::sync::Arc::new(WavetableOscillator {
            oversampling,
            ..WavetableOscillator::ratio(calmsynth_testing::test_table(), 1.0)
                .copies(copies)
                .warped(calmsynth_dsp::warp::PhaseWarp::Remap(2))
        }));
    }
    // Modules begun again by a trigger, whose wrapper keeps each voice's trigger and number.
    listed.push(std::sync::Arc::new(Envelope { retrigger: Retrigger::Trigger, ..envelope }));
    listed.push(std::sync::Arc::new(WavetableOscillator {
        retrigger: Retrigger::Trigger,
        oversampling: Oversampling::Two,
        ..WavetableOscillator::ratio(calmsynth_testing::test_table(), 1.0)
    }));
    // Each engine of the twist oscillator, which allocate as their models need.
    for engine in 0..16 {
        let twist = calmsynth_engine::modules::SurgeTwist { engine, ..Default::default() };
        listed.push(std::sync::Arc::new(twist));
    }
    // A chain of partials, as the planner builds one, of most kinds that keep anything.
    let mut additive = Document::new();
    let parts: Vec<std::sync::Arc<dyn ModuleSpec>> = vec![
        std::sync::Arc::new(calmsynth_engine::modules::Operators::default()),
        std::sync::Arc::new(calmsynth_engine::modules::Tilt::default()),
        std::sync::Arc::new(calmsynth_engine::modules::Flutter::default()),
        std::sync::Arc::new(calmsynth_engine::modules::PartialCompressor::default()),
        std::sync::Arc::new(calmsynth_engine::modules::PartialStack::default()),
        std::sync::Arc::new(calmsynth_engine::modules::Sidebands::default()),
        std::sync::Arc::new(calmsynth_engine::modules::Render::default()),
    ];
    let ids: Vec<_> =
        parts.into_iter().enumerate().map(|(at, spec)| additive.add_named(spec, format!("part{at}"))).collect();
    for pair in ids.windows(2) {
        additive.connect(pair[0].port(0), pair[1].port(0)).unwrap();
    }
    let chained = additive.with_partials().expect("a chain");
    let chain = chained
        .modules()
        .find(|(_, spec)| spec.name() == calmsynth_engine::partials::CHAIN)
        .map(|(id, _)| chained.module(id).unwrap())
        .expect("the chain");
    let specs = specs.into_iter().chain(listed.iter().map(|spec| &**spec)).chain(std::iter::once(chain));
    for spec in specs {
        // Built once before it is counted: what a kind finds once and keeps for every module of
        // it, as the instrument kit's evening is measured the first time a kit set so is built,
        // is not the module's memory.
        drop(spec.build(&CONFIG, Numbering::all(1)));
        for voices in [1, 5, 64] {
            let (_module, counted) = measure(|| spec.build(&CONFIG, Numbering::all(voices)));
            let declared = spec.memory(&CONFIG, voices);
            assert_eq!(counted.bytes, declared, "{spec:?} with {voices} voices");
            assert_eq!(counted.frees, 0, "{spec:?} with {voices} voices");
        }
    }
}

proptest! {
    #[test]
    fn running_and_installing_never_allocate_or_free(
        before in patches::patch(),
        edits in patches::edits(),
        played in patches::playing(300),
        played_after in patches::playing(300),
    ) {
        let mut planner = Planner::new(CONFIG);
        let mut engine = Engine::new();
        let (mut left, mut right) = (vec![0.0; 300], vec![0.0; 300]);

        let plan = planner.plan(&before);
        let (retired, counted) = measure(|| {
            let retired = engine.install(plan);
            engine.process(&played, &mut left, &mut right);
            retired
        });
        prop_assert_eq!(counted, Counted::NOTHING);
        prop_assert!(retired.is_none());

        let mut after = before.clone();
        for edit in &edits {
            edit.apply(&mut after);
        }
        let plan = planner.plan(&after);
        let (retired, counted) = measure(|| {
            let retired = engine.install(plan);
            engine.process(&played_after, &mut left, &mut right);
            retired
        });
        prop_assert_eq!(counted, Counted::NOTHING);
        prop_assert!(retired.is_some());
    }
}
