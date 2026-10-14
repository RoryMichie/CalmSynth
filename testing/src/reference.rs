//! FOR TESTS ONLY. The reference: a patch run the simplest way there is.
//!
//! Every module advances one sample at a time and one voice at a time, in one fixed order, and
//! every delay is a queue. There are no groups, no spans, no rings, and no plan. It shares no
//! code with the engine's planner, scheduler, or voices, which is the point: the engine is right
//! when it gives the same samples as this does, bit for bit, on any patch and whatever is played.
//!
//! It does share the document's settling of which modules are per voice, and a mono patch's
//! keys and glide (calmsynth_engine::polyphony::Mono), each of which has tests of its own.
//!
//! A poly patch runs as many spare voices as the engine does, for notes taken from a full patch
//! to fade out in: taken, a note goes down a straight line to silence over 5 ms of samples, where
//! the voices are added together, while the note that took it begins in a spare. Where the patch
//! holds at most so many notes, a note beyond them first releases the one held longest.
//!
//! This is not a scheduler for the synthesizer. It allocates as it goes, it is many times slower
//! than the engine, and it cannot follow an edit. Do not use it outside a test.

use std::collections::VecDeque;

use calmsynth_dsp::pitch::frequency_of_key;
use calmsynth_engine::polyphony::{
    ChordMove, ChordRules, ChordVoices, OldNotes, Chords, Glider, Mono, MonoChange, Polyphony, SmartGlide,
};
use calmsynth_engine::modules::Modulation;
use calmsynth_engine::{
    Buffer, CHUNK, Combines, Copies, Document, EngineConfig, Event, Half, Inputs, Layout, MACROS, Map,
    Module, Note, Numbering, Outputs, Pace, Played, Rest, Side, Voices, half_ports, pace_of, random_of, random_place, SECOND_RANDOM, NoteSeed,
    rest_glide_samples,
};

struct Wire {
    from: (usize, usize),
    to: (usize, usize),
    /// Which channels of the input hear it; nothing goes along the wire for the rest.
    side: Side,
    delayed: bool,
    delay: usize,
    combines: Combines,
    /// Whether the wire carries a signal for every voice from end to end.
    voiced: bool,
    /// Whether it is a modulation for every voice into a global module, which hears the newest
    /// sounding voice alone.
    newest: bool,
    /// The samples on their way along the wire, where it has a delay: for each channel of the
    /// input in turn, a queue, or a queue for each voice where the wire is voiced.
    on_the_way: Vec<VecDeque<f32>>,
}

/// A body as the reference sees it: a module, or one half of a module of two halves.
struct Placed {
    /// The document's module, by its place among the modules, and which half of it this is.
    module: usize,
    half: Half,
    /// For each input and each output, the module's own index for it, or nothing for the link.
    document_ports: Vec<Option<usize>>,
    output_ports: Vec<Option<usize>>,
    per_voice: bool,
    /// The group of voices it has, per voice, or whose notes it is told of: a module of two
    /// halves' own, and any other global body's the patch's, 0.
    group: usize,
    /// Whether it is where the voices are summed.
    sums: bool,
    voices: usize,
    /// For each port, how many channels it has.
    inputs: Vec<usize>,
    outputs: Vec<usize>,
    /// Where each input rests, moving where a rest was set while playing.
    rests: Vec<Rest>,
    /// Whether each input hears a rest set at once.
    steps: Vec<bool>,
    maps: Vec<Map>,
    /// How each input follows the host's tempo.
    paces: Vec<Pace>,
    input_firsts: Vec<usize>,
    output_firsts: Vec<usize>,
}

impl Placed {
    /// Whether the module gives a signal for every voice.
    fn gives_voices(&self) -> bool {
        self.per_voice && !self.sums
    }
}

