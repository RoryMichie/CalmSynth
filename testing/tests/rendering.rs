//! A patch rendered with one key held and let go: what an instance writes to a file when its
//! player asks for a rendering.

use calmsynth_editing::{edit, patch_message, starting_patch};
use calmsynth_engine::Document;
use calmsynth_protocol::{Command, End, Module, Side};
use calmsynth_render::notes::{MOST_TAIL, held};

const RATE: u32 = 48_000;

fn module(document: &Document, kind: &str) -> Module {
    patch_message(document, None, 0, 0)
        .patch
        .modules
        .into_iter()
        .find(|module| module.kind == kind)
        .unwrap_or_else(|| panic!("no {kind}"))
}

fn input(module: &Module, name: &str) -> End {
    End {
        module: module.id,
        port: module
            .inputs
            .iter()
            .position(|input| input.name == name)
            .unwrap_or_else(|| panic!("no input called {name}")) as u32,
    }
}

fn loudest(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |most, sample| most.max(sample.abs()))
}

/// The starting patch with an amplitude envelope: the voice sum's amplitude rests at 0 and the
/// envelope adds up to a quarter, its release so many seconds.
fn enveloped(release: f32) -> Document {
    let mut document = starting_patch();
    let made = edit(
        &mut document,
        Command::Insert {
            place: calmsynth_protocol::Place::Free,
            module_kind: "envelope".into(),
        },
    )
    .unwrap()
    .expect("the envelope");
    let amplitude = input(&module(&document, "summed voices"), "amplitude");
    edit(
        &mut document,
        Command::SetRest {
            module: amplitude.module,
            port: amplitude.port,
            value: 0.0,
        },
    )
    .unwrap();
    edit(
        &mut document,
        Command::Modulate {
            from: End {
                module: made.number(),
                port: 0,
            },
            to: amplitude,
            side: Side::Both,
            minimum: 0.0,
            maximum: 0.25,
        },
    )
    .unwrap();
    // What is connected to an amplitude multiplies it unless told to add.
    let connection = patch_message(&document, None, 0, 0)
        .patch
        .connections
        .into_iter()
        .find(|connection| connection.to == amplitude)
        .expect("the modulation's connection")
        .id;
    edit(
        &mut document,
        Command::SetCombines {
            connection,
            combines: calmsynth_protocol::Combines::Adds,
        },
    )
    .unwrap();
    let length = input(&module(&document, "envelope"), "release");
    edit(
        &mut document,
        Command::SetRest {
            module: length.module,
            port: length.port,
            value: release,
        },
    )
    .unwrap();
    document
}

#[test]
fn a_key_is_held_and_let_go_and_the_patch_played_until_it_is_silent() {
    // With no envelope the sound stops with the key, within a chunk of it, and a tenth of a
    // second of the silence after it is kept.
    let bare = held(&starting_patch(), RATE, &[], 120.0,45, 0.8, 0.5).unwrap();
    assert_eq!((bare.rate, bare.right.len()), (RATE, bare.left.len()));
    assert!((28_800..=28_832).contains(&bare.left.len()), "{}", bare.left.len());
    assert!(loudest(&bare.left[..24_000]) > 0.1);
    assert_eq!(loudest(&bare.left[24_032..]), 0.0);

    // With one, its release is played out: a fifth of a second here, and then the tenth.
    let released = held(&enveloped(0.2), RATE, &[], 120.0,45, 0.8, 0.5).unwrap();
    let seconds = released.left.len() as f64 / f64::from(RATE);
    assert!((0.78..=0.802).contains(&seconds), "{seconds}");
    assert!(loudest(&released.left[24_000..28_800]) > 0.01, "the release sounds");
    assert!(loudest(&released.left[released.left.len() - 4_000..]) < 1e-4);
}

#[test]
fn a_rendering_ends_though_the_patch_never_falls_silent() {
    // A drone: the envelope never releases within the tail, so the tail is as long as it may be.
    let drone = held(&enveloped(10_000.0), RATE, &[], 120.0,45, 0.8, 0.25).unwrap();
    let most = ((0.25 + MOST_TAIL) * f64::from(RATE)) as usize + 1;
    assert_eq!(drone.left.len(), most);
}

#[test]
fn what_cannot_be_played_is_refused() {
    let patch = starting_patch();
    for seconds in [0.0, -1.0, f64::NAN, 601.0] {
        assert_eq!(
            held(&patch, RATE, &[], 120.0,45, 0.8, seconds).err().as_deref(),
            Some("a key is held for more than 0 and at most 600 seconds"),
            "{seconds}"
        );
    }
    assert_eq!(
        held(&patch, RATE, &[], 120.0,128, 0.8, 1.0).err().as_deref(),
        Some("keys are numbered from 0 to 127")
    );
    assert_eq!(
        held(&patch, 0, &[], 120.0, 45, 0.8, 1.0).err().as_deref(),
        Some("the patch is played nowhere yet")
    );
    // A macro there is none of is passed over, as one the host has that the patch never heard.
    assert!(held(&patch, RATE, &[(0, 0.5), (100_000, 0.5)], 120.0, 45, 0.8, 0.1).is_ok());
}
