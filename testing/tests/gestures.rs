//! The controller's gestures, each as docs/engine/graph.md, section 7, and docs/controller/tree.md and
//! docs/controller/dialogs.md have them.

use std::sync::Arc;

use calmsynth_engine::gestures::{self, Insert};
use calmsynth_engine::modules::{
    Envelope, EnvelopeCurves, EnvelopeMode, Gain, Modulation, Mseg, Oscillator, Pan, Retrigger, Splitter, SummedVoices,
    WavetableOscillator,
};
use calmsynth_engine::settings::SettingChange;
use calmsynth_engine::{Combines, Document, EditError, End, ModuleId, Voicing};
use calmsynth_testing::test_table;

fn envelope() -> Envelope {
    Envelope {
        attack: 0.01,
        decay: 0.1,
        sustain: 0.5,
        release: 0.1,
        retrigger: Retrigger::EveryNote,
        mode: EnvelopeMode::Gated,
        hold: 0.0,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::EXPONENTIAL,
    }
}

/// The ends of every connection, as (from module, from port, to module, to port), in order.
fn wiring(patch: &Document) -> Vec<(ModuleId, usize, ModuleId, usize)> {
    patch.connections().map(|(_, c)| (c.from.module, c.from.port, c.to.module, c.to.port)).collect()
}

/// waves1 into gain1 into the output.
fn chain() -> (Document, ModuleId, ModuleId) {
    let mut patch = Document::new();
    let osc = patch.add(Oscillator::hertz(220.0));
    let gain = patch.add(Gain { amplitude: 0.5 });
    let output = patch.output();
    patch.connect(osc.port(0), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(0), output.port(0)).unwrap();
    (patch, osc, gain)
}

#[test]
fn sound_to_sound_is_a_plain_connection() {
    let mut patch = Document::new();
    let osc = patch.add(Oscillator::hertz(220.0));
    let output = patch.output();
    gestures::connect(&mut patch, osc.port(0), output.port(0)).unwrap();
    assert_eq!(wiring(&patch), [(osc, 0, output, 0)]);
}

#[test]
fn anything_else_makes_a_modulation_at_the_input_s_depth() {
    let mut patch = Document::new();
    let lfo = patch.add(Oscillator::hertz(2.0));
    let osc = patch.add(Oscillator::hertz(220.0));
    gestures::connect(&mut patch, lfo.port(0), osc.port(Oscillator::PITCH)).unwrap();
    let modulation =
        patch.modules().find(|(_, spec)| spec.is_modulation()).map(|(id, _)| id).expect("a modulation was made");
    assert_eq!(wiring(&patch), [(lfo, 0, modulation, 0), (modulation, 0, osc, Oscillator::PITCH)]);
    // Pitch starts a semitone either way, and adds.
    let debug = format!("{:?}", patch.module(modulation).unwrap());
    assert!(debug.contains("minimum: -1.0") && debug.contains("maximum: 1.0"), "{debug}");
    let (_, into) = patch.connections().nth(1).unwrap();
    assert_eq!(into.combines, Combines::Adds);
    // An envelope into a gain multiplies, from 1 to 2.
    let env = patch.add(envelope());
    let gain = patch.add(Gain { amplitude: 0.5 });
    gestures::connect(&mut patch, env.port(0), gain.port(Gain::AMPLITUDE)).unwrap();
    let (_, into) = patch.connections().last().unwrap();
    assert_eq!(into.combines, Combines::Multiplies);
}

#[test]
fn deleting_a_module_joins_what_fed_it_to_where_it_went() {
    let (mut patch, osc, gain) = chain();
    gestures::remove_module(&mut patch, gain).unwrap();
    assert_eq!(wiring(&patch), [(osc, 0, patch.output(), 0)]);
}

#[test]
fn the_core_modules_are_neither_deleted_nor_added() {
    let mut patch = Document::new();
    let sum = patch.add(SummedVoices { amplitude: 1.0 });
    assert_eq!(patch.name(sum), Some("voice sum"));
    assert_eq!(gestures::remove_module(&mut patch, sum), Err(EditError::Core));
    let output = patch.output();
    assert_eq!(gestures::remove_module(&mut patch, output), Err(EditError::Core));
    let refused = gestures::insert(&mut patch, Insert::Free, Arc::new(SummedVoices { amplitude: 1.0 }));
    assert_eq!(refused, Err(EditError::Core));
}

#[test]
fn unthreading_a_lonely_source_joins_it_on_and_one_that_is_not_is_left() {
    // waves1 into gain1 into the output: cutting waves1 from gain1 leaves waves1 feeding
    // nothing, so it goes where gain1 went.
    let (mut patch, osc, gain) = chain();
    let cut = patch.connections().next().unwrap().0;
    gestures::remove_connection(&mut patch, cut).unwrap();
    let output = patch.output();
    assert_eq!(wiring(&patch), [(gain, 0, output, 0), (osc, 0, output, 0)]);

    // With waves1 also feeding the output straight, cutting it from gain1 adds nothing.
    let (mut patch, osc, gain) = chain();
    let output = patch.output();
    patch.connect(osc.port(0), output.port(0)).unwrap();
    let cut = patch.connections().next().unwrap().0;
    gestures::remove_connection(&mut patch, cut).unwrap();
    assert_eq!(wiring(&patch), [(gain, 0, output, 0), (osc, 0, output, 0)]);
}

