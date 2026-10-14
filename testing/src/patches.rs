//! FOR TESTS ONLY. Random patches, as random runs of edits, and random playing.

use calmsynth_dsp::spectral::SpectralWarp;
use calmsynth_dsp::warp::PhaseWarp;
use calmsynth_engine::modules::dx7::Dx7Lfo;
use calmsynth_engine::modules::{Control, FmKit, FrameInterpolation, Envelope, EnvelopeCurves, EnvelopeMode, Gain, Macro, Mallet, NoteSignals, Oscillator, Pan,
    Pickup, Resonator, ResonatorKind, Retrigger, Shape, SpreadMode, StageShape, StringResonator, SummedVoices, WavetableOscillator,
    BlowShape, Bow, Breath, BreathKind, Tube, TubeMouth, InstrumentKit, Exciter, KitBody,
};
use calmsynth_engine::{Combines, ConnectionId, Document, Event, ModuleId, ModuleSpec, Played, Side, Voicing};
use proptest::prelude::*;

use crate::TestOnlyDelay;

/// One edit to a patch. Modules, ports, and connections are picked by position among those the
/// patch has at the time, wrapping round, so that every edit means something on every patch.
#[derive(Clone, Debug)]
pub enum Edit {
    AddFixedOscillator {
        frequency: f64,
        shape: Shape,
    },
    /// A classic FM kit as a stack of so many operators, the top one fed back from itself; or,
    /// for four with an index below 1, a twelfth of them, under the DX7's laws: its initial voice
    /// with operator 2 into operator 1 at the index times output level 99 and the feedback's
    /// share of 7, and a DX7 LFO bending it, with the Mark I's grit for an index below a half. Four with a higher index are three, as a DX7 kit
    /// in every few patches made the shards' test a third slower.
    AddFmKit {
        operators: usize,
        index: f32,
        feedback: f32,
    },
    AddPlayedOscillator {
        ratio: f64,
        tracking: f64,
        retrigger: Retrigger,
        shape: Shape,
    },
    AddWavetable {
        ratio: f64,
        tracking: f64,
        retrigger: Retrigger,
        frame: f32,
        unison: Unison,
    },
    AddMacro {
        index: usize,
    },
    /// A resonator of the kind so far down its list, with a few modes, short of decay so that
    /// voices end within a test.
    AddResonator {
        kind: usize,
        modes: usize,
        tracking: bool,
        damper: bool,
        decay: f32,
    },
    /// A mallet, which may bounce.
    AddMallet {
        hardness: f32,
        noise: f32,
        bounce_time: f32,
        bounciness: f32,
        felt: bool,
    },
    /// An instrument kit, a module of two halves: with a felt or a round hammer, so many strings
    /// to a note, and a plate or no body.
    AddInstrumentKit {
        /// Which exciter and which part, among their settings' options.
        exciter: usize,
        strings: usize,
        plate: bool,
        part: usize,
    },
    /// A pickup, near or far, before the sound or to its side.
    AddPickup {
        distance: f32,
        offset: f32,
    },
    /// A tube, closed or open at the mouth, short of decay.
    AddTube {
        open: bool,
        decay: f32,
        bell: f32,
    },
    /// A breath, a reed or a jet, at a pressure.
    AddBreath {
        jet: bool,
        pressure: f32,
        noise: f32,
    },
    /// A bow.
    AddBow {
        velocity: f32,
        force: f32,
    },
    /// A string with places and a unison.
    AddString {
        unison: usize,
        strike: f32,
        pickup: f32,
        decay: f32,
    },
    AddNote,
    /// The host's song, as signals.
    AddTransport,
    /// A flow with voices of its own (docs/ideas.md, section 2.6), and its note: mono gliding,
    /// mono retriggering, or poly with so many voices, and a few spares.
    AddGroup {
        polyphony: usize,
        spares: usize,
    },
    /// A group's note, the patch's own or a flow's, wrapping round, given MIDI notes' gate by
    /// its input, and its pitch, velocity, and pressure as `parts` has bits for them, each
    /// through a gain where `through` has its bit: so the group plays the notes its cables bring
    /// (docs/ideas.md, section 2.4). MIDI notes is made if the patch has none.
    CableGroup {
        group: usize,
        parts: u8,
        through: u8,
    },
    /// A step sequencer of a few steps, each a note, a rest, or a glide by two bits of `kinds`,
    /// at the shortest step and a gate length of `gate`, so that its notes come quickly; and, by
    /// `cable`, a group's note, wrapping round, given its pitch, gate, and velocity.
    AddStepSequencer {
        count: usize,
        kinds: u32,
        gate: f32,
        cable: Option<usize>,
    },
    /// A polyphonic sequencer of a loop of a quarter of a beat, so that its notes come quickly:
    /// each note a start and a length in sixty-fourths of a beat and a pitch; and, by `cable`, a
    /// group's note, wrapping round, given its pitch, gate, and velocity.
    AddPolySequencer {
        notes: Vec<(u8, u8, i8)>,
        cable: Option<usize>,
    },
    /// A stack of a few blocks, each fed by a source of notes the patch has, wrapping round, or
    /// MIDI notes where it has none, at so many semitones; with so many channels; and, by
    /// `cable`, a group's note, wrapping round, given its pitch, gate, and velocity.
    AddStack {
        blocks: Vec<(usize, i8)>,
        channels: usize,
        cable: Option<usize>,
    },
    /// An arpeggiator of the shortest steps and short notes, so that its notes come quickly: its
    /// mode, octaves, channels, pattern, and timing by `shape`'s bits; and, by `cable`, a
    /// group's note, wrapping round, given its pitch, gate, and velocity.
    AddArpeggiator {
        shape: u32,
        cable: Option<usize>,
    },
    /// A module put into a group, the first, second, or so on of the patch's, wrapping round.
    IntoGroup {
        module: usize,
        group: usize,
    },
    SetRest {
        module: usize,
        port: usize,
        value: f32,
    },
    Rename {
        module: usize,
        name: u8,
    },
    /// Sets one of a module's settings to a value picked by `pick` from what it allows.
    ChangeSetting {
        module: usize,
        setting: usize,
        pick: u32,
    },
    AddGain {
        gain: f32,
    },
    /// A gain whose amplitude an option of a choice multiplies through a modulation from 0, so
    /// that what feeds only it may stand still (docs/engine/planning.md, section 9): of the
    /// latest choice where `again` and there is one, or else of a new one of so many options,
    /// resting on `chosen`; and where `fed`, an oscillator of that frequency into its sound.
    AddGatedGain {
        options: usize,
        chosen: f32,
        option: usize,
        again: bool,
        fed: Option<f64>,
    },
    AddPan {
        pan: f32,
    },
    AddSummedVoices {
        gain: f32,
    },
    AddEnvelope {
        envelope: Envelope,
    },
    AddDelay {
        samples: usize,
    },
    Remove {
        module: usize,
    },
    /// To one side of the input or to both; one side of an input with one channel is refused.
    Connect {
        from: usize,
        to: usize,
        port: usize,
        side: Side,
    },
    Disconnect {
        connection: usize,
    },
    SetDelayed {
        connection: usize,
        delayed: bool,
    },
    Modulate {
        from: usize,
        to: usize,
        port: usize,
        side: Side,
        minimum: f32,
        maximum: f32,
    },
    SetCombines {
        connection: usize,
        multiplies: bool,
    },
    SetVoicing {
        module: usize,
        voicing: Voicing,
    },
    SetVoices {
        voices: usize,
    },
    /// The most notes held at once, or none for all.
    SetHeld {
        held: Option<usize>,
    },
    /// A release hold short enough to be heard in a test.
    SetReleaseHold {
        seconds: f64,
    },
    /// The old notes: following the polyphony, ringing out, or fading out.
    SetOldNotes {
        old_notes: usize,
    },
    /// Few spares, so that the oldest ringing fades.
    SetSpares {
        spares: usize,
    },
    SetFadeTime {
        seconds: f64,
    },
    /// Smart poly glide, off, retargeting, nearest, or from the last note, with a short window
    /// and a short glide, gliding always or not.
    SetPolyGlide {
        mode: usize,
        window: f64,
        time: f64,
        always: bool,
    },
    /// Mono, gliding or retriggering, and a glide short enough to be heard in a test, straight
    /// or bent, gliding always or not.
    SetMono {
        glide: bool,
        by_rate: bool,
        time: f64,
        rate: f64,
        halfway: f64,
        always: bool,
    },
}

