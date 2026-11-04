//! Plaits' grain engine (engine/grain_engine.cc, oscillator/grainlet_oscillator.h and
//! z_oscillator.h), Surge's "Formant/PD": two grainlet oscillators (a shaped carrier windowing a
//! sine formant whose frequency is timbre, the second at a ratio set by harmonics) on OUT, and on
//! AUX the Z oscillator, a phase-distortion formant whose mode is harmonics and shape morph; both
//! with a one-pole DC blocker.

use crate::plaits::oscillators::MAX_FREQUENCY;
use crate::plaits::resources::LUT_SINE;
use crate::plaits::stmlib::{
    Approx, Interpolator, OnePole, integral_fractional, interpolate_wrap, next_blep, semitones_to_ratio, this_blep,
};
use crate::plaits::{Engine, EngineParameters, note_to_frequency};

#[inline(always)]
fn sine(phase: f32) -> f32 {
    interpolate_wrap(&LUT_SINE, phase, 1024.0)
}

/// Plaits' GrainletOscillator.
#[derive(Clone, Copy, Debug, Default)]
pub struct GrainletOscillator {
    carrier_phase: f32,
    formant_phase: f32,
    next_sample: f32,
    carrier_frequency: f32,
    formant_frequency: f32,
    carrier_shape: f32,
    carrier_bleed: f32,
}

impl GrainletOscillator {
    fn carrier(mut phase: f32, shape: f32) -> f32 {
        let (si, sf) = integral_fractional(shape * 3.0);
        let mut t = 1.0 - sf;
        if si == 0 {
            phase *= 1.0 + t * t * t * 15.0;
            if phase >= 1.0 {
                phase = 1.0;
            }
            phase += 0.75;
        } else if si == 1 {
            let breakpoint = 0.001 + 0.499 * t * t * t;
            if phase < breakpoint {
                phase *= 0.5 / breakpoint;
            } else {
                phase = 0.5 + (phase - breakpoint) * 0.5 / (1.0 - breakpoint);
            }
            phase += 0.75;
        } else {
            t = 1.0 - t;
            phase = 0.25 + phase * (0.5 + t * t * t * 14.5);
            if phase >= 0.75 {
                phase = 0.75;
            }
        }
        (sine(phase) + 1.0) * 0.25
    }

    fn grainlet(carrier_phase: f32, formant_phase: f32, shape: f32, bleed: f32) -> f32 {
        let carrier = Self::carrier(carrier_phase, shape);
        let formant = sine(formant_phase);
        carrier * (formant + bleed) / (1.0 + bleed)
    }

    pub fn render(
        &mut self,
        mut carrier_frequency: f32,
        mut formant_frequency: f32,
        carrier_shape: f32,
        carrier_bleed: f32,
        out: &mut [f32],
    ) {
        if carrier_frequency >= MAX_FREQUENCY * 0.5 {
            carrier_frequency = MAX_FREQUENCY * 0.5;
        }
        if formant_frequency >= MAX_FREQUENCY {
            formant_frequency = MAX_FREQUENCY;
        }
        let size = out.len();
        let mut cfm = Interpolator::new(self.carrier_frequency, carrier_frequency, size);
        let mut ffm = Interpolator::new(self.formant_frequency, formant_frequency, size);
        let mut csm = Interpolator::new(self.carrier_shape, carrier_shape, size);
        let mut cbm = Interpolator::new(self.carrier_bleed, carrier_bleed, size);
        let mut next_sample = self.next_sample;
        for o in out.iter_mut() {
            let mut this_sample = next_sample;
            next_sample = 0.0;
            let f0 = cfm.next();
            let f1 = ffm.next();
            self.carrier_phase += f0;
            if self.carrier_phase >= 1.0 {
                self.carrier_phase -= 1.0;
                let reset_time = self.carrier_phase / f0;
                let before = Self::grainlet(
                    1.0,
                    self.formant_phase + (1.0 - reset_time) * f1,
                    csm.subsample(1.0 - reset_time),
                    cbm.subsample(1.0 - reset_time),
                );
                let after = Self::grainlet(0.0, 0.0, csm.subsample(1.0), cbm.subsample(1.0));
                let discontinuity = after - before;
                this_sample += discontinuity * this_blep(reset_time);
                next_sample += discontinuity * next_blep(reset_time);
                self.formant_phase = reset_time * f1;
            } else {
                self.formant_phase += f1;
                if self.formant_phase >= 1.0 {
                    self.formant_phase -= 1.0;
                }
            }
            next_sample += Self::grainlet(self.carrier_phase, self.formant_phase, csm.next(), cbm.next());
            *o = this_sample;
        }
        self.next_sample = next_sample;
        self.carrier_frequency = cfm.value;
        self.formant_frequency = ffm.value;
        self.carrier_shape = csm.value;
        self.carrier_bleed = cbm.value;
    }
}

/// Plaits' ZOscillator.
#[derive(Clone, Copy, Debug, Default)]
pub struct ZOscillator {
    carrier_phase: f32,
    discontinuity_phase: f32,
    formant_phase: f32,
    next_sample: f32,
    carrier_frequency: f32,
    formant_frequency: f32,
    carrier_shape: f32,
    mode: f32,
}

