//! An edit builds only what it added, and what was already sounding goes on as it was.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use calmsynth_engine::modules::Oscillator;
use calmsynth_engine::{
    Combines, Document, Engine, EngineConfig, Input, Inputs, Module, ModuleSpec, Output, Outputs,
    Planner, Voices, Voicing,
};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

/// A module that does nothing but keep count of how many of its kind were built and dropped.
#[derive(Clone, Debug, Default)]
struct Probe {
    built: Arc<AtomicUsize>,
    dropped: Arc<AtomicUsize>,
}

struct ProbeModule {
    dropped: Arc<AtomicUsize>,
}

impl Probe {
    fn built(&self) -> usize {
        self.built.load(Ordering::Relaxed)
    }

    fn dropped(&self) -> usize {
        self.dropped.load(Ordering::Relaxed)
    }
}

impl ModuleSpec for Probe {
    fn name(&self) -> &'static str {
        "probe"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![Input::audio("audio")]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, _: usize) -> usize {
        size_of::<ProbeModule>()
    }

    fn build(&self, _: &EngineConfig, _: calmsynth_engine::Numbering) -> Box<dyn Module> {
        self.built.fetch_add(1, Ordering::Relaxed);
        Box::new(ProbeModule {
            dropped: self.dropped.clone(),
        })
    }
}

impl Module for ProbeModule {
    fn process(&mut self, voices: &Voices<'_>, _: Inputs<'_>, mut outputs: Outputs<'_>) {
        for &voice in voices.sounding() {
            for channel in outputs.stereo(0, voice) {
                channel.fill(0.0);
            }
        }
    }
}

impl Drop for ProbeModule {
    fn drop(&mut self) {
        self.dropped.fetch_add(1, Ordering::Relaxed);
    }
}

fn feedback_patch() -> Document {
    let mut patch = Document::new();
    let oscillator = patch.add(Oscillator::hertz(220.0));
    let output = patch.output();
    patch
        .modulate(
            oscillator.port(0),
            oscillator.port(Oscillator::PHASE),
            -0.2,
            0.2,
        )
        .unwrap();
    patch.connect(oscillator.port(0), output.port(0)).unwrap();
    patch
}

#[test]
fn an_edit_elsewhere_in_the_patch_is_not_heard() {
    let mut patch = feedback_patch();
    let unedited = render(&patch, CONFIG, &[2000], &[]);

    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    let (mut left, mut right) = (vec![0.0; 2000], vec![0.0; 2000]);
    engine.install(planner.plan(&patch));
    engine.process(&[], &mut left[..777], &mut right[..777]);

    // Two new modules, connected to each other and to nothing that is heard.
    let modulator = patch.add(Oscillator::hertz(5.0));
    let modulated = patch.add(Oscillator::hertz(50.0));
    patch
        .connect(modulator.port(0), modulated.port(Oscillator::PHASE))
        .unwrap();
    engine.install(planner.plan(&patch));
    engine.process(&[], &mut left[777..1400], &mut right[777..1400]);

    patch.remove(modulator).unwrap();
    engine.install(planner.plan(&patch));
    engine.process(&[], &mut left[1400..], &mut right[1400..]);

    assert_same_bits(&unedited.left, &left);
    assert_same_bits(&unedited.right, &right);
}

#[test]
fn an_edit_to_a_connection_is_heard_and_builds_nothing() {
    let probe = Probe::default();
    let mut patch = feedback_patch();
    let listener = patch.add(probe.clone());
    let oscillator = patch.modules().nth(1).unwrap().0;
    let heard = patch.connect(oscillator.port(0), listener.port(0)).unwrap();
    let to_output = patch
        .connections()
        .find(|(_, connection)| connection.to.module == patch.output())
        .unwrap()
        .0;

    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    let (mut left, mut right) = (vec![0.0; 2000], vec![0.0; 2000]);
    engine.install(planner.plan(&patch));
    engine.process(&[], &mut left[..1000], &mut right[..1000]);

    patch.set_delayed(to_output, true).unwrap();
    patch.set_combines(heard.id, Combines::Multiplies).unwrap();
    engine.install(planner.plan(&patch));
    engine.process(&[], &mut left[1000..], &mut right[1000..]);
    assert_eq!(probe.built(), 1);

    let unedited = render(&feedback_patch(), CONFIG, &[2000], &[]).left;
    // The delay is new, and gives nothing until its one sample has passed through it.
    let later: Vec<f32> = [0.0].iter().chain(&unedited[1000..1999]).copied().collect();
    assert_same_bits(&left[..1000], &unedited[..1000]);
    assert_same_bits(&left[1000..], &later);
}