impl Edit {
    /// Makes the edit. An edit the document refuses leaves the document as it was, which is a
    /// case worth testing like any other.
    pub fn apply(&self, document: &mut Document) {
        let modules: Vec<ModuleId> = document.modules().map(|(id, _)| id).collect();
        let connections: Vec<ConnectionId> = document.connections().map(|(id, _)| id).collect();
        let module = |position: usize| modules[position % modules.len()];
        let connection = |position: usize| {
            connections
                .get(position % connections.len().max(1))
                .copied()
        };
        match *self {
            Self::AddFixedOscillator { frequency, shape } => {
                document.add(Oscillator::hertz(frequency).shaped(shape));
            }
            Self::AddFmKit {
                operators,
                index,
                feedback,
            } => {
                if operators == 4 && index < 1.0 {
                    // With the Mark I's grit for an index below a half.
                    let kit = document.add(FmKit { grit: index < 0.5, ..FmKit::dx7() });
                    let rests = [
                        (FmKit::dx7_voice_port("algorithm"), 3.0),
                        (FmKit::dx7_voice_port("feedback"), (feedback * 7.0).round()),
                        (FmKit::dx7_operator_port(1, "output level"), (index * 99.0).round()),
                        (FmKit::dx7_voice_port("LFO pitch modulation depth"), 40.0),
                    ];
                    for (port, value) in rests {
                        document.set_rest(kit.port(port.unwrap()), value).unwrap();
                    }
                    let lfo = document.add(Dx7Lfo);
                    document.set_rest(lfo.port(Dx7Lfo::SPEED), 70.0).unwrap();
                    for (from, to) in [(Dx7Lfo::OUT, "LFO"), (Dx7Lfo::FADE, "LFO fade")] {
                        document.connect(lfo.port(from), kit.port(FmKit::dx7_voice_port(to).unwrap())).unwrap();
                    }
                } else {
                    let mut kit = FmKit::stack(operators.min(3));
                    let top = kit.operators.len() - 1;
                    kit.operators[top].index = index;
                    kit.operators[top].feedback = feedback;
                    document.add(kit);
                }
            }
            Self::AddPlayedOscillator {
                ratio,
                tracking,
                retrigger,
                shape,
            } => {
                document.add(Oscillator {
                    tracking,
                    retrigger,
                    ..Oscillator::ratio(ratio).shaped(shape)
                });
            }
            Self::AddWavetable {
                ratio,
                tracking,
                retrigger,
                frame,
                unison,
            } => {
                document.add(WavetableOscillator {
                    tracking,
                    retrigger,
                    frame,
                    detune: unison.detune,
                    blend: unison.blend,
                    spread: unison.spread,
                    spread_mode: unison.spread_mode,
                    random_phase: unison.random_phase,
                    warp: unison.warp,
                    warp_amount: unison.warp_amount,
                    spectral: unison.spectral,
                    spectral_amount: unison.spectral_amount,
                    interpolation: if unison.audio_rate {
                        FrameInterpolation::AudioRateCrossfade
                    } else {
                        FrameInterpolation::Crossfade
                    },
                    rebuild_milliseconds: unison.rebuild_milliseconds,
                    ..WavetableOscillator::ratio(crate::test_table(), ratio).copies(unison.copies)
                });
            }
            Self::AddMacro { index } => {
                document.add(Macro::new(index));
            }
            Self::AddResonator {
                kind,
                modes,
                tracking,
                damper,
                decay,
            } => {
                const KINDS: [ResonatorKind; 7] = [
                    ResonatorKind::Bar,
                    ResonatorKind::Tine,
                    ResonatorKind::Membrane,
                    ResonatorKind::Plate,
                    ResonatorKind::String,
                    ResonatorKind::ClosedTube,
                    ResonatorKind::Formula,
                ];
                let mut resonator = Resonator::new(KINDS[kind % KINDS.len()], modes);
                (resonator.tracking, resonator.damper, resonator.decay) = (tracking, damper, decay);
                document.add(resonator);
            }
            Self::AddInstrumentKit { exciter, strings, plate, part } => {
                use calmsynth_engine::settings::SettingChange;
                let mut kit = InstrumentKit::piano();
                kit.exciter = [
                    Exciter::FeltHammer,
                    Exciter::RoundHammer,
                    Exciter::Pluck,
                    Exciter::Bow,
                    Exciter::Reed,
                    Exciter::Jet,
                ][exciter % 6];
                kit.strings = strings;
                kit.body = if plate { KitBody::Plate } else { KitBody::None };
                // A small board and a small part, as the reference takes their modes one at a
                // time.
                let kit = kit
                    .with_setting("soundboard modes", &SettingChange::Whole(8))
                    .expect("8 modes")
                    .with_setting("part", &SettingChange::Choice(part % 8))
                    .expect("a part")
                    .with_setting("part modes", &SettingChange::Whole(8))
                    .expect("8 modes");
                let name = document.first_free_name(kit.short_name());
                document.add_named(kit, name);
            }
            Self::AddMallet {
                hardness,
                noise,
                bounce_time,
                bounciness,
                felt,
            } => {
                document.add(Mallet {
                    hardness,
                    noise,
                    bounce_time,
                    bounciness,
                    blow: if felt { BlowShape::Felt } else { BlowShape::Round },
                    ..Mallet::default()
                });
            }
            Self::AddPickup { distance, offset } => {
                document.add(Pickup {
                    distance,
                    offset,
                    ..Pickup::default()
                });
            }
            Self::AddTube { open, decay, bell } => {
                document.add(Tube {
                    mouth: if open { TubeMouth::Open } else { TubeMouth::Closed },
                    decay,
                    bell,
                    lowest: 100.0,
                    ..Tube::default()
                });
            }
            Self::AddBreath { jet, pressure, noise } => {
                document.add(Breath {
                    kind: if jet { BreathKind::Jet } else { BreathKind::Reed },
                    pressure,
                    noise,
                    lowest: 100.0,
                    ..Breath::default()
                });
            }
            Self::AddBow { velocity, force } => {
                document.add(Bow { velocity, force });
            }
            Self::AddString {
                unison,
                strike,
                pickup,
                decay,
            } => {
                document.add(StringResonator {
                    unison,
                    strike,
                    pickup,
                    decay,
                    lowest: 100.0,
                    ..StringResonator::default()
                });
            }
            Self::AddNote => {
                document.add(NoteSignals::default());
            }
            Self::AddTransport => {
                document.add(calmsynth_engine::modules::TransportSignals);
            }
            Self::AddGroup { polyphony, spares } => {
                let flow = document.add(calmsynth_engine::modules::Flow { own_voices: true, ..Default::default() });
                let mut voices = calmsynth_engine::polyphony::VoiceSettings::default();
                let polyphony = match polyphony {
                    0 => calmsynth_engine::polyphony::Polyphony::MonoGlide,
                    1 => calmsynth_engine::polyphony::Polyphony::MonoRetrigger,
                    voices => calmsynth_engine::polyphony::Polyphony::Poly(voices - 1),
                };
                voices.set_polyphony(polyphony).expect("a polyphony there can be");
                voices.set_spares(spares).expect("spares there can be");
                let note = document.add(NoteSignals { voices, ..NoteSignals::default() });
                let _ = document.set_flow(note, Some(flow));
            }
            Self::CableGroup { group, parts, through } => {
                use calmsynth_engine::modules::{Gain, MidiNotes};
                let found = document.modules().find(|(_, spec)| spec.name() == MidiNotes.name()).map(|(id, _)| id);
                let notes = match found {
                    Some(notes) => notes,
                    None => document.add(MidiNotes),
                };
                let groups = document.groups();
                let key = groups[group % groups.len()];
                if let Some(note) = document.group_note(key) {
                    let wires = [
                        (MidiNotes::GATE, NoteSignals::GATE_IN, true),
                        (MidiNotes::PITCH, NoteSignals::PITCH_IN, parts & 1 != 0),
                        (MidiNotes::VELOCITY, NoteSignals::VELOCITY_IN, parts & 2 != 0),
                        (MidiNotes::PRESSURE, NoteSignals::PRESSURE_IN, parts & 4 != 0),
                    ];
                    for (place, (from, to, wired)) in wires.into_iter().enumerate() {
                        if !wired {
                            continue;
                        }
                        if through & (1 << place) != 0 {
                            let gain = document.add(Gain { amplitude: 1.0 });
                            let _ = document.connect(notes.port(from), gain.port(Gain::AUDIO));
                            let _ = document.connect(gain.port(0), note.port(to));
                        } else {
                            let _ = document.connect(notes.port(from), note.port(to));
                        }
                    }
                }
            }
            Self::AddStepSequencer { count, kinds, gate, cable } => {
                use calmsynth_engine::modules::{Step, StepKind, StepSequencer};
                let steps: Vec<Step> = (0..count)
                    .map(|k| Step {
                        kind: [StepKind::Note, StepKind::Rest, StepKind::Glide, StepKind::Note][(kinds >> (2 * k) & 3) as usize],
                        ..Step::note(k as i32 * 5 - 7)
                    })
                    .collect();
                // Keeping time with the host by the top bit.
                let with_host = kinds & (1 << 31) != 0;
                let sequencer = document.add(StepSequencer { steps: steps.into(), with_host, ..StepSequencer::default() });
                let _ = document.set_rest(sequencer.port(StepSequencer::STEP_LENGTH), 1.0 / 64.0);
                let _ = document.set_rest(sequencer.port(StepSequencer::GATE_LENGTH), gate);
                if let Some(group) = cable {
                    let groups = document.groups();
                    if let Some(note) = document.group_note(groups[group % groups.len()]) {
                        for (from, to) in [
                            (StepSequencer::PITCH, NoteSignals::PITCH_IN),
                            (StepSequencer::GATE, NoteSignals::GATE_IN),
                            (StepSequencer::VELOCITY, NoteSignals::VELOCITY_IN),
                        ] {
                            let _ = document.connect(sequencer.port(from), note.port(to));
                        }
                    }
                }
            }
            Self::AddPolySequencer { ref notes, cable } => {
                use calmsynth_engine::modules::{PolySequencer, SequencedNote};
                let notes: Vec<SequencedNote> = notes
                    .iter()
                    .map(|&(start, length, semitones)| {
                        SequencedNote::new(f64::from(start % 16) / 64.0, f64::from(length % 16 + 1) / 64.0, i32::from(semitones))
                    })
                    .collect();
                // Keeping time with the host where the first note's start has its top bit.
                let with_host = notes.first().is_some_and(|note| note.start >= 0.125);
                let sequencer = document.add(PolySequencer { notes: notes.into(), loop_length: 0.25, with_host, ..PolySequencer::default() });
                if let Some(group) = cable {
                    let groups = document.groups();
                    if let Some(note) = document.group_note(groups[group % groups.len()]) {
                        for (from, to) in [
                            (PolySequencer::PITCH, NoteSignals::PITCH_IN),
                            (PolySequencer::GATE, NoteSignals::GATE_IN),
                            (PolySequencer::VELOCITY, NoteSignals::VELOCITY_IN),
                        ] {
                            let _ = document.connect(sequencer.port(from), note.port(to));
                        }
                    }
                }
            }
            Self::AddStack { ref blocks, channels, cable } => {
                use calmsynth_engine::modules::{MidiNotes, Stack};
                let mut sources: Vec<ModuleId> = document
                    .note_sources()
                    .into_iter()
                    .filter(|&source| document.module(source).is_some_and(|spec| spec.stacked_sources() == 0))
                    .collect();
                if sources.is_empty() {
                    sources.push(document.add(MidiNotes));
                }
                let stack = document.add(Stack { semitones: blocks.iter().map(|&(_, semitones)| i32::from(semitones)).collect(), channels });
                for (k, &(source, _)) in blocks.iter().enumerate() {
                    let source = sources[source % sources.len()];
                    for (from, to) in [(0, Stack::pitch(k)), (1, Stack::gate(k)), (2, Stack::velocity(k))] {
                        let _ = document.connect(source.port(from), stack.port(to));
                    }
                }
                if let Some(group) = cable {
                    let groups = document.groups();
                    if let Some(note) = document.group_note(groups[group % groups.len()]) {
                        for (from, to) in [
                            (Stack::PITCH, NoteSignals::PITCH_IN),
                            (Stack::GATE, NoteSignals::GATE_IN),
                            (Stack::VELOCITY, NoteSignals::VELOCITY_IN),
                        ] {
                            let _ = document.connect(stack.port(from), note.port(to));
                        }
                    }
                }
            }
            Self::AddArpeggiator { shape, cable } => {
                use calmsynth_engine::modules::{ArpMode, Arpeggiator};
                let modes = [
                    ArpMode::Off,
                    ArpMode::Forward,
                    ArpMode::Back,
                    ArpMode::ForwardAndBack,
                    ArpMode::BackAndForward,
                    ArpMode::ForwardAndBackEndsTwice,
                    ArpMode::BackAndForwardEndsTwice,
                ];
                let arp = document.add(Arpeggiator {
                    mode: modes[(shape % 7) as usize],
                    channels: (shape >> 5 & 3) as usize + 1,
                    with_host: shape >> 24 & 1 != 0,
                    until_played: shape >> 28 & 1 != 0,
                });
                let _ = document.set_rest(arp.port(Arpeggiator::OCTAVES), (shape >> 3 & 3) as f32 + 1.0);
                let _ = document.set_rest(arp.port(Arpeggiator::PATTERN), (shape >> 7 & 1) as f32);
                for k in 0..16 {
                    let _ = document.set_rest(arp.port(Arpeggiator::step(k)), (shape >> (k + 8) & 1) as f32);
                }
                let _ = document.set_rest(arp.port(Arpeggiator::STEP_LENGTH), 1.0 / 64.0);
                let _ = document.set_rest(arp.port(Arpeggiator::NOTE_LENGTH), 0.004 + f32::from((shape >> 25) as u8 & 7) * 0.002);
                if let Some(group) = cable {
                    let groups = document.groups();
                    if let Some(note) = document.group_note(groups[group % groups.len()]) {
                        for (from, to) in [
                            (Arpeggiator::PITCH, NoteSignals::PITCH_IN),
                            (Arpeggiator::GATE, NoteSignals::GATE_IN),
                            (Arpeggiator::VELOCITY, NoteSignals::VELOCITY_IN),
                        ] {
                            let _ = document.connect(arp.port(from), note.port(to));
                        }
                    }
                }
            }
            Self::IntoGroup { module: position, group } => {
                let groups: Vec<ModuleId> = document.groups().into_iter().flatten().collect();
                if let Some(&flow) = groups.get(group % groups.len().max(1)) {
                    let _ = document.set_flow(module(position), Some(flow));
                }
            }
            Self::SetRest {
                module: position,
                port,
                value,
            } => {
                let module = module(position);
                let ports = document
                    .module(module)
                    .map_or(0, |spec| spec.inputs().len());
                let _ = document.set_rest(module.port(port % ports.max(1)), value);
            }
            Self::Rename {
                module: position,
                name,
            } => {
                let _ = document.rename(module(position), &format!("name {name}"));
            }
            Self::ChangeSetting {
                module: position,
                setting,
                pick,
            } => {
                use calmsynth_engine::settings::{SettingChange, SettingValue};
                let module = module(position);
                let Some(spec) = document.module(module) else {
                    return;
                };
                let settings = spec.settings();
                let Some(chosen) = settings.get(setting % settings.len().max(1)) else {
                    return;
                };
                let change = match chosen.value {
                    // Small numbers, so that times stay short and depths modest.
                    SettingValue::Number { .. } => {
                        SettingChange::Number(f64::from(pick % 1000) / 1000.0)
                    }
                    // Small whole numbers too: a kit of a thousand operators, or a splitter
                    // of a thousand bands, would take the reference minutes.
                    SettingValue::Whole { least, most, .. } => {
                        SettingChange::Whole(least + i64::from(pick) % (most - least + 1).min(16))
                    }
                    SettingValue::Choice { options, .. } => {
                        SettingChange::Choice(pick as usize % options.len())
                    }
                    SettingValue::Switch(_) => SettingChange::Switch(pick % 2 == 0),
                    SettingValue::Key { .. } => SettingChange::Whole(i64::from(pick % 128)),
                    SettingValue::Table { .. } | SettingValue::Sample { .. } | SettingValue::Formula { .. } | SettingValue::Text { .. } => return,
                };
                if let Ok(changed) = spec.with_setting(chosen.name, &change) {
                    let _ = document.replace(module, changed);
                }
            }
            Self::AddGain { gain } => {
                document.add(Gain { amplitude: gain });
            }
            Self::AddGatedGain { options, chosen, option, again, fed } => {
                let latest = document
                    .modules()
                    .filter(|&(_, spec)| spec.chunked())
                    .map(|(id, _)| id)
                    .last();
                let choice = match latest {
                    Some(choice) if again => choice,
                    _ => {
                        let words: Vec<String> = (1..=options).map(|n| format!("o{n}")).collect();
                        let choice = document.add(Control::choice("choice", &words.join(", ")));
                        let _ = document.set_rest(choice.port(0), chosen);
                        choice
                    }
                };
                let count = document.module(choice).map_or(1, |spec| spec.outputs().len() - 1);
                let gain = document.add(Gain { amplitude: 1.0 });
                let _ = document.modulate(choice.port(1 + option % count), gain.port(Gain::AMPLITUDE), 0.0, 1.0);
                if let Some(frequency) = fed {
                    let oscillator = document.add(Oscillator::hertz(frequency));
                    let _ = document.connect(oscillator.port(0), gain.port(Gain::AUDIO));
                }
            }
            Self::AddPan { pan } => {
                document.add(Pan { pan });
            }
            Self::AddSummedVoices { gain } => {
                document.add(SummedVoices { amplitude: gain });
            }
            Self::AddEnvelope { envelope } => {
                document.add(envelope);
            }
            Self::AddDelay { samples } => {
                document.add(TestOnlyDelay { samples });
            }
            Self::Remove { module: position } => {
                // MIDI notes is every patch's, and the controller cannot remove it.
                let module = module(position);
                if document.module(module).is_none_or(|spec| spec.name() != calmsynth_engine::modules::MidiNotes.name()) {
                    let _ = document.remove(module);
                }
            }
            Self::Connect { from, to, port, side } => {
                let to = module(to);
                let ports = document.module(to).map_or(0, |spec| spec.inputs().len());
                let _ = document.connect_side(module(from).port(0), to.port(port % ports.max(1)), side);
            }
            Self::Disconnect {
                connection: position,
            } => {
                if let Some(connection) = connection(position) {
                    let _ = document.disconnect(connection);
                }
            }
            Self::SetDelayed {
                connection: position,
                delayed,
            } => {
                if let Some(connection) = connection(position) {
                    let _ = document.set_delayed(connection, delayed);
                }
            }
            Self::Modulate {
                from,
                to,
                port,
                side,
                minimum,
                maximum,
            } => {
                let to = module(to);
                let ports = document.module(to).map_or(0, |spec| spec.inputs().len());
                let to = to.port(port % ports.max(1));
                let _ = document.modulate_side(module(from).port(0), to, side, minimum, maximum);
            }
            Self::SetCombines {
                connection: position,
                multiplies,
            } => {
                let combines = if multiplies {
                    Combines::Multiplies
                } else {
                    Combines::Adds
                };
                if let Some(connection) = connection(position) {
                    let _ = document.set_combines(connection, combines);
                }
            }
            Self::SetVoicing {
                module: position,
                voicing,
            } => {
                let _ = document.set_voicing(module(position), voicing);
            }
            Self::SetMono {
                glide,
                by_rate,
                time,
                rate,
                halfway,
                always,
            } => {
                use calmsynth_engine::polyphony::{Glide, GlideBy, Polyphony};
                let _ = document.set_polyphony(if glide {
                    Polyphony::MonoGlide
                } else {
                    Polyphony::MonoRetrigger
                });
                let _ = document.set_glide(Glide {
                    by: if by_rate { GlideBy::Rate } else { GlideBy::Time },
                    time,
                    rate,
                    halfway,
                    always,
                });
            }
            Self::SetVoices { voices } => {
                let _ = document.set_voices(voices);
            }
            Self::SetHeld { held } => {
                let _ = document.set_held(held);
            }
            Self::SetReleaseHold { seconds } => {
                let _ = document.set_release_hold(seconds);
            }
            Self::SetOldNotes { old_notes } => {
                use calmsynth_engine::polyphony::OldNotes;
                document.set_old_notes([None, Some(OldNotes::RingOut), Some(OldNotes::FadeOut)][old_notes % 3]);
            }
            Self::SetSpares { spares } => {
                let _ = document.set_spares(spares);
            }
            Self::SetFadeTime { seconds } => {
                let _ = document.set_fade_time(seconds);
            }
            Self::SetPolyGlide {
                mode,
                window,
                time,
                always,
            } => {
                use calmsynth_engine::polyphony::{Glide, GlideBy, PolyGlide, SmartGlide};
                let modes = [SmartGlide::Off, SmartGlide::Retarget, SmartGlide::Nearest, SmartGlide::FromLast];
                let mode = modes[mode % modes.len()];
                let _ = document.set_poly_glide(PolyGlide { mode, window });
                let _ = document.set_glide(Glide {
                    by: GlideBy::Time,
                    time,
                    always,
                    ..document.glide()
                });
            }
        }
    }
}