impl ZOscillator {
    fn z(c: f32, d: f32, f: f32, mut shape: f32, mode: f32) -> f32 {
        let mut ramp_down = 0.5 * (1.0 + sine(0.5 * d + 0.25));
        let offset;
        let phase_shift;
        if mode < 0.333 {
            offset = 1.0;
            phase_shift = 0.25 + mode * 1.50;
        } else if mode < 0.666 {
            phase_shift = 0.7495 - (mode - 0.33) * 0.75;
            offset = -sine(phase_shift);
        } else {
            phase_shift = 0.7495 - (mode - 0.33) * 0.75;
            offset = 0.001;
        }
        let discontinuity = sine(f + phase_shift);
        let contour;
        if shape < 0.5 {
            shape *= 2.0;
            if c >= 0.5 {
                ramp_down *= shape;
            }
            contour = 1.0 + (sine(c + 0.25) - 1.0) * shape;
        } else {
            contour = sine(c + shape * 0.5);
        }
        (ramp_down * (offset + discontinuity) - offset) * contour
    }

    pub fn render(
        &mut self,
        mut carrier_frequency: f32,
        mut formant_frequency: f32,
        carrier_shape: f32,
        mode: f32,
        out: &mut [f32],
    ) {
        if carrier_frequency >= MAX_FREQUENCY * 0.5 {
            carrier_frequency = MAX_FREQUENCY * 0.5;
        }
        if formant_frequency >= MAX_FREQUENCY {
            formant_frequency = MAX_FREQUENCY;
        }
        let size = out.len();
        let mut cfm = Interpolator::new(self.carrier_frequency, carrier_frequency, size);
        let mut ffm = Interpolator::new(self.formant_frequency, formant_frequency, size);
        let mut csm = Interpolator::new(self.carrier_shape, carrier_shape, size);
        let mut mm = Interpolator::new(self.mode, mode, size);
        let mut next_sample = self.next_sample;
        for o in out.iter_mut() {
            let mut this_sample = next_sample;
            next_sample = 0.0;
            let f0 = cfm.next();
            let f1 = ffm.next();
            self.discontinuity_phase += 2.0 * f0;
            self.carrier_phase += f0;
            if self.discontinuity_phase >= 1.0 {
                self.discontinuity_phase -= 1.0;
                let reset_time = self.discontinuity_phase / (2.0 * f0);
                let before_c = if self.carrier_phase >= 1.0 { 1.0 } else { 0.5 };
                let after_c = if self.carrier_phase >= 1.0 { 0.0 } else { 0.5 };
                let before = Self::z(
                    before_c,
                    1.0,
                    self.formant_phase + (1.0 - reset_time) * f1,
                    csm.subsample(1.0 - reset_time),
                    mm.subsample(1.0 - reset_time),
                );
                let after = Self::z(after_c, 0.0, 0.0, csm.subsample(1.0), mm.subsample(1.0));
                let discontinuity = after - before;
                this_sample += discontinuity * this_blep(reset_time);
                next_sample += discontinuity * next_blep(reset_time);
                self.formant_phase = reset_time * f1;
                if self.carrier_phase > 1.0 {
                    self.carrier_phase = self.discontinuity_phase * 0.5;
                }
            } else {
                self.formant_phase += f1;
                if self.formant_phase >= 1.0 {
                    self.formant_phase -= 1.0;
                }
            }
            if self.carrier_phase >= 1.0 {
                self.carrier_phase -= 1.0;
            }
            next_sample +=
                Self::z(self.carrier_phase, self.discontinuity_phase, self.formant_phase, csm.next(), mm.next());
            *o = this_sample;
        }
        self.next_sample = next_sample;
        self.carrier_frequency = cfm.value;
        self.formant_frequency = ffm.value;
        self.carrier_shape = csm.value;
        self.mode = mm.value;
    }
}

#[derive(Default)]
pub struct GrainEngine {
    grainlet: [GrainletOscillator; 2],
    z_oscillator: ZOscillator,
    dc_blocker: [OnePole; 2],
}

impl GrainEngine {
    pub fn new() -> Self {
        let mut e = Self::default();
        e.dc_blocker[0].init();
        e.dc_blocker[1].init();
        e
    }
}

impl Engine for GrainEngine {
    fn init(&mut self) {
        *self = Self::new();
    }

    fn reset(&mut self) {}

    fn render(&mut self, p: &EngineParameters, out: &mut [f32], aux: &mut [f32], _: &mut bool) {
        let root = p.note;
        let f0 = note_to_frequency(root);
        let f1 = note_to_frequency(24.0 + 84.0 * p.timbre);
        let ratio = semitones_to_ratio(-24.0 + 48.0 * p.harmonics);
        let carrier_bleed = if p.harmonics < 0.5 { 1.0 - 2.0 * p.harmonics } else { 0.0 };
        let carrier_bleed_fixed = carrier_bleed * (2.0 - carrier_bleed);
        let carrier_shape = 0.33 + (p.morph - 0.33) * (1.0 - f0 * 24.0).max(0.0);
        self.grainlet[0].render(f0, f1, carrier_shape, carrier_bleed_fixed, out);
        self.grainlet[1].render(f0, f1 * ratio, carrier_shape, carrier_bleed_fixed, aux);
        self.dc_blocker[0].set_f(Approx::Dirty, 0.3 * f0);
        for i in 0..out.len() {
            out[i] = self.dc_blocker[0].high_pass(out[i] + aux[i]);
        }
        let cutoff = note_to_frequency(root + 96.0 * p.timbre);
        self.z_oscillator.render(f0, cutoff, p.morph, p.harmonics, aux);
        self.dc_blocker[1].set_f(Approx::Dirty, 0.3 * f0);
        for x in aux.iter_mut() {
            *x = self.dc_blocker[1].high_pass(*x);
        }
    }
}
