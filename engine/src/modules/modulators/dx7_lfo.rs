//! The DX7 LFO.

use crate::modules::dx7::{BLOCK, Lfo, prepare};

/// The DX7's LFO as a module: one for every voice, as the DX7 has it, its speed, delay, key sync,
/// and wave in the DX7's numbers, giving out its wave and its delay's fade in, for a classic FM
/// kit under the DX7's laws (docs/modules/modulators/dx7-lfo.md). It is global by its nature, so
/// that every key pressed after silence starts it again for every voice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dx7Lfo;

impl Dx7Lfo {
    pub const SPEED: usize = 0;
    pub const DELAY: usize = 1;
    pub const KEY_SYNC: usize = 2;
    pub const WAVE: usize = 3;
    /// The wave, from -1 to 1, 0 being the middle of its swing.
    pub const OUT: usize = 0;
    /// The delay's fade in, from 0 to 1.
    pub const FADE: usize = 1;
}

struct Dx7LfoState {
    lfo: Lfo,
    /// Samples until the next block, which are counted from when the module began.
    countdown: usize,
    /// A key has gone down after silence, to be heard at the next block.
    keyed: bool,
    wave: f32,
    delay: f32,
}

impl crate::module::ModuleSpec for Dx7Lfo {
    fn name(&self) -> &'static str {
        "DX7 LFO"
    }

    fn short_name(&self) -> &'static str {
        "LFO"
    }

    fn inputs(&self) -> Vec<crate::module::Input> {
        use crate::module::{Combines, Input};
        let number = |name: &'static str, rest: f32, highest: f32| {
            let reach = (highest / 10.0).max(1.0);
            Input::parameter(name, rest, Combines::Adds)
                .range(0.0, highest)
                .depth(-reach, reach)
                .nudged_by(1.0)
                .stepping()
        };
        vec![number("speed", 35.0, 99.0), number("delay", 0.0, 99.0), number("key sync", 1.0, 1.0), number("wave", 0.0, 5.0)]
    }

    fn outputs(&self) -> Vec<crate::module::Output> {
        use crate::module::Output;
        vec![Output::mono("LFO", -1.0, 1.0).sound(), Output::mono("fade", 0.0, 1.0).sound()]
    }

    fn voicing(&self) -> crate::module::Voicing {
        crate::module::Voicing::Global
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &crate::module::EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &crate::module::EngineConfig, _: usize) -> usize {
        size_of::<Dx7LfoState>()
    }

    fn build(&self, config: &crate::module::EngineConfig, _: crate::module::Numbering) -> Box<dyn crate::module::Module> {
        prepare();
        Box::new(Dx7LfoState { lfo: Lfo::new(config.sample_rate), countdown: 0, keyed: false, wave: 0.0, delay: 0.0 })
    }
}

impl crate::module::Module for Dx7LfoState {
    fn process(&mut self, voices: &crate::module::Voices<'_>, inputs: crate::module::Inputs<'_>, mut outputs: crate::module::Outputs<'_>) {
        for &voice in voices.sounding() {
            let inputs = inputs.voice(voice);
            let mut outputs = outputs.voice(voice);
            let read = |port: usize, at: usize| {
                let value = inputs.mono(port)[at];
                if value.is_finite() { value.round() as i32 } else { 0 }
            };
            for at in 0..inputs.span() {
                if self.countdown == 0 {
                    self.countdown = BLOCK;
                    let sync = read(Dx7Lfo::KEY_SYNC, at) >= 1;
                    self.lfo.set(read(Dx7Lfo::SPEED, at), read(Dx7Lfo::DELAY, at), sync, read(Dx7Lfo::WAVE, at));
                    if self.keyed {
                        self.lfo.key();
                        self.keyed = false;
                    }
                    self.wave = (self.lfo.step() - (1 << 23)) as f32 / (1 << 23) as f32;
                    self.delay = self.lfo.step_delay() as f32 / (1 << 24) as f32;
                }
                self.countdown -= 1;
                outputs.mono(Dx7Lfo::OUT)[at] = self.wave;
                outputs.mono(Dx7Lfo::FADE)[at] = self.delay;
            }
        }
    }

    fn note_on(&mut self, _: usize, first: bool) {
        if first {
            self.keyed = true;
        }
    }
}
