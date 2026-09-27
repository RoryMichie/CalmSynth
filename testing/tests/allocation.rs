//! The audio side never allocates or frees, and a module takes the memory it declares.

use calmsynth_engine::modules::{Gain, Sine};
use calmsynth_engine::{Document, Engine, EngineConfig, ModuleSpec, Planner};
use calmsynth_testing::allocation::{Counted, measure};
use calmsynth_testing::{TestOnlyDelay, patches};
use proptest::prelude::*;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

#[test]
fn the_counting_allocator_counts() {
    let (boxed, counted) = measure(|| Box::new([0u8; 100]));
    assert_eq!(
        counted,
        Counted {
            allocations: 1,
            frees: 0,
            bytes: 100
        }
    );
    let ((), counted) = measure(|| drop(boxed));
    assert_eq!(
        counted,
        Counted {
            allocations: 0,
            frees: 1,
            bytes: 0
        }
    );
}

#[test]
fn a_module_takes_the_memory_it_declares() {
    let specs: [&dyn ModuleSpec; 5] = [
        &Sine { frequency: 440.0 },
        &Gain { amount: 0.5 },
        &TestOnlyDelay { samples: 0 },
        &TestOnlyDelay { samples: 33 },
        &TestOnlyDelay { samples: 5000 },
    ];
    for spec in specs {
        let (_module, counted) = measure(|| spec.build(&CONFIG));
        assert_eq!(counted.bytes, spec.memory(&CONFIG), "{spec:?}");
        assert_eq!(counted.frees, 0, "{spec:?}");
    }
    let output = Document::new();
    let spec = output.module(output.output()).unwrap();
    let (_module, counted) = measure(|| spec.build(&CONFIG));
    assert_eq!(counted.bytes, spec.memory(&CONFIG));
}

proptest! {
    #[test]
    fn running_and_installing_never_allocate_or_free(
        before in patches::patch(),
        edits in patches::edits(),
    ) {
        let mut planner = Planner::new(CONFIG);
        let mut engine = Engine::new();
        let mut block = vec![0.0; 300];

        let plan = planner.plan(&before);
        let (retired, counted) = measure(|| {
            let retired = engine.install(plan);
            engine.process(&mut block);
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
            engine.process(&mut block);
            retired
        });
        prop_assert_eq!(counted, Counted::NOTHING);
        prop_assert!(retired.is_some());
    }
}
