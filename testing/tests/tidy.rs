//! Tidying (editing/src/tidy.rs, docs/engine/tidy.md): a gain at rest is taken out to the bit;
//! a level, a pan, and a dry wet are folded into the module before or after, what moved them
//! moving its minimixer, and the patch sounds as it did; a gain after the voice sum becomes the
//! sum's own; and what cannot be folded with the same sound is left: a muted trim, a neighbour
//! bypassed, a source heard elsewhere too, a gain for all voices moved per voice, and a sum whose
//! going would make the module after it per voice.

use calmsynth_editing::tidy;
use calmsynth_engine::minimixer::Role;
use calmsynth_engine::modules::{DryWet, Filter, Gain, NoteSignals, Oscillator, Pan, SummedVoices};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, Played, Voicing};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

fn played() -> Vec<Event> {
    vec![
        Event { at: 0, played: Played::Pressed { key: 57, velocity: 1.0 } },
        Event { at: 700, played: Played::Pressed { key: 64, velocity: 0.6 } },
        Event { at: 3000, played: Played::Released { key: 57 } },
    ]
}

fn heard(patch: &Document) -> Vec<f32> {
    render(patch, CONFIG, &[5000], &played()).both()
}

/// The two within a millionth of full scale of one another, and not silent.
fn assert_same_sound(before: &[f32], after: &[f32]) {
    assert_eq!(before.len(), after.len());
    assert!(before.iter().any(|&sample| sample.abs() > 0.01), "the patch is silent");
    let worst = before.iter().zip(after).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1e-6, "the two are {worst} apart at the worst");
}

fn has(patch: &Document, kind: &str) -> usize {
    patch.modules().filter(|(_, spec)| spec.name() == kind).count()
}

fn role(patch: &Document, module: ModuleId, role: Role) -> f32 {
    let port = patch.module(module).unwrap().minimixer().unwrap().port(role).expect("the module has the input");
    patch.rest(module.port(port)).unwrap()
}

/// A saw for all voices, a module after it, and the output; the module is not yet joined.
fn chain(module: impl calmsynth_engine::ModuleSpec + 'static) -> (Document, ModuleId, ModuleId) {
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::hertz(220.0));
    let module = patch.add(module);
    (patch, saw, module)
}