/// waves1 into the voice sum into the output, waves1 as `voicing` says.
fn voiced(voicing: Voicing) -> (Document, ModuleId, ModuleId) {
    let mut patch = Document::new();
    let osc = patch.add(Oscillator::hertz(220.0));
    patch.set_voicing(osc, voicing).unwrap();
    let sum = patch.add(SummedVoices { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(osc.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    (patch, osc, sum)
}

#[test]
fn a_per_voice_source_cut_from_the_voice_sum_is_not_joined_past_it() {
    let (mut patch, _, sum) = voiced(Voicing::PerVoice);
    let cut = patch.connections().next().unwrap().0;
    gestures::remove_connection(&mut patch, cut).unwrap();
    assert_eq!(wiring(&patch), [(sum, 0, patch.output(), 0)]);

    // A source for all voices is one signal on either side of the sum, and goes on to the output.
    let (mut patch, osc, sum) = voiced(Voicing::Global);
    let cut = patch.connections().next().unwrap().0;
    gestures::remove_connection(&mut patch, cut).unwrap();
    let output = patch.output();
    assert_eq!(wiring(&patch), [(sum, 0, output, 0), (osc, 0, output, 0)]);
}

#[test]
fn deleting_a_module_joins_nothing_across_the_voices() {
    // A per-voice waves1 into a global gain into the output: the gain heard the voices summed,
    // and waves1 is not joined to the output in its place.
    let (mut patch, osc, gain) = chain();
    patch.set_voicing(osc, Voicing::PerVoice).unwrap();
    patch.set_voicing(gain, Voicing::Global).unwrap();
    gestures::remove_module(&mut patch, gain).unwrap();
    assert_eq!(wiring(&patch), []);

    // Into a per-voice gain into the voice sum, it is joined to the sum.
    let (mut patch, osc, sum) = voiced(Voicing::PerVoice);
    let gain =
        gestures::insert(&mut patch, Insert::Before(sum.port(SummedVoices::AUDIO)), Arc::new(Gain { amplitude: 0.5 }))
            .unwrap();
    gestures::remove_module(&mut patch, gain).unwrap();
    let output = patch.output();
    assert_eq!(wiring(&patch), [(sum, 0, output, 0), (osc, 0, sum, SummedVoices::AUDIO)]);
}

#[test]
fn deleting_a_connection_through_a_modulation_deletes_the_modulation() {
    let mut patch = Document::new();
    let lfo = patch.add(Oscillator::hertz(2.0));
    let osc = patch.add(Oscillator::hertz(220.0));
    gestures::connect(&mut patch, lfo.port(0), osc.port(Oscillator::PITCH)).unwrap();
    let into_pitch = patch.connections().nth(1).unwrap().0;
    gestures::remove_connection(&mut patch, into_pitch).unwrap();
    assert!(patch.connections().next().is_none());
    assert!(!patch.modules().any(|(_, spec)| spec.is_modulation()));
}

/// waves1 into gain1 into the output; an envelope opening gain1's gain through a modulation; and
/// an LFO moving that modulation's maximum through a modulation of its own. Gives the patch, the
/// oscillator, the gain, the envelope, and the LFO.
fn depth_modulated() -> (Document, ModuleId, ModuleId, ModuleId, ModuleId) {
    let (mut patch, osc, gain) = chain();
    let env = patch.add(envelope());
    gestures::connect(&mut patch, env.port(0), gain.port(Gain::AMPLITUDE)).unwrap();
    let opening = modulation(&patch).expect("the envelope's modulation");
    let lfo = patch.add(Oscillator::hertz(2.0));
    gestures::connect(&mut patch, lfo.port(0), opening.port(Modulation::MAXIMUM)).unwrap();
    assert_eq!(modulations(&patch), 2);
    (patch, osc, gain, env, lfo)
}

fn modulations(patch: &Document) -> usize {
    patch.modules().filter(|(_, spec)| spec.is_modulation()).count()
}

#[test]
fn a_modulation_s_maximum_is_modulated_as_any_parameter_is_and_goes_with_it() {
    // Deleting the envelope's connection into the gain deletes its modulation, and with it the
    // modulation of its maximum, which would move nothing.
    let (mut patch, osc, gain, ..) = depth_modulated();
    let into_gain = patch.connections().find(|(_, c)| c.to == gain.port(Gain::AMPLITUDE)).unwrap().0;
    gestures::remove_connection(&mut patch, into_gain).unwrap();
    assert_eq!(modulations(&patch), 0);
    let output = patch.output();
    assert_eq!(wiring(&patch), [(osc, 0, gain, Gain::AUDIO), (gain, 0, output, 0)]);

    // Deleting the connection into the maximum deletes only the modulation of the maximum.
    let (mut patch, _, gain, env, _) = depth_modulated();
    let opening = modulation(&patch).unwrap();
    let into_maximum = patch.connections().find(|(_, c)| c.to == opening.port(Modulation::MAXIMUM)).unwrap().0;
    gestures::remove_connection(&mut patch, into_maximum).unwrap();
    assert_eq!(modulations(&patch), 1);
    assert!(wiring(&patch).contains(&(env, 0, opening, Modulation::SIGNAL)));
    assert!(wiring(&patch).contains(&(opening, 0, gain, Gain::AMPLITUDE)));
}

#[test]
fn deleting_a_module_deletes_the_modulations_through_which_it_moved_or_was_moved() {
    // The envelope gone, its modulation of the gain has nothing to hear, and goes, with the
    // LFO's modulation of its maximum.
    let (mut patch, osc, gain, env, lfo) = depth_modulated();
    gestures::remove_module(&mut patch, env).unwrap();
    assert_eq!(modulations(&patch), 0);
    assert!(patch.module(lfo).is_some());
    let output = patch.output();
    assert_eq!(wiring(&patch), [(osc, 0, gain, Gain::AUDIO), (gain, 0, output, 0)]);

    // The gain gone, the modulation has nothing to move; the oscillator is joined on.
    let (mut patch, osc, gain, ..) = depth_modulated();
    gestures::remove_module(&mut patch, gain).unwrap();
    assert_eq!(modulations(&patch), 0);
    assert_eq!(wiring(&patch), [(osc, 0, patch.output(), 0)]);

    // The LFO gone, only its own modulation goes.
    let (mut patch, _, _, _, lfo) = depth_modulated();
    gestures::remove_module(&mut patch, lfo).unwrap();
    assert_eq!(modulations(&patch), 1);
}

#[test]
fn insert_between_threads_the_new_module_into_the_connection() {
    let mut patch = Document::new();
    let osc = patch.add(Oscillator::hertz(220.0));
    let output = patch.output();
    patch.connect(osc.port(0), output.port(0)).unwrap();
    let connection = patch.connections().next().unwrap().0;
    let gain = gestures::insert(&mut patch, Insert::Between(connection), Arc::new(Gain { amplitude: 0.5 })).unwrap();
    assert_eq!(patch.name(gain), Some("gain1"));
    assert_eq!(wiring(&patch), [(osc, 0, gain, Gain::AUDIO), (gain, 0, output, 0)]);
}

#[test]
fn insert_before_a_copy_fm_connects_the_new_oscillators_copies_and_nothing_else() {
    // A wavetable oscillator, for all voices, into the output; another before its copy FM.
    let mut patch = Document::new();
    let carrier = patch.add(WavetableOscillator::ratio(test_table(), 1.0));
    let output = patch.output();
    patch.connect(carrier.port(0), output.port(0)).unwrap();
    patch.set_voicing(carrier, Voicing::Global).unwrap();
    let to = carrier.port(WavetableOscillator::COPY_FM);
    let kind = calmsynth_engine::kinds::entry("wavetable").unwrap();
    let first = gestures::insert(&mut patch, Insert::Before(to), kind.make()).unwrap();
    // Its copies into the copy FM, straight, and its sound into nothing.
    assert_eq!(modulations(&patch), 0);
    assert_eq!(
        sorted(wiring(&patch)),
        sorted(vec![
            (carrier, 0, output, 0),
            (first, WavetableOscillator::COPIES_OUT, carrier, WavetableOscillator::COPY_FM)
        ])
    );
    // It plays as the oscillator it moves does.
    assert_eq!(patch.voicing(first), Some(Voicing::Global));
    // Another goes in beside the first, which stays.
    let second = gestures::insert(&mut patch, Insert::Before(to), kind.make()).unwrap();
    assert_eq!(
        sorted(wiring(&patch)),
        sorted(vec![
            (carrier, 0, output, 0),
            (first, WavetableOscillator::COPIES_OUT, carrier, WavetableOscillator::COPY_FM),
            (second, WavetableOscillator::COPIES_OUT, carrier, WavetableOscillator::COPY_FM),
        ])
    );
    // A module with no copies to give is refused, and the patch is as it was.
    let before = patch.modules().count();
    let refused = gestures::insert(&mut patch, Insert::Before(to), Arc::new(Gain { amplitude: 0.5 }));
    assert_eq!(refused, Err(EditError::Copies));
    assert_eq!(patch.modules().count(), before);
    // The kind that input takes is what the catalogue's key makes.
    let input = patch.module(carrier).unwrap().inputs()[WavetableOscillator::COPY_FM];
    assert_eq!(calmsynth_engine::kinds::giving(input.signal), Some("wavetable"));
    assert!(kind.make().outputs().iter().any(|output| output.signal == input.signal));
    assert_eq!(calmsynth_engine::kinds::giving(calmsynth_engine::Signal::Stereo), None);
}

#[test]
fn a_module_whose_outputs_are_one_sound_in_parts_gives_every_part_on() {
    // A band splitter between, before an input, and before an output: every band goes on, so the
    // sound is whole until a band is taken elsewhere.
    let (mut patch, osc, gain) = chain();
    let output = patch.output();
    let connection = patch.connections().next().unwrap().0;
    let split = gestures::insert(&mut patch, Insert::Between(connection), Arc::new(Splitter::new(3))).unwrap();
    assert_eq!(
        sorted(wiring(&patch)),
        sorted(vec![
            (osc, 0, split, Splitter::AUDIO),
            (split, 0, gain, Gain::AUDIO),
            (split, 1, gain, Gain::AUDIO),
            (split, 2, gain, Gain::AUDIO),
            (gain, 0, output, 0),
        ])
    );

    let (mut patch, _, gain) = chain();
    let output = patch.output();
    let split = gestures::insert(&mut patch, Insert::Before(output.port(0)), Arc::new(Splitter::new(2))).unwrap();
    for band in 0..2 {
        assert!(wiring(&patch).contains(&(split, band, output, 0)));
    }
    assert!(wiring(&patch).contains(&(gain, 0, split, Splitter::AUDIO)));
    assert!(!wiring(&patch).contains(&(gain, 0, output, 0)));

    let (mut patch, osc, gain) = chain();
    let split = gestures::insert(&mut patch, Insert::Leaving(osc.port(0)), Arc::new(Splitter::new(2))).unwrap();
    assert_eq!(
        sorted(wiring(&patch)),
        sorted(vec![
            (osc, 0, split, Splitter::AUDIO),
            (split, 0, gain, Gain::AUDIO),
            (split, 1, gain, Gain::AUDIO),
            (gain, 0, patch.output(), 0),
        ])
    );

    // Before a parameter it modulates by its first output alone, and a module of one sound and
    // more outputs beside it gives on its first.
    let (mut patch, _, gain) = chain();
    let before = patch.connections().count();
    gestures::insert(&mut patch, Insert::Before(gain.port(Gain::AMPLITUDE)), Arc::new(Splitter::new(4))).unwrap();
    assert_eq!(patch.connections().count(), before + 2);
}

/// waves1 into gain1 into the output, as [`chain`], with the wiring a splitter of `bands` makes
/// of it between the two.
fn split_chain(bands: usize) -> (Document, ModuleId, ModuleId, ModuleId) {
    let (mut patch, osc, gain) = chain();
    let connection = patch.connections().next().unwrap().0;
    let split = gestures::insert(&mut patch, Insert::Between(connection), Arc::new(Splitter::new(bands))).unwrap();
    (patch, osc, split, gain)
}

/// waves1 into `first` into `second` into the output, where `parts` says how many bands go from
/// one that is a splitter.
fn assert_in_a_row(patch: &Document, osc: ModuleId, first: (ModuleId, usize), second: (ModuleId, usize)) {
    let mut expected = vec![(osc, 0, first.0, 0)];
    expected.extend((0..first.1).map(|port| (first.0, port, second.0, 0)));
    expected.extend((0..second.1).map(|port| (second.0, port, patch.output(), 0)));
    assert_eq!(sorted(wiring(patch)), sorted(expected));
}

#[test]
fn replacing_keeps_a_sound_in_parts_whole() {
    // A module replaced by a splitter: every band goes where it went.
    let (mut patch, osc, gain) = chain();
    let split = gestures::replace(&mut patch, gain, Arc::new(Splitter::new(3))).unwrap();
    let output = patch.output();
    let mut expected = vec![(osc, 0, split, Splitter::AUDIO)];
    expected.extend((0..3).map(|band| (split, band, output, 0)));
    assert_eq!(sorted(wiring(&patch)), sorted(expected));

    // More bands and then fewer, and back to one sound.
    let more = gestures::replace(&mut patch, split, Arc::new(Splitter::new(4))).unwrap();
    assert_eq!(patch.connections().count(), 5);
    let fewer = gestures::replace(&mut patch, more, Arc::new(Splitter::new(2))).unwrap();
    assert_eq!(patch.connections().count(), 3);
    let gain = gestures::replace(&mut patch, fewer, Arc::new(Gain { amplitude: 0.5 })).unwrap();
    assert_eq!(sorted(wiring(&patch)), sorted(vec![(osc, 0, gain, Gain::AUDIO), (gain, 0, output, 0)]));

    // A band taken elsewhere is not lost with the splitter: one sound goes everywhere they did.
    let (mut patch, _, split, after) = split_chain(2);
    let output = patch.output();
    let second = patch.connections().find(|(_, c)| c.from == split.port(1)).unwrap().0;
    patch.disconnect(second).unwrap();
    patch.connect(split.port(1), output.port(0)).unwrap();
    let new = gestures::replace(&mut patch, split, Arc::new(Gain { amplitude: 1.0 })).unwrap();
    assert!(wiring(&patch).contains(&(new, 0, after, Gain::AUDIO)));
    assert!(wiring(&patch).contains(&(new, 0, output, 0)));
}

#[test]
fn a_splitter_given_more_or_fewer_bands_stays_whole() {
    let bands = |patch: &mut Document, split: ModuleId, count: i64| {
        let new = patch.module(split).unwrap().with_setting("bands", &SettingChange::Whole(count)).unwrap();
        gestures::change_spec(patch, split, new)
    };
    let (mut patch, osc, split, gain) = split_chain(2);
    bands(&mut patch, split, 4).unwrap();
    assert_in_a_row(&patch, osc, (split, 4), (gain, 1));
    bands(&mut patch, split, 3).unwrap();
    assert_in_a_row(&patch, osc, (split, 3), (gain, 1));

    // A top band taken elsewhere: the new bands go with it, and fold back into it, but it is
    // not folded into a band that goes somewhere else.
    let output = patch.output();
    let top = patch.connections().find(|(_, c)| c.from == split.port(2)).unwrap().0;
    patch.disconnect(top).unwrap();
    patch.connect(split.port(2), output.port(0)).unwrap();
    bands(&mut patch, split, 4).unwrap();
    assert!(wiring(&patch).contains(&(split, 3, output, 0)));
    assert!(!wiring(&patch).contains(&(split, 3, gain, Gain::AUDIO)));
    bands(&mut patch, split, 3).unwrap();
    let before = wiring(&patch);
    assert_eq!(bands(&mut patch, split, 2), Err(EditError::DifferentPorts));
    assert_eq!(wiring(&patch), before);

    // Nothing connected to the top band, nothing is connected to the new one.
    let mut patch = Document::new();
    let split = patch.add(Splitter::new(2));
    bands(&mut patch, split, 3).unwrap();
    assert!(wiring(&patch).is_empty());
}

#[test]
fn swapping_and_moving_take_every_part() {
    let (mut patch, osc, split, gain) = split_chain(3);
    gestures::swap_modules(&mut patch, split, gain).unwrap();
    assert_in_a_row(&patch, osc, (gain, 1), (split, 3));
    gestures::swap_modules(&mut patch, gain, split).unwrap();
    assert_in_a_row(&patch, osc, (split, 3), (gain, 1));

    let output = patch.output();
    gestures::move_module(&mut patch, split, Insert::Before(output.port(0))).unwrap();
    assert_in_a_row(&patch, osc, (gain, 1), (split, 3));
    let first = patch.connections().find(|(_, c)| c.from.module == osc).unwrap().0;
    gestures::move_module(&mut patch, split, Insert::Between(first)).unwrap();
    assert_in_a_row(&patch, osc, (split, 3), (gain, 1));
}

#[test]
fn a_duplicated_splitter_s_copy_gives_it_every_part() {
    let (mut patch, osc, split, gain) = split_chain(3);
    let copy = gestures::duplicate(&mut patch, split).unwrap();
    let mut expected = vec![(osc, 0, copy, Splitter::AUDIO), (gain, 0, patch.output(), 0)];
    expected.extend((0..3).map(|band| (copy, band, split, Splitter::AUDIO)));
    expected.extend((0..3).map(|band| (split, band, gain, Gain::AUDIO)));
    assert_eq!(sorted(wiring(&patch)), sorted(expected));
}

#[test]
fn a_splitter_beside_a_module_goes_where_it_goes_from_every_part() {
    let (mut patch, osc, gain) = chain();
    let split = gestures::insert(&mut patch, Insert::Beside(osc), Arc::new(Splitter::new(3))).unwrap();
    for band in 0..3 {
        assert!(wiring(&patch).contains(&(split, band, gain, Gain::AUDIO)));
    }
}

#[test]
fn insert_before_takes_every_connection_into_the_input() {
    let mut patch = Document::new();
    let a = patch.add(Oscillator::hertz(220.0));
    let b = patch.add(Oscillator::hertz(330.0));
    let output = patch.output();
    patch.connect(a.port(0), output.port(0)).unwrap();
    patch.connect(b.port(0), output.port(0)).unwrap();
    let gain = gestures::insert(&mut patch, Insert::Before(output.port(0)), Arc::new(Gain { amplitude: 0.5 })).unwrap();
    assert_eq!(wiring(&patch), [(a, 0, gain, Gain::AUDIO), (b, 0, gain, Gain::AUDIO), (gain, 0, output, 0)]);
}

#[test]
fn insert_before_with_no_input_for_sound_joins_what_the_input_hears() {
    // waves1, per voice, into the voice sum: a second oscillator before the voice sum has
    // nowhere to take waves1's sound in, so it goes in beside it, and plays as it does.
    let mut patch = Document::new();
    let osc = patch.add(Oscillator::ratio(1.0));
    let sum = patch.add(SummedVoices { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(osc.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    patch.set_voicing(osc, Voicing::Global).unwrap();
    let second =
        gestures::insert(&mut patch, Insert::Before(sum.port(SummedVoices::AUDIO)), Arc::new(Oscillator::ratio(2.0)))
            .unwrap();
    assert_eq!(patch.name(second), Some("waves2"));
    assert_eq!(patch.voicing(second), Some(Voicing::Global));
    assert_eq!(
        wiring(&patch),
        [(osc, 0, sum, SummedVoices::AUDIO), (sum, 0, output, 0), (second, 0, sum, SummedVoices::AUDIO)]
    );
}

fn sorted(mut wiring: Vec<(ModuleId, usize, ModuleId, usize)>) -> Vec<(ModuleId, usize, ModuleId, usize)> {
    wiring.sort();
    wiring
}

#[test]
fn insert_before_an_output_takes_every_connection_leaving_it() {
    let (mut patch, osc, gain) = chain();
    let output = patch.output();
    patch.connect(osc.port(0), output.port(0)).unwrap();
    let new = gestures::insert(&mut patch, Insert::Leaving(osc.port(0)), Arc::new(Gain { amplitude: 0.5 })).unwrap();
    assert_eq!(
        sorted(wiring(&patch)),
        sorted(vec![
            (gain, 0, output, 0),
            (new, 0, gain, Gain::AUDIO),
            (new, 0, output, 0),
            (osc, 0, new, Gain::AUDIO)
        ])
    );
}

#[test]
fn insert_before_an_output_moves_its_modulations_too() {
    let (mut patch, _, gain, env, _) = depth_modulated();
    let opening = patch.connections().find(|(_, c)| c.from == env.port(0)).unwrap().1.to;
    let new = gestures::insert(&mut patch, Insert::Leaving(env.port(0)), Arc::new(Gain { amplitude: 0.5 })).unwrap();
    let wiring = wiring(&patch);
    assert!(wiring.contains(&(env, 0, new, Gain::AUDIO)));
    assert!(wiring.contains(&(new, 0, opening.module, opening.port)));
    assert!(!wiring.iter().any(|&(from, port, to, _)| from == env && port == 0 && to != new));
    assert_eq!(modulations(&patch), 2);
    assert!(patch.connections().any(|(_, c)| c.to == gain.port(Gain::AMPLITUDE)));
}

#[test]
fn insert_before_an_output_with_no_input_for_sound_goes_beside_it() {
    let (mut patch, osc, gain) = chain();
    let before = wiring(&patch);
    let new = gestures::insert(&mut patch, Insert::Leaving(osc.port(0)), Arc::new(Oscillator::hertz(330.0))).unwrap();
    let mut expected = before;
    expected.push((new, 0, gain, Gain::AUDIO));
    assert_eq!(sorted(wiring(&patch)), sorted(expected));
}

#[test]
fn insert_before_an_output_connected_to_nothing_is_connected_to_it_alone() {
    let mut patch = Document::new();
    let osc = patch.add(Oscillator::hertz(220.0));
    let new = gestures::insert(&mut patch, Insert::Leaving(osc.port(0)), Arc::new(Gain { amplitude: 0.5 })).unwrap();
    assert_eq!(wiring(&patch), [(osc, 0, new, Gain::AUDIO)]);
}

#[test]
fn insert_beside_goes_where_the_module_goes() {
    let (mut patch, osc, gain) = chain();
    let second = gestures::insert(&mut patch, Insert::Beside(osc), Arc::new(Oscillator::hertz(330.0))).unwrap();
    assert_eq!(patch.name(second), Some("waves2"));
    assert!(wiring(&patch).contains(&(second, 0, gain, Gain::AUDIO)));
}

#[test]
fn insert_free_connects_nothing_and_says_so_in_the_name() {
    let (mut patch, ..) = chain();
    let before = patch.connections().count();
    let lfo = gestures::insert(&mut patch, Insert::Free, Arc::new(Oscillator::hertz(2.0))).unwrap();
    assert_eq!(patch.name(lfo), Some("free waves1"));
    assert_eq!(patch.connections().count(), before);
}

#[test]
fn inserted_free_an_oscillator_or_an_mseg_has_plain_edges_and_as_a_sound_smoothed_ones() {
    // The kind as the catalogue makes it is a sound; freed, it is a modulator, whose saw is a
    // ramp at every sample.
    let smoothing = |patch: &Document, module: ModuleId| {
        let spec = patch.module(module).unwrap();
        let setting = spec.settings().into_iter().find(|s| s.name == "edge smoothing").unwrap();
        match setting.value {
            calmsynth_engine::settings::SettingValue::Choice { chosen, options } => options[chosen],
            _ => panic!("edge smoothing is a choice"),
        }
    };
    let (mut patch, osc, ..) = chain();
    let sound = patch.add(Oscillator::ratio(1.0));
    assert_eq!(smoothing(&patch, sound), "smooth");
    let lfo = gestures::insert(&mut patch, Insert::Free, Arc::new(Oscillator::ratio(1.0))).unwrap();
    assert_eq!(smoothing(&patch, lfo), "none");
    let mseg = gestures::insert(&mut patch, Insert::Free, Arc::new(Mseg::triangle())).unwrap();
    assert_eq!(smoothing(&patch, mseg), "none");
    let drawn = gestures::insert(&mut patch, Insert::Beside(osc), Arc::new(Mseg::triangle())).unwrap();
    assert_eq!(smoothing(&patch, drawn), "smooth");
}

#[test]
fn insert_before_a_parameter_makes_a_free_modulator_of_it_and_keeps_what_was_there() {
    let mut patch = Document::new();
    let osc = patch.add(Oscillator::ratio(1.0));
    let output = patch.output();
    patch.connect(osc.port(0), output.port(0)).unwrap();
    let vibrato = patch.add(Oscillator::hertz(5.0));
    gestures::connect(&mut patch, vibrato.port(0), osc.port(Oscillator::PITCH)).unwrap();
    let before = wiring(&patch);
    // A VA as the list makes it, following the keyboard, per voice, starting with every note.
    let lfo =
        gestures::insert(&mut patch, Insert::Before(osc.port(Oscillator::PITCH)), Arc::new(Oscillator::ratio(1.0)))
            .unwrap();
    // Made as Insert free makes it, free running and for all voices, but not named free.
    assert_eq!(patch.name(lfo), Some("waves3"));
    assert_eq!(patch.voicing(lfo), Some(Voicing::Global));
    let spec = patch.module(lfo).unwrap();
    let tracking = spec.settings().into_iter().find(|s| s.name == "key tracking").unwrap();
    assert!(matches!(tracking.value, calmsynth_engine::settings::SettingValue::Number { value, .. } if value == 0.0));
    // Everything that was there still is, and the new one reaches the pitch through a
    // modulation of its own.
    let after = wiring(&patch);
    assert!(before.iter().all(|w| after.contains(w)));
    let modulations: Vec<ModuleId> =
        patch.modules().filter(|(_, spec)| spec.is_modulation()).map(|(id, _)| id).collect();
    assert_eq!(modulations.len(), 2);
    assert!(
        modulations.iter().any(|&m| after.contains(&(lfo, 0, m, 0)) && after.contains(&(m, 0, osc, Oscillator::PITCH)))
    );
}

#[test]
fn a_refused_insert_leaves_the_patch_as_it_was() {
    let (mut patch, ..) = chain();
    let modules = patch.modules().count();
    let output = patch.output();
    let refused = gestures::insert(
        &mut patch,
        Insert::Before(End { module: output, port: 9 }),
        Arc::new(Gain { amplitude: 0.5 }),
    );
    assert_eq!(refused, Err(EditError::NoSuchPort));
    assert_eq!(patch.modules().count(), modules);
}

/// waves1 into gain1 into the output, with lfo 1 moving waves1's pitch through a modulation, and
/// waves1's pitch resting a fifth up.
fn modulated() -> (Document, ModuleId, ModuleId, ModuleId) {
    let (mut patch, osc, gain) = chain();
    let lfo = patch.add(Oscillator::hertz(2.0));
    gestures::connect(&mut patch, lfo.port(0), osc.port(Oscillator::PITCH)).unwrap();
    patch.set_rest(osc.port(Oscillator::PITCH), 7.0).unwrap();
    (patch, osc, gain, lfo)
}

fn modulation(patch: &Document) -> Option<ModuleId> {
    patch.modules().find(|(_, spec)| spec.is_modulation()).map(|(id, _)| id)
}

#[test]
fn a_replaced_module_keeps_its_connections_rests_and_modulations_where_the_new_has_the_ports() {
    let (mut patch, osc, gain, lfo) = modulated();
    let wavetable =
        gestures::replace(&mut patch, osc, Arc::new(WavetableOscillator::ratio(test_table(), 1.0))).unwrap();
    assert_eq!(patch.name(wavetable), Some("WT1"));
    assert!(patch.module(osc).is_none());
    let modulation = modulation(&patch).expect("the modulation is kept");
    let output = patch.output();
    let mut wiring = wiring(&patch);
    wiring.sort_by_key(|&(from, ..)| from.number());
    assert_eq!(
        wiring,
        [
            (gain, 0, output, 0),
            (lfo, 0, modulation, 0),
            (modulation, 0, wavetable, WavetableOscillator::PITCH),
            (wavetable, 0, gain, Gain::AUDIO),
        ]
    );
    assert_eq!(patch.rest(wavetable.port(WavetableOscillator::PITCH)), Some(7.0));
}

#[test]
fn a_name_the_player_gave_is_kept_and_a_made_one_is_made_again() {
    let (mut patch, osc, ..) = modulated();
    patch.rename(osc, "growl").unwrap();
    let kept = gestures::replace(&mut patch, osc, Arc::new(Oscillator::ratio(2.0))).unwrap();
    assert_eq!(patch.name(kept), Some("growl"));

    let mut patch = Document::new();
    let free = gestures::insert(&mut patch, Insert::Free, Arc::new(Oscillator::hertz(2.0))).unwrap();
    let made = gestures::replace(&mut patch, free, Arc::new(WavetableOscillator::hertz(test_table(), 2.0))).unwrap();
    assert_eq!(patch.name(made), Some("free WT1"));
}

#[test]
fn a_modulation_the_new_module_has_no_input_for_is_deleted_and_the_sound_kept() {
    let (mut patch, osc, gain) = chain();
    let env = patch.add(envelope());
    gestures::connect(&mut patch, env.port(0), gain.port(Gain::AMPLITUDE)).unwrap();
    assert!(modulation(&patch).is_some());
    let pan = gestures::replace(&mut patch, gain, Arc::new(Pan { pan: 0.0 })).unwrap();
    assert!(modulation(&patch).is_none(), "a pan has no gain");
    let output = patch.output();
    assert_eq!(wiring(&patch), [(osc, 0, pan, Pan::AUDIO), (pan, 0, output, 0)]);
    assert_eq!(patch.name(pan), Some("pan1"));
}

#[test]
fn a_core_module_is_not_replaced() {
    let mut patch = Document::new();
    let sum = patch.add(SummedVoices { amplitude: 1.0 });
    assert_eq!(gestures::replace(&mut patch, sum, Arc::new(Gain { amplitude: 1.0 })), Err(EditError::Core));
    let output = patch.output();
    assert_eq!(gestures::replace(&mut patch, output, Arc::new(Gain { amplitude: 1.0 })), Err(EditError::Core));
}

/// The modulations whose signal is `from` and which move `to`.
fn modulations_between(patch: &Document, from: ModuleId, to: End) -> Vec<ModuleId> {
    let wired = wiring(patch);
    patch
        .modules()
        .filter(|(_, spec)| spec.is_modulation())
        .map(|(id, _)| id)
        .filter(|&m| wired.contains(&(from, 0, m, Modulation::SIGNAL)) && wired.contains(&(m, 0, to.module, to.port)))
        .collect()
}

#[test]
fn a_duplicate_is_connected_to_the_same_modules_with_its_modulations_copied() {
    let (mut patch, osc, gain, lfo) = modulated();
    patch.set_voicing(osc, Voicing::PerVoice).unwrap();
    let before = wiring(&patch);
    let copy = gestures::duplicate(&mut patch, osc).unwrap();
    assert_eq!(patch.name(copy), Some("waves3"));
    assert!(Arc::ptr_eq(&patch.spec(copy).unwrap(), &patch.spec(osc).unwrap()));
    assert_eq!(patch.voicing(copy), Some(Voicing::PerVoice));
    assert_eq!(patch.rest(copy.port(Oscillator::PITCH)), Some(7.0));
    // The original is as it was, and the copy feeds the same gain.
    let after = wiring(&patch);
    assert!(before.iter().all(|w| after.contains(w)));
    assert!(after.contains(&(copy, 0, gain, Gain::AUDIO)));
    // The LFO moves the copy's pitch through a modulation of its own, of the same depth.
    let original = modulations_between(&patch, lfo, osc.port(Oscillator::PITCH));
    let copied = modulations_between(&patch, lfo, copy.port(Oscillator::PITCH));
    assert_eq!((original.len(), copied.len(), modulations(&patch)), (1, 1, 2));
    assert!(Arc::ptr_eq(&patch.spec(original[0]).unwrap(), &patch.spec(copied[0]).unwrap()));
}

#[test]
fn a_duplicated_modulator_moves_what_the_original_moves() {
    let (mut patch, osc, _, lfo) = modulated();
    let copy = gestures::duplicate(&mut patch, lfo).unwrap();
    assert_eq!(modulations_between(&patch, copy, osc.port(Oscillator::PITCH)).len(), 1);
    assert_eq!(modulations_between(&patch, lfo, osc.port(Oscillator::PITCH)).len(), 1);
    assert_eq!(modulations(&patch), 2);
}

#[test]
fn a_duplicate_s_modulations_keep_what_moves_their_depth() {
    // The envelope opens the gain through a modulation whose maximum the LFO moves: the copy of
    // the envelope opens the gain through a modulation of its own, its maximum moved by the same
    // LFO through a modulation of its own too.
    let (mut patch, _, gain, env, lfo) = depth_modulated();
    let copy = gestures::duplicate(&mut patch, env).unwrap();
    assert_eq!(modulations(&patch), 4);
    let opening = modulations_between(&patch, copy, gain.port(Gain::AMPLITUDE));
    assert_eq!(opening.len(), 1);
    assert_eq!(modulations_between(&patch, lfo, opening[0].port(Modulation::MAXIMUM)).len(), 1);

    // The copy of the LFO moves the same maximum, the envelope's modulation not copied.
    let (mut patch, _, gain, env, lfo) = depth_modulated();
    let copy = gestures::duplicate(&mut patch, lfo).unwrap();
    assert_eq!(modulations(&patch), 3);
    let opening = modulations_between(&patch, env, gain.port(Gain::AMPLITUDE));
    assert_eq!(opening.len(), 1);
    assert_eq!(modulations_between(&patch, copy, opening[0].port(Modulation::MAXIMUM)).len(), 1);
}

#[test]
fn a_duplicate_sounds_as_the_original_does() {
    // waves1, its pitch moved by an LFO, into the output: duplicated, the output hears exactly twice
    // what it did.
    let mut patch = Document::new();
    let osc = patch.add(Oscillator::hertz(220.0));
    let output = patch.output();
    patch.connect(osc.port(0), output.port(0)).unwrap();
    let lfo = patch.add(Oscillator::hertz(3.0));
    gestures::connect(&mut patch, lfo.port(0), osc.port(Oscillator::PITCH)).unwrap();
    patch.set_tempo_synced(osc, true).unwrap();
    let render = |patch: &Document| {
        let played =
            [calmsynth_engine::Event { at: 0, played: calmsynth_engine::Played::Pressed { key: 60, velocity: 0.7 } }];
        calmsynth_render::render(patch, calmsynth_engine::EngineConfig::at(48_000.0), &[64; 100], &played).left
    };
    let once = render(&patch);
    let copy = gestures::duplicate(&mut patch, osc).unwrap();
    assert_eq!(patch.tempo_synced(copy), Some(true));
    let twice = render(&patch);
    assert!(once.iter().any(|&s| s != 0.0));
    assert_eq!(twice, once.iter().map(|s| 2.0 * s).collect::<Vec<f32>>());
}

#[test]
fn a_duplicated_effect_is_a_copy_before_it() {
    // waves1 into gain1 into the output, an envelope opening the gain: the copy takes what came
    // into the gain and feeds the gain alone, with a modulation of its own from the envelope.
    let (mut patch, osc, gain) = chain();
    let env = patch.add(envelope());
    gestures::connect(&mut patch, env.port(0), gain.port(Gain::AMPLITUDE)).unwrap();
    patch.set_rest(gain.port(Gain::AMPLITUDE), 0.25).unwrap();
    let coming = patch.connections().find(|(_, c)| c.from.module == osc).unwrap().0;
    let copy = gestures::duplicate(&mut patch, gain).unwrap();
    assert_eq!(patch.name(copy), Some("gain2"));
    assert_eq!(patch.rest(copy.port(Gain::AMPLITUDE)), Some(0.25));
    let output = patch.output();
    let sound: Vec<_> = wiring(&patch)
        .into_iter()
        .filter(|&(from, _, to, _)| [osc, gain, copy].contains(&from) && [gain, copy, output].contains(&to))
        .collect();
    assert_eq!(sound.len(), 3, "{sound:?} {:?}", (osc, gain, copy, output));
    for wire in [(osc, 0, copy, Gain::AUDIO), (copy, 0, gain, Gain::AUDIO), (gain, 0, output, 0)] {
        assert!(sound.contains(&wire), "{wire:?}");
    }
    // The connection that came in is the same one, moved.
    assert_eq!(patch.connection(coming).unwrap().to, copy.port(Gain::AUDIO));
    assert_eq!(modulations_between(&patch, env, gain.port(Gain::AMPLITUDE)).len(), 1);
    assert_eq!(modulations_between(&patch, env, copy.port(Gain::AMPLITUDE)).len(), 1);
    assert_eq!(modulations(&patch), 2);
    // Again: the newest copy is nearest the original.
    let second = gestures::duplicate(&mut patch, gain).unwrap();
    let wires = wiring(&patch);
    assert!(wires.contains(&(copy, 0, second, Gain::AUDIO)) && wires.contains(&(second, 0, gain, Gain::AUDIO)));
}

#[test]
fn a_duplicate_takes_the_next_number_or_one_of_its_own() {
    let (mut patch, osc, ..) = chain();
    patch.rename(osc, "Bass").unwrap();
    let first = gestures::duplicate(&mut patch, osc).unwrap();
    let second = gestures::duplicate(&mut patch, osc).unwrap();
    assert_eq!((patch.name(first), patch.name(second)), (Some("Bass 2"), Some("Bass 3")));
    let free = gestures::insert(&mut patch, Insert::Free, Arc::new(Oscillator::hertz(2.0))).unwrap();
    let copy = gestures::duplicate(&mut patch, free).unwrap();
    assert_eq!(patch.name(copy), Some("free waves2"));
    let output = patch.output();
    assert_eq!(gestures::duplicate(&mut patch, output), Err(EditError::Core));
}

#[test]
fn an_oscillator_inserted_free_is_ready_to_modulate() {
    let mut patch = Document::new();
    let free = gestures::insert(&mut patch, Insert::Free, Arc::new(Oscillator::ratio(1.0))).unwrap();
    assert_eq!(patch.voicing(free), Some(Voicing::Global));
    let debug = format!("{:?}", patch.module(free).unwrap());
    assert!(
        debug.contains("tracking: 0.0") && debug.contains("frequency: 2.0") && debug.contains("retrigger: Never"),
        "{debug}"
    );
    // Its pitch is not used, and its frequency is.
    let inputs = patch.module(free).unwrap().inputs();
    assert!(!inputs[Oscillator::PITCH].used && inputs[Oscillator::FREQUENCY].used);
}

#[test]
fn an_oscillator_inserted_beside_another_plays_as_it_does() {
    let (mut patch, osc, _) = chain();
    // waves1 has no key tracking, so plays for all voices; one that follows the keyboard would
    // play per voice.
    assert_eq!(patch.voicing(osc), Some(Voicing::Global));
    let beside = gestures::insert(&mut patch, Insert::Beside(osc), Arc::new(Oscillator::ratio(2.0))).unwrap();
    assert_eq!(patch.voicing(beside), Some(Voicing::Global));
    // And the other way.
    patch.set_voicing(osc, Voicing::PerVoice).unwrap();
    let again = gestures::insert(&mut patch, Insert::Beside(osc), Arc::new(Oscillator::hertz(3.0))).unwrap();
    assert_eq!(patch.voicing(again), Some(Voicing::PerVoice));
    // A module that is not an oscillator keeps its own.
    let gain = gestures::insert(&mut patch, Insert::Beside(osc), Arc::new(Gain { amplitude: 1.0 })).unwrap();
    assert_eq!(patch.voicing(gain), Some(Voicing::Follow));
}

/// The whole half of a module of two halves, already every voice summed, goes into the summed
/// voices' sound as anything does, an instrument kit inserted before the sum, connected to it, or
/// put in an oscillator's place there, and the patch has it so; it is played added to what the
/// sum gives once, so that three notes are not three times one (Rory, 4 October 2026: the voice
/// sum's job is not to multiply). Before, the gestures moved such a connection past the sum.
#[test]
fn a_whole_half_goes_into_the_voice_sum_and_is_added_once() {
    use calmsynth_engine::modules::{InstrumentKit, Oscillator, SummedVoices};
    let mut patch = Document::new();
    let sum = patch.add(SummedVoices { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    let kit =
        gestures::insert(&mut patch, Insert::Before(sum.port(SummedVoices::AUDIO)), Arc::new(InstrumentKit::piano()))
            .unwrap();
    let second = patch.add(InstrumentKit::piano());
    gestures::connect(&mut patch, second.port(InstrumentKit::STRINGS), sum.port(SummedVoices::AUDIO)).unwrap();
    let saw = patch.add(Oscillator::ratio(1.0));
    gestures::connect(&mut patch, saw.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    // An oscillator that fed the sum, replaced by a kit: the kit lands past the sum too.
    let replaced = patch.add(Oscillator::ratio(1.0));
    gestures::connect(&mut patch, replaced.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    let third = gestures::replace(&mut patch, replaced, Arc::new(InstrumentKit::marimba())).unwrap();
    let wired = wiring(&patch);
    assert!(wired.contains(&(third, InstrumentKit::AUDIO, sum, SummedVoices::AUDIO)), "{wired:?}");
    assert!(wired.contains(&(kit, InstrumentKit::AUDIO, sum, SummedVoices::AUDIO)), "{wired:?}");
    assert!(wired.contains(&(second, InstrumentKit::STRINGS, sum, SummedVoices::AUDIO)), "{wired:?}");
    assert!(wired.contains(&(saw, 0, sum, SummedVoices::AUDIO)), "{wired:?}");
    assert!(
        !wired.iter().any(|&(from, _, to, _)| (from == kit || from == second || from == third) && to == output),
        "{wired:?}"
    );
    // Played, each connection is as it was made; the kits' whole outputs are one signal into the
    // sum, their strings outputs too, which goes through its gain once, and the saw's is every
    // voice's.
    let played = patch.connections_played();
    let as_one = patch.played_as_one(&played);
    let one = |from, port| {
        played
            .iter()
            .zip(&as_one)
            .find(|((_, _, c), _)| c.from.module == from && c.from.port == port && c.to.module == sum)
            .map(|(_, &as_one)| as_one)
    };
    assert_eq!(one(kit, InstrumentKit::AUDIO), Some(true));
    assert_eq!(one(third, InstrumentKit::AUDIO), Some(true));
    assert_eq!(one(second, InstrumentKit::STRINGS), Some(true));
    assert_eq!(one(saw, 0), Some(false));
    assert!(!played.iter().any(|(_, _, c)| c.from.module == kit && c.to.module == output));
    // Three notes of the kit alone, inserted before the sum, are not three times as loud as one.
    let mut patch = Document::new();
    let sum = patch.add(SummedVoices { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    gestures::insert(&mut patch, Insert::Before(sum.port(SummedVoices::AUDIO)), Arc::new(InstrumentKit::piano()))
        .unwrap();
    let peak = |x: &[f32]| x.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let render_notes = |keys: &[u8]| {
        let mut played: Vec<calmsynth_engine::Event> = keys
            .iter()
            .flat_map(|&key| {
                [
                    calmsynth_engine::Event { at: 0, played: calmsynth_engine::Played::Pressed { key, velocity: 0.7 } },
                    calmsynth_engine::Event { at: 20_000, played: calmsynth_engine::Played::Released { key } },
                ]
            })
            .collect();
        played.sort_by_key(|event| event.at);
        calmsynth_render::render(&patch, calmsynth_engine::EngineConfig::at(48_000.0), &[64; 400], &played).left
    };
    let (one, three) = (peak(&render_notes(&[60])), peak(&render_notes(&[60, 64, 67])));
    // Through the board the three notes' partials add as they draw it: 2.3 times one note's
    // peak, where three kits added would be three.
    assert!(three < 2.6 * one, "one note {one}, three {three}");
    // And through the sum it is the kit straight to the output, sample for sample, its
    // soundboard ringing on after its voices have ended.
    let through = render_notes(&[60, 64, 67]);
    let mut straight = Document::new();
    let kit = straight.add(InstrumentKit::piano());
    let output = straight.output();
    straight.connect(kit.port(InstrumentKit::AUDIO), output.port(0)).unwrap();
    let patch = straight;
    let render_notes = |keys: &[u8]| {
        let mut played: Vec<calmsynth_engine::Event> = keys
            .iter()
            .flat_map(|&key| {
                [
                    calmsynth_engine::Event { at: 0, played: calmsynth_engine::Played::Pressed { key, velocity: 0.7 } },
                    calmsynth_engine::Event { at: 20_000, played: calmsynth_engine::Played::Released { key } },
                ]
            })
            .collect();
        played.sort_by_key(|event| event.at);
        calmsynth_render::render(&patch, calmsynth_engine::EngineConfig::at(48_000.0), &[64; 400], &played).left
    };
    assert_eq!(through, render_notes(&[60, 64, 67]));
}

#[test]
fn replacing_carries_the_rests_the_player_moved_and_not_the_old_kinds_defaults() {
    let kind = |key| (calmsynth_engine::kinds::by_key(key).expect("a kind").make)();
    let detune = |spec: &Arc<dyn calmsynth_engine::ModuleSpec>| {
        spec.inputs().iter().position(|input| input.name == "detune").unwrap()
    };
    let (wavetable, kit) = (kind("wavetable"), kind("instrument"));
    let kits_own = kit.inputs()[detune(&kit)].rest;
    assert_ne!(kits_own, wavetable.inputs()[detune(&wavetable)].rest);
    for moved in [None, Some(0.5)] {
        let (mut patch, osc, ..) = modulated();
        let wt = gestures::replace(&mut patch, osc, kind("wavetable")).unwrap();
        if let Some(rest) = moved {
            patch.set_rest(wt.port(detune(&wavetable)), rest).unwrap();
        }
        let replaced = gestures::replace(&mut patch, wt, kind("instrument")).unwrap();
        assert_eq!(patch.rest(replaced.port(detune(&kit))), Some(moved.unwrap_or(kits_own)));
    }
}

/// waves1 into three gains in a row into the output.
fn three_gains() -> (Document, ModuleId, [ModuleId; 3]) {
    let mut patch = Document::new();
    let osc = patch.add(Oscillator::hertz(220.0));
    let gains = [(); 3].map(|()| patch.add(Gain { amplitude: 0.5 }));
    let output = patch.output();
    patch.connect(osc.port(0), gains[0].port(Gain::AUDIO)).unwrap();
    patch.connect(gains[0].port(0), gains[1].port(Gain::AUDIO)).unwrap();
    patch.connect(gains[1].port(0), gains[2].port(Gain::AUDIO)).unwrap();
    patch.connect(gains[2].port(0), output.port(0)).unwrap();
    (patch, osc, gains)
}

/// The chain of sound from a module to the output, following the first connection out of each
/// that is not into a modulation.
fn chain_from(patch: &Document, from: ModuleId) -> Vec<ModuleId> {
    let mut chain = vec![from];
    let mut at = from;
    while at != patch.output() {
        at = patch
            .connections()
            .find(|(_, c)| c.from.module == at && !patch.module(c.to.module).unwrap().is_modulation())
            .map(|(_, c)| c.to.module)
            .expect("goes on");
        chain.push(at);
    }
    chain
}

#[test]
fn swapping_neighbours_turns_the_connection_between_them_round() {
    let (mut patch, osc, [a, b, c]) = three_gains();
    let count = patch.connections().count();
    gestures::swap_modules(&mut patch, a, b).unwrap();
    assert_eq!(chain_from(&patch, osc), [osc, b, a, c, patch.output()]);
    assert_eq!(patch.connections().count(), count);
    assert!(patch.connections().all(|(_, c)| !c.delayed));
}

#[test]
fn swapping_far_apart_trades_their_places_alone() {
    let (mut patch, osc, [a, b, c]) = three_gains();
    gestures::swap_modules(&mut patch, a, c).unwrap();
    assert_eq!(chain_from(&patch, osc), [osc, c, b, a, patch.output()]);
}

#[test]
fn a_swapped_module_keeps_what_modulates_it() {
    let (mut patch, osc, [a, b, _]) = three_gains();
    let lfo = patch.add(Oscillator::hertz(2.0));
    gestures::connect(&mut patch, lfo.port(0), a.port(Gain::AMPLITUDE)).unwrap();
    gestures::swap_modules(&mut patch, a, b).unwrap();
    assert!(patch.connections().any(|(_, c)| c.to == a.port(Gain::AMPLITUDE)));
    assert!(!patch.connections().any(|(_, c)| c.to == b.port(Gain::AMPLITUDE)));
    assert_eq!(chain_from(&patch, osc)[1], b);
}

#[test]
fn an_oscillator_swaps_only_where_nothing_would_be_left_without_an_input() {
    let (mut patch, osc, [a, _, _]) = three_gains();
    assert_eq!(gestures::swap_modules(&mut patch, osc, a), Err(EditError::CannotSwap));
    let other = patch.add(Oscillator::hertz(330.0));
    gestures::swap_modules(&mut patch, osc, other).unwrap();
    assert_eq!(chain_from(&patch, other)[1], a);
    assert!(!patch.connections().any(|(_, c)| c.from.module == osc));
}

#[test]
fn moving_a_module_closes_its_old_place_and_opens_the_new() {
    let (mut patch, osc, [a, b, c]) = three_gains();
    let first = patch.connections().find(|(_, c)| c.from.module == osc).map(|(id, _)| id).unwrap();
    gestures::move_module(&mut patch, c, Insert::Between(first)).unwrap();
    assert_eq!(chain_from(&patch, osc), [osc, c, a, b, patch.output()]);
    let output = patch.output();
    gestures::move_module(&mut patch, c, Insert::Before(output.port(0))).unwrap();
    assert_eq!(chain_from(&patch, osc), [osc, a, b, c, patch.output()]);
    assert_eq!(patch.connections().count(), 4);
}

#[test]
fn moving_a_module_where_it_is_is_refused() {
    let (mut patch, _, [a, b, _]) = three_gains();
    let into = patch.connections().find(|(_, c)| c.to.module == b).map(|(id, _)| id).unwrap();
    assert_eq!(gestures::move_module(&mut patch, a, Insert::Between(into)), Err(EditError::AlreadyThere));
}

#[test]
fn a_swap_or_move_that_would_make_a_loop_is_refused_and_changes_nothing() {
    // osc into a into the output, and osc2 into c into the output, a moving c's amplitude: c
    // moved in before a would hear itself through a.
    let mut patch = Document::new();
    let osc = patch.add(Oscillator::hertz(220.0));
    let osc2 = patch.add(Oscillator::hertz(330.0));
    let a = patch.add(Gain { amplitude: 0.5 });
    let c = patch.add(Gain { amplitude: 0.5 });
    let output = patch.output();
    let first = patch.connect(osc.port(0), a.port(Gain::AUDIO)).unwrap().id;
    patch.connect(a.port(0), output.port(0)).unwrap();
    patch.connect(osc2.port(0), c.port(Gain::AUDIO)).unwrap();
    patch.connect(c.port(0), output.port(0)).unwrap();
    gestures::connect(&mut patch, a.port(0), c.port(Gain::AMPLITUDE)).unwrap();
    let before = wiring(&patch);
    assert_eq!(gestures::move_module(&mut patch, c, Insert::Between(first)), Err(EditError::MakesLoop));
    assert_eq!(wiring(&patch), before);
    assert_eq!(gestures::swap_modules(&mut patch, a, c), Ok(()), "a and c trade places with no loop");
    // Connecting by hand still makes feedback, delayed.
    let (mut patch, _, [x, _, z]) = three_gains();
    gestures::connect(&mut patch, z.port(0), x.port(Gain::AUDIO)).unwrap();
    assert!(patch.connections().any(|(_, c)| c.delayed));
}

fn modulation_into(patch: &Document, to: End) -> ModuleId {
    patch.connections().find(|(_, c)| c.to == to).map(|(_, c)| c.from.module).expect("modulated")
}

#[test]
fn swapping_two_modulations_swaps_their_modulators_and_keeps_each_range() {
    let mut patch = Document::new();
    let (lfo1, lfo2) = (patch.add(Oscillator::hertz(2.0)), patch.add(Oscillator::hertz(3.0)));
    let (osc, gain) = (patch.add(Oscillator::hertz(220.0)), patch.add(Gain { amplitude: 0.5 }));
    gestures::connect(&mut patch, lfo1.port(0), osc.port(Oscillator::PITCH)).unwrap();
    gestures::connect(&mut patch, lfo2.port(0), gain.port(Gain::AMPLITUDE)).unwrap();
    let pitch = modulation_into(&patch, osc.port(Oscillator::PITCH));
    patch.set_rest(pitch.port(Modulation::MAXIMUM), 7.0).unwrap();
    let shown = |patch: &Document, to: End| patch.connections().find(|(_, c)| c.to == to).map(|(id, _)| id).unwrap();
    let (a, b) = (shown(&patch, osc.port(Oscillator::PITCH)), shown(&patch, gain.port(Gain::AMPLITUDE)));
    gestures::swap_connections(&mut patch, a, b).unwrap();
    assert_eq!(modulation_into(&patch, osc.port(Oscillator::PITCH)), pitch);
    assert!(patch.connections().any(|(_, c)| c.from == lfo2.port(0) && c.to.module == pitch));
    assert_eq!(patch.rest(pitch.port(Modulation::MAXIMUM)), Some(7.0));
}

#[test]
fn moving_a_modulation_keeps_its_range_in_the_same_unit_and_starts_afresh_in_another() {
    let mut patch = Document::new();
    let lfo = patch.add(Oscillator::hertz(2.0));
    let (osc, osc2) = (patch.add(Oscillator::hertz(220.0)), patch.add(Oscillator::hertz(330.0)));
    let gain = patch.add(Gain { amplitude: 0.5 });
    gestures::connect(&mut patch, lfo.port(0), osc.port(Oscillator::PITCH)).unwrap();
    let modulation = modulation_into(&patch, osc.port(Oscillator::PITCH));
    patch.set_rest(modulation.port(Modulation::MAXIMUM), 7.0).unwrap();
    let shown = patch.connections().find(|(_, c)| c.from.module == modulation).map(|(id, _)| id).unwrap();
    gestures::move_connection(
        &mut patch,
        shown,
        gestures::NewEnd::To(osc2.port(Oscillator::PITCH), Default::default()),
    )
    .unwrap();
    assert_eq!(modulation_into(&patch, osc2.port(Oscillator::PITCH)), modulation);
    assert_eq!(patch.rest(modulation.port(Modulation::MAXIMUM)), Some(7.0));
    // To an amplitude, another unit, a modulation is made afresh.
    gestures::move_connection(&mut patch, shown, gestures::NewEnd::To(gain.port(Gain::AMPLITUDE), Default::default()))
        .unwrap();
    assert!(patch.module(modulation).is_none());
    let made = modulation_into(&patch, gain.port(Gain::AMPLITUDE));
    assert!(patch.connections().any(|(_, c)| c.from == lfo.port(0) && c.to.module == made));
    // And from another modulator, the range stays.
    let lfo2 = patch.add(Oscillator::hertz(5.0));
    let shown = patch.connections().find(|(_, c)| c.from.module == made).map(|(id, _)| id).unwrap();
    let range = patch.rest(made.port(Modulation::MAXIMUM));
    gestures::move_connection(&mut patch, shown, gestures::NewEnd::From(lfo2.port(0))).unwrap();
    assert!(patch.connections().any(|(_, c)| c.from == lfo2.port(0) && c.to.module == made));
    assert_eq!(patch.rest(made.port(Modulation::MAXIMUM)), range);
}

#[test]
fn moving_a_plain_connection_keeps_its_number() {
    let (mut patch, osc, [a, b, _]) = three_gains();
    let id = patch.connections().find(|(_, c)| c.from.module == osc).map(|(id, _)| id).unwrap();
    gestures::move_connection(&mut patch, id, gestures::NewEnd::To(b.port(Gain::AUDIO), Default::default())).unwrap();
    assert_eq!(patch.connection(id).unwrap().to, b.port(Gain::AUDIO));
    assert!(!patch.connections().any(|(_, c)| c.to == a.port(Gain::AUDIO)));
}

#[test]
fn what_a_moved_module_s_sound_moves_goes_with_it() {
    let (mut patch, osc, [a, b, c]) = three_gains();
    let other = patch.add(Oscillator::hertz(330.0));
    gestures::connect(&mut patch, a.port(0), other.port(Oscillator::PITCH)).unwrap();
    let modulation = modulation_into(&patch, other.port(Oscillator::PITCH));
    let output = patch.output();
    gestures::move_module(&mut patch, a, Insert::Before(output.port(0))).unwrap();
    assert_eq!(chain_from(&patch, osc), [osc, b, c, a, output]);
    assert!(patch.connections().any(|(_, c)| c.from == a.port(0) && c.to.module == modulation));
}

/// osc per voice into a gain into the voice sum into the output.
fn gain_before_the_sum(voicing: Voicing) -> (Document, ModuleId, ModuleId, ModuleId) {
    let mut patch = Document::new();
    let osc = patch.add(Oscillator::hertz(220.0));
    patch.set_voicing(osc, Voicing::PerVoice).unwrap();
    let gain = patch.add(Gain { amplitude: 0.5 });
    patch.set_voicing(gain, voicing).unwrap();
    let sum = patch.add(SummedVoices { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(osc.port(0), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    (patch, osc, gain, sum)
}

/// Rory, 10 November 2026: a filter swapped with the voice sum to hear it global, which was
/// refused, the sum being core. It swaps and moves as any module, and what crosses it follows its
/// inputs: a gain per voice taken after the sum is for all voices, not the whole sum heard in
/// every voice and summed again.
#[test]
fn a_module_swapped_or_moved_across_the_voice_sum_plays_as_its_new_side() {
    let (mut patch, osc, gain, sum) = gain_before_the_sum(Voicing::PerVoice);
    gestures::swap_modules(&mut patch, gain, sum).unwrap();
    assert_eq!(chain_from(&patch, osc), [osc, sum, gain, patch.output()]);
    assert_eq!(patch.voicing(gain), Some(Voicing::Follow));
    assert!(!patch.per_voice().contains(&gain));
    gestures::move_module(&mut patch, gain, Insert::Before(sum.port(SummedVoices::AUDIO))).unwrap();
    assert_eq!(chain_from(&patch, osc), [osc, gain, sum, patch.output()]);
    assert!(patch.per_voice().contains(&gain));
    // The sum itself moves too, and one told to be for all voices taken into the voices follows.
    let (mut patch, osc, gain, sum) = gain_before_the_sum(Voicing::PerVoice);
    let into = patch.connections().find(|(_, c)| c.to.module == gain).map(|(id, _)| id).unwrap();
    gestures::move_module(&mut patch, sum, Insert::Between(into)).unwrap();
    assert_eq!(chain_from(&patch, osc), [osc, sum, gain, patch.output()]);
    assert!(!patch.per_voice().contains(&gain));
}

#[test]
fn a_module_moved_on_its_own_side_of_the_voice_sum_keeps_its_voicing() {
    // A gain told to be for all voices before the sum, moved to before the same sum's input
    // another way, is still told so: only crossing changes it.
    let (mut patch, osc, gain, sum) = gain_before_the_sum(Voicing::Global);
    let other = patch.add(Gain { amplitude: 0.5 });
    patch.connect(osc.port(0), other.port(Gain::AUDIO)).unwrap();
    patch.connect(other.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    gestures::move_module(&mut patch, gain, Insert::Before(other.port(Gain::AUDIO))).unwrap();
    assert_eq!(patch.voicing(gain), Some(Voicing::Global));
}
