//! The renderer: partials made sound, by a bank of sines (calmsynth_dsp::additive), the end of
//! every chain of additive modules.
//!
//! Each partial heard is told to its sine as its slot comes round in the stream, once a frame
//! (docs/engine/partials.md): its frequency, its gain on each side by its pan as the pan module
//! has it (a balance: 0 is the amplitude on both sides), and its phase. Its gains move in a
//! straight line to what they were told over the frame, [`GROUPS`] samples, so a level that
//! changes from frame to frame is heard as a line through its frames, never a step; a frequency
//! moves at once, which carries the phase on unbroken. A partial at or above the ceiling, or half
//! the sample rate, is told silence and fades out over the frame: so nothing aliases, and a
//! partial gliding past the ceiling fades rather than clicks.
//!
//! The bank begins again, every partial silent, when a key is pressed with none held and when
//! the voice ends: so a note's partials line up as the wave their phases say, and a voice taken
//! for a new note while it sounds moves its partials to the new ones without a break.
//!
//! It costs a sine a sample for each block of eight partials up to the highest that sounds: a
//! source of 32 partials costs a sixteenth of one of 512.
//!
//! Tested in testing/tests/additive.rs.

use calmsynth_dsp::additive::Bank;

use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Signal, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::partials::{Field, GROUPS, Heard, LANES, MOST, group_of, slot};

/// Partials made sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Render {
    /// Where the ceiling rests, in hertz.
    pub ceiling: f32,
}

impl Default for Render {
    fn default() -> Self {
        Self { ceiling: 20_000.0 }
    }
}

impl Render {
    pub const PARTIALS: usize = 0;
    pub const CEILING: usize = 1;
}

struct RenderVoice {
    bank: Bank,
    rate: f32,
}

impl ModuleSpec for Render {
    fn name(&self) -> &'static str {
        "additive/render"
    }

    fn short_name(&self) -> &'static str {
        "render"
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::partials("partials"),
            Input { signal: Signal::Mono, ..Input::frequency("ceiling", self.ceiling) }.range(20.0, 20_000.0).pitched(),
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
        Each::<RenderVoice>::memory(voices) + voices * Bank::memory(MOST)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, || RenderVoice { bank: Bank::new(MOST), rate })
    }
}

impl Voice for RenderVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let heard = Heard::new(&inputs, Render::PARTIALS);
        let ceiling = inputs.mono(Render::CEILING);
        let [left, right] = outputs.stereo(0);
        let ramp = GROUPS as f32;
        let half = 0.5 * self.rate;
        let period = 1.0 / f64::from(self.rate);
        let fields = |field| -> [&[f32]; LANES] { std::array::from_fn(|lane| heard.field(field, lane)) };
        let (frequencies, amplitudes, pans, phases) =
            (fields(Field::Frequency), fields(Field::Amplitude), fields(Field::Pan), fields(Field::Phase));
        for k in 0..heard.span() {
            let group = group_of(heard.group[k]);
            let top = ceiling[k].min(half);
            for lane in 0..LANES {
                let mut amplitude = amplitudes[lane][k];
                // Silence told to a sine already silent changes nothing: the commonest case, every
                // slot past what a source gives.
                if amplitude == 0.0 && self.bank.quiet(slot(group, lane)) {
                    continue;
                }
                let mut frequency = frequencies[lane][k];
                let mut pan = pans[lane][k];
                let mut phase = phases[lane][k];
                // A partial that is not all numbers is silence, as the plugin makes such a sample.
                if !(frequency.is_finite() && amplitude.is_finite() && pan.is_finite() && phase.is_finite()) {
                    (frequency, amplitude, pan, phase) = (0.0, 0.0, 0.0, 0.0);
                }
                if frequency.abs() >= top {
                    amplitude = 0.0;
                }
                let (gain_left, gain_right) =
                    (amplitude * (1.0 - pan.clamp(0.0, 1.0)), amplitude * (1.0 + pan.clamp(-1.0, 0.0)));
                let cycles = f64::from(frequency) * period;
                self.bank.tell(slot(group, lane), cycles, gain_left, gain_right, phase, ramp);
            }
            [left[k], right[k]] = self.bank.next();
            if group == GROUPS - 1 {
                self.bank.tidy();
            }
        }
    }

    fn note_on(&mut self, first: bool) {
        if first {
            self.bank.restart();
        }
    }

    fn ended(&mut self) {
        self.bank.restart();
    }

    fn forget(&mut self) {
        self.bank.restart();
    }
}
