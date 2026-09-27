//! FOR TESTS ONLY. The reference: a patch run the simplest way there is.
//!
//! Every module advances one sample at a time, in one fixed order, and every delay is a queue.
//! There are no groups, no spans, no rings, and no plan. It shares no code with the engine's
//! planner or scheduler, which is the point: the engine is right when it gives the same samples
//! as this does, bit for bit, on any patch.
//!
//! This is not a scheduler for the synthesizer. It allocates as it goes, it is many times slower
//! than the engine, and it cannot follow an edit. Do not use it outside a test.

use std::collections::VecDeque;

use calmsynth_engine::{Buffer, CHUNK, Document, EngineConfig, Inputs, Module, Outputs};

struct Wire {
    from: (usize, usize),
    to: (usize, usize),
    delayed: bool,
    /// The samples on their way along the wire, where it has a delay.
    on_the_way: Option<VecDeque<f32>>,
}

/// FOR TESTS ONLY. Renders a patch one sample at a time. See the module's documentation.
pub fn render_one_sample_at_a_time(
    document: &Document,
    config: EngineConfig,
    samples: usize,
) -> Vec<f32> {
    let ids: Vec<_> = document.modules().map(|(id, _)| id).collect();
    let specs: Vec<_> = document.modules().map(|(_, spec)| spec).collect();
    let index_of = |id| ids.iter().position(|&other| other == id).expect("a module");
    let mut wires: Vec<Wire> = document
        .connections()
        .map(|(_, connection)| Wire {
            from: (index_of(connection.from.module), connection.from.port),
            to: (index_of(connection.to.module), connection.to.port),
            delayed: connection.delayed,
            on_the_way: None,
        })
        .collect();

    // The order: repeatedly, the oldest module that waits on nothing still to come.
    let mut order = Vec::new();
    while order.len() < ids.len() {
        let ready = (0..ids.len())
            .find(|module| {
                !order.contains(module)
                    && wires.iter().all(|wire| {
                        wire.delayed || wire.to.0 != *module || order.contains(&wire.from.0)
                    })
            })
            .expect("a document has no cycle among its undelayed connections");
        order.push(ready);
    }

    // Latency: push each module's lateness along its wires until nothing moves.
    let mut arrival = vec![0; ids.len()];
    loop {
        let mut moved = false;
        for wire in wires.iter().filter(|wire| !wire.delayed) {
            let departure = arrival[wire.from.0] + specs[wire.from.0].latency(&config);
            if departure > arrival[wire.to.0] {
                arrival[wire.to.0] = departure;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    for wire in &mut wires {
        let delay = if wire.delayed {
            1
        } else {
            arrival[wire.to.0] - arrival[wire.from.0] - specs[wire.from.0].latency(&config)
        };
        if delay > 0 {
            wire.on_the_way = Some(VecDeque::from(vec![0.0; delay]));
        }
    }

    let mut modules: Vec<Box<dyn Module>> = specs.iter().map(|spec| spec.build(&config)).collect();
    let mut inputs: Vec<Vec<Buffer>> = specs
        .iter()
        .map(|spec| vec![[0.0; CHUNK]; spec.inputs()])
        .collect();
    let mut outputs: Vec<Vec<Buffer>> = specs
        .iter()
        .map(|spec| vec![[0.0; CHUNK]; spec.outputs()])
        .collect();
    let output = index_of(document.output());

    let mut rendered = Vec::with_capacity(samples);
    for _ in 0..samples {
        for &module in &order {
            for port in 0..specs[module].inputs() {
                let mut sum = 0.0;
                for wire in wires.iter_mut().filter(|wire| wire.to == (module, port)) {
                    sum += match &mut wire.on_the_way {
                        None => outputs[wire.from.0][wire.from.1][0],
                        Some(on_the_way) => on_the_way.pop_front().expect("a sample on the way"),
                    };
                }
                inputs[module][port][0] = sum;
            }
            modules[module].process(
                Inputs::new(&inputs[module], 0, 1),
                Outputs::new(&mut outputs[module], 0, 1),
            );
            for wire in wires.iter_mut().filter(|wire| wire.from.0 == module) {
                if let Some(on_the_way) = &mut wire.on_the_way {
                    on_the_way.push_back(outputs[module][wire.from.1][0]);
                }
            }
        }
        rendered.push(inputs[output][0][0]);
    }
    rendered
}
