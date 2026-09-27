//! FOR TESTS ONLY. The reference: a patch run the simplest way there is.
//!
//! Every module advances one sample at a time and one voice at a time, in one fixed order, and
//! every delay is a queue. There are no groups, no spans, no rings, and no plan. It shares no
//! code with the engine's planner, scheduler, or voices, which is the point: the engine is right
//! when it gives the same samples as this does, bit for bit, on any patch and whatever is played.
//!
//! This is not a scheduler for the synthesizer. It allocates as it goes, it is many times slower
//! than the engine, and it cannot follow an edit. Do not use it outside a test.

use std::collections::VecDeque;

use calmsynth_dsp::pitch::frequency_of_key;
use calmsynth_engine::{
    Buffer, CHUNK, Document, EngineConfig, Event, Inputs, Module, Note, Outputs, Played, Voices,
    Voicing,
};

struct Wire {
    from: (usize, usize),
    to: (usize, usize),
    delayed: bool,
    delay: usize,
    /// The samples on their way along the wire, where it has a delay: a queue for each voice
    /// where both ends are per voice, and one queue otherwise.
    on_the_way: Vec<VecDeque<f32>>,
}

/// FOR TESTS ONLY. Renders a patch one sample at a time. See the module's documentation.
pub fn render_one_sample_at_a_time(
    document: &Document,
    config: EngineConfig,
    samples: usize,
    played: &[Event],
) -> Vec<f32> {
    let ids: Vec<_> = document.modules().map(|(id, _)| id).collect();
    let specs: Vec<_> = document.modules().map(|(_, spec)| spec).collect();
    let per_voice: Vec<bool> = ids
        .iter()
        .map(|&id| document.voicing(id) == Some(Voicing::PerVoice))
        .collect();
    let voices_of = |module: usize| {
        if per_voice[module] {
            document.voices()
        } else {
            1
        }
    };
    let index_of = |id| ids.iter().position(|&other| other == id).expect("a module");
    let mut wires: Vec<Wire> = document
        .connections()
        .map(|(_, connection)| Wire {
            from: (index_of(connection.from.module), connection.from.port),
            to: (index_of(connection.to.module), connection.to.port),
            delayed: connection.delayed,
            delay: 0,
            on_the_way: Vec::new(),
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
        wire.delay = if wire.delayed {
            1
        } else {
            arrival[wire.to.0] - arrival[wire.from.0] - specs[wire.from.0].latency(&config)
        };
        if wire.delay > 0 {
            let queues = if per_voice[wire.from.0] && per_voice[wire.to.0] {
                document.voices()
            } else {
                1
            };
            wire.on_the_way = vec![VecDeque::from(vec![0.0; wire.delay]); queues];
        }
    }

    let mut modules: Vec<Box<dyn Module>> = (0..ids.len())
        .map(|module| specs[module].build(&config, voices_of(module)))
        .collect();
    let mut inputs: Vec<Vec<Buffer>> = (0..ids.len())
        .map(|module| vec![[0.0; CHUNK]; specs[module].inputs() * voices_of(module)])
        .collect();
    let mut outputs: Vec<Vec<Buffer>> = (0..ids.len())
        .map(|module| vec![[0.0; CHUNK]; specs[module].outputs() * voices_of(module)])
        .collect();
    let output = index_of(document.output());

    // What is being played.
    let mut sounding: Vec<usize> = Vec::new();
    let mut notes = vec![Note::NONE; document.voices()];
    let mut keys = vec![0u8; document.voices()];
    let mut began = vec![0usize; document.voices()];
    let mut pressed = 0;
    let mut global = [Note::NONE];

    let mut rendered = Vec::with_capacity(samples);
    for time in 0..samples {
        if time % CHUNK == 0 {
            sounding.retain(|&voice| {
                notes[voice].gate
                    || (0..ids.len())
                        .any(|module| per_voice[module] && modules[module].holds(voice))
            });
        }
        for event in played.iter().filter(|event| event.at == time) {
            match event.played {
                Played::Pressed { key, velocity } => {
                    let first = !sounding.iter().any(|&voice| notes[voice].gate);
                    let voice = (0..document.voices())
                        .find(|voice| !sounding.contains(voice))
                        .unwrap_or_else(|| {
                            *sounding
                                .iter()
                                .min_by_key(|&&voice| began[voice])
                                .expect("a patch has at least one voice")
                        });
                    if !sounding.contains(&voice) {
                        sounding.push(voice);
                        sounding.sort_unstable();
                    }
                    notes[voice] = Note {
                        frequency: frequency_of_key(key),
                        velocity,
                        gate: true,
                    };
                    keys[voice] = key;
                    began[voice] = pressed;
                    pressed += 1;
                    global[0] = notes[voice];
                    for module in 0..ids.len() {
                        modules[module].note_on(if per_voice[module] { voice } else { 0 }, first);
                    }
                    // What was on its way to the voice belonged to the note before.
                    for wire in &mut wires {
                        if wire.delay > 0 && per_voice[wire.from.0] && per_voice[wire.to.0] {
                            wire.on_the_way[voice] = VecDeque::from(vec![0.0; wire.delay]);
                        }
                    }
                }
                Played::Released { key } => {
                    for &voice in &sounding {
                        if keys[voice] == key {
                            notes[voice].gate = false;
                        }
                    }
                }
            }
            global[0].gate = sounding.iter().any(|&voice| notes[voice].gate);
        }

        for &module in &order {
            let advancing: &[usize] = if per_voice[module] { &sounding } else { &[0] };
            let voices = voices_of(module);
            for port in 0..specs[module].inputs() {
                for &voice in advancing {
                    inputs[module][port * voices + voice][0] = 0.0;
                }
                for wire in wires.iter_mut().filter(|wire| wire.to == (module, port)) {
                    let (from, from_port) = wire.from;
                    let first = from_port * voices_of(from);
                    match (per_voice[from], per_voice[module]) {
                        // From a per-voice module to a global one: the sum of the voices.
                        (true, false) => {
                            let arriving = if wire.delay > 0 {
                                wire.on_the_way[0].pop_front().expect("a sample on the way")
                            } else {
                                sum_of(&sounding, &outputs[from][first..])
                            };
                            inputs[module][port][0] += arriving;
                        }
                        // From a global module to a per-voice one: the same to every voice.
                        (false, true) => {
                            let arriving = if wire.delay > 0 {
                                wire.on_the_way[0].pop_front().expect("a sample on the way")
                            } else {
                                outputs[from][first][0]
                            };
                            for &voice in advancing {
                                inputs[module][port * voices + voice][0] += arriving;
                            }
                        }
                        _ => {
                            for &voice in advancing {
                                let arriving = if wire.delay > 0 {
                                    wire.on_the_way[voice]
                                        .pop_front()
                                        .expect("a sample on the way")
                                } else {
                                    outputs[from][first + voice][0]
                                };
                                inputs[module][port * voices + voice][0] += arriving;
                            }
                        }
                    }
                }
            }

            let heard: &[Note] = if per_voice[module] { &notes } else { &global };
            for &voice in advancing {
                modules[module].process(
                    &Voices::new(&[voice], heard),
                    Inputs::new(&inputs[module], voices, 0, 1),
                    Outputs::new(&mut outputs[module], voices, 0, 1),
                );
            }

            for wire in wires.iter_mut().filter(|wire| wire.from.0 == module) {
                if wire.delay == 0 {
                    continue;
                }
                let first = wire.from.1 * voices;
                match (per_voice[module], per_voice[wire.to.0]) {
                    (true, false) => {
                        wire.on_the_way[0].push_back(sum_of(&sounding, &outputs[module][first..]));
                    }
                    (false, true) => wire.on_the_way[0].push_back(outputs[module][first][0]),
                    _ => {
                        for &voice in advancing {
                            wire.on_the_way[voice].push_back(outputs[module][first + voice][0]);
                        }
                    }
                }
            }
        }
        rendered.push(inputs[output][0][0]);
    }
    rendered
}

/// The sum of the first sample of each sounding voice, added in the order of their numbers.
fn sum_of(sounding: &[usize], voices: &[Buffer]) -> f32 {
    let mut sum = 0.0;
    for &voice in sounding {
        sum += voices[voice][0];
    }
    sum
}
