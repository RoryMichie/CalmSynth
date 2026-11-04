//! Plaits' two-operator FM engine (engine/fm_engine.cc), Surge's "2-Operator FM": a sine carrier
//! two octaves below the note, phase modulated by a sine at a ratio quantized from harmonics, its
//! index timbre and its feedback morph (phase feedback below the middle, frequency feedback
//! above), run at four times the rate and brought down by an eight-tap FIR. AUX is a sub an
//! octave below, modulated by the carrier.

use crate::plaits::resources::{LUT_FM_FREQUENCY_QUANTIZER, LUT_SINE};
use crate::plaits::stmlib::{Interpolator, constrain, interpolate, one_pole};
use crate::plaits::{A0, Engine, EngineParameters, note_to_frequency, to_u32};

const OVERSAMPLING: usize = 4;
const FIR: [f32; 4] = [0.02442415, 0.09297315, 0.16712938, 0.21547332];

#[derive(Default)]
pub struct FmEngine {
    carrier_phase: u32,
    modulator_phase: u32,
    sub_phase: u32,
    previous_carrier_frequency: f32,
    previous_modulator_frequency: f32,
    previous_amount: f32,
    previous_feedback: f32,
    previous_sample: f32,
    sub_fir: f32,
    carrier_fir: f32,
}

#[inline(always)]
fn sine_pm(phase: u32, fm: f32) -> f32 {
    let phase = phase.wrapping_add(to_u32((fm + 4.0) * 536_870_912.0) << 3);
    let integral = (phase >> 22) as usize;
    let fractional = (phase << 10) as f32 / 4_294_967_296.0;
    let a = LUT_SINE[integral];
    let b = LUT_SINE[integral + 1];
    a + (b - a) * fractional
}

/// The FIR's two running sums.
struct Downsampler {
    head: f32,
    tail: f32,
}

impl Downsampler {
    #[inline(always)]
    fn accumulate(&mut self, i: usize, sample: f32) {
        self.head += sample * FIR[3 - (i & 3)];
        self.tail += sample * FIR[i & 3];
    }

    #[inline(always)]
    fn read(&mut self) -> f32 {
        let value = self.head;
        self.head = self.tail;
        self.tail = 0.0;
        value
    }
}

impl FmEngine {
    pub fn new() -> Self {
        Self { previous_carrier_frequency: A0, previous_modulator_frequency: A0, ..Self::default() }
    }
}

impl Engine for FmEngine {
    fn init(&mut self) {
        *self = Self::new();
    }

    fn reset(&mut self) {}

    fn render(&mut self, p: &EngineParameters, out: &mut [f32], aux: &mut [f32], _: &mut bool) {
        let size = out.len();
        let note = p.note - 24.0;
        let ratio = interpolate(&LUT_FM_FREQUENCY_QUANTIZER, p.harmonics, 128.0);
        let modulator_note = note + ratio;
        let target_modulator_frequency = constrain(note_to_frequency(modulator_note), 0.0, 0.5);
        let mut hf_taming = constrain(1.0 - (modulator_note - 72.0) * 0.025, 0.0, 1.0);
        hf_taming *= hf_taming;

        let mut carrier_frequency = Interpolator::new(self.previous_carrier_frequency, note_to_frequency(note), size);
        let mut modulator_frequency =
            Interpolator::new(self.previous_modulator_frequency, target_modulator_frequency, size);
        let mut amount_mod =
            Interpolator::new(self.previous_amount, 2.0 * p.timbre * p.timbre * hf_taming, size);
        let mut feedback_mod = Interpolator::new(self.previous_feedback, 2.0 * p.morph - 1.0, size);
        let mut carrier_down = Downsampler { head: self.carrier_fir, tail: 0.0 };
        let mut sub_down = Downsampler { head: self.sub_fir, tail: 0.0 };

        for i in 0..size {
            let amount = amount_mod.next();
            let feedback = feedback_mod.next();
            let phase_feedback = if feedback < 0.0 { 0.5 * feedback * feedback } else { 0.0 };
            let carrier_increment = to_u32(4_294_967_296.0 * carrier_frequency.next());
            let modulator_f = modulator_frequency.next();
            for j in 0..OVERSAMPLING {
                self.modulator_phase = self.modulator_phase.wrapping_add(to_u32(
                    4_294_967_296.0 * modulator_f * (1.0 + self.previous_sample * phase_feedback),
                ));
                self.carrier_phase = self.carrier_phase.wrapping_add(carrier_increment);
                self.sub_phase = self.sub_phase.wrapping_add(carrier_increment >> 1);
                let modulator_fb = if feedback > 0.0 { 0.25 * feedback * feedback } else { 0.0 };
                let modulator = sine_pm(self.modulator_phase, modulator_fb * self.previous_sample);
                let carrier = sine_pm(self.carrier_phase, amount * modulator);
                let sub = sine_pm(self.sub_phase, amount * carrier * 0.25);
                one_pole(&mut self.previous_sample, carrier, 0.05);
                carrier_down.accumulate(j, carrier);
                sub_down.accumulate(j, sub);
            }
            out[i] = carrier_down.read();
            aux[i] = sub_down.read();
        }
        self.carrier_fir = carrier_down.head;
        self.sub_fir = sub_down.head;
        self.previous_carrier_frequency = carrier_frequency.value;
        self.previous_modulator_frequency = modulator_frequency.value;
        self.previous_amount = amount_mod.value;
        self.previous_feedback = feedback_mod.value;
    }
}
