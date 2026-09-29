//! The patch the plugin plays, until there is a controller to make others.

use std::sync::Arc;

use calmsynth_dsp::spectral::SpectralWarp;
use calmsynth_dsp::warp::PhaseWarp;
use calmsynth_dsp::wavetable::Wavetable;
use calmsynth_engine::Document;
use calmsynth_engine::modules::{
    Envelope, Macro, Modulation, NoteSignals, Retrigger, SummedVoices, WavetableOscillator,
};

/// One wavetable oscillator of seven copies into the end of the voice, whose gain an envelope
/// opens and closes, to a peak set by the note's velocity; the table's 64 frames run from a sine through a saw to a square. The four
/// macros move the frame over the whole table, the detune from nothing to a semitone, the bend
/// warp from one end to the other, its middle straight, and a low pass in the spectrum from
/// nothing kept but the fundamental to everything.
pub fn patch() -> Document {
    let mut patch = Document::new();
    let output = patch.output();
    let oscillator = patch.add(WavetableOscillator {
        detune: 0.0,
        random_phase: 1.0,
        warp_amount: 0.0,
        spectral_amount: 0.0,
        ..WavetableOscillator::ratio(table(), 1.0)
            .copies(7)
            .warped(PhaseWarp::Bend)
            .spectrally(SpectralWarp::LowPass)
    });
    let envelope = patch.add(Envelope {
        attack: 0.005,
        decay: 0.3,
        sustain: 0.7,
        release: 0.3,
        retrigger: Retrigger::EveryNote,
    });
    let end_of_voice = patch.add(SummedVoices { gain: 0.0 });
    let knobs = [0, 1, 2, 3].map(|index| patch.add(Macro { index }));
    let modulate = |patch: &mut Document, knob, port, most| {
        patch
            .modulate(knob, oscillator.port(port), 0.0, most)
            .expect("the patch's own ports");
    };
    modulate(
        &mut patch,
        knobs[0].port(0),
        WavetableOscillator::FRAME,
        1.0,
    );
    modulate(
        &mut patch,
        knobs[1].port(0),
        WavetableOscillator::DETUNE,
        1.0,
    );
    modulate(&mut patch, knobs[2].port(0), WavetableOscillator::WARP, 1.0);
    modulate(
        &mut patch,
        knobs[3].port(0),
        WavetableOscillator::SPECTRAL,
        1.0,
    );
    let connect = |patch: &mut Document, from, to| {
        patch.connect(from, to).expect("the patch's own ports");
    };
    connect(
        &mut patch,
        oscillator.port(0),
        end_of_voice.port(SummedVoices::AUDIO),
    );
    // The gain rests at nothing and the envelope adds to it, up to a quarter at the hardest
    // velocity, so that a chord of four at full sustain stays well below full scale. The
    // envelope's peak rests at the softest, 0.075, and velocity adds the rest: the softest note
    // is about 10 dB below the hardest.
    let level = patch
        .modulate(
            envelope.port(0),
            end_of_voice.port(SummedVoices::GAIN),
            0.0,
            0.075,
        )
        .expect("the patch's own ports");
    patch
        .set_combines(level.to.id, calmsynth_engine::Combines::Adds)
        .expect("the patch's own connection");
    let note = patch.add(NoteSignals);
    patch
        .modulate(
            note.port(NoteSignals::VELOCITY),
            level.modulation.port(Modulation::MAXIMUM),
            0.0,
            0.175,
        )
        .expect("the patch's own ports");
    connect(&mut patch, end_of_voice.port(0), output.port(0));
    patch
}

pub fn table() -> Arc<Wavetable> {
    let frames = 64;
    Arc::new(Wavetable::from_harmonics(frames, |frame, harmonic| {
        let along = frame as f32 / (frames - 1) as f32;
        let h = harmonic as f32;
        let saw = 2.0 / (std::f32::consts::PI * h);
        if harmonic == 1 {
            1.0 + (saw - 1.0) * (2.0 * along).min(1.0)
        } else if along <= 0.5 {
            saw * 2.0 * along
        } else if harmonic % 2 == 0 {
            saw * (2.0 - 2.0 * along)
        } else {
            saw * (1.0 + (2.0 * along - 1.0))
        }
    }))
}

#[cfg(test)]
mod tests {
    use calmsynth_engine::{Engine, EngineConfig, Event, Planner, Played};

    use super::*;

    #[test]
    fn a_harder_note_is_louder() {
        let loudest = |velocity| {
            let mut engine = Engine::new();
            let config = EngineConfig {
                sample_rate: 48_000.0,
            };
            engine.install(Planner::new(config).plan(&patch()));
            let played = [Event {
                at: 0,
                played: Played::Pressed { key: 57, velocity },
            }];
            let (mut left, mut right) = (vec![0.0; 9600], vec![0.0; 9600]);
            engine.process(&played, &mut left, &mut right);
            left.iter()
                .fold(0.0f32, |most, sample| most.max(sample.abs()))
        };
        let (soft, hard) = (loudest(0.0), loudest(1.0));
        let apart = 20.0 * (hard / soft).log10();
        assert!((8.0..12.0).contains(&apart), "{apart} dB apart");
    }

    #[test]
    fn the_patch_plays_a_chord_below_full_scale() {
        let config = EngineConfig {
            sample_rate: 48_000.0,
        };
        let mut engine = Engine::new();
        engine.install(Planner::new(config).plan(&patch()));
        let mut played: Vec<Event> = [(0, 0.5), (1, 0.3), (2, 0.5), (3, 1.0)]
            .into_iter()
            .map(|(index, value)| Event {
                at: 0,
                played: Played::Macro { index, value },
            })
            .collect();
        played.extend([48, 55, 60, 64].map(|key| Event {
            at: 0,
            played: Played::Pressed { key, velocity: 1.0 },
        }));
        let (mut left, mut right) = (vec![0.0; 48_000], vec![0.0; 48_000]);
        engine.process(&played, &mut left, &mut right);
        let loudest = left
            .iter()
            .chain(&right)
            .fold(0.0f32, |most, sample| most.max(sample.abs()));
        assert!(left.iter().chain(&right).all(|sample| sample.is_finite()));
        assert!(loudest > 0.05 && loudest < 1.0, "the loudest is {loudest}");
    }
}
