//! Plaits' chord engine (engine/chord_engine.cc, oscillator/string_synth_oscillator.h), Surge's
//! "Chords": four notes of one of eleven chords (harmonics), inverted by timbre across five
//! voices, each a divide-down string-machine oscillator whose registration is morph, fading into a
//! wavetable voice as morph passes the middle. The root note, the lowest voice, goes to AUX.

use super::wavetable::WavetableOscillator;
use crate::plaits::resources::WAV_INTEGRATED_WAVES;
use crate::plaits::stmlib::{
    Interpolator, constrain, integral_fractional, next_blep, one_pole, semitones_to_ratio, this_blep,
};
use crate::plaits::{Engine, EngineParameters, note_to_frequency};

const NUM_NOTES: usize = 4;
const NUM_VOICES: usize = 5;
const NUM_HARMONICS: usize = 3;
const NUM_CHORDS: usize = 11;

const CHORDS: [[f32; NUM_NOTES]; NUM_CHORDS] = [
    [0.00, 0.01, 11.99, 12.00], // OCT
    [0.00, 7.01, 7.00, 12.00],  // 5
    [0.00, 5.00, 7.00, 12.00],  // sus4
    [0.00, 3.00, 7.00, 12.00],  // m
    [0.00, 3.00, 7.00, 10.00],  // m7
    [0.00, 3.00, 10.00, 14.00], // m9
    [0.00, 3.00, 10.00, 17.00], // m11
    [0.00, 2.00, 9.00, 16.00],  // 69
    [0.00, 4.00, 11.00, 14.00], // M9
    [0.00, 4.00, 7.00, 11.00],  // M7
    [0.00, 4.00, 7.00, 12.00],  // M
];

const FADE_POINT: [f32; NUM_VOICES] = [0.55, 0.47, 0.49, 0.51, 0.53];

