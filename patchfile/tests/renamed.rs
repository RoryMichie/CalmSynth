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
        retrigger_on_glide: false,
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
    document.add(Follower { attack: 0.005, release: 0.1 });
    let now = save(&document, None);
    let mut then = now.clone();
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
