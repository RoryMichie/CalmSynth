//! Settings whose names changed after patches were saved with them.

use calmsynth_engine::Document;
use calmsynth_engine::modules::{Envelope, EnvelopeMode, Follower, Oscillator, Retrigger};
use calmsynth_patchfile::{load, save};
use serde_json::Value;

#[test]
fn runs_free_and_begins_again_are_read_as_retrigger() {
    let mut document = Document::new();
    document.add(Oscillator::hertz(2.0));
    document.add(Envelope {
        attack: 0.01,
        decay: 0.1,
        sustain: 0.5,
        release: 0.1,
        retrigger: Retrigger::FirstNote,
        mode: EnvelopeMode::Gated,
        hold: 0.0,
        retrigger_on_glide: false,
        curves: Default::default(),
    });
    let now = save(&document, None);
    let mut then = now.clone();
    let oscillator = &mut then.modules[1].settings;
    oscillator.remove("retrigger");
    oscillator.insert("runs free".into(), Value::Bool(true));
    let envelope = &mut then.modules[2].settings;
    let chosen = envelope.remove("retrigger").unwrap();
    envelope.insert("begins again".into(), chosen);
    assert_eq!(save(&load(&then).unwrap(), None), now);
}

#[test]
fn a_follower_is_read_as_a_level_follower() {
    let mut document = Document::new();
    // Times of nothing, which format 13's step, dividing them, leaves as they are.
    document.add(Follower { attack: 0.0, release: 0.0 });
    let now = save(&document, None);
    let mut then = now.clone();
    // Called "follower" until 30 September 2026; a format before shortnames.
    then.calmsynth = 8;
    then.modules[1].kind = "follower".into();
    assert_eq!(save(&load(&then).unwrap(), None), now);
}

#[test]
fn an_oscillator_saved_before_it_had_a_frequency_plays_the_pitch_it_had() {
    let mut document = Document::new();
    document.add(Oscillator::hertz(2.0));
    let mut then = save(&document, None);
    let rests = &mut then.modules[1].rests;
    rests.remove("frequency");
    // Two octaves below 440 Hz: 110 Hz.
    rests.insert("pitch".into(), Value::from(-24.0));
    let loaded = save(&load(&then).unwrap(), None);
    assert_eq!(loaded.modules[1].rests["frequency"], Value::from(110.0f32));
}

/// A string saved with a brightness, before its top decay, loads without it, the rest and any
/// connection into it passed over.
#[test]
fn a_strings_brightness_is_passed_over() {
    use calmsynth_engine::modules::StringResonator;
    let mut document = Document::new();
    let oscillator = document.add(Oscillator::hertz(2.0));
    let string = document.add(StringResonator::default());
    document.connect(oscillator.port(0), string.port(StringResonator::AUDIO)).unwrap();
    let now = save(&document, None);
    let mut then = now.clone();
    then.modules[2].rests.insert("brightness".into(), Value::from(8.0));
    let mut into_brightness = then.connections[0].clone();
    into_brightness.to.1 = "brightness".into();
    then.connections.push(into_brightness);
    assert_eq!(save(&load(&then).unwrap(), None), now);
}

#[test]
fn a_sampler_with_its_key_tracking_off_loads() {
    // The frequency an old untracked oscillator is given is not given a sampler, which has none.
    let mut document = Document::new();
    let mut sampler = calmsynth_engine::modules::Sampler::empty();
    sampler.tracking = 0.0;
    document.add(sampler);
    let now = save(&document, None);
    assert_eq!(save(&load(&now).unwrap(), None), now);
}

#[test]
fn a_worst_interpolator_is_read_as_a_sample_interleaver_its_smoothing_polyblep() {
    use calmsynth_engine::modules::{InterleaverSmoothing, SampleInterleaver};
    let mut document = Document::new();
    // Times of nothing, which format 13's step, dividing them, leaves as they are.
    document.add(SampleInterleaver {
        smoothing: InterleaverSmoothing::PolyBlep,
        attack: 0.0,
        release: 0.0,
        ..SampleInterleaver::default()
    });
    let now = save(&document, None);
    // As a patch saved before kinds had shortnames has it.
    let mut then = now.clone();
    then.calmsynth = 8;
    then.modules[1].kind = "worst interpolator".into();
    then.modules[1].settings.insert("smoothing".into(), Value::Bool(true));
    assert_eq!(save(&load(&then).unwrap(), None), now);
}

#[test]
fn surge_modules_saved_with_their_sxt_names_load_by_their_new_ones() {
    use calmsynth_engine::modules::{SurgeClassic, SurgeFm2};
    let mut document = Document::new();
    document.add(SurgeClassic::default());
    document.add(SurgeFm2::default());
    document.add(calmsynth_engine::modules::SurgeDelay::default());
    let now = save(&document, None);
    let mut then = now.clone();
    then.modules[1].kind = "SXT classic oscillator".into();
    then.modules[2].kind = "SXT FM2 oscillator".into();
    then.modules[3].kind = "SXT delay".into();
    assert_eq!(save(&load(&then).unwrap(), None), now);
}
