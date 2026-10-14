//! Voices split among shards and run side by side sound the same, to the bit, as voices run
//! together, whatever the patch, whatever is played, and through any run of edits.

use calmsynth_engine::modules::MidiNotes;
use calmsynth_engine::{Document, Engine, EngineConfig, Event, ModuleSpec, Planner, Serial};
use calmsynth_render::{render, render_split};
use calmsynth_testing::patches;
use calmsynth_testing::{Threads, assert_same_bits};
use proptest::prelude::*;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

const SAMPLES: usize = 1500;

proptest! {
    #[test]
    fn any_patch_split_among_shards_sounds_as_it_does_whole(
        patch in patches::patch(),
        played in patches::playing(SAMPLES),
        tasks in 2usize..9,
        block in 1usize..100,
    ) {
        let blocks: Vec<usize> = (0..SAMPLES.div_ceil(block))
            .map(|n| block.min(SAMPLES - n * block))
            .collect();
        let whole = render(&patch, CONFIG, &blocks, &played).both();
        let threaded = render_split(&patch, CONFIG, &blocks, &played, tasks, &Threads).both();
        assert_same_bits(&threaded, &whole);
        let in_turn = render_split(&patch, CONFIG, &blocks, &played, tasks, &Serial).both();
        assert_same_bits(&in_turn, &whole);
    }

    #[test]
    fn edits_made_while_playing_sound_the_same_split(
        edits in patches::edits(),
        played in patches::playing(SAMPLES),
        tasks in 2usize..9,
    ) {
        // With MIDI notes from the start, as every patch has: its 128 channels are the largest
        // group, so the shard count stays where it is through any edit. A change in it carries
        // no state per voice, which whole, with one shard always, does.
        let mut document = Document::new();
        document.add(MidiNotes);
        let (mut whole, mut split) = (Engine::new(), Engine::new());
        let (mut whole_planner, mut split_planner) =
            (Planner::new(CONFIG), Planner::with_tasks(CONFIG, tasks));
        let block = SAMPLES / edits.len().max(1);
        let mut played = played.into_iter().peekable();
        for (n, edit) in edits.iter().enumerate() {
            edit.apply(&mut document);
            heard(&mut document, n);
            whole.install(whole_planner.plan(&document));
            split.install(split_planner.plan(&document));
            let start = n * block;
            let events: Vec<Event> = std::iter::from_fn(|| {
                played.next_if(|event| event.at < start + block)
            })
            .map(|event| Event {
                at: event.at.saturating_sub(start),
                ..event
            })
            .collect();
            let (mut left, mut right) = (vec![0.0; block], vec![0.0; block]);
            let (mut split_left, mut split_right) = (vec![0.0; block], vec![0.0; block]);
            whole.process(&events, &mut left, &mut right);
            split.process_with(&events, &mut split_left, &mut split_right, &Threads);
            assert_same_bits(&split_left, &left);
            assert_same_bits(&split_right, &right);
        }
    }
}

/// Connects the first module the edits made to the output, once, so that most runs of edits
/// can be heard.
fn heard(document: &mut Document, edits_made: usize) {
    if edits_made == 0 {
        return;
    }
    let output = document.output();
    let first = document
        .modules()
        .find(|&(id, spec)| id != output && spec.name() != MidiNotes.name())
        .map(|(id, _)| id);
    if let Some(first) = first {
        let _ = document.connect(first.port(0), output.port(0));
    }
}

#[test]
fn every_stress_patch_sounds_the_same_split_eight_ways() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../patches/stress");
    let played: Vec<Event> = (0..24u8)
        .map(|n| Event {
            at: 7 * usize::from(n),
            played: calmsynth_engine::Played::Pressed {
                key: 36 + 2 * n,
                velocity: 0.8,
            },
        })
        .chain((0..8u8).map(|n| Event {
            at: 2000 + 100 * usize::from(n),
            played: calmsynth_engine::Played::Released { key: 36 + 2 * n },
        }))
        .collect();
    let mut tried = 0;
    for entry in std::fs::read_dir(&folder).expect("the stress patches") {
        let path = entry.expect("a file").path();
        if path.file_name().is_some_and(|name| name == "bloat.calmsynth") {
            // Eight megabytes, and not committed; its tables are nothing the others lack.
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a readable patch");
        let saved = calmsynth_patchfile::from_text(&text).expect("a patch file");
        let patch = calmsynth_patchfile::load(&saved).expect("a patch that loads");
        let blocks = [64; 60];
        let whole = render(&patch, CONFIG, &blocks, &played).both();
        let split = render_split(&patch, CONFIG, &blocks, &played, 8, &Threads).both();
        assert_same_bits(&split, &whole);
        tried += 1;
    }
    assert!(tried >= 8, "only {tried} stress patches were found");
}

/// Counts the times it is asked to work shards side by side, and works them in turn.
struct Counting(std::sync::atomic::AtomicUsize);

impl calmsynth_engine::Parallel for Counting {
    fn each(&self, shards: &mut [calmsynth_engine::Shard], work: &(dyn Fn(&mut calmsynth_engine::Shard) + Sync)) {
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Serial.each(shards, work);
    }
}

#[test]
fn the_host_s_threads_are_asked_only_where_two_shards_have_voices() {
    use calmsynth_engine::modules::Oscillator;
    use calmsynth_engine::Played;
    let mut patch = Document::new();
    let osc = patch.add(Oscillator::ratio(1.0));
    let output = patch.output();
    patch.connect(osc.port(0), output.port(0)).unwrap();
    let mut engine = Engine::new();
    engine.install(Planner::with_tasks(CONFIG, 4).plan(&patch));
    let asked = Counting(Default::default());
    let count = || asked.0.load(std::sync::atomic::Ordering::Relaxed);
    let (mut left, mut right) = (vec![0.0; 512], vec![0.0; 512]);
    let press = |key| Event { at: 0, played: Played::Pressed { key, velocity: 1.0 } };
    // Silence, and then one voice: worked in turn.
    engine.process_with(&[], &mut left, &mut right, &asked);
    engine.process_with(&[press(60)], &mut left, &mut right, &asked);
    assert_eq!(count(), 0);
    // A second voice, in another shard: side by side.
    engine.process_with(&[press(64)], &mut left, &mut right, &asked);
    assert!(count() > 0);
}