/// FOR TESTS ONLY. Renders a patch one sample at a time, and gives the left channel and the
/// right. See the module's documentation.
pub fn render_one_sample_at_a_time(
    document: &Document,
    config: EngineConfig,
    samples: usize,
    played: &[Event],
) -> [Vec<f32>; 2] {
    let up_at_presses = up_at_presses(played);
    let ids: Vec<_> = document.modules().map(|(id, _)| id).collect();
    let specs: Vec<_> = document.modules().map(|(_, spec)| spec).collect();
    let settled = document.voice_groups();
    // The groups of voices, the patch's own first, each with what is played as it hears it,
    // its own release hold and the pedal between.
    let group_keys = document.groups();
    // The sources of notes come after the groups, each its channels as a group has voices.
    let sources = document.note_sources();
    let group_place = |copies| match copies {
        Copies::Voices(key) => group_keys.iter().position(|&other| other == key).unwrap_or(0),
        Copies::Notes(source) => group_keys.len() + sources.iter().position(|&other| other == source).unwrap_or(0),
    };
    let settings: Vec<_> = group_keys.iter().map(|&key| document.group_settings(key)).collect();
    let channels = |group: usize| {
        if group < group_keys.len() {
            settings[group].running()
        } else {
            let source = sources[group - group_keys.len()];
            document.module(source).and_then(|spec| spec.note_channels()).unwrap_or(1)
        }
    };
    // Where the notes' random values begin: a seed by time is the engine's until a plugin gives
    // it the clock, 0.
    let seed = match document.note_seed() {
        NoteSeed::Fixed(seed) => u64::from(seed),
        NoteSeed::ByTime => 0,
    };
    // Bodies, as the planner has them: a module of one half is one body, and a module of two
    // halves is a voice body and a whole body, the whole fed by the voice along a hidden wire.
    let mut placed: Vec<Placed> = Vec::new();
    for (module, (id, spec)) in ids.iter().zip(&specs).enumerate() {
        let halves: &[(Half, bool)] = if spec.link_channels() > 0 {
            &[(Half::Voice, true), (Half::Whole, false)]
        } else {
            &[(Half::Voice, settled.contains_key(id))]
        };
        let group = match settled.get(id) {
            Some(&copies) => group_place(copies),
            None if spec.link_channels() > 0 => group_place(Copies::Voices(document.group_of(*id))),
            None => 0,
        };
        for &(half, per_voice) in halves {
            let ports = half_ports(*spec, half);
            let voices = if per_voice { channels(group) } else { 1 };
            let inputs: Vec<usize> = ports.inputs.iter().map(|input| input.signal.channels()).collect();
            let outputs: Vec<usize> = ports.outputs.iter().map(|output| output.signal.channels()).collect();
            placed.push(Placed {
                module,
                half,
                per_voice,
                group,
                sums: spec.sums_voices(),
                voices,
                rests: ports
                    .input_index
                    .iter()
                    .map(|&index| {
                        Rest::at(match index {
                            Some(index) => document
                                .rest(id.port(index))
                                .expect("the document's own input"),
                            None => 0.0,
                        })
                    })
                    .collect(),
                steps: ports.inputs.iter().map(|input| input.steps).collect(),
                maps: ports.inputs.iter().map(|input| input.map).collect(),
                paces: ports
                    .inputs
                    .iter()
                    .zip(&ports.input_index)
                    .map(|(input, index)| match index {
                        Some(_) if document.tempo_synced(*id) == Some(true) => input.pace(),
                        _ => Pace::Free,
                    })
                    .collect(),
                input_firsts: Layout::firsts(inputs.iter().copied(), voices),
                output_firsts: Layout::firsts(outputs.iter().copied(), voices),
                inputs,
                outputs,
                document_ports: ports.input_index,
                output_ports: ports.output_index,
            });
        }
    }
    let index_of = |id| ids.iter().position(|&other| other == id).expect("a module");
    let mut wires: Vec<Wire> = document
        .connections_played()
        .into_iter()
        .map(|(_, _, connection)| {
            let from = output_at(&placed, index_of(connection.from.module), connection.from.port)
                .expect("an output of the document's");
            let to = input_at(&placed, index_of(connection.to.module), connection.to.port)
                .expect("an input of the document's");
            Wire {
                from,
                to,
                side: connection.side,
                delayed: connection.delayed,
                delay: 0,
                combines: connection.combines,
                // Voice for voice within a group; from one group's voices into another's, as into
                // a global module, and heard by every voice.
                voiced: placed[from.0].gives_voices()
                    && placed[to.0].per_voice
                    && placed[from.0].group == placed[to.0].group,
                newest: placed[from.0].gives_voices()
                    && (!placed[to.0].per_voice || placed[from.0].group != placed[to.0].group)
                    && specs[placed[from.0].module].is_modulation(),
                on_the_way: Vec::new(),
            }
        })
        .collect();
    // The hidden links, from each voice body to the whole body made just after it.
    for (body, here) in placed.iter().enumerate() {
        if here.half == Half::Voice && specs[here.module].link_channels() > 0 {
            wires.push(Wire {
                from: (body, here.outputs.len() - 1),
                to: (body + 1, placed[body + 1].inputs.len() - 1),
                side: Side::Both,
                delayed: false,
                delay: 0,
                combines: Combines::Adds,
                voiced: false,
                newest: false,
                on_the_way: Vec::new(),
            });
        }
    }
    let latency_of = |body: usize| match placed[body].half {
        Half::Voice => specs[placed[body].module].latency(&config),
        Half::Whole => specs[placed[body].module].whole_latency(&config),
    };

    // The order: repeatedly, the oldest module that waits on nothing still to come.
    let mut order = Vec::new();
    while order.len() < placed.len() {
        let ready = (0..placed.len())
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
    let mut arrival = vec![0; placed.len()];
    loop {
        let mut moved = false;
        for wire in wires.iter().filter(|wire| !wire.delayed) {
            let departure = arrival[wire.from.0] + latency_of(wire.from.0);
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
            arrival[wire.to.0] - arrival[wire.from.0] - latency_of(wire.from.0)
        };
        if wire.delay > 0 {
            let channels = placed[wire.to.0].inputs[wire.to.1];
            let voices = if wire.voiced { placed[wire.to.0].voices } else { 1 };
            wire.on_the_way = vec![VecDeque::from(vec![0.0; wire.delay]); channels * voices];
        }
    }

    let mut modules: Vec<Box<dyn Module>> = placed
        .iter()
        .map(|here| {
            // Built from what the planner builds from.
            let spec = calmsynth_engine::spec_to_build(document, ids[here.module], specs[here.module]);
            match here.half {
                Half::Voice => spec.build(&config, Numbering::all(here.voices)),
                Half::Whole => spec.build_whole(&config),
            }
        })
        .collect();
    // Where each input rests, told to its module's bodies that play for all voices, as the
    // engine tells them when a plan begins.
    for here in 0..placed.len() {
        for (port, own) in placed[here].document_ports.clone().into_iter().enumerate() {
            let Some(own) = own else { continue };
            let value = placed[here].rests[port].target();
            for other in 0..placed.len() {
                if placed[other].module == placed[here].module && !placed[other].per_voice {
                    modules[other].rest_moved(own, value);
                }
            }
        }
    }
    let buffers =
        |ports: &[usize], voices: usize| vec![[0.0; CHUNK]; ports.iter().sum::<usize>() * voices];
    let mut inputs: Vec<Vec<Buffer>> = placed
        .iter()
        .map(|placed| buffers(&placed.inputs, placed.voices))
        .collect();
    let mut outputs: Vec<Vec<Buffer>> = placed
        .iter()
        .map(|placed| buffers(&placed.outputs, placed.voices))
        .collect();
    let output = input_at(&placed, index_of(document.output()), 0)
        .expect("the output has an input")
        .0;

    // What may stand still (docs/engine/planning.md, section 9), found afresh here. A gate: a
    // choice for all voices, an option of it into a modulation of nothing else, whose minimum
    // and maximum nothing moves, with no delay multiplying a level that silences a sound, or
    // adding to one that nothing else adds to and nothing maps, which must rest at 0 as well.
    struct Gate {
        choice: usize,
        port: usize,
        modulation: usize,
        lowest: f32,
        scale: f32,
        level: Option<(usize, usize)>,
    }
    let mut gates: Vec<Gate> = Vec::new();
    // For each sound input, by its body and port, the gates that silence it.
    let mut silenced: Vec<((usize, usize), usize)> = Vec::new();
    for wire in &wires {
        let ((modulation, out), (body, level)) = (wire.from, wire.to);
        if wire.delay != 0 || out != 0 {
            continue;
        }
        let level_rest = match wire.combines {
            Combines::Multiplies => None,
            Combines::Adds => {
                let others_add = wires.iter().any(|other| {
                    other.to == wire.to && other.combines == Combines::Adds && other.from != wire.from
                });
                if others_add || placed[body].maps[level] != Map::Nothing {
                    continue;
                }
                Some((body, level))
            }
        };
        let Some(own) = placed[body].document_ports[level] else { continue };
        let Some(sound) = specs[placed[body].module]
            .silences()
            .into_iter()
            .find(|&(level, _)| level == own)
            .and_then(|(_, sound)| input_at(&placed, placed[body].module, sound))
        else {
            continue;
        };
        let Some(made) = specs[placed[modulation].module].as_modulation() else { continue };
        if sound.0 != body {
            continue;
        }
        let into: Vec<&Wire> = wires.iter().filter(|other| other.to.0 == modulation).collect();
        if into.len() != 1 || into[0].to.1 != 0 {
            continue;
        }
        let signal = into[0];
        let (choice, port) = signal.from;
        if signal.combines != Combines::Adds
            || signal.delay != 0
            || port == 0
            || placed[choice].per_voice
            || !specs[placed[choice].module].chunked()
        {
            continue;
        }
        let gate = gates
            .iter()
            .position(|gate| (gate.choice, gate.port, gate.modulation, gate.level) == (choice, port, modulation, level_rest))
            .unwrap_or_else(|| {
                gates.push(Gate { choice, port, modulation, lowest: made.lowest, scale: made.scale(), level: level_rest });
                gates.len() - 1
            });
        silenced.push((sound, gate));
    }
    // A body may stand still where none is on a cycle, it is not the output, and something hears
    // it; and every wire from it goes into a sound a gate silences or into a body that may.
    let reaches = |from: usize, to: usize| {
        let mut seen = vec![false; placed.len()];
        let mut stack = vec![from];
        while let Some(body) = stack.pop() {
            for wire in wires.iter().filter(|wire| wire.from.0 == body) {
                if wire.to.0 == to {
                    return true;
                }
                if !std::mem::replace(&mut seen[wire.to.0], true) {
                    stack.push(wire.to.0);
                }
            }
        }
        false
    };
    let gated = |to: (usize, usize)| -> Vec<usize> {
        silenced.iter().filter(|&&(sound, _)| sound == to).map(|&(_, gate)| gate).collect()
    };
    let mut may: Vec<bool> = (0..placed.len())
        .map(|body| {
            !gates.is_empty()
                && body != output
                && wires.iter().any(|wire| wire.from.0 == body)
                && !reaches(body, body)
        })
        .collect();
    loop {
        let cannot: Vec<usize> = (0..placed.len())
            .filter(|&body| {
                may[body]
                    && wires
                        .iter()
                        .any(|wire| wire.from.0 == body && gated(wire.to).is_empty() && !may[wire.to.0])
            })
            .collect();
        if cannot.is_empty() {
            break;
        }
        for body in cannot {
            may[body] = false;
        }
    }
    let chunked: Vec<usize> = (0..placed.len()).filter(|&body| specs[placed[body].module].chunked()).collect();
    let mut still = vec![false; placed.len()];

    // What is being played, in each group.
    let mut groups: Vec<Played_> = settings
        .iter()
        .map(|settings| {
            let running = settings.running();
            let hold = (settings.release_hold() * config.sample_rate).round() as usize;
            let poly_glide = settings.poly_glide();
            Played_ {
                played: pedalled(&hold_back(played, hold)),
                polyphony: settings.polyphony,
                running,
                limit: settings.voices(),
                held: settings.held,
                spares: settings.spares,
                fade_length: calmsynth_engine::polyphony::fade_samples(settings.fade_time(), config.sample_rate),
                old_notes: settings.old_notes(),
                glide: settings.glide,
                legato: (settings.polyphony == Polyphony::MonoGlide).then_some(settings.glide),
                gliding: !settings.polyphony.is_mono() && poly_glide.mode != SmartGlide::Off,
                rules: ChordRules {
                    window: (poly_glide.window * config.sample_rate).round() as u64,
                    mode: poly_glide.mode,
                    glide: settings.glide,
                    sample_rate: config.sample_rate,
                },
                sounding: Vec::new(),
                notes: vec![Note::NONE; running],
                keys: vec![0u8; running],
                began: vec![0usize; running],
                fades: vec![None; running],
                pressed: 0,
                global: [Note::NONE],
                mono: Mono::new(),
                mono_voice: 0,
                gliders: vec![Glider::new(); running],
                chords: Chords::new(),
                heard_up: [false; 256],
                presses: 0,
            }
        })
        .collect();
    let mut pedal = false;
    let mut macros = [0.0f32; MACROS];
    let mut pace = 1.0f32;
    // The keys held, as MIDI notes gives them: a channel for each key, played as played, before
    // any group's release hold or the pedal; their notes numbered over every key from 1.
    let notes_group = (!sources.is_empty()).then_some(group_keys.len());
    let mut keys = Lanes {
        sounding: Vec::new(),
        notes: vec![Note::NONE; 128],
        began: vec![0; 128],
        fades: vec![None; 128],
        number: 0,
        pressed: 0,
    };

    let mut rendered = [Vec::with_capacity(samples), Vec::with_capacity(samples)];
    for time in 0..samples {
        if time % CHUNK == 0 {
            // Where a chunk begins, choices turn, and what nothing hears stands still: the
            // greatest set of bodies that may whose every wire goes into a sound a closed gate
            // silences or into another of the set. One heard again forgets what it held.
            for &body in &chunked {
                modules[body].chunk_begins();
            }
            let closed: Vec<bool> = gates
                .iter()
                .map(|gate| {
                    let rests = &placed[gate.modulation].rests;
                    let (minimum, maximum) = (&rests[1], &rests[2]);
                    let level_rests = gate.level.is_none_or(|(body, level)| {
                        let rest = &placed[body].rests[level];
                        !rest.moving() && rest.target() == 0.0
                    });
                    level_rests
                        && !minimum.moving()
                        && !maximum.moving()
                        && modules[gate.choice].held(gate.port).is_some_and(|held| {
                            Modulation::gives(gate.lowest, gate.scale, held, minimum.target(), maximum.target()) == 0.0
                        })
                })
                .collect();
            let mut now = may.clone();
            loop {
                let heard: Vec<usize> = (0..placed.len())
                    .filter(|&body| {
                        now[body]
                            && wires.iter().any(|wire| {
                                wire.from.0 == body
                                    && !now[wire.to.0]
                                    && !gated(wire.to).iter().any(|&gate| closed[gate])
                            })
                    })
                    .collect();
                if heard.is_empty() {
                    break;
                }
                for body in heard {
                    now[body] = false;
                }
            }
            for body in 0..placed.len() {
                if still[body] && !now[body] {
                    modules[body].forget();
                }
            }
            still = now;
            for (group, here) in groups.iter_mut().enumerate() {
                let before = here.sounding.clone();
                let (fades, notes, fade_length) = (&here.fades, &here.notes, here.fade_length);
                here.sounding.retain(|&voice| {
                    if let Some(done) = fades[voice] {
                        return done < fade_length;
                    }
                    notes[voice].gate
                        || (0..placed.len()).any(|module| {
                            placed[module].per_voice
                                && placed[module].group == group
                                && !still[module]
                                && modules[module].holds(voice)
                        })
                });
                // A voice let go has its modules told, so that what rings in them is stilled.
                for voice in before.into_iter().filter(|voice| !here.sounding.contains(voice)) {
                    for module in (0..placed.len()).filter(|&module| placed[module].per_voice && placed[module].group == group) {
                        modules[module].voice_ended(voice);
                    }
                }
                for voice in 0..here.running {
                    if !here.sounding.contains(&voice) {
                        here.fades[voice] = None;
                    }
                }
                if here.polyphony.is_mono() {
                    here.mono.advance();
                    here.notes[here.mono_voice].frequency = here.mono.frequency();
                    here.global[0].frequency = here.notes[here.mono_voice].frequency;
                }
            }
        }
        for event in played.iter().filter(|event| event.at == time) {
            match event.played {
                Played::Pressed { key, velocity } => {
                    let lane = usize::from(key & 0x7F);
                    let first = keys.sounding.is_empty();
                    keys.number = if keys.number >= (1 << 24) - 1 { 1 } else { keys.number + 1 };
                    keys.notes[lane] = Note {
                        frequency: frequency_of_key(key),
                        key,
                        velocity,
                        gate: true,
                        pedal,
                        lane: key,
                        number: keys.number,
                        wheel: document.wheel_start(),
                        ..Note::NONE
                    };
                    if !keys.sounding.contains(&lane) {
                        keys.sounding.push(lane);
                        keys.sounding.sort_unstable();
                    }
                    keys.began[lane] = keys.pressed;
                    keys.pressed += 1;
                    if let Some(group) = notes_group {
                        for module in (0..placed.len()).filter(|&module| placed[module].per_voice && placed[module].group == group) {
                            modules[module].note_on_at(lane, first, time as u64, 0);
                        }
                    }
                }
                Played::Released { key } => {
                    let lane = usize::from(key & 0x7F);
                    if let Some(place) = keys.sounding.iter().position(|&other| other == lane) {
                        keys.sounding.remove(place);
                        keys.notes[lane].gate = false;
                        if let Some(group) = notes_group {
                            for module in (0..placed.len()).filter(|&module| placed[module].per_voice && placed[module].group == group) {
                                modules[module].voice_ended(lane);
                            }
                        }
                    }
                }
                Played::Pedal { down } => {
                    for note in &mut keys.notes {
                        note.pedal = down;
                    }
                }
                _ => {}
            }
        }
        for (group, here) in groups.iter_mut().enumerate() {
            // What is to be done at this sample, in order: where a chunk begins, what the chord
            // asks once the voices have moved on; then what was played.
            let mut work: VecDeque<Work> = VecDeque::new();
            if time % CHUNK == 0 && here.gliding {
                for &voice in &here.sounding {
                    here.gliders[voice].advance();
                    here.notes[voice].frequency = here.gliders[voice].frequency();
                }
                let view = View {
                    sounding: &here.sounding,
                    fades: &here.fades,
                    notes: &here.notes,
                    keys: &here.keys,
                    gliders: &here.gliders,
                    let_go: &[false; 256],
                };
                work.extend(here.chords.tick(&view).iter().map(Work::from));
            }
            work.extend(
                here.played
                    .iter()
                    .filter(|event| event.at == time)
                    .map(|event| Work::Played(event.played)),
            );
            // What on the way to a voice of this group is to be forgotten, and the bodies told
            // of a note, are told below for its own bodies and, for the patch's own group, the
            // global ones.
            let told: Vec<bool> = (0..placed.len())
                .map(|module| if placed[module].per_voice { placed[module].group == group } else { group == 0 })
                .collect();
            while let Some(item) = work.pop_front() {
                // A note begun from a pitch: where it sets out, and the place the chord is told of.
                let mut begun = None;
                let (played, through_chord) = match item {
                    Work::Played(played) => {
                        match played {
                            Played::Pressed { key, .. } => here.heard_up[usize::from(key)] = false,
                            Played::Released { key } => here.heard_up[usize::from(key)] = true,
                            _ => {}
                        }
                        (played, here.gliding)
                    }
                    Work::Start { key, velocity } => (Played::Pressed { key, velocity }, false),
                    Work::Begin {
                        key,
                        velocity,
                        glider,
                        slot,
                    } => {
                        begun = Some((glider, slot));
                        (Played::Pressed { key, velocity }, false)
                    }
                    Work::Take { voice, key, fresh } => {
                        here.gliders[voice].glide_to(key, &here.glide, config.sample_rate);
                        here.keys[voice] = key;
                        here.notes[voice].key = key;
                        here.notes[voice].frequency = here.gliders[voice].frequency();
                        here.global[0] = Note {
                            frequency: frequency_of_key(key),
                            key,
                            velocity: here.notes[voice].velocity,
                            gate: true,
                            pedal,
                            wheel: document.wheel_start(),
                            ..Note::NONE
                        };
                        if fresh {
                            for module in (0..placed.len()).filter(|&module| told[module]) {
                                let voice = if placed[module].per_voice { voice } else { 0 };
                                modules[module].note_moved(voice);
                            }
                        }
                        continue;
                    }
                };
                if through_chord {
                    match played {
                        Played::Pressed { key, velocity } => {
                            let mut let_go = up_at_presses[here.presses];
                            here.presses += 1;
                            for (up, heard) in let_go.iter_mut().zip(here.heard_up) {
                                *up &= !heard;
                            }
                            let view = View {
                                sounding: &here.sounding,
                                fades: &here.fades,
                                notes: &here.notes,
                                keys: &here.keys,
                                gliders: &here.gliders,
                                let_go: &let_go,
                            };
                            let moves = here.chords.press(time as u64, key, velocity, &here.rules, &view);
                            for (at, change) in moves.iter().enumerate() {
                                work.insert(at, Work::from(change));
                            }
                            continue;
                        }
                        Played::Released { key } => here.chords.release(key),
                        Played::Macro { .. }
                        | Played::Rest { .. }
                        | Played::Pedal { .. }
                        | Played::Tempo { .. }
                        | Played::Controller { .. }
                        | Played::Bend { .. }
                        | Played::Aftertouch { .. }
                        | Played::KeyPressure { .. } => {}
                    }
                }
                let event = Event { at: time, played };
                // A mono group: a note begun or ended is played as poly plays it; a move is played
                // here.
                let change = match event.played {
                    Played::Pressed { key, velocity } if here.polyphony.is_mono() => {
                        Some(here.mono.press(key, velocity, here.legato.as_ref(), config.sample_rate))
                    }
                    Played::Released { key } if here.polyphony.is_mono() => {
                        Some(here.mono.release(key, here.legato.as_ref(), config.sample_rate))
                    }
                    _ => None,
                };
                let played = match change {
                    None => event.played,
                    Some(MonoChange::Begin { key, velocity }) => Played::Pressed { key, velocity },
                    Some(MonoChange::End) => Played::Released { key: here.keys[here.mono_voice] },
                    Some(MonoChange::Nothing) => continue,
                    Some(MonoChange::Move {
                        key,
                        velocity,
                        retrigger: true,
                    }) => Played::Pressed { key, velocity },
                    Some(MonoChange::Move { key, .. }) => {
                        let voice = here.mono_voice;
                        here.keys[voice] = key;
                        here.notes[voice].key = key;
                        here.notes[voice].frequency = here.mono.frequency();
                        for module in (0..placed.len()).filter(|&module| told[module]) {
                            let voice = if placed[module].per_voice { voice } else { 0 };
                            modules[module].note_moved(voice);
                        }
                        here.global[0] = here.notes[voice];
                        continue;
                    }
                };
                match played {
                    Played::Pressed { key, velocity } => {
                        let Played_ { sounding, notes, keys, began, fades, .. } = here;
                        let first = !sounding.iter().any(|&voice| notes[voice].gate);
                        let is_held = |voice: usize, fades: &[Option<u32>], notes: &[Note]| fades[voice].is_none() && notes[voice].gate;
                        let is_ringing = |voice: usize, fades: &[Option<u32>], notes: &[Note]| fades[voice].is_none() && !notes[voice].gate;
                        // Its place among the notes, before any is let go or taken for it.
                        let held_order = (sounding.iter().filter(|&&v| is_held(v, fades, notes)).count() + 1) as f32;
                        let sounding_order = (sounding.iter().filter(|&&v| fades[v].is_none()).count() + 1) as f32;
                        if let Some(most) = here.held {
                            loop {
                                let held: Vec<usize> = sounding.iter().copied().filter(|&v| is_held(v, fades, notes)).collect();
                                if held.len() < most {
                                    break;
                                }
                                let oldest = *held.iter().min_by_key(|&&voice| began[voice]).unwrap();
                                notes[oldest].gate = false;
                            }
                        }
                        let held: Vec<usize> = sounding.iter().copied().filter(|&v| is_held(v, fades, notes)).collect();
                        if held.len() >= here.limit {
                            let taken = *held.iter().min_by_key(|&&voice| began[voice]).unwrap();
                            notes[taken].gate = false;
                            if here.old_notes == OldNotes::FadeOut {
                                fades[taken] = Some(0);
                            }
                        }
                        match here.old_notes {
                            OldNotes::FadeOut => {
                                for &voice in sounding.iter() {
                                    if is_ringing(voice, fades, notes) {
                                        fades[voice] = Some(0);
                                    }
                                }
                            }
                            OldNotes::RingOut => loop {
                                let ringing: Vec<usize> = sounding.iter().copied().filter(|&v| is_ringing(v, fades, notes)).collect();
                                if ringing.len() < here.spares {
                                    break;
                                }
                                let oldest = *ringing.iter().min_by_key(|&&voice| began[voice]).unwrap();
                                fades[oldest] = Some(0);
                            },
                        }
                        let voice = (0..here.running)
                            .find(|voice| !sounding.contains(voice))
                            .unwrap_or_else(|| {
                                let fading = sounding.iter().filter(|&&voice| fades[voice].is_some());
                                match fading.min_by_key(|&&voice| began[voice]) {
                                    Some(&voice) => voice,
                                    None => *sounding
                                        .iter()
                                        .min_by_key(|&&voice| began[voice])
                                        .expect("a patch has at least one voice"),
                                }
                            });
                        fades[voice] = None;
                        if !sounding.contains(&voice) {
                            sounding.push(voice);
                            sounding.sort_unstable();
                        }
                        notes[voice] = Note {
                            frequency: frequency_of_key(key),
                            key,
                            velocity,
                            gate: true,
                            pedal,
                            random: random_of(random_place(seed, here.pressed as u64)),
                            random_2: random_of(random_place(seed, here.pressed as u64) ^ SECOND_RANDOM),
                            held_order,
                            sounding_order,
                            wheel: document.wheel_start(),
                            ..Note::NONE
                        };
                        here.gliders[voice].jump(key);
                        keys[voice] = key;
                        began[voice] = here.pressed;
                        here.pressed += 1;
                        if here.polyphony.is_mono() {
                            here.mono_voice = voice;
                            here.notes[voice].frequency = here.mono.frequency();
                        }
                        here.global[0] = here.notes[voice];
                        if let Some((glider, slot)) = begun {
                            here.gliders[voice] = glider;
                            here.notes[voice].frequency = glider.frequency();
                            if let Some(slot) = slot {
                                here.chords.began(slot, voice);
                            }
                        }
                        for module in (0..placed.len()).filter(|&module| told[module]) {
                            let voice = if placed[module].per_voice { voice } else { 0 };
                            modules[module].note_on_at(voice, first, time as u64, 0);
                        }
                        // What was on its way to the voice belonged to the note before.
                        for wire in wires.iter_mut().filter(|wire| wire.voiced && placed[wire.to.0].group == group) {
                            let voices = here.running;
                            for queue in wire.on_the_way.iter_mut().skip(voice).step_by(voices) {
                                *queue = VecDeque::from(vec![0.0; wire.delay]);
                            }
                        }
                    }
                    Played::Released { key } => {
                        for &voice in &here.sounding {
                            if here.keys[voice] == key {
                                here.notes[voice].gate = false;
                            }
                        }
                    }
                    // What is the patch's, and not a group's, is heard once, from the patch's own
                    // group's stream, which has it where every other has.
                    Played::Macro { index, value } if group == 0 => {
                        if index < MACROS {
                            macros[index] = value.clamp(0.0, 1.0);
                        }
                    }
                    Played::Rest { input, value } if group == 0 => {
                        if let Some(module) = ids.iter().position(|&id| id == input.module) {
                            if let Some((body, port)) = input_at(&placed, module, input.port) {
                                let length = if placed[body].steps[port] { 1 } else { rest_glide_samples(config.sample_rate) };
                                placed[body].rests[port].set(value, length);
                                for other in 0..placed.len() {
                                    if placed[other].module == module && !placed[other].per_voice {
                                        modules[other].rest_moved(input.port, value);
                                    }
                                }
                            }
                        }
                    }
                    Played::Pedal { down } => {
                        pedal = down;
                        for note in here.notes.iter_mut().chain(here.global.iter_mut()) {
                            note.pedal = down;
                        }
                    }
                    Played::Tempo { bpm } if group == 0 => {
                        if let Some(now) = pace_of(bpm) {
                            pace = now;
                        }
                    }
                    Played::Macro { .. }
                    | Played::Rest { .. }
                    | Played::Tempo { .. }
                    | Played::Controller { .. }
                    | Played::Bend { .. }
                    | Played::Aftertouch { .. }
                    | Played::KeyPressure { .. } => {}
                }
                here.global[0].gate = here.sounding.iter().any(|&voice| here.notes[voice].gate);
            }
        }

        // The sounding voice of each group whose note began last.
        // Each group's voices, and then the keys' channels, as the bodies hear them: sounding,
        // their notes, their fades, and the newest.
        let views: Vec<View_<'_>> = groups
            .iter()
            .map(|here| View_ {
                sounding: &here.sounding,
                notes: &here.notes,
                fades: &here.fades,
                fade_length: here.fade_length,
                newest: here.sounding.iter().copied().max_by_key(|&voice| here.began[voice]).into_iter().collect(),
            })
            .chain(notes_group.map(|_| View_ {
                sounding: &keys.sounding,
                notes: &keys.notes,
                fades: &keys.fades,
                fade_length: 1,
                newest: keys.sounding.iter().copied().max_by_key(|&lane| keys.began[lane]).into_iter().collect(),
            }))
            .collect();
        let global = groups[0].global;
        for &module in &order {
            let here = &placed[module];
            let group = &views[here.group];
            let advancing: &[usize] = if here.per_voice { group.sounding } else { &[0] };
            let heard: &[Note] = if here.per_voice { group.notes } else { &global };
            for (port, &channels) in here.inputs.iter().enumerate() {
                for channel in 0..channels {
                    let first = here.input_firsts[port] + channel * here.voices;
                    for &voice in advancing {
                        inputs[module][first + voice][0] = here.rests[port].ahead(0);
                    }
                    // Those that add, in the order they were made, then the map, and then those that
                    // multiply.
                    for combines in [Combines::Adds, Combines::Multiplies] {
                        if combines == Combines::Multiplies {
                            for &voice in advancing {
                                let sum = &mut inputs[module][first + voice][..1];
                                here.maps[port].apply(sum, &heard[voice]);
                            }
                        }
                        let arriving = wires.iter_mut().filter(|wire| {
                            wire.to == (module, port)
                                && wire.combines == combines
                                && wire.side.reaches(channel)
                        });
                        for wire in arriving {
                            let from = &placed[wire.from.0];
                            let made = &outputs[wire.from.0];
                            let of = (channel, channels);
                            let mut take_up = |voice: usize, brought: f32| {
                                let heard = &mut inputs[module][first + voice][0];
                                match combines {
                                    Combines::Adds => *heard += brought,
                                    Combines::Multiplies => *heard *= brought,
                                }
                            };
                            if wire.voiced {
                                for &voice in advancing {
                                    let brought = if wire.delay > 0 {
                                        wire.on_the_way[channel * here.voices + voice]
                                            .pop_front()
                                            .expect("a sample on the way")
                                    } else {
                                        one_voice(from, made, wire.from.1, of, voice)
                                    };
                                    take_up(voice, brought);
                                }
                                continue;
                            }
                            // One signal, made once whether or not there is a voice to hear it,
                            // and heard alike by every voice there is.
                            let brought = if wire.delay > 0 {
                                wire.on_the_way[channel]
                                    .pop_front()
                                    .expect("a sample on the way")
                            } else if from.per_voice {
                                let source = &views[from.group];
                                let voices = if wire.newest { &source.newest[..] } else { source.sounding };
                                all_voices(from, made, wire.from.1, of, voices, source.fades, source.fade_length)
                            } else {
                                one_voice(from, made, wire.from.1, of, 0)
                            };
                            for &voice in advancing {
                                take_up(voice, brought);
                            }
                        }
                    }
                    // Last, a time of a synced module brought to the host's tempo.
                    let factor = here.paces[port].factor(pace);
                    if here.paces[port] != Pace::Free {
                        for &voice in advancing {
                            inputs[module][first + voice][0] *= factor;
                        }
                    }
                }
            }

            // Standing still, a body gives out nothing.
            if still[module] {
                for buffer in &mut outputs[module] {
                    buffer[0] = 0.0;
                }
            }
            for &voice in advancing.iter().filter(|_| !still[module]) {
                modules[module].process(
                    &Voices::of_patch(&[voice], heard, &macros, group.sounding, group.notes),
                    Inputs::new(
                        &inputs[module],
                        Layout::new(&here.input_firsts, here.voices),
                        0,
                        1,
                    ),
                    Outputs::new(
                        &mut outputs[module],
                        Layout::new(&here.output_firsts, here.voices),
                        0,
                        1,
                    ),
                );
            }

            let made = &outputs[module];
            for wire in wires.iter_mut().filter(|wire| wire.from.0 == module) {
                if wire.delay == 0 {
                    continue;
                }
                let channels = placed[wire.to.0].inputs[wire.to.1];
                for channel in (0..channels).filter(|&channel| wire.side.reaches(channel)) {
                    let of = (channel, channels);
                    if wire.voiced {
                        for &voice in advancing {
                            let sample = one_voice(here, made, wire.from.1, of, voice);
                            wire.on_the_way[channel * here.voices + voice].push_back(sample);
                        }
                    } else if here.per_voice {
                        let voices = if wire.newest { &group.newest[..] } else { group.sounding };
                        let sample = all_voices(here, made, wire.from.1, of, voices, group.fades, group.fade_length);
                        wire.on_the_way[channel].push_back(sample);
                    } else {
                        let sample = one_voice(here, made, wire.from.1, of, 0);
                        wire.on_the_way[channel].push_back(sample);
                    }
                }
            }
        }
        for (channel, rendered) in rendered.iter_mut().enumerate() {
            rendered.push(inputs[output][channel][0]);
        }
        for here in &mut groups {
            for &voice in &here.sounding {
                if let Some(done) = &mut here.fades[voice] {
                    *done += 1;
                }
            }
        }
        for rest in placed.iter_mut().flat_map(|here| &mut here.rests) {
            rest.advance(1);
        }
    }
    rendered
}

/// Where an input of the document's is among the bodies: the body, and the port's place in it.
fn input_at(placed: &[Placed], module: usize, port: usize) -> Option<(usize, usize)> {
    placed.iter().enumerate().find_map(|(body, here)| {
        (here.module == module)
            .then(|| here.document_ports.iter().position(|&index| index == Some(port)))
            .flatten()
            .map(|place| (body, place))
    })
}

/// Where an output of the document's is among the bodies.
fn output_at(placed: &[Placed], module: usize, port: usize) -> Option<(usize, usize)> {
    placed.iter().enumerate().find_map(|(body, here)| {
        (here.module == module)
            .then(|| here.output_ports.iter().position(|&index| index == Some(port)))
            .flatten()
            .map(|place| (body, place))
    })
}

/// What one voice of an output port brings to one channel of an input. `channels` is the
/// channel of the input and how many it has.
fn one_voice(
    from: &Placed,
    made: &[Buffer],
    port: usize,
    channels: (usize, usize),
    voice: usize,
) -> f32 {
    let of = |channel: usize| made[from.output_firsts[port] + channel * from.voices + voice][0];
    match (from.outputs[port], channels) {
        (1, _) => of(0),
        (_, (channel, 2)) => of(channel),
        (made, (channel, heard)) if made == heard => of(channel),
        _ => (of(0) + of(1)) * 0.5,
    }
}

/// What the sounding voices of an output port bring together, added in the order of their
/// numbers, a fading voice brought down to its place on the line from full to silence.
fn all_voices(
    from: &Placed,
    made: &[Buffer],
    port: usize,
    channels: (usize, usize),
    sounding: &[usize],
    fades: &[Option<u32>],
    fade_length: u32,
) -> f32 {
    let mut sum = 0.0;
    for &voice in sounding {
        let mut one = one_voice(from, made, port, channels, voice);
        if let Some(done) = fades[voice] {
            one *= if done >= fade_length {
                0.0
            } else {
                // Down half a cosine, from just below full to nothing at the last sample.
                0.5 + 0.5 * libm::cosf(std::f32::consts::PI * (done + 1) as f32 / fade_length as f32)
            };
        }
        sum += one;
    }
    sum
}

/// For each key pressed, in order, which keys are up as it is pressed, as played and before any
/// release is held back or kept, the key pressed itself down.
fn up_at_presses(played: &[Event]) -> Vec<[bool; 256]> {
    let mut up = [false; 256];
    let mut at_presses = Vec::new();
    for event in played {
        match event.played {
            Played::Pressed { key, .. } => {
                up[usize::from(key)] = false;
                at_presses.push(up);
            }
            Played::Released { key } => up[usize::from(key)] = true,
            _ => {}
        }
    }
    at_presses
}

/// What is played with each key's release held back by `hold` samples, as the patch hears it: a
/// key pressed again while its release is held back has the release then, just before; releases
/// due at one time come in the order of their keys, and before anything played at that time.
fn hold_back(played: &[Event], hold: usize) -> Vec<Event> {
    if hold == 0 {
        return played.to_vec();
    }
    let mut heard = Vec::new();
    let mut pending: Vec<(usize, u8)> = Vec::new();
    let due_by = |time: usize, pending: &mut Vec<(usize, u8)>, heard: &mut Vec<Event>| {
        pending.sort_unstable();
        while let Some(&(due, key)) = pending.first().filter(|&&(due, _)| due <= time) {
            pending.remove(0);
            heard.push(Event {
                at: due,
                played: Played::Released { key },
            });
        }
    };
    for event in played {
        due_by(event.at, &mut pending, &mut heard);
        match event.played {
            Played::Released { key } => {
                pending.retain(|&(_, waiting)| waiting != key);
                pending.push((event.at + hold, key));
            }
            Played::Pressed { key, .. } => {
                let before = pending.len();
                pending.retain(|&(_, waiting)| waiting != key);
                if pending.len() < before {
                    heard.push(Event {
                        at: event.at,
                        played: Played::Released { key },
                    });
                }
                heard.push(*event);
            }
            Played::Macro { .. } | Played::Rest { .. } | Played::Pedal { .. } | Played::Tempo { .. } => {
                heard.push(*event)
            }
            // The wheels and pressures do not change the graph's consequences, and are held by
            // the engine's own tests (docs/testing.md, section 1).
            Played::Controller { .. }
            | Played::Bend { .. }
            | Played::Aftertouch { .. }
            | Played::KeyPressure { .. } => {}
        }
    }
    due_by(usize::MAX, &mut pending, &mut heard);
    heard
}

/// What is played with the sustain pedal between the keys and the patch, as the patch hears it:
/// a release while the pedal is down is kept; a key pressed again while its release is kept has
/// the release then, just before; and the pedal coming up is followed, at its sample, by every
/// release kept, in the order of the keys. A pedal already where it is put changes nothing.
fn pedalled(played: &[Event]) -> Vec<Event> {
    let mut heard = Vec::new();
    let mut down = false;
    let mut kept = [false; 256];
    for event in played {
        match event.played {
            Played::Released { key } if down => kept[usize::from(key)] = true,
            Played::Pressed { key, .. } => {
                if std::mem::take(&mut kept[usize::from(key)]) {
                    heard.push(Event {
                        at: event.at,
                        played: Played::Released { key },
                    });
                }
                heard.push(*event);
            }
            Played::Pedal { down: now } => {
                if now == down {
                    continue;
                }
                down = now;
                heard.push(*event);
                if !down {
                    for key in 0..=u8::MAX {
                        if std::mem::take(&mut kept[usize::from(key)]) {
                            heard.push(Event {
                                at: event.at,
                                played: Played::Released { key },
                            });
                        }
                    }
                }
            }
            _ => heard.push(*event),
        }
    }
    heard
}

/// The keys' channels as the reference plays them.
struct Lanes {
    sounding: Vec<usize>,
    notes: Vec<Note>,
    began: Vec<usize>,
    fades: Vec<Option<u32>>,
    number: u32,
    pressed: usize,
}

/// What a body hears of its group's voices or the keys' channels at a sample.
struct View_<'a> {
    sounding: &'a [usize],
    notes: &'a [Note],
    fades: &'a [Option<u32>],
    fade_length: u32,
    newest: Vec<usize>,
}

