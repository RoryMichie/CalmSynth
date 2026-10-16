//! What nothing hears through a choice stands still (docs/engine/planning.md, section 9): an
//! option not chosen, silenced by its level through a gain, is not run, gives out nothing, and
//! sounds the same as its modules muted; the same bits in any blocks, among shards, and as the
//! reference; and an option heard again forgets what it held. The level may be the option's,
//! multiplying; another option's read from 1 to 0, multiplying; or the option's added to a
//! level resting at 0.

use calmsynth_engine::modules::{Control, Delay, Filter, Gain, Oscillator, Shape, SummedVoices};
use calmsynth_engine::{Combines, Document, Engine, EngineConfig, Event, ModuleId, Planner, Played, Serial};
use calmsynth_render::{render, render_as_planned, render_split};
use calmsynth_testing::reference::render_one_sample_at_a_time;
use calmsynth_testing::{Threads, assert_same_bits};

const CONFIG: EngineConfig = EngineConfig { sample_rate: 48_000.0 };

/// A saw through a choice of two filters, each into a gain whose amplitude the option's level
/// multiplies, into the voice sum; the second chosen.
struct Options {
    document: Document,
    choice: ModuleId,
    first: [ModuleId; 2],
}

/// How each option's gain hears the choice.
#[derive(Clone, Copy, Debug)]
enum Wiring {
    /// Its own option, from 0 to 1, multiplying.
    Multiplied,
    /// The other option, from 1 to 0, multiplying: shut where the other is chosen.
    Inverted,
    /// Its own option, from 0 to 1, added to an amplitude resting at 0.
    Added,
}

const WIRINGS: [Wiring; 3] = [Wiring::Multiplied, Wiring::Inverted, Wiring::Added];

fn options() -> Options {
    wired(Wiring::Multiplied)
}

