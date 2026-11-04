//! Plaits' particle engine (engine/particle_engine.cc, noise/particle.h, fx/diffuser.h), Surge's
//! "Particle Noise": six streams of dust (random impulses, as dense as timbre), each impulse ringing
//! a band pass at a frequency drawn around the note (spread by harmonics); morph from a diffuser's
//! smear below the middle to the band passes' resonance above it. AUX is the raw dust.

use crate::plaits::fx::Diffuser;
use crate::plaits::stmlib::{Approx, Mode, Random, Svf, semitones_to_ratio};
use crate::plaits::{Engine, EngineParameters, note_to_frequency};

const NUM_PARTICLES: usize = 6;

/// Plaits' Particle.
#[derive(Clone, Copy, Debug, Default)]
struct Particle {
    pre_gain: f32,
    filter: Svf,
}

impl Particle {
    fn init(&mut self) {
        self.pre_gain = 0.0;
        self.filter.init();
    }

    #[allow(clippy::too_many_arguments)]
    fn render(
        &mut self,
        sync: bool,
        density: f32,
        gain: f32,
        frequency: f32,
        spread: f32,
        q: f32,
        out: &mut [f32],
        aux: &mut [f32],
        rng: &mut Random,
    ) {
        let mut u = rng.float();
        if sync {
            u = density;
        }
        let mut can_randomize_frequency = true;
        for i in 0..out.len() {
            let mut s = 0.0;
            if u <= density {
                s = u * gain;
                if can_randomize_frequency {
                    let u = 2.0 * rng.float() - 1.0;
                    let f = (semitones_to_ratio(spread * u) * frequency).min(0.25);
                    self.pre_gain = 0.5 / (q * f * density.sqrt()).sqrt();
                    self.filter.set_f_q(Approx::Dirty, f, q);
                    can_randomize_frequency = false;
                }
            }
            aux[i] += s;
            out[i] += self.filter.process(Mode::BandPass, self.pre_gain * s);
            u = rng.float();
        }
    }
}

pub struct ParticleEngine {
    particles: [Particle; NUM_PARTICLES],
    diffuser: Diffuser,
    post_filter: Svf,
    rng: Random,
}

impl ParticleEngine {
    pub fn new(seed: u32) -> Self {
        let mut e = Self {
            particles: [Particle::default(); NUM_PARTICLES],
            diffuser: Diffuser::new(),
            post_filter: Svf::default(),
            rng: Random(seed),
        };
        e.init();
        e
    }
}

impl Engine for ParticleEngine {
    fn init(&mut self) {
        for p in &mut self.particles {
            p.init();
        }
        self.diffuser.init();
        self.post_filter.init();
    }

    fn reset(&mut self) {
        self.diffuser.clear();
    }

    fn render(&mut self, p: &EngineParameters, out: &mut [f32], aux: &mut [f32], _: &mut bool) {
        let f0 = note_to_frequency(p.note);
        let density_sqrt = note_to_frequency(60.0 + p.timbre * p.timbre * 72.0);
        let density = density_sqrt * density_sqrt * (1.0 / NUM_PARTICLES as f32);
        let gain = 1.0 / density;
        let q_sqrt = semitones_to_ratio(if p.morph >= 0.5 { (p.morph - 0.5) * 120.0 } else { 0.0 });
        let q = 0.5 + q_sqrt * q_sqrt;
        let spread = 48.0 * p.harmonics * p.harmonics;
        let raw_diffusion_sqrt = 2.0 * (p.morph - 0.5).abs();
        let raw_diffusion = raw_diffusion_sqrt * raw_diffusion_sqrt;
        let diffusion = if p.morph < 0.5 { raw_diffusion } else { 0.0 };
        let sync = p.trigger.rising();
        out.fill(0.0);
        aux.fill(0.0);
        for particle in &mut self.particles {
            particle.render(sync, density, gain, f0, spread, q, out, aux, &mut self.rng);
        }
        self.post_filter.set_f_q(Approx::Dirty, f0.min(0.49), 0.5);
        for x in out.iter_mut() {
            *x = self.post_filter.process(Mode::LowPass, *x);
        }
        self.diffuser.process(0.8 * diffusion * diffusion, 0.5 * diffusion + 0.25, out);
    }
}