const REGISTRATIONS: [[f32; NUM_HARMONICS * 2]; 8] = [
    [0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
    [1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.5, 0.0, 0.5, 0.0, 0.0, 0.0],
    [0.33, 0.0, 0.33, 0.0, 0.33, 0.0],
    [0.33, 0.0, 0.0, 0.33, 0.0, 0.33],
    [0.5, 0.0, 0.0, 0.0, 0.0, 0.5],
    [0.0, 0.5, 0.0, 0.0, 0.0, 0.5],
    [0.0, 0.1, 0.1, 0.0, 0.2, 0.6],
];

const fn wave(bank: usize, row: usize, column: usize) -> usize {
    (bank * 64 + row * 8 + column) * 260
}

const WAVETABLE: [usize; 15] = [
    wave(2, 6, 1),
    wave(2, 6, 6),
    wave(2, 6, 4),
    wave(0, 6, 0),
    wave(0, 6, 1),
    wave(0, 6, 2),
    wave(0, 6, 7),
    wave(2, 4, 7),
    wave(2, 4, 6),
    wave(2, 4, 5),
    wave(2, 4, 4),
    wave(2, 4, 3),
    wave(2, 4, 2),
    wave(2, 4, 1),
    wave(2, 4, 0),
];

/// Plaits' StringSynthOscillator: four saws an octave apart, made by dividing down one phase.
#[derive(Clone, Copy, Debug, Default)]
pub struct StringSynthOscillator {
    phase: f32,
    next_sample: f32,
    segment: i32,
    frequency: f32,
    saw_8_gain: f32,
    saw_4_gain: f32,
    saw_2_gain: f32,
    saw_1_gain: f32,
}

impl StringSynthOscillator {
    pub fn init(&mut self) {
        *self = Self { frequency: 0.001, ..Self::default() };
    }

    /// Adds into `out`. `unshifted` holds seven registration levels.
    pub fn render(&mut self, mut frequency: f32, unshifted: &[f32; 8], gain: f32, out: &mut [f32]) {
        frequency *= 8.0;
        let mut shift = 0usize;
        let mut guard = 0;
        while frequency > 0.5 && guard < 64 {
            shift += 2;
            frequency *= 0.5;
            guard += 1;
        }
        if shift >= 8 {
            return;
        }
        let mut registration = [0.0f32; 7];
        registration[shift..7].copy_from_slice(&unshifted[0..7 - shift]);
        let size = out.len();
        let mut fm = Interpolator::new(self.frequency, frequency, size);
        let mut g8 = Interpolator::new(self.saw_8_gain, (registration[0] + 2.0 * registration[1]) * gain, size);
        let mut g4 = Interpolator::new(
            self.saw_4_gain,
            (registration[2] - registration[1] + 2.0 * registration[3]) * gain,
            size,
        );
        let mut g2 = Interpolator::new(
            self.saw_2_gain,
            (registration[4] - registration[3] + 2.0 * registration[5]) * gain,
            size,
        );
        let mut g1 = Interpolator::new(self.saw_1_gain, (registration[6] - registration[5]) * gain, size);
        let mut phase = self.phase;
        let mut next_sample = self.next_sample;
        let mut segment = self.segment;
        for o in out.iter_mut() {
            let mut this_sample = next_sample;
            next_sample = 0.0;
            let frequency = fm.next();
            let saw_8_gain = g8.next();
            let saw_4_gain = g4.next();
            let saw_2_gain = g2.next();
            let saw_1_gain = g1.next();
            phase += frequency;
            let mut next_segment = phase as i32;
            if next_segment != segment {
                let mut discontinuity = 0.0;
                if next_segment == 8 {
                    phase -= 8.0;
                    next_segment -= 8;
                    discontinuity -= saw_8_gain;
                }
                if next_segment & 3 == 0 {
                    discontinuity -= saw_4_gain;
                }
                if next_segment & 1 == 0 {
                    discontinuity -= saw_2_gain;
                }
                discontinuity -= saw_1_gain;
                if discontinuity != 0.0 {
                    let fraction = phase - next_segment as f32;
                    let t = fraction / frequency;
                    this_sample += this_blep(t) * discontinuity;
                    next_sample += next_blep(t) * discontinuity;
                }
            }
            segment = next_segment;
            next_sample += (phase - 4.0) * saw_8_gain * 0.125;
            next_sample += (phase - (segment & 4) as f32 - 2.0) * saw_4_gain * 0.25;
            next_sample += (phase - (segment & 6) as f32 - 1.0) * saw_2_gain * 0.5;
            next_sample += (phase - (segment & 7) as f32 - 0.5) * saw_1_gain;
            *o += 2.0 * this_sample;
        }
        self.next_sample = next_sample;
        self.phase = phase;
        self.segment = segment;
        self.frequency = fm.value;
        self.saw_8_gain = g8.value;
        self.saw_4_gain = g4.value;
        self.saw_2_gain = g2.value;
        self.saw_1_gain = g1.value;
    }
}

pub struct ChordEngine {
    divide_down_voice: [StringSynthOscillator; NUM_VOICES],
    wavetable_voice: [WavetableOscillator<256, 15, true>; NUM_VOICES],
    morph_lp: f32,
    timbre_lp: f32,
    ratios: [f32; NUM_CHORDS * NUM_NOTES],
}

impl ChordEngine {
    pub fn new() -> Self {
        let mut e = Self {
            divide_down_voice: Default::default(),
            wavetable_voice: Default::default(),
            morph_lp: 0.0,
            timbre_lp: 0.0,
            ratios: [0.0; NUM_CHORDS * NUM_NOTES],
        };
        for v in &mut e.divide_down_voice {
            v.init();
        }
        e
    }

    fn compute_registration(registration: f32, amplitudes: &mut [f32; 8]) {
        let (ri, rf) = integral_fractional(registration * (8.0 - 1.001));
        let ri = ri.clamp(0, 6) as usize;
        for i in 0..NUM_HARMONICS * 2 {
            let a = REGISTRATIONS[ri][i];
            let b = REGISTRATIONS[ri + 1][i];
            amplitudes[i] = a + (b - a) * rf;
        }
    }

    fn compute_chord_inversion(
        &self,
        chord_index: usize,
        inversion: f32,
        ratios: &mut [f32; NUM_VOICES],
        amplitudes: &mut [f32; NUM_VOICES],
    ) -> i32 {
        let base_ratio = &self.ratios[chord_index * NUM_NOTES..];
        let (ii, inv_f) = integral_fractional(inversion * (NUM_NOTES * 5) as f32);
        let ii = ii.max(0);
        let num_rotations = ii / NUM_NOTES as i32;
        let rotated_note = ii % NUM_NOTES as i32;
        const BASE_GAIN: f32 = 0.25;
        let mut mask = 0;
        for i in 0..NUM_NOTES as i32 {
            let shift = ((NUM_NOTES as i32 - 1 + ii - i) / NUM_NOTES as i32).clamp(0, 30);
            let transposition = 0.25 * (1i32 << shift) as f32;
            let target_voice = (i - num_rotations + NUM_VOICES as i32).rem_euclid(NUM_VOICES as i32) as usize;
            let previous_voice = (target_voice + NUM_VOICES - 1) % NUM_VOICES;
            let iu = i as usize;
            if i == rotated_note {
                ratios[target_voice] = base_ratio[iu] * transposition;
                ratios[previous_voice] = ratios[target_voice] * 2.0;
                amplitudes[previous_voice] = BASE_GAIN * inv_f;
                amplitudes[target_voice] = BASE_GAIN * (1.0 - inv_f);
            } else if i < rotated_note {
                ratios[previous_voice] = base_ratio[iu] * transposition;
                amplitudes[previous_voice] = BASE_GAIN;
            } else {
                ratios[target_voice] = base_ratio[iu] * transposition;
                amplitudes[target_voice] = BASE_GAIN;
            }
            if i == 0 {
                if i >= rotated_note {
                    mask |= 1 << target_voice;
                }
                if i <= rotated_note {
                    mask |= 1 << previous_voice;
                }
            }
        }
        mask
    }
}

impl Engine for ChordEngine {
    fn init(&mut self) {
        *self = Self::new();
    }

    fn reset(&mut self) {
        for i in 0..NUM_CHORDS {
            for j in 0..NUM_NOTES {
                self.ratios[i * NUM_NOTES + j] = semitones_to_ratio(CHORDS[i][j]);
            }
        }
    }

    fn render(&mut self, p: &EngineParameters, out: &mut [f32], aux: &mut [f32], _: &mut bool) {
        one_pole(&mut self.morph_lp, p.morph, 0.1);
        one_pole(&mut self.timbre_lp, p.timbre, 0.1);
        let chord_index =
            libm::floorf((NUM_CHORDS as f32 - 1.0).min(0.0f32.max(p.harmonics * NUM_CHORDS as f32))) as usize;
        let mut harmonics = [0.0f32; 8];
        let registration = (1.0 - self.morph_lp * 2.15).max(0.0);
        Self::compute_registration(registration, &mut harmonics);
        harmonics[NUM_HARMONICS * 2] = 0.0;
        let mut ratios = [0.0f32; NUM_VOICES];
        let mut note_amplitudes = [0.0f32; NUM_VOICES];
        let aux_note_mask =
            self.compute_chord_inversion(chord_index, self.timbre_lp, &mut ratios, &mut note_amplitudes);
        out.fill(0.0);
        aux.fill(0.0);
        let f0 = note_to_frequency(p.note) * 0.998;
        let waveform = ((self.morph_lp - 0.535) * 2.15).max(0.0);
        for note in 0..NUM_VOICES {
            let wavetable_amount = constrain(50.0 * (self.morph_lp - FADE_POINT[note]), 0.0, 1.0);
            let mut divide_down_amount = 1.0 - wavetable_amount;
            let destination: &mut [f32] = if (1 << note) & aux_note_mask != 0 { &mut *aux } else { &mut *out };
            let note_f0 = f0 * ratios[note];
            let divide_down_gain = constrain(4.0 - note_f0 * 32.0, 0.0, 1.0);
            divide_down_amount *= divide_down_gain;
            if wavetable_amount != 0.0 {
                self.wavetable_voice[note].render(
                    note_f0 * 1.004,
                    note_amplitudes[note] * wavetable_amount,
                    waveform,
                    &WAV_INTEGRATED_WAVES,
                    &WAVETABLE,
                    destination,
                );
            }
            if divide_down_amount != 0.0 {
                self.divide_down_voice[note].render(
                    note_f0,
                    &harmonics,
                    note_amplitudes[note] * divide_down_amount,
                    destination,
                );
            }
        }
        for i in 0..out.len() {
            out[i] += aux[i];
            aux[i] *= 3.0;
        }
    }
}
