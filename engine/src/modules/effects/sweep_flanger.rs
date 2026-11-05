//! The sweep flanger: Serum's flanger as its code builds it (reference/serum-chorus.md, section
//! 3), the arithmetic in calmsynth_dsp::sweep_flanger: each channel through a gentle clip and a
//! low pass at 8 kHz into a short delay line whose length sweeps in straight lines, with feedback,
//! mixed back in. The right channel's sweep runs ahead of the left's by the stereo input. Its
//! voicing follows its inputs. The Serum import makes Serum's flanger with it. A new one is Serum's
//! as it starts, half wet. Its short name is "sweep".
//!
//! Serum's mix knob is its mix law of half the knob (docs/cli/import.md, section 2): at full the
//! dry is 0.75 and the wet 0.5, the two alike, never the sweep alone. The import maps the knob
//! through that law to the dry and wet.
//!
//! Tested in dsp/src/sweep_flanger.rs: a click with no rate comes back at the base of 0.1 ms;
//! finite at every input's most. testing/tests/kinds.rs and allocation.rs hold it to the same bits
//! in any blocks and to allocating nothing.
//!
//! Open: Serum's LFO phase runs free between notes; the comparisons at slow rates differ by where
//! the sweep happens to be.

use calmsynth_dsp::sweep_flanger::{FlangerSettings, SweepFlanger};

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};

/// Serum's flanger, as its code builds it (dsp/src/sweep_flanger.rs): each channel through a soft
/// clip and a low pass at 8 kHz into a delay line swept by a triangle, the right's ahead by the
/// stereo offset, with feedback, mixed by a dry and a wet gain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SweepFlangerEffect {
    pub rate: f32,
    pub depth: f32,
    pub feedback: f32,
    pub stereo: f32,
    pub dry: f32,
    pub wet: f32,
}

impl Default for SweepFlangerEffect {
    /// Serum's flanger as it starts, half wet.
    fn default() -> Self {
        Self { rate: 0.078, depth: 7.0, feedback: 0.5, stereo: 0.5, dry: 0.75, wet: 0.5 }
    }
}

impl SweepFlangerEffect {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const DEPTH: usize = 2;
    pub const FEEDBACK: usize = 3;
    pub const STEREO: usize = 4;
    pub const DRY: usize = 5;
    pub const WET: usize = 6;
}

impl ModuleSpec for SweepFlangerEffect {
    fn name(&self) -> &'static str {
        "effects/serum/flanger"
    }

    fn short_name(&self) -> &'static str {
        "sweep"
    }

    /// Serum's knobs k, each from 0 to 1, in these units: the rate is 20 k^4 Hz and the depth
    /// 7 k ms, which the delay reaches half of at the sweep's top; the feedback, of which 0.99 goes
    /// back in, and the stereo, in cycles, are Serum's knobs as they are.
    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("rate", self.rate, Combines::Multiplies).unit("Hz").range(0.0, 20.0),
            Input::parameter("depth", self.depth, Combines::Adds).unit("milliseconds").range(0.0, 7.0).nudged_by(0.5),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("stereo", self.stereo, Combines::Adds).unit("cycles").range(0.0, 1.0),
            Input::parameter("dry", self.dry, Combines::Adds),
            Input::parameter("wet", self.wet, Combines::Adds),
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
        Each::<SweepVoice>::memory(voices) + voices * SweepFlanger::bytes(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || SweepVoice(SweepFlanger::new(config.sample_rate)))
    }
}

struct SweepVoice(SweepFlanger);

impl Voice for SweepVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(SweepFlangerEffect::AUDIO);
        let [rate, depth, feedback, stereo, dry, wet] = [
            SweepFlangerEffect::RATE,
            SweepFlangerEffect::DEPTH,
            SweepFlangerEffect::FEEDBACK,
            SweepFlangerEffect::STEREO,
            SweepFlangerEffect::DRY,
            SweepFlangerEffect::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let s = FlangerSettings {
                rate: f64::from(rate[at]),
                depth: f64::from(depth[at]),
                feedback: feedback[at],
                stereo: f64::from(stereo[at]),
                dry: dry[at],
                wet: wet[at],
            };
            let [l, r] = self.0.next([sound[0][at], sound[1][at]], &s);
            left[at] = l;
            right[at] = r;
        }
    }

    /// A voice let go, or heard again after standing still, forgets what its line holds.
    fn ended(&mut self) {
        self.0.clear();
    }
}