fn envelope() -> impl Strategy<Value = Envelope> {
    (
        0.0..0.003,
        0.0..0.003,
        0.0f32..1.0,
        0.0..0.003,
        any::<bool>(),
        0usize..3,
        any::<bool>(),
        (
            0usize..3,
            0usize..3,
            [0.0f32..1.0, 0.0f32..1.0, 0.0f32..1.0],
        ),
    )
        .prop_map(
            |(
                attack,
                decay,
                sustain,
                release,
                every,
                mode,
                on_glide,
                (timed_decay, timed_release, halfways),
            )| {
                let shape = |chosen| {
                    [StageShape::Timed, StageShape::Exponential, StageShape::TimedFromFull][chosen]
                };
                Envelope {
                    attack,
                    decay,
                    sustain,
                    release,
                    retrigger: if every {
                        Retrigger::EveryNote
                    } else {
                        Retrigger::FirstNote
                    },
                    mode: [
                        EnvelopeMode::Gated,
                        EnvelopeMode::OneShot,
                        EnvelopeMode::Looping,
                    ][mode],
                    hold: 0.0,
                    retrigger_on_glide: on_glide,
                    curves: EnvelopeCurves {
                        decay: shape(timed_decay),
                        release: shape(timed_release),
                        attack_halfway: halfways[0],
                        decay_halfway: halfways[1],
                        release_halfway: halfways[2],
                    },
                }
            },
        )
}

