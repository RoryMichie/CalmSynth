//! The host input (engine/src/modules/mixing/host_input.rs): what the host sends in, heard as it
//! was sent, by port and channels; always, into the voice sum, and only while a voice sounds,
//! through a module per voice; silence where nothing is sent; and the same in any blocks as the
//! reference.

use calmsynth_engine::modules::{Gain, HostInputSignals, SummedVoices};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, Played, Voicing};
use calmsynth_render::{render_as_planned_with_input, render_with_input};
use calmsynth_testing::assert_same_bits;
use calmsynth_testing::reference::render_one_sample_at_a_time_with_input;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);
const LENGTH: usize = 3000;

/// Ten channels, each its own tone at its own level, below full scale.
fn sent() -> Vec<Vec<f32>> {
    (0..calmsynth_engine::HOST_INPUT_CHANNELS)
        .map(|channel| {
            let hertz = 110.0 * (channel + 1) as f32;
            let level = 0.5 - 0.05 * channel as f32;
            (0..LENGTH).map(|n| level * (std::f32::consts::TAU * hertz * n as f32 / 48_000.0).sin()).collect()
        })
        .collect()
}

/// A host input straight into the voice sum, at an amplitude of 1, into the output.
fn into_the_sum(input: HostInputSignals) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let host = patch.add(input);
    let sum = patch.add(SummedVoices { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(host.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    (patch, host)
}

/// A host input into a gain per voice, into the voice sum.
fn through_the_voices() -> Document {
    let mut patch = Document::new();
    let host = patch.add(HostInputSignals::default());
    let gain = patch.add(Gain { amplitude: 1.0 });
    patch.set_voicing(gain, Voicing::PerVoice).unwrap();
    let sum = patch.add(SummedVoices { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(host.port(0), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    patch
}

#[test]
fn the_main_input_into_the_voice_sum_is_heard_as_sent_with_no_key_held() {
    let input = sent();
    let (patch, _) = into_the_sum(HostInputSignals::default());
    let heard = render_with_input(&patch, CONFIG, &[LENGTH], &[], &input);
    assert_same_bits(&heard.left, &input[0]);
    assert_same_bits(&heard.right, &input[1]);
    // And the same with keys held: it is added once, whatever sounds.
    let chord: Vec<Event> =
        [57, 61, 64].map(|key| Event { at: 100, played: Played::Pressed { key, velocity: 1.0 } }).to_vec();
    let with_chord = render_with_input(&patch, CONFIG, &[LENGTH], &chord, &input);
    assert_same_bits(&with_chord.both(), &heard.both());
}

#[test]
fn each_port_and_choice_of_channels_gives_what_it_says() {
    let input = sent();
    for port in 0..calmsynth_engine::modules::HOST_INPUT_PORTS.len() {
        let (l, r) = (&input[port * 2], &input[port * 2 + 1]);
        let mid: Vec<f32> = l.iter().zip(r).map(|(a, b)| (a + b) * 0.5).collect();
        let side: Vec<f32> = l.iter().zip(r).map(|(a, b)| (a - b) * 0.5).collect();
        let wanted = [(l, r), (l, l), (r, r), (&mid, &mid), (&side, &side)];
        for (channels, (left, right)) in wanted.into_iter().enumerate() {
            let (patch, _) = into_the_sum(HostInputSignals { port, channels });
            let heard = render_with_input(&patch, CONFIG, &[LENGTH], &[], &input);
            assert_same_bits(&heard.left, left);
            assert_same_bits(&heard.right, right);
        }
    }
}

#[test]
fn nothing_sent_is_silence() {
    // Nothing at all, and the main input alone for a sidechain.
    let (patch, _) = into_the_sum(HostInputSignals::default());
    let heard = render_with_input(&patch, CONFIG, &[LENGTH], &[], &[]);
    assert!(heard.both().iter().all(|&sample| sample == 0.0));
    let (patch, _) = into_the_sum(HostInputSignals { port: 2, channels: 0 });
    let heard = render_with_input(&patch, CONFIG, &[LENGTH], &[], &sent()[..2]);
    assert!(heard.both().iter().all(|&sample| sample == 0.0));
}

#[test]
fn through_a_module_per_voice_it_sounds_only_while_a_voice_does() {
    let input = sent();
    let patch = through_the_voices();
    let none = render_with_input(&patch, CONFIG, &[LENGTH], &[], &input);
    assert!(none.both().iter().all(|&sample| sample == 0.0), "it sounds with no key held");
    let played = [
        Event { at: 0, played: Played::Pressed { key: 60, velocity: 1.0 } },
        Event { at: 1000, played: Played::Released { key: 60 } },
    ];
    let one = render_with_input(&patch, CONFIG, &[LENGTH], &played, &input);
    // Heard as sent while the key is down; let go where the next chunk begins, at 1024.
    assert_same_bits(&one.left[..1000], &input[0][..1000]);
    assert!(one.left[1024..].iter().all(|&sample| sample == 0.0));
}

#[test]
fn it_is_the_same_in_any_blocks_as_the_reference() {
    let input = sent();
    let refs: Vec<&[f32]> = input.iter().map(Vec::as_slice).collect();
    let played = [
        Event { at: 37, played: Played::Pressed { key: 60, velocity: 1.0 } },
        Event { at: 500, played: Played::Pressed { key: 64, velocity: 0.5 } },
        Event { at: 1500, played: Played::Released { key: 60 } },
    ];
    for patch in [into_the_sum(HostInputSignals { port: 1, channels: 3 }).0, through_the_voices()] {
        let [left, right] = render_one_sample_at_a_time_with_input(&patch, CONFIG, LENGTH, &played, &refs);
        for blocks in [vec![LENGTH], vec![1; LENGTH], vec![7, 64, 129, 2800]] {
            let heard = render_as_planned_with_input(&patch, CONFIG, &blocks, &played, &input);
            assert_same_bits(&heard.left, &left);
            assert_same_bits(&heard.right, &right);
        }
    }
}