/// One group of voices as the reference plays it: what is played as it hears it, its settings,
/// and its voices.
struct Played_ {
    played: Vec<Event>,
    polyphony: Polyphony,
    running: usize,
    limit: usize,
    held: Option<usize>,
    spares: usize,
    fade_length: u32,
    old_notes: OldNotes,
    glide: calmsynth_engine::polyphony::Glide,
    legato: Option<calmsynth_engine::polyphony::Glide>,
    gliding: bool,
    rules: ChordRules,
    sounding: Vec<usize>,
    notes: Vec<Note>,
    keys: Vec<u8>,
    began: Vec<usize>,
    /// How far into its fade each taken voice is.
    fades: Vec<Option<u32>>,
    pressed: usize,
    global: [Note; 1],
    mono: Mono,
    /// The voice a mono note is in: each begun or retriggered takes its own.
    mono_voice: usize,
    /// Smart poly glide: each voice's pitch, and the chords, played through the one Chords of
    /// polyphony.rs as the engine plays them.
    gliders: Vec<Glider>,
    chords: Chords,
    /// For each key, whether the group has heard its release since it was last pressed; and how
    /// many keys have been pressed, for `up_at_presses`.
    heard_up: [bool; 256],
    presses: usize,
}

/// Something to be done at a sample: what was played, or what a chord asks.
enum Work {
    Played(Played),
    Take { voice: usize, key: u8, fresh: bool },
    Start { key: u8, velocity: f32 },
    Begin { key: u8, velocity: f32, glider: Glider, slot: Option<usize> },
}

impl From<ChordMove> for Work {
    fn from(change: ChordMove) -> Self {
        match change {
            ChordMove::Take { voice, key, fresh } => Self::Take { voice, key, fresh },
            ChordMove::Start { key, velocity } => Self::Start { key, velocity },
            ChordMove::Begin {
                key,
                velocity,
                glider,
                slot,
            } => Self::Begin {
                key,
                velocity,
                glider,
                slot,
            },
        }
    }
}

/// What a chord sees of the reference's voices.
struct View<'a> {
    sounding: &'a [usize],
    fades: &'a [Option<u32>],
    notes: &'a [Note],
    keys: &'a [u8],
    gliders: &'a [Glider],
    let_go: &'a [bool; 256],
}

impl ChordVoices for View<'_> {
    fn count(&self) -> usize {
        self.gliders.len()
    }

    fn held(&self, voice: usize) -> bool {
        self.sounding.contains(&voice) && self.fades[voice].is_none() && self.notes[voice].gate
    }

    fn let_go(&self, voice: usize) -> bool {
        self.let_go[usize::from(self.keys[voice])]
    }

    fn glider(&self, voice: usize) -> Glider {
        self.gliders[voice]
    }
}