/// A wavetable oscillator's unison and warp, as its rests have them.
#[derive(Clone, Copy, Debug)]
pub struct Unison {
    pub spectral: SpectralWarp,
    pub spectral_amount: f32,
    pub warp: PhaseWarp,
    pub warp_amount: f32,
    pub copies: usize,
    pub detune: f32,
    pub blend: f32,
    pub spread: f32,
    pub spread_mode: SpreadMode,
    pub random_phase: f32,
    /// Whether it reads its table's mipmaps by the audio-rate crossfade.
    pub audio_rate: bool,
    pub rebuild_milliseconds: f64,
}

/// Mostly one copy, as most oscillators are, and sometimes up to five.
fn unison() -> impl Strategy<Value = Unison> {
    (
        prop_oneof![3 => Just(1usize), 2 => 2usize..=5],
        -1.0f32..1.0,
        -0.2f32..1.2,
        -0.2f32..1.2,
        prop_oneof![Just(0.0f32), 0.0f32..1.0],
        (warp(), -0.2f32..1.2),
        (spectral(), -0.2f32..1.2),
        prop_oneof![Just(SpreadMode::Sides), Just(SpreadMode::Spaced)],
        prop_oneof![4 => Just(false), 1 => Just(true)],
        prop_oneof![3 => Just(WavetableOscillator::REBUILD_MILLISECONDS), 1 => 0.2f64..20.0],
    )
        .prop_map(
            |(
                copies,
                detune,
                blend,
                spread,
                random_phase,
                warp,
                spectral,
                spread_mode,
                audio_rate,
                rebuild_milliseconds,
            )| Unison {
                warp: warp.0,
                warp_amount: warp.1,
                spectral: spectral.0,
                spectral_amount: spectral.1,
                copies,
                detune,
                blend,
                spread,
                spread_mode,
                random_phase,
                audio_rate,
                rebuild_milliseconds,
            },
        )
}

