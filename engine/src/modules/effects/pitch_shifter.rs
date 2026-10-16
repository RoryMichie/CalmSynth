//! The pitch shifter: moves the sound's pitch by so many semitones, by two taps reading the sound
//! from a delay line faster or slower than it goes in, each faded in and out so that together they
//! keep the sound's level, mixed with the sound. A longer window smears less and echoes more. Its
//! voicing follows its inputs, and it has no latency.
//!
//! The taps read by the line's Catmull-Rom cubic, which is not band-limited, so a large shift up
//! aliases.
//!
//! Tested in testing/tests/effects.rs: `a_pitch_shifter_an_octave_up_is_mostly_the_octave`, a 440
//! Hz sine an octave up having a hundred times the energy within 80 Hz of 880 Hz that it has about
//! 440, over bands of 160 Hz as the crossfade spreads a steady tone into sidebands.

use calmsynth_dsp::line::Line;

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use super::lines::{lines_memory, samples};

/// A pitch shifter: two taps reading the sound from a line, their delays sweeping across the
/// window so that each reads faster or slower than the sound goes in, which moves its pitch by the
/// shift, in semitones; each faded in and out by sin^2 and cos^2 of its place in the window, so
/// that the two add up to the sound's level wherever they are. A longer window, in milliseconds,
/// smears less and echoes more. Mixed with the sound. The shift is held from -36 to 36
/// semitones, the window from 5 to 195 ms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PitchShifter {
    pub shift: f32,
    pub window: f32,
    pub mix: f32,
}

impl PitchShifter {
    pub const AUDIO: usize = 0;
    pub const SHIFT: usize = 1;
    pub const WINDOW: usize = 2;
    pub const MIX: usize = 3;
    const LONGEST_MS: f32 = 200.0;
}

struct PitchShifterVoice {
    lines: [Line; 2],
    /// Where the first tap is in the window, from 0 to 1, a channel each.
    places: [f64; 2],
    rate: f32,
}

impl ModuleSpec for PitchShifter {
    fn name(&self) -> &'static str {
        "pitch shifter"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("shift", self.shift, Combines::Adds)
                .unit("semitones")
                .depth(-1.0, 1.0)
                .nudged_by(1.0),
            Input::parameter("window", self.window, Combines::Adds)
                .unit("milliseconds")
                .depth(0.0, 10.0)
                .nudged_by(5.0),
            Input::parameter("mix", self.mix, Combines::Adds),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<PitchShifterVoice>::memory(voices)
            + voices * lines_memory(f64::from(Self::LONGEST_MS) / 1000.0, config)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let longest = samples(f64::from(Self::LONGEST_MS) / 1000.0, config);
        Each::build(numbering.count, || PitchShifterVoice {
            lines: [Line::new(longest), Line::new(longest)],
            places: [0.0; 2],
            rate: config.sample_rate as f32,
        })
    }
}

impl Voice for PitchShifterVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(PitchShifter::AUDIO);
        let shift = inputs.stereo(PitchShifter::SHIFT);
        let window = inputs.mono(PitchShifter::WINDOW);
        let mix = inputs.mono(PitchShifter::MIX);
        let heard = outputs.stereo(0);
        let width_of = |window: f32| (window.clamp(5.0, PitchShifter::LONGEST_MS - 5.0) * 0.001 * self.rate) as f64;
        let ratio_of = |shift: f32| f64::from(libm::exp2f(shift.clamp(-36.0, 36.0) / 12.0));
        // A window and a shift that stand still through the span are worked out once: the same
        // bits, and a power of two every sample is most of what a shifter costs.
        let steady_width = crate::module::steady(window).map(width_of);
        for (channel, heard) in heard.into_iter().enumerate() {
            let line = &mut self.lines[channel];
            let place = &mut self.places[channel];
            let steady_ratio = crate::module::steady(shift[channel]).map(ratio_of);
            for (at, out) in heard.iter_mut().enumerate() {
                let x = sound[channel][at];
                line.push(x);
                let width = steady_width.unwrap_or_else(|| width_of(window[at]));
                // Reading at the ratio, the delay grows by 1 - ratio a sample.
                let ratio = steady_ratio.unwrap_or_else(|| ratio_of(shift[channel][at]));
                // Brought back into 0 to 1 by a whole turn, which is exact for a place within a
                // turn of it, as each step is far less than one: what rem_euclid gives.
                *place = wrap_once(*place + (1.0 - ratio) / width);
                let other = wrap_once(*place + 0.5);
                // Each tap fades out as it wraps from one end of the window to the other, where
                // the other is at its loudest: sin^2 + cos^2 = 1.
                let tap = |p: f64| line.read((1.0 + p * width) as f32);
                let fade = |p: f64| {
                    let s = (std::f64::consts::PI * p).sin();
                    (s * s) as f32
                };
                let wet = tap(*place) * fade(*place) + tap(other) * fade(other);
                let m = mix[at].clamp(0.0, 1.0);
                *out = x * (1.0 - m) + wet * m;
            }
        }
    }

    /// A voice let go, or heard again after standing still, forgets what its lines hold.
    fn ended(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.places = [0.0; 2];
    }
}

/// A number from -1 to 2 brought into 0 to 1 by adding or taking away a whole turn: exactly what
/// `rem_euclid(1.0)` gives there, as x - 1 is exact for x from 1 to 2 and x + 1 for x from -1 to
/// 0, without the remainder's division.
#[inline]
fn wrap_once(x: f64) -> f64 {
    if x >= 1.0 {
        x - 1.0
    } else if x < 0.0 {
        x + 1.0
    } else {
        x
    }
}