#[test]
fn an_edit_builds_only_what_it_added() {
    let probe = Probe::default();
    let mut patch = Document::new();
    let mut last = patch.add(probe.clone());
    for _ in 1..50 {
        let next = patch.add(probe.clone());
        patch.connect(last.port(0), next.port(0)).unwrap();
        last = next;
    }
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    engine.install(planner.plan(&patch));
    assert_eq!(probe.built(), 50);

    // The new module goes at the head of the chain, so every module's place in the order moves.
    let added = patch.add(probe.clone());
    let first = patch.modules().nth(1).unwrap().0;
    patch.connect(added.port(0), first.port(0)).unwrap();
    drop(engine.install(planner.plan(&patch)));
    assert_eq!(probe.built(), 51);
    assert_eq!(probe.dropped(), 0);

    engine.process(&[], &mut [0.0; 100], &mut [0.0; 100]);
}

#[test]
fn what_an_edit_removed_is_handed_back_to_be_dropped() {
    let probe = Probe::default();
    let mut patch = Document::new();
    let kept = patch.add(probe.clone());
    let removed = patch.add(probe.clone());
    patch.connect(kept.port(0), removed.port(0)).unwrap();
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    assert!(engine.install(planner.plan(&patch)).is_none());

    patch.remove(removed).unwrap();
    let retired = engine.install(planner.plan(&patch)).unwrap();
    assert_eq!(probe.dropped(), 0);
    drop(retired);
    assert_eq!(probe.dropped(), 1);

    drop(engine);
    assert_eq!(probe.dropped(), 2);
}

#[test]
fn a_change_of_rest_is_heard_and_builds_nothing() {
    // An oscillator through a gain; the probe beside them counts what is built. At 1000 the
    // gain's rest goes from a half to a quarter.
    let probe = Probe::default();
    let mut patch = Document::new();
    let oscillator = patch.add(Oscillator::hertz(220.0));
    let gain = patch.add(calmsynth_engine::modules::Gain { amplitude: 0.5 });
    let _listener = patch.add(probe.clone());
    let output = patch.output();
    patch.connect(oscillator.port(0), gain.port(0)).unwrap();
    patch.connect(gain.port(0), output.port(0)).unwrap();

    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    let (mut left, mut right) = (vec![0.0; 2000], vec![0.0; 2000]);
    engine.install(planner.plan(&patch));
    engine.process(&[], &mut left[..1000], &mut right[..1000]);
    let gain_port = gain.port(calmsynth_engine::modules::Gain::AMPLITUDE);
    patch.set_rest(gain_port, 0.25).unwrap();
    assert_eq!(patch.rest(gain_port), Some(0.25));
    engine.install(planner.plan(&patch));
    engine.process(&[], &mut left[1000..], &mut right[1000..]);
    assert_eq!(probe.built(), 1, "nothing was built again");

    let unedited = render(
        &{
            let mut plain = Document::new();
            let oscillator = plain.add(Oscillator::hertz(220.0));
            let output = plain.output();
            plain.connect(oscillator.port(0), output.port(0)).unwrap();
            plain
        },
        CONFIG,
        &[2000],
        &[],
    )
    .left;
    let expected: Vec<f32> = unedited
        .iter()
        .enumerate()
        .map(|(n, sample)| sample * if n < 1000 { 0.5 } else { 0.25 })
        .collect();
    assert_same_bits(&left, &expected);
}

/// Blocks of 64 samples played on `engine`, the events in the first.
fn play(engine: &mut Engine, blocks: usize, events: &[calmsynth_engine::Event]) -> Vec<f32> {
    let mut sound = Vec::new();
    let (mut left, mut right) = (vec![0.0f32; 64], vec![0.0f32; 64]);
    for block in 0..blocks {
        engine.process(if block == 0 { events } else { &[] }, &mut left, &mut right);
        sound.extend_from_slice(&left);
    }
    sound
}

