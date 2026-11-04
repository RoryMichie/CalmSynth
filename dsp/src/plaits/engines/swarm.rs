//! Plaits' swarm engine (engine/swarm_engine.h, swarm_engine.cc), Surge's "Granular Cloud": eight
//! saws (sines on AUX), each a grain whose pitch wanders at random, spread apart by harmonics, their
//! grains as dense as timbre and as long as morph; struck as a burst when triggered.

use crate::plaits::oscillators::{FastSineOscillator, MAX_FREQUENCY};
use crate::plaits::resources::LUT_SINE;
use crate::plaits::stmlib::{Interpolator, Random, constrain, interpolate_wrap, next_blep, one_pole, semitones_to_ratio, this_blep};
use crate::plaits::{Engine, EngineParameters, note_to_frequency};

const NUM_VOICES: usize = 8;

/// Plaits' GrainEnvelope.
#[derive(Clone, Copy, Debug, Default)]
struct GrainEnvelope {
    from: f32,
    interval: f32,
    phase: f32,
    fm: f32,
    amplitude: f32,
    previous_size_ratio: f32,
    filter_coefficient: f32,
}

impl GrainEnvelope {
    fn init(&mut self) {
        self.from = 0.0;
        self.interval = 1.0;
        self.phase = 1.0;
        self.fm = 0.0;
        self.amplitude = 0.5;
        self.previous_size_ratio = 0.0;
    }

    fn step(&mut self, rate: f32, burst_mode: bool, start_burst: bool, rng: &mut Random) {
        let mut randomize = false;
        if start_burst {
            self.phase = 0.5;
            self.fm = 16.0;
            randomize = true;
        } else {
            self.phase += rate * self.fm;
            if self.phase >= 1.0 {
                self.phase -= (self.phase as i32) as f32;
                randomize = true;
            }
        }
        if randomize {
            self.from += self.interval;
            self.interval = rng.float() - self.from;
            if burst_mode {
                self.fm *= 0.8 + 0.2 * rng.float();
            } else {
                self.fm = 0.5 + 1.5 * rng.float();
            }
        }
    }

    fn frequency(&self, size_ratio: f32) -> f32 {
        if size_ratio < 1.0 { 2.0 * (self.from + self.interval * self.phase) - 1.0 } else { self.from }
    }

    fn amplitude(&mut self, size_ratio: f32) -> f32 {
        let mut target = 1.0;
        if size_ratio >= 1.0 {
            let phase = constrain((self.phase - 0.5) * size_ratio, -1.0, 1.0);
            let e = interpolate_wrap(&LUT_SINE, 0.5 * phase + 1.25, 1024.0);
            target = 0.5 * (e + 1.0);
        }
        if (size_ratio >= 1.0) ^ (self.previous_size_ratio >= 1.0) {
            self.filter_coefficient = 0.5;
        }
        self.filter_coefficient *= 0.95;
        self.previous_size_ratio = size_ratio;
        one_pole(&mut self.amplitude, target, 0.5 - self.filter_coefficient);
        self.amplitude
    }
}

/// Plaits' AdditiveSawOscillator: a polyblep saw added into its output.
#[derive(Clone, Copy, Debug, Default)]
struct AdditiveSawOscillator {
    phase: f32,
    next_sample: f32,
    frequency: f32,
    gain: f32,
}

impl AdditiveSawOscillator {
    fn init(&mut self) {
        *self = Self { frequency: 0.01, ..Self::default() };
    }

    fn render(&mut self, frequency: f32, level: f32, out: &mut [f32]) {
        let frequency = if frequency >= MAX_FREQUENCY { MAX_FREQUENCY } else { frequency };
        let size = out.len();
        let mut fm = Interpolator::new(self.frequency, frequency, size);
        let mut gain = Interpolator::new(self.gain, level, size);
        let mut next_sample = self.next_sample;
        let mut phase = self.phase;
        for o in out.iter_mut() {
            let mut this_sample = next_sample;
            next_sample = 0.0;
            let frequency = fm.next();
            phase += frequency;
            if phase >= 1.0 {
                phase -= 1.0;
                let t = phase / frequency;
                this_sample -= this_blep(t);
                next_sample -= next_blep(t);
            }
            next_sample += phase;
            *o += (2.0 * this_sample - 1.0) * gain.next();
        }
        self.phase = phase;
        self.next_sample = next_sample;
        self.frequency = fm.value;
        self.gain = gain.value;
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct SwarmVoice {
    rank: f32,
    envelope: GrainEnvelope,
    saw: AdditiveSawOscillator,
    sine: FastSineOscillator,
}

impl SwarmVoice {
    fn init(&mut self, rank: f32) {
        self.rank = rank;
        self.envelope.init();
        self.saw.init();
        self.sine.init();
    }

    #[allow(clippy::too_many_arguments)]
    fn render(
        &mut self,
        mut f0: f32,
        density: f32,
        burst_mode: bool,
        start_burst: bool,
        spread: f32,
        size_ratio: f32,
        saw: &mut [f32],
        sine: &mut [f32],
        rng: &mut Random,
    ) {
        self.envelope.step(density, burst_mode, start_burst, rng);
        let scale = 1.0 / NUM_VOICES as f32;
        let amplitude = self.envelope.amplitude(size_ratio) * scale;
        let expo_amount = self.envelope.frequency(size_ratio);
        f0 *= semitones_to_ratio(48.0 * expo_amount * spread * self.rank);
        let linear_amount = self.rank * (self.rank + 0.01) * spread * 0.25;
        f0 *= 1.0 + linear_amount;
        self.saw.render(f0, amplitude, saw);
        self.sine.render_add(f0, amplitude, sine);
    }
}

pub struct SwarmEngine {
    voices: [SwarmVoice; NUM_VOICES],
    rng: Random,
    seed: u32,
}

impl SwarmEngine {
    pub fn new(seed: u32) -> Self {
        let mut e = Self { voices: [SwarmVoice::default(); NUM_VOICES], rng: Random(seed), seed };
        e.init();
        e
    }
}

impl Engine for SwarmEngine {
    fn init(&mut self) {
        // (kNumSwarmVoices - 1) / 2 in whole numbers, as Plaits has it: 3.
        let n = ((NUM_VOICES - 1) / 2) as f32;
        for (i, v) in self.voices.iter_mut().enumerate() {
            *v = SwarmVoice::default();
            v.init((i as f32 - n) / n);
        }
        let _ = self.seed;
    }

    fn reset(&mut self) {}

    fn render(&mut self, p: &EngineParameters, out: &mut [f32], aux: &mut [f32], _: &mut bool) {
        let size = out.len();
        let f0 = note_to_frequency(p.note);
        let control_rate = size as f32;
        let density = note_to_frequency(p.timbre * 120.0) * 0.025 * control_rate;
        let spread = p.harmonics * p.harmonics * p.harmonics;
        let mut size_ratio = 0.25 * semitones_to_ratio((1.0 - p.morph) * 84.0);
        let burst_mode = !p.trigger.unpatched();
        let start_burst = p.trigger.rising();
        out.fill(0.0);
        aux.fill(0.0);
        for v in self.voices.iter_mut() {
            v.render(f0, density, burst_mode, start_burst, spread, size_ratio, out, aux, &mut self.rng);
            size_ratio *= 0.97;
        }
    }
}