fn wired(wiring: Wiring) -> Options {
    let mut document = Document::new();
    let sum = document.add(SummedVoices { amplitude: 0.3 });
    let output = document.output();
    document.connect(sum.port(0), output.port(0)).unwrap();
    let saw = document.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let choice = document.add(Control::choice("filter", "dark, bright"));
    document.set_rest(choice.port(0), 2.0).unwrap();
    let mut first = Vec::new();
    for (option, cutoff) in [(1, 300.0), (2, 3000.0)] {
        let filter = document.add(Filter::low_pass(cutoff));
        let gain = document.add(Gain { amplitude: 1.0 });
        document.connect(saw.port(0), filter.port(Filter::AUDIO)).unwrap();
        document.connect(filter.port(0), gain.port(Gain::AUDIO)).unwrap();
        document.connect(gain.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
        match wiring {
            Wiring::Multiplied => {
                document.modulate(choice.port(option), gain.port(Gain::AMPLITUDE), 0.0, 1.0).unwrap();
            }
            Wiring::Inverted => {
                document.modulate(choice.port(3 - option), gain.port(Gain::AMPLITUDE), 1.0, 0.0).unwrap();
            }
            Wiring::Added => {
                document.set_rest(gain.port(Gain::AMPLITUDE), 0.0).unwrap();
                let made = document.modulate(choice.port(option), gain.port(Gain::AMPLITUDE), 0.0, 1.0).unwrap();
                document.set_combines(made.to.id, Combines::Adds).unwrap();
            }
        }
        if option == 1 {
            first = vec![filter, gain];
        }
    }
    Options { document, choice, first: [first[0], first[1]] }
}

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

fn chosen(at: usize, choice: ModuleId, value: f32) -> Event {
    Event { at, played: Played::Rest { input: choice.port(0), value } }
}

/// How many slots stand still once a note has played a block.
fn standing(document: &Document) -> usize {
    let mut engine = Engine::new();
    engine.install(Planner::new(CONFIG).plan(document));
    let (mut left, mut right) = (vec![0.0; 64], vec![0.0; 64]);
    engine.process(&[pressed(0, 48)], &mut left, &mut right);
    engine.standing_still()
}

#[test]
fn an_option_not_chosen_stands_still_and_sounds_as_though_muted() {
    for wiring in WIRINGS {
        let options = wired(wiring);
        // The first filter: its gain is heard, if as nothing, and the saw feeds the second too.
        assert_eq!(standing(&options.document), 1, "{wiring:?}");
        let played = [pressed(0, 48), pressed(3000, 55)];
        let mut muted = options.document.clone();
        for module in options.first {
            muted.set_muted(module, true).unwrap();
        }
        assert_same_bits(
            &render(&options.document, CONFIG, &[24_000], &played).both(),
            &render(&muted, CONFIG, &[24_000], &played).both(),
        );
    }
}

/// Added to, a level silences only where it rests at 0 and nothing else adds to it.
#[test]
fn an_option_added_to_a_level_silences_only_where_it_alone_moves_it_from_nothing() {
    let first_gain = |options: &Options| options.first[1];
    let mut resting = wired(Wiring::Added);
    resting.document.set_rest(first_gain(&resting).port(Gain::AMPLITUDE), 0.001).unwrap();
    assert_eq!(standing(&resting.document), 0);
    let mut joined = wired(Wiring::Added);
    let gain = first_gain(&joined);
    let wobble = joined.document.add(Oscillator::hertz(3.0));
    let made = joined.document.modulate(wobble.port(0), gain.port(Gain::AMPLITUDE), 0.0, 0.1).unwrap();
    joined.document.set_combines(made.to.id, Combines::Adds).unwrap();
    assert_eq!(standing(&joined.document), 0);
}

#[test]
fn a_modulation_that_does_not_rest_at_nothing_silences_nothing() {
    let mut options = options();
    let modulation = options.document.modules().find(|&(_, spec)| spec.is_modulation()).map(|(id, _)| id).unwrap();
    options.document.set_rest(modulation.port(1), 0.001).unwrap();
    let mut engine = Engine::new();
    engine.install(Planner::new(CONFIG).plan(&options.document));
    let (mut left, mut right) = (vec![0.0; 64], vec![0.0; 64]);
    engine.process(&[pressed(0, 48)], &mut left, &mut right);
    assert_eq!(engine.standing_still(), 0);
}

/// The choice moved back and forth while notes play, some of it inside a chunk.
fn switching(choice: ModuleId) -> Vec<Event> {
    vec![
        pressed(0, 48),
        chosen(1000, choice, 1.0),
        pressed(2017, 55),
        chosen(3333, choice, 2.0),
        chosen(3340, choice, 1.0),
        chosen(6400, choice, 2.0),
        Event { at: 7000, played: Played::Released { key: 48 } },
        chosen(9001, choice, 1.0),
    ]
}

#[test]
fn a_choice_moved_while_playing_gives_the_same_bits_in_any_blocks_among_shards_and_as_the_reference() {
    for wiring in WIRINGS {
        moved_while_playing(wired(wiring));
    }
}

fn moved_while_playing(options: Options) {
    let played = switching(options.choice);
    let samples = 12_000;
    let whole = render_as_planned(&options.document, CONFIG, &[samples], &played).both();
    for block in [1, 7, 32, 33, 100, 4096] {
        let blocks: Vec<usize> = (0..samples.div_ceil(block)).map(|n| block.min(samples - n * block)).collect();
        assert_same_bits(&render_as_planned(&options.document, CONFIG, &blocks, &played).both(), &whole);
        for tasks in [2, 5] {
            assert_same_bits(
                &render_split(&options.document, CONFIG, &blocks, &played, tasks, &Threads).both(),
                &whole,
            );
            assert_same_bits(&render_split(&options.document, CONFIG, &blocks, &played, tasks, &Serial).both(), &whole);
        }
    }
    let [left, right] = render_one_sample_at_a_time(&options.document, CONFIG, samples, &played);
    let reference: Vec<f32> = left.into_iter().chain(right).collect();
    assert_same_bits(&whole, &reference);
}

#[test]
fn an_option_heard_again_brings_back_nothing_it_held() {
    // A saw into a delay of a quarter of a second, heard through the first option.
    let mut document = Document::new();
    let output = document.output();
    let saw = document.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let delay = document.add(Delay { time: 0.25, longest: 1.0 });
    document.set_voicing(delay, calmsynth_engine::Voicing::Global).unwrap();
    let choice = document.add(Control::choice("echo", "on, off"));
    let gain = document.add(Gain { amplitude: 1.0 });
    document.connect(saw.port(0), delay.port(Delay::AUDIO)).unwrap();
    document.connect(delay.port(0), gain.port(Gain::AUDIO)).unwrap();
    document.connect(gain.port(0), output.port(0)).unwrap();
    document.modulate(choice.port(1), gain.port(Gain::AMPLITUDE), 0.0, 1.0).unwrap();
    // A note for a fifth of a second; the echo turned off at a quarter, as it plays, and on
    // again at half a second, with nothing played since.
    let played = [
        pressed(0, 48),
        Event { at: 9600, played: Played::Released { key: 48 } },
        chosen(12_000, choice, 2.0),
        chosen(24_000, choice, 1.0),
    ];
    let heard = render(&document, CONFIG, &[36_000], &played).left;
    assert!(heard[12_000..12_100].iter().any(|&x| x != 0.0), "the echo is heard before it is turned off");
    // What the line held when it stood still is not heard again.
    assert!(heard[24_000..].iter().all(|&x| x == 0.0));
}