/// A patch loaded in place of another is another patch, though its modules are numbered from
/// nothing as the other's were: nothing of the one before is carried into it. Until 3 October
/// 2026 a module of the patch loaded took up the state of whichever module of the patch
/// before had its number, of whatever kind, and the starting patch's saw played on inside a
/// marimba (Rory, who heard it).
#[test]
fn a_patch_loaded_in_place_of_another_keeps_nothing_of_it() {
    use calmsynth_engine::modules::{Mallet, Resonator, ResonatorKind, SummedVoices};
    use calmsynth_engine::{Event, Played};
    // The patch before: a saw for each voice into the summed voices.
    let mut before = Document::new();
    let saw = before.add(Oscillator::ratio(1.0).shaped(calmsynth_engine::modules::Shape::Saw));
    let end = before.add(SummedVoices { amplitude: 0.25 });
    let output = before.output();
    before.connect(saw.port(0), end.port(SummedVoices::AUDIO)).unwrap();
    before.connect(end.port(0), output.port(0)).unwrap();
    // The patch loaded: its modules made in another order, so that the numbers the saw and the
    // summed voices had are now the summed voices' and a mallet's.
    let loaded = || {
        let mut patch = Document::new();
        let end = patch.add(SummedVoices { amplitude: 0.25 });
        let mallet = patch.add(Mallet::default());
        let bar = patch.add(Resonator::new(ResonatorKind::Bar, 6));
        let output = patch.output();
        patch.connect(mallet.port(0), bar.port(0)).unwrap();
        patch.connect(bar.port(0), end.port(SummedVoices::AUDIO)).unwrap();
        patch.connect(end.port(0), output.port(0)).unwrap();
        patch
    };
    let pressed = |key| Event {
        at: 0,
        played: Played::Pressed { key, velocity: 1.0 },
    };
    let released = |key| Event {
        at: 0,
        played: Played::Released { key },
    };
    // A note on the patch before, let go and gone; then the other patch, and a note on it.
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    engine.install(planner.plan(&before));
    play(&mut engine, 4, &[pressed(60)]);
    play(&mut engine, 4, &[released(60)]);
    engine.install(planner.plan(&loaded()));
    let heard = play(&mut engine, 100, &[pressed(72)]);
    // The same on an engine that never had the patch before.
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    engine.install(planner.plan(&loaded()));
    play(&mut engine, 8, &[]);
    let alone = play(&mut engine, 100, &[pressed(72)]);
    assert_same_bits(&heard, &alone);
    // And a patch edited is the same patch still: a copy of it changed keeps what sounds.
    let probe = Probe::default();
    let mut patch = Document::new();
    patch.add(probe.clone());
    let mut planner = Planner::new(CONFIG);
    engine.install(planner.plan(&patch));
    let mut edited = patch.clone();
    edited.add(Oscillator::hertz(1.0));
    engine.install(planner.plan(&edited));
    assert_eq!(probe.built(), 1);
}

#[test]
fn a_replaced_module_is_built_anew_and_keeps_its_name_and_connections() {
    let probe = Probe::default();
    let mut patch = Document::new();
    let listener = patch.add(probe.clone());
    let output = patch.output();
    patch.connect(listener.port(0), output.port(0)).unwrap();
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    engine.install(planner.plan(&patch));
    patch.rename(listener, "the probe").unwrap();
    patch
        .replace(listener, std::sync::Arc::new(probe.clone()))
        .unwrap();
    engine.install(planner.plan(&patch));
    assert_eq!(probe.built(), 2);
    assert_eq!(patch.name(listener), Some("the probe"));
    assert_eq!(patch.connections().count(), 1);
    // A module without a port a connection uses cannot take its place; one without only ports
    // nothing uses can.
    let source = patch.add(Oscillator::hertz(1.0));
    let made = patch.connect(source.port(0), listener.port(0)).unwrap();
    let inputless = std::sync::Arc::new(calmsynth_engine::modules::NoteSignals::default());
    let refused = patch.replace(listener, inputless.clone());
    assert_eq!(refused, Err(calmsynth_engine::EditError::DifferentPorts));
    patch.disconnect(made.id).unwrap();
    patch.replace(listener, inputless).unwrap();
    assert_eq!(patch.module(listener).unwrap().outputs().len(), 11);
}
