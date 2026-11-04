//! Plaits' noise engine (engine/noise_engine.cc, noise/clocked_noise.h), Surge's "Filtered
//! Noise": clocked noise (its clock timbre) through a filter moving from low pass to band pass to
//! high pass with harmonics, its resonance morph; AUX two band passes, the second set apart from the
//! first by harmonics.

use crate::plaits::stmlib::{
    Approx, Interpolator, Mode, Random, Svf, constrain, next_blep, semitones_to_ratio, this_blep,
};
use crate::plaits::{Engine, EngineParameters, MAX_BLOCK_SIZE, note_to_frequency};

/// Plaits' ClockedNoise: random levels held for a clock's period, band-limited at each step.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClockedNoise {
    phase: f32,
    sample: f32,
    next_sample: f32,
    frequency: f32,
}

impl ClockedNoise {
    pub fn init(&mut self) {
        *self = Self { frequency: 0.001, ..Self::default() };
    }

    pub fn render(&mut self, sync: bool, frequency: f32, out: &mut [f32], rng: &mut Random) {
        let frequency = constrain(frequency, 0.0, 1.0);
        let size = out.len();
        let mut fm = Interpolator::new(self.frequency, frequency, size);
        let mut next_sample = self.next_sample;
        let mut sample = self.sample;
        if sync {
            self.phase = 1.0;
        }
        for o in out.iter_mut() {
            let mut this_sample = next_sample;
            next_sample = 0.0;
            let frequency = fm.next();
            let raw_sample = rng.float() * 2.0 - 1.0;
            let raw_amount = constrain(4.0 * (frequency - 0.25), 0.0, 1.0);
            self.phase += frequency;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                let t = self.phase / frequency;
                let discontinuity = raw_sample - sample;
                this_sample += discontinuity * this_blep(t);
                next_sample += discontinuity * next_blep(t);
                sample = raw_sample;
            }
            next_sample += sample;
            *o = this_sample + raw_amount * (raw_sample - this_sample);
        }
        self.next_sample = next_sample;
        self.sample = sample;
        self.frequency = fm.value;
    }
}

pub struct NoiseEngine {
    clocked_noise: [ClockedNoise; 2],
    lp_hp_filter: Svf,
    bp_filter: [Svf; 2],
    previous_f0: f32,
    previous_f1: f32,
    previous_q: f32,
    previous_mode: f32,
    temp: [f32; MAX_BLOCK_SIZE],
    rng: Random,
}

impl NoiseEngine {
    pub fn new(seed: u32) -> Self {
        let mut e = Self {
            clocked_noise: [ClockedNoise::default(); 2],
            lp_hp_filter: Svf::default(),
            bp_filter: [Svf::default(); 2],
            previous_f0: 0.0,
            previous_f1: 0.0,
            previous_q: 0.0,
            previous_mode: 0.0,
            temp: [0.0; MAX_BLOCK_SIZE],
            rng: Random(seed),
        };
        e.init();
        e
    }
}

impl Engine for NoiseEngine {
    fn init(&mut self) {
        self.clocked_noise[0].init();
        self.clocked_noise[1].init();
        self.lp_hp_filter.init();
        self.bp_filter[0].init();
        self.bp_filter[1].init();
        self.previous_f0 = 0.0;
        self.previous_f1 = 0.0;
        self.previous_q = 0.0;
        self.previous_mode = 0.0;
    }

    fn reset(&mut self) {}

    fn render(&mut self, p: &EngineParameters, out: &mut [f32], aux: &mut [f32], _: &mut bool) {
        let size = out.len();
        let f0 = note_to_frequency(p.note);
        let f1 = note_to_frequency(p.note + p.harmonics * 48.0 - 24.0);
        let clock_lowest_note = if p.trigger.unpatched() { 0.0 } else { -24.0 };
        let clock_f = note_to_frequency(p.timbre * (128.0 - clock_lowest_note) + clock_lowest_note);
        let q = 0.5 * semitones_to_ratio(p.morph * 120.0);
        let sync = p.trigger.rising();
        self.clocked_noise[0].render(sync, clock_f, aux, &mut self.rng);
        let temp = &mut self.temp[..size];
        self.clocked_noise[1].render(sync, clock_f * f1 / f0, temp, &mut self.rng);

        let mut f0m = Interpolator::new(self.previous_f0, f0, size);
        let mut f1m = Interpolator::new(self.previous_f1, f1, size);
        let mut qm = Interpolator::new(self.previous_q, q, size);
        let mut mm = Interpolator::new(self.previous_mode, p.harmonics, size);
        for i in 0..size {
            let f0 = f0m.next();
            let f1 = f1m.next();
            let q = qm.next();
            let gain = 1.0 / ((0.5 + q) * 40.0 * f0).sqrt();
            self.lp_hp_filter.set_f_q(Approx::Accurate, f0, q);
            self.bp_filter[0].set_f_q(Approx::Accurate, f0, q);
            self.bp_filter[1].set_f_q(Approx::Accurate, f1, q);
            let input_1 = aux[i] * gain;
            let input_2 = temp[i] * gain;
            out[i] = self.lp_hp_filter.multimode_lp_to_hp(input_1, mm.next());
            aux[i] =
                self.bp_filter[0].process(Mode::BandPass, input_1) + self.bp_filter[1].process(Mode::BandPass, input_2);
        }
        self.previous_f0 = f0m.value;
        self.previous_f1 = f1m.value;
        self.previous_q = qm.value;
        self.previous_mode = mm.value;
    }
}