fn spectral() -> impl Strategy<Value = SpectralWarp> {
    prop_oneof![
        4 => Just(SpectralWarp::None),
        1 => Just(SpectralWarp::Vocode),
        1 => Just(SpectralWarp::FormantScale),
        1 => Just(SpectralWarp::HarmonicStretch),
        1 => Just(SpectralWarp::InharmonicStretch),
        1 => Just(SpectralWarp::Smear),
        1 => Just(SpectralWarp::RandomAmplitudes),
        1 => Just(SpectralWarp::LowPass),
        1 => Just(SpectralWarp::HighPass),
        1 => Just(SpectralWarp::PhaseDisperse),
        1 => Just(SpectralWarp::Skew),
    ]
}

fn warp() -> impl Strategy<Value = PhaseWarp> {
    prop_oneof![
        3 => Just(PhaseWarp::None),
        1 => Just(PhaseWarp::Sync),
        1 => Just(PhaseWarp::Formant),
        1 => Just(PhaseWarp::Quantize),
        1 => Just(PhaseWarp::Bend),
        1 => Just(PhaseWarp::Squeeze),
        1 => Just(PhaseWarp::PulseWidth),
    ]
}

fn shape() -> impl Strategy<Value = Shape> {
    prop_oneof![
        Just(Shape::Sine),
        Just(Shape::Triangle),
        Just(Shape::Saw),
        Just(Shape::Square),
    ]
}

