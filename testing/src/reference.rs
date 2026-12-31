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
use calmsynth_engine::modules::{Modulation, NoteSignals};
use calmsynth_engine::polyphony::{
    ChordMove, ChordRules, ChordVoices, Chords, Glider, Mono, MonoChange, OldNotes, Polyphony, SmartGlide,
};
use calmsynth_engine::{
    Buffer, CHUNK, Combines, Copies, Document, EngineConfig, Event, Half, Inputs, Layout, MACROS, Map, Module,
    ModuleSpec, Note, NoteSeed, Numbering, Outputs, Pace, Played, Rest, SECOND_RANDOM, Side, Voices, body_ports,
    half_ports, pace_of, random_of, random_place, rest_glide_samples,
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
    /// input in turn, a queue, or a queue for each voice where the wire is voiced or by note.
    on_the_way: Vec<VecDeque<f32>>,
    /// Whether it goes from what is copied for a source's notes into a group's voices, each
    /// voice hearing its note's channel while its note holds it (docs/engine/voices.md, section
    /// 2.3); and what each voice, of each channel in turn, last heard so.
    by_note: bool,
    held: Vec<f32>,
    /// Whether, by note, it runs from before a group that plays its cables' notes into after it,
    /// so that what goes on its way to a voice is put there as the voice takes it up.
    early: bool,
    /// Into a stack's block of inputs for the source it comes from, at once: the block, each of
    /// the stack's channels carrying a note of it hearing the source's channel it carries.
    block: Option<usize>,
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
    /// For each port, how many channels it has; and how many of them are one phase, all of them
    /// but within an oversampled flow (docs/engine/flows.md, section 9), where each of the
    /// host's samples carries the zone's, phase by phase.
    inputs: Vec<usize>,
    outputs: Vec<usize>,
    input_bases: Vec<usize>,
    output_bases: Vec<usize>,
    /// Where each input rests, moving where a rest was set while playing.
    rests: Vec<Rest>,
    /// Whether each input hears a rest set at once.
    steps: Vec<bool>,
    maps: Vec<Map>,
    /// How each input follows the host's tempo.
    paces: Vec<Pace>,
    input_firsts: Vec<usize>,
    output_firsts: Vec<usize>,
    /// The spec of a body of the module's minimixer, which it is played by in place of the
    /// module's.
    mixer: Option<std::sync::Arc<dyn ModuleSpec>>,
    /// How many times the host's rate it is built at, and its ports so laid out.
    factor: usize,
    ports: calmsynth_engine::HalfPorts,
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
    render_one_sample_at_a_time_with_input(document, config, samples, played, &[])
}

