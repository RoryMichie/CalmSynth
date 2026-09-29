//! Settings whose names changed after patches were saved with them.

use calmsynth_engine::Document;
use calmsynth_engine::modules::{Envelope, Oscillator, Retrigger};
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