/// Mostly all or nothing, as tracking usually is, and sometimes a share.
fn tracking() -> impl Strategy<Value = f64> {
    prop_oneof![3 => Just(1.0), 1 => Just(0.0), 1 => 0.0..1.0]
}

fn voicing() -> impl Strategy<Value = Voicing> {
    prop_oneof![
        Just(Voicing::PerVoice),
        Just(Voicing::Global),
        Just(Voicing::Follow),
    ]
}

/// Any edit. Adding and connecting are the likeliest, so that patches grow.
/// Any of an oscillator's retriggers.
fn retrigger() -> impl Strategy<Value = Retrigger> {
    prop_oneof![
        Just(Retrigger::Never),
        Just(Retrigger::EveryNote),
        Just(Retrigger::FirstNote),
        Just(Retrigger::Trigger),
    ]
}

/// Both sides of an input more often than one.
fn side() -> impl Strategy<Value = Side> {
    prop_oneof![
        3 => Just(Side::Both),
        1 => Just(Side::Left),
        1 => Just(Side::Right),
    ]
}

pub fn edit() -> impl Strategy<Value = Edit> {
    prop_oneof![
        2 => (20.0..4000.0, shape())
            .prop_map(|(frequency, shape)| Edit::AddFixedOscillator { frequency, shape }),
        2 => (1usize..=4, 0.0f32..3.0, 0.0f32..1.0).prop_map(
            |(operators, index, feedback)| Edit::AddFmKit { operators, index, feedback }
        ),
        3 => (0.5..4.0, tracking(), retrigger(), shape()).prop_map(
            |(ratio, tracking, retrigger, shape)| Edit::AddPlayedOscillator {
                ratio,
                tracking,
                retrigger,
                shape,
            }
        ),
        2 => (0.5..4.0, tracking(), retrigger(), -0.2f32..1.2, unison()).prop_map(
            |(ratio, tracking, retrigger, frame, unison)| Edit::AddWavetable {
                ratio,
                tracking,
                retrigger,
                frame,
                unison,
            }
        ),
        1 => (0usize..3).prop_map(|index| Edit::AddMacro { index }),
        2 => (0usize..7, 1usize..12, any::<(bool, bool)>(), 0.001f32..0.05).prop_map(
            |(kind, modes, (tracking, damper), decay)| Edit::AddResonator {
                kind,
                modes,
                tracking,
                damper,
                decay,
            }
        ),
        1 => (0usize..6, 1usize..=3, any::<bool>(), 0usize..8)
            .prop_map(|(exciter, strings, plate, part)| Edit::AddInstrumentKit { exciter, strings, plate, part }),
        2 => (100.0f32..8000.0, 0.0f32..1.0, 0.0f32..0.004, 0.0f32..0.9, any::<bool>()).prop_map(
            |(hardness, noise, bounce_time, bounciness, felt)| Edit::AddMallet {
                hardness,
                noise,
                bounce_time,
                bounciness,
                felt,
            }
        ),
        1 => (0.0f32..1.0, -0.5f32..0.5)
            .prop_map(|(distance, offset)| Edit::AddPickup { distance, offset }),
        1 => (any::<bool>(), 0.001f32..0.05, 200.0f32..8000.0)
            .prop_map(|(open, decay, bell)| Edit::AddTube { open, decay, bell }),
        1 => (any::<bool>(), 0.0f32..1.2, 0.0f32..0.5)
            .prop_map(|(jet, pressure, noise)| Edit::AddBreath { jet, pressure, noise }),
        1 => (0.0f32..1.5, 0.0f32..1.0).prop_map(|(velocity, force)| Edit::AddBow { velocity, force }),
        1 => (1usize..4, 0.0f32..1.0, 0.0f32..1.0, 0.001f32..0.05).prop_map(
            |(unison, strike, pickup, decay)| Edit::AddString { unison, strike, pickup, decay }
        ),
        1 => Just(Edit::AddNote),
        1 => Just(Edit::AddTransport),
        1 => (0usize..6, 1usize..4).prop_map(|(polyphony, spares)| Edit::AddGroup { polyphony, spares }),
        2 => any::<(usize, usize)>().prop_map(|(module, group)| Edit::IntoGroup { module, group }),
        1 => (any::<usize>(), 0u8..8, 0u8..16).prop_map(|(group, parts, through)| Edit::CableGroup { group, parts, through }),
        1 => (1usize..6, any::<u32>(), 0.0f32..1.0, prop::option::of(any::<usize>()))
            .prop_map(|(count, kinds, gate, cable)| Edit::AddStepSequencer { count, kinds, gate, cable }),
        1 => (prop::collection::vec((any::<u8>(), any::<u8>(), -12i8..12), 1..5), prop::option::of(any::<usize>()))
            .prop_map(|(notes, cable)| Edit::AddPolySequencer { notes, cable }),
        1 => (prop::collection::vec((any::<usize>(), -12i8..12), 2..4), 1usize..6, prop::option::of(any::<usize>()))
            .prop_map(|(blocks, channels, cable)| Edit::AddStack { blocks, channels, cable }),
        1 => (any::<u32>(), prop::option::of(any::<usize>())).prop_map(|(shape, cable)| Edit::AddArpeggiator { shape, cable }),
        3 => (any::<usize>(), any::<usize>(), -1.5f32..1.5)
            .prop_map(|(module, port, value)| Edit::SetRest { module, port, value }),
        1 => (any::<usize>(), 0u8..4).prop_map(|(module, name)| Edit::Rename { module, name }),
        3 => any::<(usize, usize, u32)>().prop_map(|(module, setting, pick)| Edit::ChangeSetting {
            module,
            setting,
            pick,
        }),
        3 => (-0.9f32..0.9).prop_map(|gain| Edit::AddGain { gain }),
        4 => (2usize..4, 0.5f32..3.5, 0usize..3, any::<bool>(), prop::option::of(50.0f64..2000.0)).prop_map(
            |(options, chosen, option, again, fed)| Edit::AddGatedGain { options, chosen, option, again, fed }
        ),
        2 => (-1.5f32..1.5).prop_map(|pan| Edit::AddPan { pan }),
        2 => (0.0f32..0.9).prop_map(|gain| Edit::AddSummedVoices { gain }),
        3 => envelope().prop_map(|envelope| Edit::AddEnvelope { envelope }),
        2 => (0usize..80).prop_map(|samples| Edit::AddDelay { samples }),
        1 => any::<usize>().prop_map(|module| Edit::Remove { module }),
        14 => (any::<(usize, usize, usize)>(), side())
            .prop_map(|((from, to, port), side)| Edit::Connect { from, to, port, side }),
        1 => any::<usize>().prop_map(|connection| Edit::Disconnect { connection }),
        2 => any::<(usize, bool)>()
            .prop_map(|(connection, delayed)| Edit::SetDelayed { connection, delayed }),
        4 => (any::<(usize, usize, usize)>(), side(), -1.0f32..1.0, -1.0f32..1.0).prop_map(
            |((from, to, port), side, minimum, maximum)| Edit::Modulate {
                from,
                to,
                port,
                side,
                minimum,
                maximum,
            }
        ),
        3 => any::<(usize, bool)>()
            .prop_map(|(connection, multiplies)| Edit::SetCombines { connection, multiplies }),
        4 => (any::<usize>(), voicing())
            .prop_map(|(module, voicing)| Edit::SetVoicing { module, voicing }),
        1 => (1usize..6).prop_map(|voices| Edit::SetVoices { voices }),
        1 => prop::option::of(1usize..4).prop_map(|held| Edit::SetHeld { held }),
        1 => (0.0f64..0.005).prop_map(|seconds| Edit::SetReleaseHold { seconds }),
        1 => (0usize..3).prop_map(|old_notes| Edit::SetOldNotes { old_notes }),
        1 => (1usize..4).prop_map(|spares| Edit::SetSpares { spares }),
        1 => (0.0001f64..0.006).prop_map(|seconds| Edit::SetFadeTime { seconds }),
        1 => (0usize..4, 0.0f64..0.01, 0.0f64..0.005, any::<bool>()).prop_map(|(mode, window, time, always)| {
            Edit::SetPolyGlide {
                mode,
                window,
                time,
                always,
            }
        }),
        1 => (
            any::<(bool, bool, bool)>(),
            0.0f64..0.005,
            0.0f64..4000.0,
            prop_oneof![Just(calmsynth_engine::polyphony::STRAIGHT), 0.0f64..=1.0],
        )
            .prop_map(|((glide, by_rate, always), time, rate, halfway)| Edit::SetMono {
                glide,
                by_rate,
                time,
                rate,
                halfway,
                always,
            }),
    ]
}

