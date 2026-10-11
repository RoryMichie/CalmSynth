//! Muting, soloing, and bypassing (docs/engine/graph.md, section 6): a mute or a solo plays
//! exactly as the patch would with the connections it silences taken out by hand, bit for bit; a
//! modulation goes with its modulator; what is silenced is said; a bypass plays as the patch with
//! its sound joined past the module by hand; and all are saved with the patch.

use calmsynth_engine::modules::{
    Envelope, EnvelopeCurves, EnvelopeMode, Filter, Oscillator, Retrigger, Shape, SummedVoices,
};
use calmsynth_engine::silence::silenced;
use calmsynth_engine::{ConnectionId, Document, EngineConfig, Event, ModuleId, Played};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig { sample_rate: 48_000.0 };

/// The patch: a saw and a square into a low pass, the saw straight into the voice sum beside
/// it too, and a triangle into the voice sum; an envelope on the cutoff and a slow sine on the
/// Q.
struct Patch {
    document: Document,
    saw: ModuleId,
    square: ModuleId,
    triangle: ModuleId,
    filter: ModuleId,
    envelope: ModuleId,
    sine: ModuleId,
    saw_into_filter: ConnectionId,
    saw_into_sum: ConnectionId,
    triangle_into_sum: ConnectionId,
    /// Each modulation's connection into the filter.
    envelope_into_cutoff: ConnectionId,
    sine_into_q: ConnectionId,
}

fn patch() -> Patch {
    let mut document = Document::new();
    let saw = document.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let square = document.add(Oscillator::ratio(1.5).shaped(Shape::Square));
    let triangle = document.add(Oscillator::ratio(2.0).shaped(Shape::Triangle));
    let filter = document.add(Filter::low_pass(800.0));
    let sum = document.add(SummedVoices { amplitude: 0.3 });
    let envelope = document.add(Envelope {
        attack: 0.01,
        decay: 0.2,
        sustain: 0.3,
        release: 0.1,
        retrigger: Retrigger::EveryNote,
        mode: EnvelopeMode::Gated,
        hold: 0.0,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::default(),
    });
    let sine = document.add(Oscillator::ratio(0.01).shaped(Shape::Sine));
    let output = document.output();
    let mut connect = |from: ModuleId, to: ModuleId, port: usize| {
        document.connect(from.port(0), to.port(port)).unwrap().id
    };
    let saw_into_filter = connect(saw, filter, Filter::AUDIO);
    connect(square, filter, Filter::AUDIO);
    let saw_into_sum = connect(saw, sum, SummedVoices::AUDIO);
    let triangle_into_sum = connect(triangle, sum, SummedVoices::AUDIO);
    connect(filter, sum, SummedVoices::AUDIO);
    connect(sum, output, 0);
    let envelope_into_cutoff = document
        .modulate(envelope.port(0), filter.port(Filter::CUTOFF), 0.0, 3000.0)
        .unwrap()
        .to
        .id;
    let sine_into_q = document
        .modulate(sine.port(0), filter.port(Filter::Q), 0.0, 4.0)
        .unwrap()
        .to
        .id;
    Patch {
        document,
        saw,
        square,
        triangle,
        filter,
        envelope,
        sine,
        saw_into_filter,
        saw_into_sum,
        triangle_into_sum,
        envelope_into_cutoff,
        sine_into_q,
    }
}

fn pressed(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Pressed { key, velocity: 1.0 },
    }
}

fn played(document: &Document) -> (Vec<f32>, Vec<f32>) {
    let rendered = render(document, CONFIG, &[24_000], &[pressed(0, 48), pressed(9000, 55)]);
    (rendered.left, rendered.right)
}

/// `silencing` played as the patch with `cut` taken out by hand, bit for bit, and as something
/// other than the whole patch.
fn plays_as_cut(silencing: impl Fn(&mut Patch), cut: impl Fn(&Patch) -> Vec<ConnectionId>) {
    let mut silenced = patch();
    silencing(&mut silenced);
    let mut by_hand = patch();
    for connection in cut(&by_hand) {
        by_hand.document.disconnect(connection).unwrap();
    }
    let heard = played(&silenced.document);
    assert_eq!(heard, played(&by_hand.document));
    assert_ne!(heard, played(&patch().document));
    assert!(heard.0.iter().any(|&x| x != 0.0));
}

