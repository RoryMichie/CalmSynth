//! Plaits' string and modal engines (engine/string_engine.cc, modal_engine.cc), Surge's
//! "Inharmonic String" and "Modal Resonator": three strings struck in turn, each keeping the pitch
//! it was struck at, their inharmonicity harmonics, brightness timbre and decay morph; and one
//! modal body, its material harmonics. AUX is the exciter alone. Struck by the trigger; unpatched,
//! dust excites them all the time.

use crate::plaits::physical::{DelayLine, ModalVoice, StringVoice};
use crate::plaits::stmlib::{Random, one_pole};
use crate::plaits::{Engine, EngineParameters, MAX_BLOCK_SIZE, note_to_frequency};

const NUM_STRINGS: usize = 3;

pub struct StringEngine {
    voices: [StringVoice; NUM_STRINGS],
    f0: [f32; NUM_STRINGS],
    f0_delay: DelayLine,
    active_string: usize,
    temp: [f32; MAX_BLOCK_SIZE],
    rng: Random,
}

impl StringEngine {
    /// Bytes it allocates beyond itself.
    pub const MEMORY: usize = NUM_STRINGS * StringVoice::MEMORY + 16 * size_of::<f32>();

    pub fn new(seed: u32) -> Self {
        let mut e = Self {
            voices: std::array::from_fn(|_| StringVoice::new()),
            f0: [0.01; NUM_STRINGS],
            f0_delay: DelayLine::new(16),
            active_string: NUM_STRINGS - 1,
            temp: [0.0; MAX_BLOCK_SIZE],
            rng: Random(seed),
        };
        e.init();
        e
    }
}

impl Engine for StringEngine {
    fn init(&mut self) {
        for v in &mut self.voices {
            v.init();
        }
        self.f0 = [0.01; NUM_STRINGS];
        self.active_string = NUM_STRINGS - 1;
        // Init gives the f0 delay a fresh buffer and resets it.
        self.f0_delay.reset();
    }

    fn reset(&mut self) {
        self.f0_delay.reset();
        for v in &mut self.voices {
            v.reset();
        }
    }

    fn render(&mut self, p: &EngineParameters, out: &mut [f32], aux: &mut [f32], _: &mut bool) {
        let size = out.len();
        if p.trigger.rising() {
            self.f0[self.active_string] = self.f0_delay.read(14.0);
            self.active_string = (self.active_string + 1) % NUM_STRINGS;
        }
        let f0 = note_to_frequency(p.note);
        self.f0[self.active_string] = f0;
        self.f0_delay.write(f0);
        out.fill(0.0);
        aux.fill(0.0);
        let temp = &mut self.temp[..size];
        for i in 0..NUM_STRINGS {
            self.voices[i].render(
                p.trigger.unpatched() && i == self.active_string,
                p.trigger.rising() && i == self.active_string,
                p.accent,
                self.f0[i],
                p.harmonics,
                p.timbre * p.timbre,
                p.morph,
                temp,
                out,
                aux,
                &mut self.rng,
            );
        }
    }
}

pub struct ModalEngine {
    voice: ModalVoice,
    temp: [f32; MAX_BLOCK_SIZE],
    harmonics_lp: f32,
    rng: Random,
}

impl ModalEngine {
    pub fn new(seed: u32) -> Self {
        let mut e =
            Self { voice: ModalVoice::default(), temp: [0.0; MAX_BLOCK_SIZE], harmonics_lp: 0.0, rng: Random(seed) };
        e.init();
        e
    }
}

impl Engine for ModalEngine {
    fn init(&mut self) {
        self.harmonics_lp = 0.0;
        self.reset();
    }

    fn reset(&mut self) {
        self.voice.init();
    }

    fn render(&mut self, p: &EngineParameters, out: &mut [f32], aux: &mut [f32], _: &mut bool) {
        let size = out.len();
        out.fill(0.0);
        aux.fill(0.0);
        one_pole(&mut self.harmonics_lp, p.harmonics, 0.01);
        let temp = &mut self.temp[..size];
        self.voice.render(
            p.trigger.unpatched(),
            p.trigger.rising(),
            p.accent,
            note_to_frequency(p.note),
            self.harmonics_lp,
            p.timbre,
            p.morph,
            temp,
            out,
            aux,
            &mut self.rng,
        );
    }
}