/// A saw for every voice into a gain, into the voice sum, into the output.
fn voiced(gain: Gain) -> (Document, ModuleId, ModuleId, ModuleId) {
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let saw = patch.add(Oscillator::ratio(1.0));
    let gain = patch.add(gain);
    let sum = patch.add(SummedVoices { amplitude: 0.25 });
    let output = patch.output();
    patch.connect(note.port(NoteSignals::PITCH), saw.port(Oscillator::PITCH)).unwrap();
    patch.connect(saw.port(0), gain.port(0)).unwrap();
    patch.connect(gain.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    (patch, saw, gain, sum)
}

#[test]
fn a_gain_at_rest_is_taken_out_to_the_bit() {
    let (mut patch, saw, gain) = chain(Gain { amplitude: 1.0 });
    let filter = patch.add(Filter::low_pass(900.0));
    let output = patch.output();
    patch.connect(saw.port(0), gain.port(0)).unwrap();
    patch.connect(gain.port(0), filter.port(0)).unwrap();
    patch.connect(filter.port(0), output.port(0)).unwrap();
    let before = heard(&patch);
    let said = tidy(&mut patch);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(has(&patch, "gain"), 0);
    assert_same_bits(&before, &heard(&patch));
    assert!(tidy(&mut patch).is_empty(), "tidied, there is nothing more to tidy");
}

#[test]
fn a_level_is_folded_into_the_oscillator_before_it() {
    let (mut patch, saw, gain, _) = voiced(Gain { amplitude: 0.5 });
    patch.set_rest(gain.port(Gain::DB), -3.0).unwrap();
    let before = heard(&patch);
    tidy(&mut patch);
    assert_eq!(has(&patch, "gain"), 0);
    assert_eq!(role(&patch, saw, Role::OutputAmplitude), 0.5);
    assert_eq!(role(&patch, saw, Role::OutputDb), -3.0);
    assert_same_sound(&before, &heard(&patch));
}

#[test]
fn what_moved_a_level_moves_the_minimixer() {
    let (mut patch, saw, gain, _) = voiced(Gain { amplitude: 1.0 });
    let slow = patch.add(Oscillator::hertz(40.0));
    let made = patch.modulate(slow.port(0), gain.port(Gain::AMPLITUDE), 0.2, 1.0).unwrap();
    let before = heard(&patch);
    tidy(&mut patch);
    assert_eq!(has(&patch, "gain"), 0);
    let port = patch.module(saw).unwrap().minimixer().unwrap().port(Role::OutputAmplitude).unwrap();
    assert_eq!(patch.connection(made.to.id).unwrap().to, saw.port(port), "the modulation is the oscillator's now");
    assert_same_sound(&before, &heard(&patch));
}

#[test]
fn a_level_whose_source_is_heard_elsewhere_is_folded_into_what_it_feeds() {
    let (mut patch, saw, gain) = chain(Gain { amplitude: 0.3 });
    let filter = patch.add(Filter::low_pass(900.0));
    let output = patch.output();
    patch.connect(saw.port(0), gain.port(0)).unwrap();
    patch.connect(saw.port(0), output.port(0)).unwrap();
    patch.connect(gain.port(0), filter.port(0)).unwrap();
    patch.connect(filter.port(0), output.port(0)).unwrap();
    let before = heard(&patch);
    tidy(&mut patch);
    assert_eq!(has(&patch, "gain"), 0);
    assert_eq!(role(&patch, filter, Role::InputAmplitude), 0.3);
    assert_eq!(role(&patch, saw, Role::OutputAmplitude), 1.0, "the saw is heard as it was by the output");
    assert_same_sound(&before, &heard(&patch));
}

#[test]
fn a_pan_is_folded_into_a_neighbour() {
    let (mut patch, saw, pan) = chain(Pan { pan: 0.4 });
    let filter = patch.add(Filter::low_pass(900.0));
    let output = patch.output();
    patch.connect(saw.port(0), pan.port(0)).unwrap();
    patch.connect(pan.port(0), filter.port(0)).unwrap();
    patch.connect(filter.port(0), output.port(0)).unwrap();
    let before = render(&patch, CONFIG, &[5000], &played());
    assert_ne!(before.left, before.right, "the pan is heard");
    tidy(&mut patch);
    assert_eq!(has(&patch, "pan"), 0);
    assert_same_sound(&before.both(), &heard(&patch));
}

#[test]
fn a_dry_wet_is_folded_into_the_module_whose_sound_is_its_wet() {
    let (mut patch, saw, mix) = chain(DryWet { dry: 0.7, wet: 0.4 });
    let filter = patch.add(Filter::low_pass(500.0));
    let level = patch.add(Gain { amplitude: 1.0 });
    let output = patch.output();
    patch.set_rest(level.port(Gain::DB), -2.0).unwrap();
    patch.connect(saw.port(0), filter.port(0)).unwrap();
    patch.connect(saw.port(0), mix.port(DryWet::DRY)).unwrap();
    patch.connect(filter.port(0), level.port(0)).unwrap();
    patch.connect(level.port(0), mix.port(DryWet::WET)).unwrap();
    patch.connect(mix.port(0), output.port(0)).unwrap();
    let before = heard(&patch);
    let said = tidy(&mut patch);
    assert_eq!((has(&patch, "dry wet"), has(&patch, "gain")), (0, 0), "{said:?}");
    assert_eq!(role(&patch, filter, Role::DryAmplitude), 0.7);
    assert_eq!(role(&patch, filter, Role::WetAmplitude), 0.4);
    assert_eq!(role(&patch, filter, Role::WetDb), -2.0, "the level before the mix is the wet's");
    assert_same_sound(&before, &heard(&patch));
}

#[test]
fn a_dry_that_is_not_what_the_module_hears_keeps_its_dry_wet() {
    let (mut patch, saw, mix) = chain(DryWet { dry: 0.7, wet: 0.4 });
    let first = patch.add(Filter::low_pass(2000.0));
    let second = patch.add(Filter::low_pass(500.0));
    let output = patch.output();
    patch.connect(saw.port(0), first.port(0)).unwrap();
    patch.connect(first.port(0), second.port(0)).unwrap();
    patch.connect(saw.port(0), mix.port(DryWet::DRY)).unwrap();
    patch.connect(second.port(0), mix.port(DryWet::WET)).unwrap();
    patch.connect(mix.port(0), output.port(0)).unwrap();
    assert!(tidy(&mut patch).is_empty());
}

#[test]
fn a_gain_after_the_voice_sum_becomes_the_sum_s_own() {
    let (mut patch, _, gain, sum) = voiced(Gain { amplitude: 1.0 });
    let output = patch.output();
    let master = patch.add(Gain { amplitude: 0.5 });
    patch.set_voicing(master, Voicing::Global).unwrap();
    patch.set_rest(master.port(Gain::DB), 4.0).unwrap();
    patch.set_rest(sum.port(SummedVoices::DB), -1.0).unwrap();
    let straight = patch.connections().find(|(_, c)| c.from == sum.port(0)).unwrap().0;
    patch.disconnect(straight).unwrap();
    patch.connect(sum.port(0), master.port(0)).unwrap();
    patch.connect(master.port(0), output.port(0)).unwrap();
    // Moved by a slow sine for all voices: each voice takes what the sum took.
    let slow = patch.add(Oscillator::hertz(30.0));
    patch.modulate(slow.port(0), master.port(Gain::DB), -6.0, 0.0).unwrap();
    let _ = gain;
    let before = heard(&patch);
    tidy(&mut patch);
    assert_eq!(has(&patch, "gain"), 0);
    assert_eq!(patch.rest(sum.port(SummedVoices::AMPLITUDE)), Some(0.125), "a quarter times a half");
    assert_eq!(patch.rest(sum.port(SummedVoices::DB)), Some(3.0), "-1 dB and 4 dB");
    assert_same_sound(&before, &heard(&patch));
}

#[test]
fn what_cannot_be_folded_with_the_same_sound_is_left() {
    // Muted.
    let (mut patch, _, gain, _) = voiced(Gain { amplitude: 0.5 });
    patch.set_muted(gain, true).unwrap();
    assert!(tidy(&mut patch).is_empty());

    // Its only neighbours are bypassed, which passes a minimixer by, or have no minimixer.
    let (mut patch, saw, gain) = chain(Gain { amplitude: 0.5 });
    let filter = patch.add(Filter::low_pass(900.0));
    let output = patch.output();
    patch.connect(saw.port(0), filter.port(0)).unwrap();
    patch.connect(filter.port(0), gain.port(0)).unwrap();
    patch.connect(gain.port(0), output.port(0)).unwrap();
    patch.set_bypassed(filter, true).unwrap();
    assert!(tidy(&mut patch).is_empty());

    // For all voices, after the sum, and moved by something per voice: before the sum each voice
    // would be moved by its own.
    let (mut patch, _, gain, sum) = voiced(Gain { amplitude: 1.0 });
    let output = patch.output();
    let master = patch.add(Gain { amplitude: 1.0 });
    patch.set_voicing(master, Voicing::Global).unwrap();
    let straight = patch.connections().find(|(_, c)| c.from == sum.port(0)).unwrap().0;
    patch.disconnect(straight).unwrap();
    patch.connect(sum.port(0), master.port(0)).unwrap();
    patch.connect(master.port(0), output.port(0)).unwrap();
    let note = patch.modules().find(|(_, spec)| spec.name() == "note").unwrap().0;
    patch.modulate(note.port(NoteSignals::VELOCITY), master.port(Gain::AMPLITUDE), 0.0, 1.0).unwrap();
    let before = heard(&patch);
    tidy(&mut patch);
    assert!(patch.module(master).is_some(), "the gain the velocity moves stays after the sum");
    assert!(patch.module(gain).is_none(), "the gain at rest before the sum goes");
    assert_same_sound(&before, &heard(&patch));
}

#[test]
fn a_sum_whose_going_would_change_another_module_s_voicing_stays() {
    // A gain for all voices sums the voices; the filter after it follows its inputs, and would
    // be per voice with the gain gone.
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let saw = patch.add(Oscillator::ratio(1.0));
    let gain = patch.add(Gain { amplitude: 1.0 });
    let filter = patch.add(Filter::low_pass(900.0));
    let output = patch.output();
    patch.set_voicing(gain, Voicing::Global).unwrap();
    patch.connect(note.port(NoteSignals::PITCH), saw.port(Oscillator::PITCH)).unwrap();
    patch.connect(saw.port(0), gain.port(0)).unwrap();
    patch.connect(gain.port(0), filter.port(0)).unwrap();
    patch.connect(filter.port(0), output.port(0)).unwrap();
    assert!(!patch.per_voice().contains(&filter));
    let said = tidy(&mut patch);
    assert!(said.is_empty(), "{said:?}");
    assert!(patch.module(gain).is_some());
}