#[test]
fn a_muted_module_plays_as_if_its_connections_were_not_there() {
    plays_as_cut(
        |p| p.document.set_muted(p.saw, true).unwrap(),
        |p| vec![p.saw_into_filter, p.saw_into_sum],
    );
}

#[test]
fn a_muted_modulator_takes_its_modulation_with_it() {
    // Muted, the envelope's modulation does not hold the cutoff at its minimum; the cutoff rests
    // as it would with no modulation at all.
    plays_as_cut(
        |p| p.document.set_muted(p.envelope, true).unwrap(),
        |p| vec![p.envelope_into_cutoff],
    );
}

#[test]
fn a_soloed_sound_silences_its_sisters_as_far_as_the_output() {
    // The square: the saw into the filter beside it, and at the voice sum the saw straight in and
    // the triangle.
    plays_as_cut(
        |p| p.document.set_soloed(p.square, true).unwrap(),
        |p| vec![p.saw_into_filter, p.saw_into_sum, p.triangle_into_sum],
    );
}

#[test]
fn a_soloed_effect_keeps_what_feeds_it() {
    // The filter: both oscillators into it play on; the saw is cut only where it goes around the
    // filter, and the triangle with it.
    plays_as_cut(
        |p| p.document.set_soloed(p.filter, true).unwrap(),
        |p| vec![p.saw_into_sum, p.triangle_into_sum],
    );
}

#[test]
fn a_soloed_modulator_turns_off_the_other_modulations_of_what_it_modulates() {
    // The envelope on the cutoff: the sine on the Q goes; every sound plays on.
    plays_as_cut(
        |p| p.document.set_soloed(p.envelope, true).unwrap(),
        |p| vec![p.sine_into_q],
    );
}

#[test]
fn two_solos_keep_what_either_keeps_and_a_mute_beats_a_solo() {
    plays_as_cut(
        |p| {
            p.document.set_soloed(p.square, true).unwrap();
            p.document.set_soloed(p.triangle, true).unwrap();
        },
        |p| vec![p.saw_into_filter, p.saw_into_sum],
    );
    // The square soloed and muted: its sisters are silenced, and it is too, so nothing sounds.
    let mut p = patch();
    p.document.set_soloed(p.square, true).unwrap();
    p.document.set_muted(p.square, true).unwrap();
    let (left, right) = played(&p.document);
    assert!(left.iter().chain(&right).all(|&x| x == 0.0));
}

#[test]
fn what_is_silenced_is_said_and_cleared() {
    let mut p = patch();
    p.document.set_soloed(p.square, true).unwrap();
    let modules = silenced(&p.document).modules;
    assert_eq!(modules, [p.saw, p.triangle].into_iter().collect());
    p.document.set_soloed(p.envelope, true).unwrap();
    assert!(silenced(&p.document).modules.contains(&p.sine));
    p.document.set_muted(p.saw, true).unwrap();
    // The saw is muted, which is said of it, not that it is silenced.
    assert!(!silenced(&p.document).modules.contains(&p.saw));
    assert_eq!(p.document.clear_solos(), 2);
    assert_eq!(p.document.clear_mutes(), 1);
    assert_eq!(silenced(&p.document), Default::default());
    assert_eq!(played(&p.document), played(&patch().document));
}

/// A saw into two low passes in a row and on into the voice sum, and the connections, in order.
fn two_filters() -> (Document, [ModuleId; 3], [ConnectionId; 3]) {
    let mut document = Document::new();
    let saw = document.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let first = document.add(Filter::low_pass(800.0));
    let second = document.add(Filter::low_pass(3000.0));
    let sum = document.add(SummedVoices { amplitude: 0.3 });
    let output = document.output();
    let a = document.connect(saw.port(0), first.port(Filter::AUDIO)).unwrap().id;
    let b = document.connect(first.port(0), second.port(Filter::AUDIO)).unwrap().id;
    let c = document.connect(second.port(0), sum.port(SummedVoices::AUDIO)).unwrap().id;
    document.connect(sum.port(0), output.port(0)).unwrap();
    (document, [saw, first, second], [a, b, c])
}