/// A run of edits.
pub fn edits() -> impl Strategy<Value = Vec<Edit>> {
    prop::collection::vec(edit(), 1..40)
}

/// Any patch: a run of edits made to an empty one, after which some of the modules are connected
/// to the output, half of them by way of a pan, so that most patches can be heard and many sound
/// different on the two sides.
pub fn patch() -> impl Strategy<Value = Document> {
    let heard = prop::collection::vec(prop::option::of(prop::option::of(-1.0f32..1.0)), 8);
    (edits(), heard).prop_map(|(edits, heard)| {
        let mut document = Document::new();
        for edit in &edits {
            edit.apply(&mut document);
        }
        let output = document.output();
        let modules: Vec<ModuleId> = document.modules().map(|(id, _)| id).collect();
        for (position, &module) in modules.iter().enumerate() {
            match heard[position % heard.len()] {
                None => {}
                Some(None) => {
                    let _ = document.connect(module.port(0), output.port(0));
                }
                Some(Some(pan)) => {
                    let aside = document.add(Pan { pan });
                    let _ = document.connect(module.port(0), aside.port(0));
                    let _ = document.connect(aside.port(0), output.port(0));
                }
            }
        }
        document
    })
}

/// Any playing over so many samples, in order of time: a few keys, pressed and released with no
/// regard to whether they were held, so that keys are pressed twice, released unpressed, and
/// pressed in greater number than a patch has voices; the sustain pedal, pressed and lifted
/// likewise; macros; and rests set, of whatever inputs the first few modules have, or none, as
/// a knob turned while the patch plays.
pub fn playing(samples: usize) -> impl Strategy<Value = Vec<Event>> {
    let played = prop_oneof![
        3 => (0u8..6, 0.1f32..1.0).prop_map(|(key, velocity)| Played::Pressed {
            key: 57 + 2 * key,
            velocity,
        }),
        2 => (0u8..6).prop_map(|key| Played::Released { key: 57 + 2 * key }),
        1 => any::<bool>().prop_map(|down| Played::Pedal { down }),
        1 => (0usize..3, -0.2f32..1.2).prop_map(|(index, value)| Played::Macro { index, value }),
        2 => (0u32..8, 0usize..5, -1.0f32..2.0).prop_map(|(module, port, value)| Played::Rest {
            input: ModuleId::from_number(module).port(port),
            value,
        }),
        1 => (0.0f64..16.0, 0.0f64..4.0, 1.0f64..7.0, any::<bool>()).prop_map(|(beats, bar_start, bar_length, playing)| {
            Played::Position { beats, bar_start, bar_length, playing }
        }),
        1 => (60.0f32..200.0).prop_map(|bpm| Played::Tempo { bpm }),
    ];
    prop::collection::vec((0..samples, played), 0..24).prop_map(|mut events| {
        events.sort_by_key(|&(at, _)| at);
        events
            .into_iter()
            .map(|(at, played)| Event { at, played })
            .collect()
    })
}
