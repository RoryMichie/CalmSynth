//! The DX7 LFO: the Yamaha DX7's LFO as a module, one for the whole instrument as the DX7 has it,
//! so that every note of a chord moves together and a key pressed while others are held does not
//! start it again. It gives out its wave and how far it has faded in after its delay, for a classic
//! FM kit under the DX7's laws (engine/src/modules/kits/classic_fm.rs, `Laws::Dx7`), whose LFO and
//! LFO fade inputs take them; the depths and sensitivities are the kit's, as each voice's are on the
//! DX7. It is a module of its own rather than part of each kit's voice because a voice cannot know
//! when another voice's key went down, and a patch's voices may be split among threads: only a
//! global module hears every key. So it is global, and cannot be told otherwise.
//!
//! Its inputs are the DX7's whole numbers, heard at once when set: speed 0 to 99, delay 0 to 99,
//! key sync 0 or 1, and wave 0 to 5 (triangle, saw down, saw up, square, sine, sample and hold).
//! Every `BLOCK` samples from when the module began, at any sample rate, it reads them and steps
//! the LFO as msfa's lfo.cc does (`calmsynth_engine::modules::dx7::Lfo`, ported, with Dexed's
//! measured table of speeds; CREDITS.md, section 5). Its outputs are exact in single precision, so
//! a kit reading them back has the integers msfa has.
//!
//! Tested in testing/tests/dx7.rs, `the_lfo_steps_as_dexeds_does`: every wave at speeds 0, 35, 70,
//! and 99, delays 0, 1, 50, 98, and 99, synced and not, for 3000 blocks from a key, to the checksum
//! Dexed's own lfo.cc gives. The random patches add one bending a DX7 kit.
//!
//! Open: its blocks are counted from when the module began, not from Dexed's; a key is heard up to
//! 64 samples late, at the next block, as in Dexed.

use crate::modules::dx7::{BLOCK, Lfo, prepare};

/// The DX7's LFO as a module: one for every voice, as the DX7 has it, its speed, delay, key sync,
/// and wave in the DX7's numbers, giving out its wave and its delay's fade in, for a classic FM
/// kit under the DX7's laws. It is global by its nature, so that every key pressed after silence
/// starts it again for every voice.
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
        "modulators/dx7 lfo"
    }

    fn short_name(&self) -> &'static str {
        "LFO"
    }

    fn own_inputs(&self) -> Vec<crate::module::Input> {
        use crate::module::{Combines, Input};
        let number = |name: &'static str, rest: f32, highest: f32| {
            let reach = (highest / 10.0).max(1.0);
            Input::parameter(name, rest, Combines::Adds)
                .range(0.0, highest)
                .depth(-reach, reach)
                .nudged_by(1.0)
                .stepping()
        };
        vec![
            number("speed", 35.0, 99.0),
            number("delay", 0.0, 99.0),
            number("key sync", 1.0, 1.0),
            number("wave", 0.0, 5.0),
        ]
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

    fn build(
        &self,
        config: &crate::module::EngineConfig,
        _: crate::module::Numbering,
    ) -> Box<dyn crate::module::Module> {
        prepare();
        Box::new(Dx7LfoState { lfo: Lfo::new(config.sample_rate), countdown: 0, keyed: false, wave: 0.0, delay: 0.0 })
    }
}

impl crate::module::Module for Dx7LfoState {
    fn process(
        &mut self,
        voices: &crate::module::Voices<'_>,
        inputs: crate::module::Inputs<'_>,
        mut outputs: crate::module::Outputs<'_>,
    ) {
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
                    // The wave's 24 bits about their middle, -1 to 1, and the fade's, 0 to 1.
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