#[test]
fn a_bypassed_module_plays_as_if_its_sound_went_straight_past_it() {
    let (mut bypassed, [_, first, _], _) = two_filters();
    bypassed.set_bypassed(first, true).unwrap();
    let (mut by_hand, [saw, _, second], [a, b, _]) = two_filters();
    by_hand.disconnect(a).unwrap();
    by_hand.disconnect(b).unwrap();
    by_hand.connect(saw.port(0), second.port(Filter::AUDIO)).unwrap();
    let heard = played(&bypassed);
    assert_eq!(heard, played(&by_hand));
    assert_ne!(heard, played(&two_filters().0));
    // Put back, it plays as the patch did.
    bypassed.set_bypassed(first, false).unwrap();
    assert_eq!(played(&bypassed), played(&two_filters().0));
}

#[test]
fn bypassed_modules_in_a_row_are_passed_together() {
    let (mut bypassed, [_, first, second], _) = two_filters();
    bypassed.set_bypassed(first, true).unwrap();
    bypassed.set_bypassed(second, true).unwrap();
    let (mut by_hand, [saw, _, _], [a, b, c]) = two_filters();
    for connection in [a, b, c] {
        by_hand.disconnect(connection).unwrap();
    }
    let sum = by_hand.modules().find(|&(_, spec)| spec.sums_voices()).unwrap().0;
    by_hand.connect(saw.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    assert_eq!(played(&bypassed), played(&by_hand));
    assert_eq!(bypassed.clear_bypasses(), 2);
    assert_eq!(played(&bypassed), played(&two_filters().0));
}

#[test]
fn only_a_module_with_sound_in_and_out_is_bypassed() {
    let (mut document, [saw, _, _], _) = two_filters();
    assert!(document.set_bypassed(saw, true).is_err());
    let sum = document.modules().find(|&(_, spec)| spec.sums_voices()).unwrap().0;
    assert!(document.set_bypassed(sum, true).is_err());
    assert!(!document.bypassed(saw));
}

#[test]
fn a_bypass_is_saved_with_the_patch() {
    let (mut document, [_, first, _], _) = two_filters();
    document.set_bypassed(first, true).unwrap();
    let text = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&document, None));
    assert!(text.contains("bypassed"));
    let loaded = calmsynth_patchfile::load_finding(
        &calmsynth_patchfile::from_text(&text).unwrap(),
        calmsynth_patchfile::blank,
        &|_| None,
    )
    .unwrap();
    let bypassed: Vec<bool> = loaded.modules().map(|(id, _)| loaded.bypassed(id)).collect();
    assert_eq!(bypassed.iter().filter(|&&b| b).count(), 1);
    assert_eq!(played(&loaded), played(&document));
}

#[test]
fn mutes_and_solos_are_saved_with_the_patch() {
    let mut p = patch();
    p.document.set_muted(p.triangle, true).unwrap();
    p.document.set_soloed(p.envelope, true).unwrap();
    let text = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&p.document, None));
    let loaded = calmsynth_patchfile::load_finding(
        &calmsynth_patchfile::from_text(&text).unwrap(),
        calmsynth_patchfile::blank,
        &|_| None,
    )
    .unwrap();
    let flags = |document: &Document| -> Vec<(String, bool, bool)> {
        document
            .modules()
            .map(|(id, _)| {
                (document.name(id).unwrap().to_string(), document.muted(id), document.soloed(id))
            })
            .collect()
    };
    assert_eq!(flags(&loaded), flags(&p.document));
    assert_eq!(played(&loaded), played(&p.document));
    // A patch with neither says nothing of them.
    let plain = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&patch().document, None));
    assert!(!plain.contains("muted") && !plain.contains("soloed"));
}