/// FOR TESTS ONLY. As [`render_one_sample_at_a_time`], with what the host sends in, each
/// channel's samples from the start, for the host input module.
pub fn render_one_sample_at_a_time_with_input(
    document: &Document,
    config: EngineConfig,
    samples: usize,
    played: &[Event],
    input: &[&[f32]],
) -> [Vec<f32>; 2] {
    let host_input = calmsynth_engine::HostInput { start: 0, channels: input };
    // A note its host numbered is its key here, which is the same wherever no two notes hold
    // one key at once; where they do is held by the engine's own tests (docs/testing.md,
    // section 1).
    let played = &played
        .iter()
        .map(|event| Event {
            at: event.at,
            played: match event.played {
                Played::PressedNote { key, velocity, .. } => Played::Pressed { key, velocity },
                Played::ReleasedNote { key, .. } => Played::Released { key },
                played => played,
            },
        })
        .collect::<Vec<_>>()[..];
    let up_at_presses = up_at_presses(played);
    // Metamodules, a warper played by connections to what it governs, as the planner has them.
    let warped = document.with_metas();
    let document = warped.as_ref().unwrap_or(document);
    // Autostacks, each module stacked so many modules, as the planner has them.
    let stacked = document.with_stacks();
    let document = stacked.as_ref().unwrap_or(document);
    // Chains of partials, each one hidden module, as the planner has them.
    let chained = document.with_partials();
    let document = chained.as_ref().unwrap_or(document);
    // Oversampled flows: a crossing between every two modules at two rates, as the planner has
    // them, and every body within a flow laid out and built at its rate.
    let zoned = document.with_zones();
    let document = zoned.as_ref().unwrap_or(document);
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
    let notes_group = sources
        .iter()
        .position(|&source| document.module(source).is_some_and(|spec| spec.plays_keys()))
        .map(|place| group_keys.len() + place);
    // The sums that hear sound that is already one signal, each of which has a body more for it,
    // global: a gain it goes through once (engine/src/modules/core/voice_sum.rs).
    let joined = document.connections_played();
    let as_one = document.played_as_one(&joined);
    let hears_one = |id: &calmsynth_engine::ModuleId| {
        joined.iter().zip(&as_one).any(|((_, _, connection), &as_one)| as_one && connection.to.module == *id)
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
        // A minimixer in use is two bodies more, before the module and after, each per voice as
        // the half of the module it joins is.
        let mixer = document.minimixer_in_use(*id);
        let voiced_at =
            |half: Half| if spec.link_channels() > 0 { half == Half::Voice } else { settled.contains_key(id) };
        let mut bodies: Vec<(Half, bool, Option<std::sync::Arc<dyn ModuleSpec>>)> = Vec::new();
        let past = spec.link_channels() == 0 && hears_one(id);
        if let Some((port, _)) = mixer.as_ref().and_then(|mixer| mixer.input) {
            let spec = mixer.as_ref().expect("the minimixer").spec(Half::MixerIn);
            bodies.push((Half::MixerIn, voiced_at(specs[module].inputs()[port].half), Some(spec)));
        }
        bodies.extend(halves.iter().map(|&(half, per_voice)| (half, per_voice, None)));
        if let Some((port, _)) = mixer.as_ref().and_then(|mixer| mixer.output) {
            let spec = mixer.as_ref().expect("the minimixer").spec(Half::MixerOut);
            bodies.push((Half::MixerOut, voiced_at(specs[module].outputs()[port].half), Some(spec)));
        }
        // The sum's body for sound that is already one signal comes last, so that the sum's
        // amplitude and dB are found in its voice body.
        if past {
            bodies.push((Half::Whole, false, None));
        }
        let factor = document.zone_factor(*id);
        for (half, per_voice, mixer_spec) in bodies {
            let past = past && half == Half::Whole;
            let mut ports = if past {
                calmsynth_engine::modules::SummedVoices::past_ports(*spec)
            } else {
                body_ports(*spec, half, mixer.as_ref())
            };
            calmsynth_engine::zones::widen(&mut ports, factor);
            let voices = if per_voice { channels(group) } else { 1 };
            let inputs: Vec<usize> = ports.inputs.iter().map(|input| input.signal.channels()).collect();
            let outputs: Vec<usize> = ports.outputs.iter().map(|output| output.signal.channels()).collect();
            placed.push(Placed {
                module,
                half,
                per_voice,
                group,
                // Where the voices are summed: the sum's own body, or where its minimixer's
                // output is in use the body after it, which is where its sound then leaves; into
                // that body the sum's sound goes voice for voice.
                sums: spec.sums_voices()
                    && !past
                    && if mixer.as_ref().is_some_and(|mixer| mixer.output.is_some()) {
                        half == Half::MixerOut
                    } else {
                        mixer_spec.is_none()
                    },
                voices,
                rests: ports
                    .input_index
                    .iter()
                    .map(|&index| {
                        Rest::at(match index {
                            Some(index) => document.rest(id.port(index)).expect("the document's own input"),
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
                        Some(_) if input.pace() == Pace::Beats => Pace::Beats,
                        Some(_) if document.tempo_synced(*id) == Some(true) => input.pace(),
                        _ => Pace::Free,
                    })
                    .collect(),
                input_firsts: Layout::firsts(inputs.iter().copied(), voices),
                output_firsts: Layout::firsts(outputs.iter().copied(), voices),
                input_bases: ports.inputs.iter().map(|input| input.signal.base()).collect(),
                output_bases: ports.outputs.iter().map(|output| output.signal.base()).collect(),
                factor,
                ports: ports.clone(),
                inputs,
                outputs,
                // The sum's amplitude and dB are found in its voice body; the other only rests
                // where they do.
                document_ports: if past { vec![None; ports.input_index.len()] } else { ports.input_index },
                output_ports: ports.output_index,
                mixer: mixer_spec,
            });
        }
    }
    let index_of = |id| ids.iter().position(|&other| other == id).expect("a module");
    // A sum's body for sound that is already one signal: the whole body of a module of one half.
    let past_of = |module: usize| {
        placed
            .iter()
            .position(|here| here.module == module && here.half == Half::Whole && specs[module].link_channels() == 0)
    };
    let wire_of = |from: (usize, usize), to: (usize, usize), side: Side, delayed: bool, combines: Combines| Wire {
        from,
        to,
        side,
        delayed,
        delay: 0,
        combines,
        // Voice for voice within a group; from one group's voices into another's, or into
        // a module that hears its own voices as one, as into a global module, and heard by
        // every voice.
        voiced: placed[from.0].gives_voices()
            && placed[to.0].per_voice
            && placed[from.0].group == placed[to.0].group
            && !specs[placed[to.0].module].hears_its_voices_as_one(),
        newest: placed[from.0].gives_voices()
            && (!placed[to.0].per_voice
                || placed[from.0].group != placed[to.0].group
                || specs[placed[to.0].module].hears_its_voices_as_one())
            && (specs[placed[from.0].module].is_modulation() || specs[placed[from.0].module].governs().is_some()),
        on_the_way: Vec::new(),
        by_note: placed[from.0].gives_voices()
            && placed[to.0].per_voice
            && placed[from.0].group >= group_keys.len()
            && placed[to.0].group < group_keys.len(),
        held: Vec::new(),
        early: false,
        block: None,
    };
    let mut wires: Vec<Wire> = joined
        .iter()
        .zip(&as_one)
        .map(|((_, _, connection), &as_one)| {
            let from = output_at(&placed, index_of(connection.from.module), connection.from.port)
                .expect("an output of the document's");
            // Sound that is already one signal goes into the sum's body for it.
            let to = match past_of(index_of(connection.to.module)) {
                Some(past) if as_one => (past, 0),
                _ => input_at(&placed, index_of(connection.to.module), connection.to.port)
                    .expect("an input of the document's"),
            };
            wire_of(from, to, connection.side, connection.delayed, connection.combines)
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
                by_note: false,
                held: Vec::new(),
                early: false,
                block: None,
            });
        }
    }
    // The minimixers' hidden wires: from the body before into the module's first input for
    // sound, the dry from it into the body after, and the module's first output for sound into
    // that.
    for (module, id) in ids.iter().enumerate() {
        let Some(mixer) = document.minimixer_in_use(*id) else { continue };
        let spec = specs[module];
        let body_at = |half: Half| placed.iter().position(|here| here.module == module && here.half == half);
        let own = |half: Half, port: usize, input: bool| {
            let laid = half_ports(spec, half);
            let index = if input { laid.input_index } else { laid.output_index };
            (
                body_at(half).expect("the module's own half"),
                index.iter().position(|&i| i == Some(port)).expect("its port"),
            )
        };
        let wire = |from, to| Wire {
            from,
            to,
            side: Side::Both,
            delayed: false,
            delay: 0,
            combines: Combines::Adds,
            voiced: false,
            newest: false,
            on_the_way: Vec::new(),
            by_note: false,
            held: Vec::new(),
            early: false,
            block: None,
        };
        let (before, after) = (body_at(Half::MixerIn), body_at(Half::MixerOut));
        let mut hidden = Vec::new();
        if let (Some(before), Some((port, _))) = (before, mixer.input) {
            hidden.push(((before, 0), own(spec.inputs()[port].half, port, true)));
        }
        if let (Some(before), Some(after)) = (before, after) {
            hidden.push(((before, 1), (after, 1)));
        }
        if let (Some(after), Some((port, _))) = (after, mixer.output) {
            hidden.push((own(spec.outputs()[port].half, port, false), (after, 0)));
        }
        // For static auto gain: the input's gain into the body after, and into a shaper that
        // reckons its own makeup, whose makeup goes into the body after; the last of its ports.
        if let (Some(before), Some(after)) = (before, after) {
            hidden.push(((before, 2), (after, 2)));
            if mixer.reckons {
                let body = body_at(Half::Voice).expect("a module of one half");
                let (last_in, last_out) = (placed[body].inputs.len() - 1, placed[body].outputs.len() - 1);
                hidden.push(((before, 2), (body, last_in)));
                hidden.push(((body, last_out), (after, 3)));
            }
        }
        for (from, to) in hidden {
            // Voice for voice, as any wire within a group is.
            let mut made = wire(from, to);
            made.voiced = placed[from.0].gives_voices() && placed[to.0].per_voice;
            wires.push(made);
        }
    }
    // A sum's body for sound that is already one signal gives its sound wherever the sum's own
    // voice body gives its own, the output's part of its minimixer among them, and hears at its
    // amplitude and dB whatever the voice body hears at its.
    for module in 0..ids.len() {
        let Some(past) = past_of(module) else { continue };
        let voice = placed
            .iter()
            .position(|here| here.module == module && here.half == Half::Voice)
            .expect("the sum's voice body");
        let at = |port: usize| placed[voice].document_ports.iter().position(|&index| index == Some(port));
        let gains = [
            (at(calmsynth_engine::modules::SummedVoices::AMPLITUDE), 1),
            (at(calmsynth_engine::modules::SummedVoices::DB), 2),
        ];
        let mut twins = Vec::new();
        for wire in &wires {
            if wire.from == (voice, 0) {
                twins.push(wire_of((past, 0), wire.to, wire.side, wire.delayed, wire.combines));
            }
            for (own, mine) in gains {
                if own.is_some_and(|own| wire.to == (voice, own)) {
                    // The newest voice's, whatever brings it: it is that voice's gain the sound
                    // is to go through.
                    let mut twin = wire_of(wire.from, (past, mine), wire.side, wire.delayed, wire.combines);
                    twin.newest = placed[wire.from.0].gives_voices();
                    twins.push(twin);
                }
            }
        }
        wires.extend(twins);
    }
    let latency_of = |body: usize| {
        calmsynth_engine::stacked::latency(
            document,
            ids[placed[body].module],
            specs[placed[body].module],
            placed[body].half,
            &config,
            placed[body].factor,
        )
        .0
    };

    // The order: repeatedly, the oldest module that waits on nothing still to come.
    let mut order = Vec::new();
    while order.len() < placed.len() {
        let ready = (0..placed.len())
            .find(|module| {
                !order.contains(module)
                    && wires.iter().all(|wire| wire.delayed || wire.to.0 != *module || order.contains(&wire.from.0))
            })
            .expect("a document has no cycle among its undelayed connections");
        order.push(ready);
    }

    // The groups that play the notes their cables bring (docs/ideas.md, section 2.4), found as
    // the planner finds them: a group whose note has its gate in wired, without a delay, from
    // something copied for a source's notes, and its other note inputs, where so wired, from the
    // same source's; so long as none of them comes after a group that plays its cables' notes,
    // which is that group's voices and everything they reach. Each part is the body and output
    // that brings it.
    let lanes_of =
        |body: usize| (placed[body].per_voice && placed[body].group >= group_keys.len()).then_some(placed[body].group);
    let mut cabled: Vec<(usize, usize, [Option<(usize, usize)>; 4])> = Vec::new();
    for (place, &key) in group_keys.iter().enumerate() {
        let Some(note) = document.group_note(key) else { continue };
        let ins = [NoteSignals::PITCH_IN, NoteSignals::GATE_IN, NoteSignals::VELOCITY_IN, NoteSignals::PRESSURE_IN];
        let Some((body, _)) = input_at(&placed, index_of(note), ins[1]) else { continue };
        if !placed[body].per_voice || placed[body].group != place {
            continue;
        }
        let from = |input: usize, lanes: Option<usize>| {
            let to = input_at(&placed, index_of(note), input)?;
            wires
                .iter()
                .filter(|wire| wire.to == to && !wire.delayed)
                .find(|wire| lanes_of(wire.from.0).is_some_and(|of| lanes.is_none_or(|lanes| lanes == of)))
                .map(|wire| wire.from)
        };
        let Some(gate) = from(ins[1], None) else { continue };
        let lanes = lanes_of(gate.0).expect("a copy for notes");
        cabled.push((place, lanes, ins.map(|input| from(input, Some(lanes)))));
    }
    let after = loop {
        let mut after: Vec<bool> =
            placed.iter().map(|here| here.per_voice && cabled.iter().any(|&(group, ..)| group == here.group)).collect();
        loop {
            let mut moved = false;
            for wire in &wires {
                if after[wire.from.0] && !after[wire.to.0] {
                    after[wire.to.0] = true;
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
        let before = cabled.len();
        cabled.retain(|(_, _, parts)| parts.iter().flatten().all(|&(body, _)| !after[body]));
        if cabled.len() == before {
            break after;
        }
    };
    let root_cabled = cabled.iter().any(|&(group, ..)| group == 0);
    // By note only from the source a group's voices play: its cables', or the keys; what is by
    // note is not the newest voice's.
    for wire in &mut wires {
        let to_group = placed[wire.to.0].group;
        let plays_from =
            cabled.iter().find(|&&(group, ..)| group == to_group).map(|&(_, lanes, _)| lanes).or(notes_group);
        wire.by_note &= Some(placed[wire.from.0].group) == plays_from;
        wire.newest &= !wire.by_note;
        wire.early = wire.by_note && !after[wire.from.0] && after[wire.to.0];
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
        wire.delay = if wire.delayed { 1 } else { arrival[wire.to.0] - arrival[wire.from.0] - latency_of(wire.from.0) };
        let channels = placed[wire.to.0].inputs[wire.to.1];
        if wire.by_note {
            wire.held = vec![0.0; channels * placed[wire.to.0].voices];
        }
        if wire.delay > 0 {
            let voices = if wire.voiced || wire.by_note { placed[wire.to.0].voices } else { 1 };
            wire.on_the_way = vec![VecDeque::from(vec![0.0; wire.delay]); channels * voices];
        }
    }

    // Each stack's sources, block by block, as the planner finds them: the source whose copies
    // feed the block's gate, without a delay, itself not a stack; and a wire into a block from
    // its source, at once, heard channel by channel (engine/src/modules/notes/stack.rs).
    let group_count = group_keys.len() + sources.len();
    let is_stack = |group: usize| {
        group >= group_keys.len()
            && document.module(sources[group - group_keys.len()]).is_some_and(|spec| spec.stacked_sources() > 0)
    };
    let mut stack_blocks: Vec<Vec<Option<usize>>> = vec![Vec::new(); group_count];
    for (place, &source) in sources.iter().enumerate() {
        let group = group_keys.len() + place;
        let count = document.module(source).map_or(0, |spec| spec.stacked_sources());
        stack_blocks[group] = (0..count)
            .map(|k| {
                let to = input_at(&placed, index_of(source), calmsynth_engine::modules::Stack::gate(k))?;
                wires
                    .iter()
                    .filter(|wire| wire.to == to && !wire.delayed)
                    .find_map(|wire| lanes_of(wire.from.0).filter(|&of| of != group && !is_stack(of)))
            })
            .collect();
    }
    for wire in &mut wires {
        let (from, to) = (&placed[wire.from.0], &placed[wire.to.0]);
        let k = wire.to.1 / 4;
        if wire.delay == 0
            && from.gives_voices()
            && to.per_voice
            && from.group != to.group
            && stack_blocks[to.group].get(k).copied().flatten() == Some(from.group)
        {
            wire.block = Some(k);
            wire.newest = false;
        }
    }

    let mut modules: Vec<Box<dyn Module>> = placed
        .iter()
        .map(|here| {
            // Built from what the planner builds from.
            let spec = calmsynth_engine::spec_to_build(document, ids[here.module], specs[here.module]);
            let (half, factor, ports) = (here.half, here.factor, &here.ports);
            match &here.mixer {
                Some(mixer) => {
                    calmsynth_engine::zones::build(&**mixer, half, &config, factor, Numbering::all(here.voices), ports)
                }
                None => calmsynth_engine::zones::build(
                    &*spec,
                    half,
                    &config,
                    factor,
                    Numbering {
                        module: ids[here.module].number(),
                        ..Numbering::all(here.voices)
                            .hearing(document.numbered_inputs(ids[here.module], &settled))
                            .copied(ids[here.module].copy())
                    },
                    ports,
                ),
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
    let buffers = |ports: &[usize], voices: usize| vec![[0.0; CHUNK]; ports.iter().sum::<usize>() * voices];
    let mut inputs: Vec<Vec<Buffer>> = placed.iter().map(|placed| buffers(&placed.inputs, placed.voices)).collect();
    let mut outputs: Vec<Vec<Buffer>> = placed.iter().map(|placed| buffers(&placed.outputs, placed.voices)).collect();
    let output = input_at(&placed, index_of(document.output()), 0).expect("the output has an input").0;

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
                let others_add = wires
                    .iter()
                    .any(|other| other.to == wire.to && other.combines == Combines::Adds && other.from != wire.from);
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
            .position(|gate| {
                (gate.choice, gate.port, gate.modulation, gate.level) == (choice, port, modulation, level_rest)
            })
            .unwrap_or_else(|| {
                gates.push(Gate {
                    choice,
                    port,
                    modulation,
                    lowest: made.lowest,
                    scale: made.scale(),
                    level: level_rest,
                });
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
            !gates.is_empty() && body != output && wires.iter().any(|wire| wire.from.0 == body) && !reaches(body, body)
        })
        .collect();
    loop {
        let cannot: Vec<usize> = (0..placed.len())
            .filter(|&body| {
                may[body]
                    && wires.iter().any(|wire| wire.from.0 == body && gated(wire.to).is_empty() && !may[wire.to.0])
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
        .enumerate()
        .map(|(group, settings)| {
            let running = settings.running();
            let hold = (settings.release_hold() * config.sample_rate).round() as usize;
            let poly_glide = settings.poly_glide();
            let is_cabled = cabled.iter().any(|&(cabled, ..)| cabled == group);
            Played_ {
                // A group that plays its cables' notes hears its keys, its release hold, and the
                // pedal as it goes, below; of what is played, only what is the patch's.
                played: if is_cabled {
                    played
                        .iter()
                        .filter(|event| {
                            matches!(
                                event.played,
                                Played::Macro { .. }
                                    | Played::Rest { .. }
                                    | Played::Tempo { .. }
                                    | Played::Position { .. }
                            )
                        })
                        .copied()
                        .collect()
                } else {
                    pedalled(&hold_back(played, hold))
                },
                cabled: is_cabled,
                reuse: settings.reuse,
                gate: Gatekeeper { hold, held_back: [None; 256], down: false, kept: [false; 256] },
                pitch_of: [0.0; 256],
                number_of: [0; 256],
                pressure_of: [0.0; 256],
                heard_gate: [0.0; 128],
                polyphony: settings.polyphony,
                running,
                limit: settings.voices(),
                held: settings.held,
                spares: settings.spares,
                fade_length: calmsynth_engine::polyphony::fade_samples(settings.fade_time(), config.sample_rate),
                old_notes: settings.old_notes(),
                glide: settings.glide,
                legato: match settings.polyphony {
                    Polyphony::MonoGlide => Some(settings.glide),
                    Polyphony::MonoRetrigger if settings.glide.always => Some(settings.glide),
                    _ => None,
                },
                gliding: !is_cabled && !settings.polyphony.is_mono() && poly_glide.mode != SmartGlide::Off,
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
    let mut transport = calmsynth_engine::Transport::START;
    // The keys held, as MIDI notes gives them: a channel for each key, played as played, before
    // any group's release hold or the pedal; their notes numbered over every key from 1.
    // Every other source's channels all sound, each hearing the latest key's note as its root.
    let most_channels = (0..sources.len()).map(|place| channels(group_keys.len() + place)).max().unwrap_or(0);
    let every: Vec<usize> = (0..most_channels).collect();
    let unfaded: Vec<Option<u32>> = vec![None; most_channels];
    let unfaded_stack: Vec<Option<u32>> = vec![None; calmsynth_engine::modules::stack::MOST_STACKED];
    let mut root: Vec<Note> = vec![Note::NONE; most_channels];
    // Each stack's channels, given out as the engine gives them: every channel of a source that
    // plays always its own from the start, block by block.
    let mut stacks: Vec<RefStack> = (0..group_count)
        .map(|group| {
            let count = if stack_blocks[group].is_empty() {
                0
            } else {
                channels(group).min(calmsynth_engine::modules::stack::MOST_STACKED)
            };
            let mut stack = RefStack {
                blocks: stack_blocks[group].clone(),
                used: vec![false; count],
                block_of: vec![0; count],
                lane_of: vec![0; count],
            };
            for k in 0..stack.blocks.len() {
                if let Some(source) = stack.blocks[k].filter(|&source| Some(source) != notes_group) {
                    for lane in 0..channels(source) {
                        stack.give(k, lane);
                    }
                }
            }
            stack
        })
        .collect();
    let mut keys = Lanes {
        sounding: Vec::new(),
        notes: vec![Note::NONE; 128],
        began: vec![0; 128],
        fades: vec![None; 128],
        number: 0,
        pressed: 0,
        global: Note::NONE,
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
                    for module in
                        (0..placed.len()).filter(|&module| placed[module].per_voice && placed[module].group == group)
                    {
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
                    keys.global = keys.notes[lane];
                    if let Some(group) = notes_group {
                        for module in (0..placed.len())
                            .filter(|&module| placed[module].per_voice && placed[module].group == group)
                        {
                            modules[module].note_on_at(
                                lane,
                                first,
                                time as u64,
                                Numbering::time_seed(0, ids[placed[module].module].copy()),
                            );
                        }
                        // What was on its way to the channel belonged to the note before.
                        for wire in wires.iter_mut().filter(|wire| wire.voiced && placed[wire.to.0].group == group) {
                            let voices = placed[wire.to.0].voices;
                            for queue in wire.on_the_way.iter_mut().skip(lane).step_by(voices) {
                                *queue = VecDeque::from(vec![0.0; wire.delay]);
                            }
                        }
                        // Each stack gives the key a channel in each block of the keys.
                        for (stack_group, stack) in stacks.iter_mut().enumerate() {
                            for (channel, first) in stack.press(group, lane) {
                                for module in (0..placed.len())
                                    .filter(|&module| placed[module].per_voice && placed[module].group == stack_group)
                                {
                                    modules[module].note_on_at(
                                        channel,
                                        first,
                                        time as u64,
                                        Numbering::time_seed(0, ids[placed[module].module].copy()),
                                    );
                                }
                                for wire in wires
                                    .iter_mut()
                                    .filter(|wire| wire.voiced && placed[wire.to.0].group == stack_group)
                                {
                                    let voices = placed[wire.to.0].voices;
                                    for queue in wire.on_the_way.iter_mut().skip(channel).step_by(voices) {
                                        *queue = VecDeque::from(vec![0.0; wire.delay]);
                                    }
                                }
                            }
                        }
                    }
                    // Where the patch's own group plays its cables' notes, the global modules are
                    // told of the keys as they come.
                    if root_cabled {
                        for module in (0..placed.len()).filter(|&module| !placed[module].per_voice) {
                            modules[module].note_on_at(
                                0,
                                first,
                                time as u64,
                                Numbering::time_seed(0, ids[placed[module].module].copy()),
                            );
                        }
                    }
                }
                Played::Released { key } => {
                    let lane = usize::from(key & 0x7F);
                    if let Some(place) = keys.sounding.iter().position(|&other| other == lane) {
                        keys.sounding.remove(place);
                        keys.notes[lane].gate = false;
                        keys.global.gate = !keys.sounding.is_empty();
                        if let Some(group) = notes_group {
                            for module in (0..placed.len())
                                .filter(|&module| placed[module].per_voice && placed[module].group == group)
                            {
                                modules[module].voice_ended(lane);
                            }
                            for (stack_group, stack) in stacks.iter_mut().enumerate() {
                                for channel in stack.release(group, lane) {
                                    for module in (0..placed.len()).filter(|&module| {
                                        placed[module].per_voice && placed[module].group == stack_group
                                    }) {
                                        modules[module].voice_ended(channel);
                                    }
                                }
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
        // Twice: what comes before the groups that play their cables' notes, and then, those
        // groups having heard their cables, what comes after.
        for pass in 0..2 {
            if pass == 1 && cabled.is_empty() {
                break;
            }
            for (group, here) in groups.iter_mut().enumerate() {
                if pass == 1 && !here.cabled {
                    continue;
                }
                // What is to be done at this sample, in order: where a chunk begins, what the chord
                // asks once the voices have moved on; then what was played.
                let mut work: VecDeque<Work> = VecDeque::new();
                if pass == 1 {
                    let &(_, lanes, parts) =
                        cabled.iter().find(|&&(cabled, ..)| cabled == group).expect("a cabled group");
                    // A channel of the keys is held while its key is; a channel of another source always is.
                    let held = |lane: usize| {
                        if Some(lanes) == notes_group {
                            keys.sounding.contains(&lane)
                        } else if !stacks[lanes].blocks.is_empty() {
                            stacks[lanes].used.get(lane).copied().unwrap_or(false)
                        } else {
                            lane < channels(lanes)
                        }
                    };
                    let source_note = |lane: usize| {
                        if Some(lanes) == notes_group {
                            keys.notes[lane]
                        } else if !stacks[lanes].blocks.is_empty() {
                            stacks[lanes].note(lane, &keys, notes_group)
                        } else {
                            keys.global
                        }
                    };
                    let part = |which: usize, lane: usize| -> f32 {
                        if !held(lane) {
                            return 0.0;
                        }
                        match parts[which] {
                            Some((body, port)) => one_voice(&placed[body], &outputs[body], port, (0, 1), lane),
                            None => match which {
                                0 => f32::from(source_note(lane).key) - 69.0,
                                2 => source_note(lane).velocity,
                                _ => source_note(lane).pressure,
                            },
                        }
                    };
                    // Where a chunk begins, each note held takes its cable's pitch and pressure.
                    if time % CHUNK == 0 {
                        for &voice in &here.sounding {
                            let lane = usize::from(here.keys[voice]);
                            let number = here.notes[voice].number;
                            if !here.notes[voice].gate
                                || lane >= 128
                                || here.heard_gate[lane] != number as f32
                                || number == 0
                                || !held(lane)
                            {
                                continue;
                            }
                            let pitch = f64::from(part(0, lane));
                            here.notes[voice].pressure = part(3, lane);
                            here.pressure_of[lane] = here.notes[voice].pressure;
                            if pitch != here.pitch_of[lane] {
                                here.pitch_of[lane] = pitch;
                                let key = key_of_pitch(pitch);
                                if here.polyphony.is_mono() && voice == here.mono_voice {
                                    here.mono.retune(here.keys[voice], pitch);
                                    here.notes[voice].frequency = here.mono.frequency();
                                } else {
                                    here.gliders[voice].jump_to(key, pitch);
                                    here.notes[voice].frequency = here.gliders[voice].frequency();
                                }
                                here.notes[voice].key = key;
                            }
                        }
                    }
                    // The gates' changes: the endings, by channel, then the beginnings, by number.
                    let mut heard = Vec::new();
                    let mut begun = Vec::new();
                    for lane in 0..128 {
                        let was = here.heard_gate[lane];
                        let is = if held(lane) { part(1, lane) } else { 0.0 };
                        if is.to_bits() == was.to_bits() {
                            continue;
                        }
                        if was != 0.0 {
                            here.gate.release(lane as u8, time, &mut heard);
                        }
                        here.heard_gate[lane] = is;
                        if is != 0.0 {
                            begun.push((is as u32, lane));
                        }
                    }
                    begun.sort_unstable();
                    // The endings are heard first, the channels' notes as they were; each
                    // beginning then takes its channel's pitch, number, and pressure as it is
                    // heard, as the engine has them (engine.rs, run_cabled), so a mono voice moved
                    // by an ending onto a channel whose note begins again here is not taken for it.
                    work.extend(heard.drain(..).map(Work::Played));
                    for (number, lane) in begun {
                        work.push_back(Work::Cable {
                            lane,
                            pitch: f64::from(part(0, lane)),
                            number,
                            pressure: part(3, lane),
                        });
                        here.gate.press(lane as u8, part(2, lane), &mut heard);
                        work.extend(heard.drain(..).map(Work::Played));
                    }
                } else if here.cabled {
                    // Releases held back are heard where a chunk begins; the pedal as it goes.
                    let mut heard = Vec::new();
                    if time % CHUNK == 0 {
                        here.gate.due(time, &mut heard);
                    }
                    for event in played.iter().filter(|event| event.at == time) {
                        if let Played::Pedal { down } = event.played {
                            here.gate.pedal(down, &mut heard);
                        }
                    }
                    work.extend(heard.into_iter().map(Work::Played));
                }
                if pass == 0 && time % CHUNK == 0 && here.gliding {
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
                if pass == 0 {
                    work.extend(
                        here.played.iter().filter(|event| event.at == time).map(|event| Work::Played(event.played)),
                    );
                }
                // What on the way to a voice of this group is to be forgotten, and the bodies told
                // of a note, are told below for its own bodies and, for the patch's own group, the
                // global ones.
                let told: Vec<bool> = (0..placed.len())
                    .map(|module| {
                        if placed[module].per_voice {
                            placed[module].group == group
                        } else {
                            group == 0 && !root_cabled
                        }
                    })
                    .collect();
                while let Some(item) = work.pop_front() {
                    // A note begun from a pitch: where it sets out, and the place the chord is told of.
                    let mut begun = None;
                    let (played, through_chord) = match item {
                        Work::Cable { lane, pitch, number, pressure } => {
                            here.pitch_of[lane] = pitch;
                            here.number_of[lane] = number;
                            here.pressure_of[lane] = pressure;
                            continue;
                        }
                        Work::Played(played) => {
                            match played {
                                Played::Pressed { key, .. } => here.heard_up[usize::from(key)] = false,
                                Played::Released { key } => here.heard_up[usize::from(key)] = true,
                                _ => {}
                            }
                            (played, here.gliding)
                        }
                        Work::Start { key, velocity } => (Played::Pressed { key, velocity }, false),
                        Work::Begin { key, velocity, glider, slot } => {
                            begun = Some((glider, slot));
                            (Played::Pressed { key, velocity }, false)
                        }
                        Work::Take { voice, key, fresh } => {
                            here.gliders[voice].glide_to(key, &here.glide, config.sample_rate);
                            here.keys[voice] = key;
                            here.notes[voice].key = key;
                            here.notes[voice].lane = key;
                            here.notes[voice].number = keys.notes[usize::from(key & 0x7F)].number;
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
                            Played::PressedNote { .. } | Played::ReleasedNote { .. } => unreachable!("made keys"),
                            Played::Macro { .. }
                            | Played::Rest { .. }
                            | Played::Pedal { .. }
                            | Played::Tempo { .. }
                            | Played::Position { .. }
                            | Played::Controller { .. }
                            | Played::Bend { .. }
                            | Played::Aftertouch { .. }
                            | Played::KeyPressure { .. }
                            | Played::Timing { .. } => {}
                        }
                    }
                    let event = Event { at: time, played };
                    // A mono group: a note begun or ended is played as poly plays it; a move is played
                    // here.
                    let change = match event.played {
                        Played::Pressed { key, velocity } if here.polyphony.is_mono() => {
                            let pitch =
                                if here.cabled { here.pitch_of[usize::from(key)] } else { Glider::semitones(key) };
                            Some(here.mono.press_at(key, pitch, velocity, here.legato.as_ref(), config.sample_rate))
                        }
                        Played::Released { key } if here.polyphony.is_mono() => {
                            Some(here.mono.release(key, here.legato.as_ref(), config.sample_rate))
                        }
                        _ => None,
                    };
                    // Retriggering, a move is a note begun afresh, gliding from where the note before was.
                    let change = match change {
                        Some(MonoChange::Move { key, velocity, .. }) if here.polyphony == Polyphony::MonoRetrigger => {
                            Some(MonoChange::Move { key, velocity, retrigger: true })
                        }
                        change => change,
                    };
                    let played = match change {
                        None => event.played,
                        Some(MonoChange::Begin { key, velocity }) => Played::Pressed { key, velocity },
                        Some(MonoChange::End) => Played::Released { key: here.keys[here.mono_voice] },
                        Some(MonoChange::Nothing) => continue,
                        Some(MonoChange::Move { key, velocity, retrigger: true }) => Played::Pressed { key, velocity },
                        Some(MonoChange::Move { key, .. }) => {
                            let voice = here.mono_voice;
                            here.keys[voice] = key;
                            here.notes[voice].key = key;
                            here.notes[voice].lane = key;
                            if here.cabled {
                                let lane = usize::from(key);
                                here.notes[voice].key = key_of_pitch(here.pitch_of[lane]);
                                here.notes[voice].number = here.number_of[lane];
                                here.notes[voice].pressure = here.pressure_of[lane];
                            } else {
                                here.notes[voice].number = keys.notes[usize::from(key & 0x7F)].number;
                            }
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
                            // The number the key's note has among the keys, by which its voice holds its channel.
                            let key_number = keys.notes[usize::from(key & 0x7F)].number;
                            let Played_ { sounding, notes, keys, began, fades, .. } = here;
                            let first = !sounding.iter().any(|&voice| notes[voice].gate);
                            let is_held = |voice: usize, fades: &[Option<u32>], notes: &[Note]| {
                                fades[voice].is_none() && notes[voice].gate
                            };
                            let is_ringing = |voice: usize, fades: &[Option<u32>], notes: &[Note]| {
                                fades[voice].is_none() && !notes[voice].gate
                            };
                            // Its place among the notes, before any is let go or taken for it.
                            let held_order =
                                (sounding.iter().filter(|&&v| is_held(v, fades, notes)).count() + 1) as f32;
                            let sounding_order = (sounding.iter().filter(|&&v| fades[v].is_none()).count() + 1) as f32;
                            // Reusing old voices, a key played again takes the voice still sounding it,
                            // the newest such, unless it fades out.
                            let played_key =
                                if here.cabled { key_of_pitch(here.pitch_of[usize::from(key)]) } else { key };
                            let reused = here
                                .reuse
                                .then(|| {
                                    sounding
                                        .iter()
                                        .copied()
                                        .filter(|&v| fades[v].is_none() && notes[v].key == played_key)
                                        .max_by_key(|&v| began[v])
                                })
                                .flatten();
                            let first = first && reused.is_none();
                            let voice = if let Some(voice) = reused {
                                voice
                            } else {
                                if let Some(most) = here.held {
                                    loop {
                                        let held: Vec<usize> =
                                            sounding.iter().copied().filter(|&v| is_held(v, fades, notes)).collect();
                                        if held.len() < most {
                                            break;
                                        }
                                        let oldest = *held.iter().min_by_key(|&&voice| began[voice]).unwrap();
                                        notes[oldest].gate = false;
                                    }
                                }
                                let held: Vec<usize> =
                                    sounding.iter().copied().filter(|&v| is_held(v, fades, notes)).collect();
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
                                        let ringing: Vec<usize> =
                                            sounding.iter().copied().filter(|&v| is_ringing(v, fades, notes)).collect();
                                        if ringing.len() < here.spares {
                                            break;
                                        }
                                        let oldest = *ringing.iter().min_by_key(|&&voice| began[voice]).unwrap();
                                        fades[oldest] = Some(0);
                                    },
                                }
                                (0..here.running).find(|voice| !sounding.contains(voice)).unwrap_or_else(|| {
                                    let fading = sounding.iter().filter(|&&voice| fades[voice].is_some());
                                    match fading.min_by_key(|&&voice| began[voice]) {
                                        Some(&voice) => voice,
                                        None => *sounding
                                            .iter()
                                            .min_by_key(|&&voice| began[voice])
                                            .expect("a patch has at least one voice"),
                                    }
                                })
                            };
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
                            // A cable's note: by the channel it came by, at its pitch and the key nearest.
                            if here.cabled {
                                let (lane, pitch) = (usize::from(key), here.pitch_of[usize::from(key)]);
                                let nearest = key_of_pitch(pitch);
                                here.gliders[voice].jump_to(nearest, pitch);
                                notes[voice].key = nearest;
                                notes[voice].lane = key;
                                notes[voice].number = here.number_of[lane];
                                notes[voice].pressure = here.pressure_of[lane];
                                notes[voice].frequency = here.gliders[voice].frequency();
                            } else {
                                here.gliders[voice].jump(key);
                                notes[voice].lane = key;
                                notes[voice].number = key_number;
                            }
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
                                modules[module].note_on_at(
                                    voice,
                                    first,
                                    time as u64,
                                    Numbering::time_seed(0, ids[placed[module].module].copy()),
                                );
                            }
                            // What was on its way to the voice, and what it heard by note, belonged to the
                            // note before.
                            for wire in wires
                                .iter_mut()
                                .filter(|wire| (wire.voiced || wire.by_note) && placed[wire.to.0].group == group)
                            {
                                let voices = here.running;
                                for queue in wire.on_the_way.iter_mut().skip(voice).step_by(voices) {
                                    *queue = VecDeque::from(vec![0.0; wire.delay]);
                                }
                                for held in wire.held.iter_mut().skip(voice).step_by(voices) {
                                    *held = 0.0;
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
                            // Every copy of a stacked module rests where the module does.
                            let copies = document.copies().into_iter().filter(|&(of, _)| of == input.module);
                            let inputs: Vec<_> = copies.map(|(_, copy)| copy.port(input.port)).chain([input]).collect();
                            for input in inputs {
                                let input = document.alias(input);
                                if let Some(module) = ids.iter().position(|&id| id == input.module) {
                                    if let Some((body, port)) = input_at(&placed, module, input.port) {
                                        let length = if placed[body].steps[port] {
                                            1
                                        } else {
                                            rest_glide_samples(config.sample_rate)
                                        };
                                        placed[body].rests[port].set(value, length);
                                        // And the sum's body for sound that is already one
                                        // signal, which rests where the sum does.
                                        for other in 0..placed.len() {
                                            let mirrored = placed[other].module == module
                                                && placed[other].half == Half::Whole
                                                && specs[module].link_channels() == 0;
                                            let at = placed[other]
                                                .ports
                                                .input_index
                                                .iter()
                                                .position(|&index| index == Some(input.port));
                                            if let (true, Some(at)) = (mirrored, at) {
                                                placed[other].rests[at].set(value, length);
                                            }
                                        }
                                        for other in 0..placed.len() {
                                            if placed[other].module == module && !placed[other].per_voice {
                                                modules[other].rest_moved(input.port, value);
                                            }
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
                                transport.retime(time as u64, now, config.sample_rate);
                            }
                        }
                        Played::Position { beats, bar_start, bar_length, playing } if group == 0 => {
                            transport.told(time as u64, beats, bar_start, bar_length, playing, config.sample_rate);
                        }
                        Played::PressedNote { .. } | Played::ReleasedNote { .. } => unreachable!("made keys"),
                        Played::Macro { .. }
                        | Played::Rest { .. }
                        | Played::Tempo { .. }
                        | Played::Position { .. }
                        | Played::Controller { .. }
                        | Played::Bend { .. }
                        | Played::Aftertouch { .. }
                        | Played::KeyPressure { .. }
                        | Played::Timing { .. } => {}
                    }
                    here.global[0].gate = here.sounding.iter().any(|&voice| here.notes[voice].gate);
                }
            }

            // How many keys are held, as every note hears it.
            let held = keys.sounding.len() as f32;
            for here in &mut groups {
                here.notes.iter_mut().chain(here.global.iter_mut()).for_each(|note| note.keys_held = held);
            }
            keys.notes.iter_mut().for_each(|note| note.keys_held = held);
            keys.global.keys_held = held;
            root.fill(keys.global);
            // Each stack's channels carrying notes, rising, each with its source's note, its lane its
            // block.
            let stack_views: Vec<(Vec<usize>, Vec<Note>)> = stacks
                .iter()
                .map(|stack| {
                    let sounding: Vec<usize> = (0..stack.used.len()).filter(|&channel| stack.used[channel]).collect();
                    let mut notes = vec![Note::NONE; stack.used.len()];
                    for &channel in &sounding {
                        notes[channel] = stack.note(channel, &keys, notes_group);
                    }
                    (sounding, notes)
                })
                .collect();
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
                .chain((0..sources.len()).map(|place| {
                    let group = group_keys.len() + place;
                    if !stacks[group].blocks.is_empty() {
                        let (sounding, notes) = &stack_views[group];
                        View_ {
                            sounding,
                            notes,
                            fades: &unfaded_stack,
                            fade_length: 1,
                            newest: sounding.first().copied().into_iter().collect(),
                        }
                    } else if Some(group) == notes_group {
                        View_ {
                            sounding: &keys.sounding,
                            notes: &keys.notes,
                            fades: &keys.fades,
                            fade_length: 1,
                            newest: keys
                                .sounding
                                .iter()
                                .copied()
                                .max_by_key(|&lane| keys.began[lane])
                                .into_iter()
                                .collect(),
                        }
                    } else {
                        let count = channels(group);
                        View_ {
                            sounding: &every[..count],
                            notes: &root,
                            fades: &unfaded,
                            fade_length: 1,
                            newest: every[..count.min(1)].to_vec(),
                        }
                    }
                }))
                .collect();
            let global = if root_cabled { [keys.global] } else { groups[0].global };
            for &module in order.iter().filter(|&&module| after[module] == (pass == 1)) {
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
                                    && wire.side.reaches(channel % here.input_bases[port])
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
                                if let Some(k) = wire.block {
                                    let stack = &stacks[here.group];
                                    for &voice in advancing {
                                        let brought = if stack.block_of[voice] == k {
                                            one_voice(from, made, wire.from.1, of, stack.lane_of[voice])
                                        } else {
                                            0.0
                                        };
                                        take_up(voice, brought);
                                    }
                                    continue;
                                }
                                if wire.by_note {
                                    for &voice in advancing {
                                        let at = channel * here.voices + voice;
                                        let brought = if wire.delay > 0 {
                                            if wire.early {
                                                let sample = by_note(
                                                    from,
                                                    made,
                                                    wire.from.1,
                                                    of,
                                                    &groups[here.group],
                                                    &keys,
                                                    voice,
                                                    &mut wire.held[at],
                                                );
                                                wire.on_the_way[at].push_back(sample);
                                            }
                                            wire.on_the_way[at].pop_front().expect("a sample on the way")
                                        } else {
                                            by_note(
                                                from,
                                                made,
                                                wire.from.1,
                                                of,
                                                &groups[here.group],
                                                &keys,
                                                voice,
                                                &mut wire.held[at],
                                            )
                                        };
                                        take_up(voice, brought);
                                    }
                                    continue;
                                }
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
                                    wire.on_the_way[channel].pop_front().expect("a sample on the way")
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
                        &Voices::of_patch(&[voice], heard, &macros, group.sounding, group.notes)
                            .with_pace(pace)
                            .with_transport(transport, time as u64)
                            .with_keys(&keys.sounding, &keys.notes)
                            .with_host_input(host_input),
                        Inputs::new(&inputs[module], Layout::new(&here.input_firsts, here.voices), 0, 1),
                        Outputs::new(&mut outputs[module], Layout::new(&here.output_firsts, here.voices), 0, 1),
                    );
                }

                let made = &outputs[module];
                for wire in wires.iter_mut().filter(|wire| wire.from.0 == module) {
                    if wire.delay == 0 {
                        continue;
                    }
                    let channels = placed[wire.to.0].inputs[wire.to.1];
                    let base = placed[wire.to.0].input_bases[wire.to.1];
                    for channel in (0..channels).filter(|&channel| wire.side.reaches(channel % base)) {
                        let of = (channel, channels);
                        if wire.early {
                        } else if wire.by_note {
                            let to = &placed[wire.to.0];
                            let heard = &groups[to.group];
                            for &voice in &heard.sounding {
                                let at = channel * to.voices + voice;
                                let sample =
                                    by_note(here, made, wire.from.1, of, heard, &keys, voice, &mut wire.held[at]);
                                wire.on_the_way[at].push_back(sample);
                            }
                        } else if wire.voiced {
                            for &voice in advancing {
                                let sample = one_voice(here, made, wire.from.1, of, voice);
                                wire.on_the_way[channel * here.voices + voice].push_back(sample);
                            }
                        } else if here.per_voice {
                            let voices = if wire.newest { &group.newest[..] } else { group.sounding };
                            let sample =
                                all_voices(here, made, wire.from.1, of, voices, group.fades, group.fade_length);
                            wire.on_the_way[channel].push_back(sample);
                        } else {
                            let sample = one_voice(here, made, wire.from.1, of, 0);
                            wire.on_the_way[channel].push_back(sample);
                        }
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
fn one_voice(from: &Placed, made: &[Buffer], port: usize, channels: (usize, usize), voice: usize) -> f32 {
    // Within an oversampled flow, phase by phase: each phase of the input hears the same phase
    // of the output, as a port of one phase hears another.
    let phases = from.outputs[port] / from.output_bases[port];
    let (channel, heard) = channels;
    let (phase, channel, heard) = (channel / (heard / phases), channel % (heard / phases), heard / phases);
    let base = from.output_bases[port];
    let of = |channel: usize| made[from.output_firsts[port] + (phase * base + channel) * from.voices + voice][0];
    match (base, (channel, heard)) {
        (1, _) => of(0),
        (_, (channel, 2)) => of(channel),
        (made, (channel, heard)) if made == heard => of(channel),
        _ => (of(0) + of(1)) * 0.5,
    }
}

/// What a voice of a group hears by note from an output for every channel of a source's notes:
/// its note's channel's, where its note still holds it, kept as `held`; or `held`.
#[allow(clippy::too_many_arguments)]
fn by_note(
    from: &Placed,
    made: &[Buffer],
    port: usize,
    channels: (usize, usize),
    group: &Played_,
    keys: &Lanes,
    voice: usize,
    held: &mut f32,
) -> f32 {
    let note = &group.notes[voice];
    let lane = usize::from(note.lane);
    let owns = note.number != 0
        && lane < 128
        && if group.cabled {
            group.heard_gate[lane] == note.number as f32
        } else {
            keys.notes[lane].gate && keys.notes[lane].number == note.number
        };
    if owns {
        *held = one_voice(from, made, port, channels, lane);
    }
    *held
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
            heard.push(Event { at: due, played: Played::Released { key } });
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
                    heard.push(Event { at: event.at, played: Played::Released { key } });
                }
                heard.push(*event);
            }
            Played::Macro { .. }
            | Played::Rest { .. }
            | Played::Pedal { .. }
            | Played::Tempo { .. }
            | Played::Position { .. } => heard.push(*event),
            // The wheels, the pressures, and what the host's score says of a note do not change
            // the graph's consequences, and are held by the engine's own tests (docs/testing.md,
            // section 1).
            Played::Controller { .. }
            | Played::Bend { .. }
            | Played::Aftertouch { .. }
            | Played::KeyPressure { .. }
            | Played::Timing { .. } => {}
            Played::PressedNote { .. } | Played::ReleasedNote { .. } => unreachable!("made keys"),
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
                    heard.push(Event { at: event.at, played: Played::Released { key } });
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
                            heard.push(Event { at: event.at, played: Played::Released { key } });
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
    /// The note global modules hear where the patch's own group plays its cables' notes: the
    /// key pressed last, its gate open while any is held.
    global: Note,
}

/// The release hold and the pedal of a group that plays its cables' notes, as it goes, as the
/// engine has them: a release held back is heard where a chunk begins once it is due; a note
/// begun again on a channel whose release is held back or kept has the release first.
struct Gatekeeper {
    hold: usize,
    held_back: [Option<usize>; 256],
    down: bool,
    kept: [bool; 256],
}

impl Gatekeeper {
    fn release(&mut self, key: u8, time: usize, heard: &mut Vec<Played>) {
        if self.hold > 0 {
            self.held_back[usize::from(key)] = Some(time + self.hold);
        } else {
            self.let_go(key, heard);
        }
    }

    fn let_go(&mut self, key: u8, heard: &mut Vec<Played>) {
        if self.down {
            self.kept[usize::from(key)] = true;
        } else {
            heard.push(Played::Released { key });
        }
    }

    fn press(&mut self, key: u8, velocity: f32, heard: &mut Vec<Played>) {
        if self.held_back[usize::from(key)].take().is_some() {
            self.let_go(key, heard);
        }
        if std::mem::take(&mut self.kept[usize::from(key)]) {
            heard.push(Played::Released { key });
        }
        heard.push(Played::Pressed { key, velocity });
    }

    fn due(&mut self, time: usize, heard: &mut Vec<Played>) {
        for key in 0..=u8::MAX {
            if self.held_back[usize::from(key)].is_some_and(|due| due <= time) {
                self.held_back[usize::from(key)] = None;
                self.let_go(key, heard);
            }
        }
    }

    fn pedal(&mut self, down: bool, heard: &mut Vec<Played>) {
        if down == self.down {
            return;
        }
        self.down = down;
        heard.push(Played::Pedal { down });
        if !down {
            for key in 0..=u8::MAX {
                if std::mem::take(&mut self.kept[usize::from(key)]) {
                    heard.push(Played::Released { key });
                }
            }
        }
    }
}

/// The key nearest a pitch in semitones from the A at 440 Hz, within the keyboard.
fn key_of_pitch(pitch: f64) -> u8 {
    let key = libm::round(pitch) + 69.0;
    if key.is_nan() { 69 } else { key.clamp(0.0, 127.0) as u8 }
}

/// A stack's channels as the reference gives them out, as the engine's board does: the group of
/// the source each block carries, and for each channel whether it carries a note, of which
/// block, and which of the source's channels.
struct RefStack {
    blocks: Vec<Option<usize>>,
    used: Vec<bool>,
    block_of: Vec<usize>,
    lane_of: Vec<usize>,
}

impl RefStack {
    fn give(&mut self, k: usize, lane: usize) -> Option<usize> {
        let channel = (0..self.used.len()).find(|&channel| !self.used[channel])?;
        self.used[channel] = true;
        self.block_of[channel] = k;
        self.lane_of[channel] = lane;
        Some(channel)
    }

    /// A key went down: a channel for it in each block of the keys that has none, with whether
    /// no channel carried a note before.
    fn press(&mut self, keys: usize, lane: usize) -> Vec<(usize, bool)> {
        let mut given = Vec::new();
        for k in 0..self.blocks.len() {
            if self.blocks[k] != Some(keys) {
                continue;
            }
            let carried = (0..self.used.len())
                .any(|channel| self.used[channel] && self.block_of[channel] == k && self.lane_of[channel] == lane);
            if !carried {
                let first = !self.used.iter().any(|&used| used);
                if let Some(channel) = self.give(k, lane) {
                    given.push((channel, first));
                }
            }
        }
        given
    }

    /// A key came up: its channels let go.
    fn release(&mut self, keys: usize, lane: usize) -> Vec<usize> {
        let mut freed = Vec::new();
        for channel in 0..self.used.len() {
            if self.used[channel] && self.lane_of[channel] == lane && self.blocks[self.block_of[channel]] == Some(keys)
            {
                self.used[channel] = false;
                freed.push(channel);
            }
        }
        freed
    }

    /// A channel's note: its source's, its lane its block.
    fn note(&self, channel: usize, keys: &Lanes, notes_group: Option<usize>) -> Note {
        let source = self.blocks[self.block_of[channel]];
        let note =
            if source.is_some() && source == notes_group { keys.notes[self.lane_of[channel]] } else { keys.global };
        Note { lane: self.block_of[channel] as u8, ..note }
    }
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
    /// Whether a key played again takes the voice still sounding it.
    reuse: bool,
    /// Whether it plays the notes its cables bring; its release hold and pedal, as it goes, if
    /// so; and each channel's pitch, number, and pressure as last heard, and its gate.
    cabled: bool,
    gate: Gatekeeper,
    pitch_of: [f64; 256],
    number_of: [u32; 256],
    pressure_of: [f32; 256],
    heard_gate: [f32; 128],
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
    /// A cable's note begins on `lane`: its pitch, number, and pressure, taken up as it is heard.
    Cable {
        lane: usize,
        pitch: f64,
        number: u32,
        pressure: f32,
    },
    Take {
        voice: usize,
        key: u8,
        fresh: bool,
    },
    Start {
        key: u8,
        velocity: f32,
    },
    Begin {
        key: u8,
        velocity: f32,
        glider: Glider,
        slot: Option<usize>,
    },
}

impl From<ChordMove> for Work {
    fn from(change: ChordMove) -> Self {
        match change {
            ChordMove::Take { voice, key, fresh } => Self::Take { voice, key, fresh },
            ChordMove::Start { key, velocity } => Self::Start { key, velocity },
            ChordMove::Begin { key, velocity, glider, slot } => Self::Begin { key, velocity, glider, slot },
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
