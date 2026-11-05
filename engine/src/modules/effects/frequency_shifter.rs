//! The frequency shifter, short name "shifter": every frequency in the sound moved up by the
//! shift, in hertz, or down where it is below nothing. Unlike a pitch shift, the harmonics all move
//! by the same hertz and cease to be harmonic: small shifts beat and swirl, large ones clang. Each
//! channel has its own shift, so the two may be shifted apart for a slow swirl across the field. It
//! follows what feeds it, and is not late.
//!
//! The shift is single-sideband modulation over Olli Niemitalo's Hilbert transformer, in double
//! precision: calmsynth_dsp::hilbert, which says how. The same quadrature pair reads each band's
//! amplitude in the multiband compressor and turns the imager's side a quarter cycle from its mid.
//!
//! Tested in dsp/src/hilbert.rs: the two chains a quarter cycle apart within a degree from 30 Hz to
//! 20 kHz at 48 kHz; a 1 kHz sine moved up 100 Hz and down 250 within 0.1 dB, its mirror 40 dB down
//! or more.

use calmsynth_dsp::hilbert::Shifter;

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};

/// Moves every frequency in the sound up by the shift, in hertz, or down where it is below
/// nothing, by a Hilbert transformer; the harmonics move by the same hertz and cease to be
/// harmonic. Mixed with the sound by the mix. The two channels may be shifted apart, for a slow
/// swirl.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrequencyShifter {
    pub shift: f32,
    pub mix: f32,
}

impl FrequencyShifter {
    pub const AUDIO: usize = 0;
    pub const SHIFT: usize = 1;
    pub const MIX: usize = 2;
}

struct ShifterVoice {
    channels: [Shifter; 2],
    period: f64,
}

impl ModuleSpec for FrequencyShifter {
    fn name(&self) -> &'static str {
        "effects/frequency shifter"
    }

    fn short_name(&self) -> &'static str {
        "shifter"
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("shift", self.shift, Combines::Adds)
                .range(-5000.0, 5000.0)
                .unit("Hz")
                .depth(-10.0, 10.0)
                .nudged_by(1.0),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ShifterVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || ShifterVoice {
            channels: [Shifter::new(); 2],
            period: 1.0 / config.sample_rate,
        })
    }
}

impl Voice for ShifterVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(FrequencyShifter::AUDIO);
        let shift = inputs.stereo(FrequencyShifter::SHIFT);
        let mix = inputs.mono(FrequencyShifter::MIX);
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let shifter = &mut self.channels[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                let x = sound[channel][at];
                let wet = shifter.next(x, shift[channel][at], self.period);
                let m = mix[at].clamp(0.0, 1.0);
                *out = x * (1.0 - m) + wet * m;
            }
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.channels = [Shifter::new(); 2];
    }
}
