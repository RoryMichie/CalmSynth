//! Plaits' drum engines (engine/bass_drum_engine.cc, snare_drum_engine.cc, hi_hat_engine.cc;
//! drums/analog_bass_drum.h, synthetic_bass_drum.h, analog_snare_drum.h, synthetic_snare_drum.h,
//! hi_hat.h; fx/overdrive.h), Surge's "Analog Kick", "Analog Snare" and "Analog Hi-Hat": each an
//! analogue model on OUT (a pinged bridged-T resonator for the 808 kick, five modes and snappy
//! noise for the snare, six square waves through a band pass for the 808 hat) and a second,
//! synthetic one on AUX. Struck by the trigger; unpatched, they sustain at the note.

use crate::plaits::oscillators::{Oscillator, SineOscillator, shape};
use crate::plaits::resources::LUT_SINE;
use crate::plaits::stmlib::{
    Approx, Interpolator, Mode, OnePole, Random, Svf, constrain, integral_fractional, interpolate_wrap, one_pole,
    semitones_to_ratio, slope, soft_clip,
};
use crate::plaits::{Engine, EngineParameters, MAX_BLOCK_SIZE, SAMPLE_RATE, note_to_frequency, to_u32};

/// Plaits' Overdrive.
#[derive(Clone, Copy, Debug, Default)]
struct Overdrive {
    pre_gain: f32,
    post_gain: f32,
}

impl Overdrive {
    fn process(&mut self, drive: f32, in_out: &mut [f32]) {
        let drive_2 = drive * drive;
        let pre_gain_a = drive * 0.5;
        let pre_gain_b = drive_2 * drive_2 * drive * 24.0;
        let pre_gain = pre_gain_a + (pre_gain_b - pre_gain_a) * drive_2;
        let drive_squashed = drive * (2.0 - drive);
        let post_gain = 1.0 / soft_clip(0.33 + drive_squashed * (pre_gain - 0.33));
        let size = in_out.len();
        let mut prm = Interpolator::new(self.pre_gain, pre_gain, size);
        let mut pom = Interpolator::new(self.post_gain, post_gain, size);
        for x in in_out.iter_mut() {
            let pre = prm.next() * *x;
            *x = soft_clip(pre) * pom.next();
        }
        self.pre_gain = prm.value;
        self.post_gain = pom.value;
    }
}

#[inline(always)]
fn diode(x: f32) -> f32 {
    if x >= 0.0 {
        x
    } else {
        let x = x * 2.0;
        0.7 * x / (1.0 + x.abs())
    }
}

/// Plaits' AnalogBassDrum: the 808's.
#[derive(Clone, Copy, Debug, Default)]
struct AnalogBassDrum {
    pulse_remaining_samples: i32,
    fm_pulse_remaining_samples: i32,
    pulse: f32,
    pulse_height: f32,
    pulse_lp: f32,
    fm_pulse_lp: f32,
    retrig_pulse: f32,
    lp_out: f32,
    tone_lp: f32,
    sustain_gain: f32,
    resonator: Svf,
    oscillator: SineOscillator,
}

impl AnalogBassDrum {
    fn init(&mut self) {
        *self = Self::default();
        self.resonator.init();
        self.oscillator.init();
    }

    #[allow(clippy::too_many_arguments)]
    fn render(
        &mut self,
        sustain: bool,
        trigger: bool,
        accent: f32,
        f0: f32,
        tone: f32,
        decay: f32,
        attack_fm_amount: f32,
        self_fm_amount: f32,
        out: &mut [f32],
    ) {
        const TRIGGER_PULSE_DURATION: i32 = 48;
        const FM_PULSE_DURATION: i32 = 288;
        const PULSE_DECAY_TIME: f32 = (0.2e-3 * 48_000.0) as f32;
        const PULSE_FILTER_TIME: f32 = (0.1e-3 * 48_000.0) as f32;
        const RETRIG_PULSE_DURATION: f32 = 0.05 * SAMPLE_RATE;
        let scale = 0.001 / f0;
        let q = 1500.0 * semitones_to_ratio(decay * 80.0);
        let tone_f = (4.0 * f0 * semitones_to_ratio(tone * 108.0)).min(1.0);
        let exciter_leak = 0.08 * (tone + 0.25);
        if trigger {
            self.pulse_remaining_samples = TRIGGER_PULSE_DURATION;
            self.fm_pulse_remaining_samples = FM_PULSE_DURATION;
            self.pulse_height = 3.0 + 7.0 * accent;
            self.lp_out = 0.0;
        }
        let mut sustain_gain = Interpolator::new(self.sustain_gain, accent * decay, out.len());
        for o in out.iter_mut() {
            let mut pulse;
            if self.pulse_remaining_samples != 0 {
                self.pulse_remaining_samples -= 1;
                pulse = if self.pulse_remaining_samples != 0 { self.pulse_height } else { self.pulse_height - 1.0 };
                self.pulse = pulse;
            } else {
                self.pulse *= 1.0 - 1.0 / PULSE_DECAY_TIME;
                pulse = self.pulse;
            }
            if sustain {
                pulse = 0.0;
            }
            one_pole(&mut self.pulse_lp, pulse, 1.0 / PULSE_FILTER_TIME);
            pulse = diode((pulse - self.pulse_lp) + pulse * 0.044);

            let mut fm_pulse = 0.0;
            if self.fm_pulse_remaining_samples != 0 {
                self.fm_pulse_remaining_samples -= 1;
                fm_pulse = 1.0;
                self.retrig_pulse = if self.fm_pulse_remaining_samples != 0 { 0.0 } else { -0.8 };
            } else {
                self.retrig_pulse *= 1.0 - 1.0 / RETRIG_PULSE_DURATION;
            }
            if sustain {
                fm_pulse = 0.0;
            }
            one_pole(&mut self.fm_pulse_lp, fm_pulse, 1.0 / PULSE_FILTER_TIME);

            let punch = 0.7 + diode(10.0 * self.lp_out - 1.0);
            let attack_fm = self.fm_pulse_lp * 1.7 * attack_fm_amount;
            let self_fm = punch * 0.08 * self_fm_amount;
            let f = constrain(f0 * (1.0 + attack_fm + self_fm), 0.0, 0.4);
            let resonator_out;
            if sustain {
                let (s, c) = self.oscillator.next_sin_cos(f, sustain_gain.next());
                resonator_out = s;
                self.lp_out = c;
            } else {
                self.resonator.set_f_q(Approx::Dirty, f, 1.0 + q * f);
                let (_, bp, lp) = self.resonator.step((pulse - self.retrig_pulse * 0.2) * scale);
                resonator_out = bp;
                self.lp_out = lp;
            }
            one_pole(&mut self.tone_lp, pulse * exciter_leak + resonator_out, tone_f);
            *o = self.tone_lp;
        }
        self.sustain_gain = sustain_gain.value;
    }
}

/// Plaits' SyntheticBassDrumClick.
#[derive(Clone, Copy, Debug, Default)]
struct Click {
    lp: f32,
    hp: f32,
    filter: Svf,
}

impl Click {
    fn init(&mut self) {
        self.lp = 0.0;
        self.hp = 0.0;
        self.filter.init();
        self.filter.set_f_q(Approx::Fast, 5000.0 / SAMPLE_RATE, 2.0);
    }

    fn process(&mut self, input: f32) -> f32 {
        slope(&mut self.lp, input, 0.5, 0.1);
        one_pole(&mut self.hp, self.lp, 0.04);
        self.filter.process(Mode::LowPass, self.lp - self.hp)
    }
}

/// Plaits' SyntheticBassDrumAttackNoise.
#[derive(Clone, Copy, Debug, Default)]
struct AttackNoise {
    lp: f32,
    hp: f32,
}

impl AttackNoise {
    fn render(&mut self, rng: &mut Random) -> f32 {
        let sample = rng.float();
        one_pole(&mut self.lp, sample, 0.05);
        one_pole(&mut self.hp, self.lp, 0.005);
        self.lp - self.hp
    }
}

/// Plaits' SyntheticBassDrum: the 909's, more or less.
#[derive(Clone, Copy, Debug, Default)]
struct SyntheticBassDrum {
    f0: f32,
    phase: f32,
    phase_noise: f32,
    fm: f32,
    fm_lp: f32,
    body_env: f32,
    body_env_lp: f32,
    transient_env: f32,
    transient_env_lp: f32,
    sustain_gain: f32,
    tone_lp: f32,
    click: Click,
    noise: AttackNoise,
    body_env_pulse_width: i32,
    fm_pulse_width: i32,
}

impl SyntheticBassDrum {
    fn init(&mut self) {
        *self = Self::default();
        self.click.init();
    }

    fn distorted_sine(phase: f32, phase_noise: f32, dirtiness: f32) -> f32 {
        let phase = phase + phase_noise * dirtiness;
        let (_, phase) = integral_fractional(phase);
        let triangle = (if phase < 0.5 { phase } else { 1.0 - phase }) * 4.0 - 1.0;
        let sine = 2.0 * triangle / (1.0 + triangle.abs());
        let clean_sine = interpolate_wrap(&LUT_SINE, phase + 0.75, 1024.0);
        sine + (1.0 - dirtiness) * (clean_sine - sine)
    }

    fn transistor_vca(s: f32, gain: f32) -> f32 {
        let s = (s - 0.6) * gain;
        3.0 * s / (2.0 + s.abs()) + gain * 0.3
    }

    #[allow(clippy::too_many_arguments)]
    fn render(
        &mut self,
        sustain: bool,
        trigger: bool,
        accent: f32,
        f0: f32,
        tone: f32,
        decay: f32,
        dirtiness: f32,
        fm_envelope_amount: f32,
        fm_envelope_decay: f32,
        out: &mut [f32],
        rng: &mut Random,
    ) {
        let size = out.len();
        let decay = decay * decay;
        let fm_envelope_decay = fm_envelope_decay * fm_envelope_decay;
        let mut f0_mod = Interpolator::new(self.f0, f0, size);
        let dirtiness = dirtiness * (1.0 - 8.0 * f0).max(0.0);
        let fm_decay = 1.0 - 1.0 / (0.008 * (1.0 + fm_envelope_decay * 4.0) * SAMPLE_RATE);
        let body_env_decay = 1.0 - 1.0 / (0.02 * SAMPLE_RATE) * semitones_to_ratio(-decay * 60.0);
        let transient_env_decay = 1.0 - 1.0 / (0.005 * SAMPLE_RATE);
        let tone_f = (4.0 * f0 * semitones_to_ratio(tone * 108.0)).min(1.0);
        let transient_level = tone;
        if trigger {
            self.fm = 1.0;
            self.body_env = 0.3 + 0.7 * accent;
            self.transient_env = self.body_env;
            self.body_env_pulse_width = (SAMPLE_RATE * 0.001) as i32;
            self.fm_pulse_width = (SAMPLE_RATE * 0.0013) as i32;
        }
        let mut sustain_gain = Interpolator::new(self.sustain_gain, accent * decay, size);
        for o in out.iter_mut() {
            one_pole(&mut self.phase_noise, rng.float() - 0.5, 0.002);
            let mut mix = 0.0;
            if sustain {
                self.phase += f0_mod.next();
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                }
                let body = Self::distorted_sine(self.phase, self.phase_noise, dirtiness);
                mix -= Self::transistor_vca(body, sustain_gain.next());
            } else {
                if self.fm_pulse_width != 0 {
                    self.fm_pulse_width -= 1;
                    self.phase = 0.25;
                } else {
                    self.fm *= fm_decay;
                    let fm = 1.0 + fm_envelope_amount * 3.5 * self.fm_lp;
                    self.phase += (f0_mod.next() * fm).min(0.5);
                    if self.phase >= 1.0 {
                        self.phase -= 1.0;
                    }
                }
                if self.body_env_pulse_width != 0 {
                    self.body_env_pulse_width -= 1;
                } else {
                    self.body_env *= body_env_decay;
                    self.transient_env *= transient_env_decay;
                }
                const ENVELOPE_LP_F: f32 = 0.1;
                one_pole(&mut self.body_env_lp, self.body_env, ENVELOPE_LP_F);
                one_pole(&mut self.transient_env_lp, self.transient_env, ENVELOPE_LP_F);
                one_pole(&mut self.fm_lp, self.fm, ENVELOPE_LP_F);
                let body = Self::distorted_sine(self.phase, self.phase_noise, dirtiness);
                let transient =
                    self.click.process(if self.body_env_pulse_width != 0 { 0.0 } else { 1.0 }) + self.noise.render(rng);
                mix -= Self::transistor_vca(body, self.body_env_lp);
                mix -= transient * self.transient_env_lp * transient_level;
            }
            one_pole(&mut self.tone_lp, mix, tone_f);
            *o = self.tone_lp;
        }
        self.f0 = f0_mod.value;
        self.sustain_gain = sustain_gain.value;
    }
}

pub struct BassDrumEngine {
    analog: AnalogBassDrum,
    synthetic: SyntheticBassDrum,
    overdrive: Overdrive,
    rng: Random,
}

impl BassDrumEngine {
    pub fn new(seed: u32) -> Self {
        let mut e = Self {
            analog: AnalogBassDrum::default(),
            synthetic: SyntheticBassDrum::default(),
            overdrive: Overdrive::default(),
            rng: Random(seed),
        };
        e.init();
        e
    }
}

impl Engine for BassDrumEngine {
    fn init(&mut self) {
        self.analog.init();
        self.synthetic.init();
        self.overdrive = Overdrive::default();
    }

    fn reset(&mut self) {}

    fn render(&mut self, p: &EngineParameters, out: &mut [f32], aux: &mut [f32], _: &mut bool) {
        let f0 = note_to_frequency(p.note);
        let attack_fm_amount = (p.harmonics * 4.0).min(1.0);
        let self_fm_amount = (p.harmonics * 4.0 - 1.0).min(1.0).max(0.0);
        let drive = (p.harmonics * 2.0 - 1.0).max(0.0) * (1.0 - 16.0 * f0).max(0.0);
        let sustain = p.trigger.unpatched();
        let trigger = p.trigger.rising();
        self.analog.render(sustain, trigger, p.accent, f0, p.timbre, p.morph, attack_fm_amount, self_fm_amount, out);
        self.overdrive.process(0.5 + 0.5 * drive, out);
        self.synthetic.render(
            sustain,
            trigger,
            p.accent,
            f0,
            p.timbre,
            p.morph,
            if sustain { p.harmonics } else { 0.4 - 0.25 * p.morph * p.morph },
            (p.harmonics * 2.0).min(1.0),
            (p.harmonics * 2.0 - 1.0).max(0.0),
            aux,
            &mut self.rng,
        );
    }
}

const NUM_MODES: usize = 5;
const MODE_FREQUENCIES: [f32; NUM_MODES] = [1.00, 2.00, 3.18, 4.16, 5.62];

/// Plaits' AnalogSnareDrum: the 808's.
#[derive(Clone, Copy, Debug, Default)]
struct AnalogSnareDrum {
    pulse_remaining_samples: i32,
    pulse: f32,
    pulse_height: f32,
    pulse_lp: f32,
    noise_envelope: f32,
    sustain_gain: f32,
    resonator: [Svf; NUM_MODES],
    noise_filter: Svf,
    oscillator: [SineOscillator; NUM_MODES],
}

impl AnalogSnareDrum {
    fn init(&mut self) {
        *self = Self::default();
        for r in &mut self.resonator {
            r.init();
        }
        self.noise_filter.init();
    }

    #[allow(clippy::too_many_arguments)]
    fn render(
        &mut self,
        sustain: bool,
        trigger: bool,
        accent: f32,
        f0: f32,
        mut tone: f32,
        decay: f32,
        mut snappy: f32,
        out: &mut [f32],
        rng: &mut Random,
    ) {
        let decay_xt = decay * (1.0 + decay * (decay - 1.0));
        const TRIGGER_PULSE_DURATION: i32 = 48;
        const PULSE_DECAY_TIME: f32 = (0.1e-3 * 48_000.0) as f32;
        let q = 2000.0 * semitones_to_ratio(decay_xt * 84.0);
        let noise_envelope_decay = 1.0 - 0.0017 * semitones_to_ratio(-decay * (50.0 + snappy * 10.0));
        let exciter_leak = snappy * (2.0 - snappy) * 0.1;
        snappy = constrain(snappy * 1.1 - 0.05, 0.0, 1.0);
        if trigger {
            self.pulse_remaining_samples = TRIGGER_PULSE_DURATION;
            self.pulse_height = 3.0 + 7.0 * accent;
            self.noise_envelope = 2.0;
        }
        let mut f = [0.0f32; NUM_MODES];
        let mut gain = [0.0f32; NUM_MODES];
        for i in 0..NUM_MODES {
            f[i] = (f0 * MODE_FREQUENCIES[i]).min(0.499);
            self.resonator[i].set_f_q(Approx::Fast, f[i], 1.0 + f[i] * if i == 0 { q } else { q * 0.25 });
        }
        if tone < 0.666667 {
            tone *= 1.5;
            gain[0] = 1.5 + (1.0 - tone) * (1.0 - tone) * 4.5;
            gain[1] = 2.0 * tone + 0.15;
        } else {
            tone = (tone - 0.666667) * 3.0;
            gain[0] = 1.5 - tone * 0.5;
            gain[1] = 2.15 - tone * 0.7;
            for g in gain.iter_mut().skip(2) {
                *g = tone;
                tone *= tone;
            }
        }
        let f_noise = constrain(f0 * 16.0, 0.0, 0.499);
        self.noise_filter.set_f_q(Approx::Fast, f_noise, 1.0 + f_noise * 1.5);
        let mut sustain_gain = Interpolator::new(self.sustain_gain, accent * decay, out.len());
        for o in out.iter_mut() {
            let pulse;
            if self.pulse_remaining_samples != 0 {
                self.pulse_remaining_samples -= 1;
                pulse = if self.pulse_remaining_samples != 0 { self.pulse_height } else { self.pulse_height - 1.0 };
                self.pulse = pulse;
            } else {
                self.pulse *= 1.0 - 1.0 / PULSE_DECAY_TIME;
                pulse = self.pulse;
            }
            let sustain_gain_value = sustain_gain.next();
            one_pole(&mut self.pulse_lp, pulse, 0.75);
            let mut shell = 0.0;
            for i in 0..NUM_MODES {
                let excitation = if i == 0 { (pulse - self.pulse_lp) + 0.006 * pulse } else { 0.026 * pulse };
                shell += gain[i]
                    * if sustain {
                        self.oscillator[i].next(f[i]) * sustain_gain_value * 0.25
                    } else {
                        self.resonator[i].process(Mode::BandPass, excitation) + excitation * exciter_leak
                    };
            }
            shell = soft_clip(shell);
            let mut noise = 2.0 * rng.float() - 1.0;
            if noise < 0.0 {
                noise = 0.0;
            }
            self.noise_envelope *= noise_envelope_decay;
            noise *= (if sustain { sustain_gain_value } else { self.noise_envelope }) * snappy * 2.0;
            noise = self.noise_filter.process(Mode::BandPass, noise);
            *o = noise + shell * (1.0 - snappy);
        }
        self.sustain_gain = sustain_gain.value;
    }
}

/// Plaits' SyntheticSnareDrum: the 909's.
#[derive(Clone, Copy, Debug, Default)]
struct SyntheticSnareDrum {
    phase: [f32; 2],
    drum_amplitude: f32,
    snare_amplitude: f32,
    fm: f32,
    sustain_gain: f32,
    hold_counter: i32,
    drum_lp: OnePole,
    snare_hp: OnePole,
    snare_lp: Svf,
}

impl SyntheticSnareDrum {
    fn init(&mut self) {
        *self = Self::default();
        self.drum_lp.init();
        self.snare_hp.init();
        self.snare_lp.init();
    }

    fn distorted_sine(phase: f32) -> f32 {
        let triangle = (if phase < 0.5 { phase } else { 1.0 - phase }) * 4.0 - 1.3;
        2.0 * triangle / (1.0 + triangle.abs())
    }

    #[allow(clippy::too_many_arguments)]
    fn render(
        &mut self,
        sustain: bool,
        trigger: bool,
        accent: f32,
        f0: f32,
        fm_amount: f32,
        decay: f32,
        snappy: f32,
        out: &mut [f32],
        rng: &mut Random,
    ) {
        let decay_xt = decay * (1.0 + decay * (decay - 1.0));
        let fm_amount = fm_amount * fm_amount;
        let drum_decay =
            1.0 - 1.0 / (0.015 * SAMPLE_RATE) * semitones_to_ratio(-decay_xt * 72.0 - fm_amount * 12.0 + snappy * 7.0);
        let snare_decay = 1.0 - 1.0 / (0.01 * SAMPLE_RATE) * semitones_to_ratio(-decay * 60.0 - snappy * 7.0);
        let fm_decay = 1.0 - 1.0 / (0.007 * SAMPLE_RATE);
        let snappy = constrain(snappy * 1.1 - 0.05, 0.0, 1.0);
        let drum_level = (1.0 - snappy).sqrt();
        let snare_level = snappy.sqrt();
        let snare_f_min = (10.0 * f0).min(0.5);
        let snare_f_max = (35.0 * f0).min(0.5);
        self.snare_hp.set_f(Approx::Fast, snare_f_min);
        self.snare_lp.set_f_q(Approx::Fast, snare_f_max, 0.5 + 2.0 * snappy);
        self.drum_lp.set_f(Approx::Fast, 3.0 * f0);
        if trigger {
            self.snare_amplitude = 0.3 + 0.7 * accent;
            self.drum_amplitude = self.snare_amplitude;
            self.fm = 1.0;
            self.phase = [0.0; 2];
            self.hold_counter = ((0.04 + decay * 0.03) * SAMPLE_RATE) as i32;
        }
        let size = out.len();
        let mut sustain_gain = Interpolator::new(self.sustain_gain, accent * decay, size);
        for (k, o) in out.iter_mut().enumerate() {
            // C's `size` inside `while (size--)`: the samples left after this one.
            let remaining = size - 1 - k;
            if sustain {
                self.snare_amplitude = sustain_gain.next();
                self.drum_amplitude = self.snare_amplitude;
                self.fm = 0.0;
            } else {
                self.drum_amplitude *= if self.drum_amplitude > 0.03 || remaining & 1 == 0 { drum_decay } else { 1.0 };
                if self.hold_counter != 0 {
                    self.hold_counter -= 1;
                } else {
                    self.snare_amplitude *= snare_decay;
                }
                self.fm *= fm_decay;
            }
            let mut reset_noise = 0.0;
            let mut reset_noise_amount = constrain((0.125 - f0) * 8.0, 0.0, 1.0);
            reset_noise_amount *= reset_noise_amount;
            reset_noise_amount *= fm_amount;
            reset_noise += if self.phase[0] > 0.5 { -1.0 } else { 1.0 };
            reset_noise += if self.phase[1] > 0.5 { -1.0 } else { 1.0 };
            reset_noise *= reset_noise_amount * 0.025;
            let f = f0 * (1.0 + fm_amount * (4.0 * self.fm));
            self.phase[0] += f;
            self.phase[1] += f * 1.47;
            if reset_noise_amount > 0.1 {
                if self.phase[0] >= 1.0 + reset_noise {
                    self.phase[0] = 1.0 - self.phase[0];
                }
                if self.phase[1] >= 1.0 + reset_noise {
                    self.phase[1] = 1.0 - self.phase[1];
                }
            } else {
                if self.phase[0] >= 1.0 {
                    self.phase[0] -= 1.0;
                }
                if self.phase[1] >= 1.0 {
                    self.phase[1] -= 1.0;
                }
            }
            let mut drum = -0.1;
            drum += Self::distorted_sine(self.phase[0]) * 0.60;
            drum += Self::distorted_sine(self.phase[1]) * 0.25;
            drum *= self.drum_amplitude * drum_level;
            drum = self.drum_lp.low_pass(drum);
            let noise = rng.float();
            let mut snare = self.snare_lp.process(Mode::LowPass, noise);
            snare = self.snare_hp.high_pass(snare);
            snare = (snare + 0.1) * (self.snare_amplitude + self.fm) * snare_level;
            *o = snare + drum;
        }
        self.sustain_gain = sustain_gain.value;
    }
}

pub struct SnareDrumEngine {
    analog: AnalogSnareDrum,
    synthetic: SyntheticSnareDrum,
    rng: Random,
}

impl SnareDrumEngine {
    pub fn new(seed: u32) -> Self {
        let mut e =
            Self { analog: AnalogSnareDrum::default(), synthetic: SyntheticSnareDrum::default(), rng: Random(seed) };
        e.init();
        e
    }
}

impl Engine for SnareDrumEngine {
    fn init(&mut self) {
        self.analog.init();
        self.synthetic.init();
    }

    fn reset(&mut self) {}

    fn render(&mut self, p: &EngineParameters, out: &mut [f32], aux: &mut [f32], _: &mut bool) {
        let f0 = note_to_frequency(p.note);
        let (sustain, trigger) = (p.trigger.unpatched(), p.trigger.rising());
        self.analog.render(sustain, trigger, p.accent, f0, p.timbre, p.morph, p.harmonics, out, &mut self.rng);
        self.synthetic.render(sustain, trigger, p.accent, f0, p.timbre, p.morph, p.harmonics, aux, &mut self.rng);
    }
}

/// The metallic noise of the hats: six square waves (the 808's), or three ring-modulated pairs.
#[derive(Clone, Copy, Debug)]
enum MetallicNoise {
    Square([u32; 6]),
    RingMod([Oscillator; 6]),
}

impl MetallicNoise {
    fn init(&mut self) {
        match self {
            Self::Square(phase) => *phase = [0; 6],
            Self::RingMod(oscillators) => {
                for o in oscillators.iter_mut() {
                    o.init();
                }
            }
        }
    }

    fn render(&mut self, f0: f32, temp_1: &mut [f32], temp_2: &mut [f32], out: &mut [f32]) {
        match self {
            Self::Square(state) => {
                const RATIOS: [f32; 6] = [1.0, 1.304, 1.466, 1.787, 1.932, 2.536];
                let mut increment = [0u32; 6];
                let mut phase = *state;
                for i in 0..6 {
                    let mut f = f0 * RATIOS[i];
                    if f >= 0.499 {
                        f = 0.499;
                    }
                    increment[i] = to_u32(f * 4_294_967_296.0);
                }
                for o in out.iter_mut() {
                    let mut noise = 0u32;
                    for i in 0..6 {
                        phase[i] = phase[i].wrapping_add(increment[i]);
                        noise += phase[i] >> 31;
                    }
                    *o = 0.33 * noise as f32 - 1.0;
                }
                *state = phase;
            }
            Self::RingMod(osc) => {
                let ratio = f0 / (0.01 + f0);
                let pairs = [
                    (200.0 / SAMPLE_RATE * ratio, 7530.0 / SAMPLE_RATE * ratio),
                    (510.0 / SAMPLE_RATE * ratio, 8075.0 / SAMPLE_RATE * ratio),
                    (730.0 / SAMPLE_RATE * ratio, 10500.0 / SAMPLE_RATE * ratio),
                ];
                out.fill(0.0);
                for (k, (f1, f2)) in pairs.into_iter().enumerate() {
                    osc[2 * k].render::<{ shape::SQUARE }>(f1, 0.5, temp_1);
                    osc[2 * k + 1].render::<{ shape::SAW }>(f2, 0.5, temp_2);
                    for i in 0..out.len() {
                        out[i] += temp_1[i] * temp_2[i];
                    }
                }
            }
        }
    }
}

/// Plaits' HiHat<MetallicNoiseSource, VCA, resonance>.
#[derive(Clone, Copy, Debug)]
struct HiHat {
    envelope: f32,
    noise_clock: f32,
    noise_sample: f32,
    sustain_gain: f32,
    metallic_noise: MetallicNoise,
    noise_coloration_svf: Svf,
    hpf: Svf,
    /// SwingVCA and resonance, the first hat; LinearVCA without, the second.
    swing: bool,
}

impl HiHat {
    fn new(swing: bool) -> Self {
        let metallic_noise =
            if swing { MetallicNoise::Square([0; 6]) } else { MetallicNoise::RingMod([Oscillator::default(); 6]) };
        Self {
            envelope: 0.0,
            noise_clock: 0.0,
            noise_sample: 0.0,
            sustain_gain: 0.0,
            metallic_noise,
            noise_coloration_svf: Svf::default(),
            hpf: Svf::default(),
            swing,
        }
    }

    fn init(&mut self) {
        self.envelope = 0.0;
        self.noise_clock = 0.0;
        self.noise_sample = 0.0;
        self.sustain_gain = 0.0;
        self.metallic_noise.init();
        self.noise_coloration_svf.init();
        self.hpf.init();
    }

    #[allow(clippy::too_many_arguments)]
    fn render(
        &mut self,
        sustain: bool,
        trigger: bool,
        accent: f32,
        f0: f32,
        tone: f32,
        decay: f32,
        noisiness: f32,
        temp_1: &mut [f32],
        temp_2: &mut [f32],
        out: &mut [f32],
        rng: &mut Random,
    ) {
        let envelope_decay = 1.0 - 0.003 * semitones_to_ratio(-decay * 84.0);
        let cut_decay = 1.0 - 0.0025 * semitones_to_ratio(-decay * 36.0);
        if trigger {
            self.envelope = (1.5 + 0.5 * (1.0 - decay)) * (0.3 + 0.7 * accent);
        }
        self.metallic_noise.render(2.0 * f0, temp_1, temp_2, out);
        let cutoff = constrain(150.0 / SAMPLE_RATE * semitones_to_ratio(tone * 72.0), 0.0, 16_000.0 / SAMPLE_RATE);
        self.noise_coloration_svf.set_f_q(Approx::Accurate, cutoff, if self.swing { 3.0 + 6.0 * tone } else { 1.0 });
        for x in out.iter_mut() {
            *x = self.noise_coloration_svf.process(Mode::BandPass, *x);
        }
        let noisiness = noisiness * noisiness;
        let noise_f = constrain(f0 * (16.0 + 16.0 * (1.0 - noisiness)), 0.0, 0.5);
        for x in out.iter_mut() {
            self.noise_clock += noise_f;
            if self.noise_clock >= 1.0 {
                self.noise_clock -= 1.0;
                self.noise_sample = rng.float() - 0.5;
            }
            *x += noisiness * (self.noise_sample - *x);
        }
        let mut sustain_gain = Interpolator::new(self.sustain_gain, accent * decay, out.len());
        for x in out.iter_mut() {
            self.envelope *= if self.envelope > 0.5 { envelope_decay } else { cut_decay };
            let gain = if sustain { sustain_gain.next() } else { self.envelope };
            *x = if self.swing {
                let mut s = *x;
                s *= if s > 0.0 { 10.0 } else { 0.1 };
                s = s / (1.0 + s.abs());
                (s + 1.0) * gain
            } else {
                *x * gain
            };
        }
        self.sustain_gain = sustain_gain.value;
        self.hpf.set_f_q(Approx::Accurate, cutoff, 0.5);
        for x in out.iter_mut() {
            *x = self.hpf.process(Mode::HighPass, *x);
        }
    }
}

pub struct HiHatEngine {
    hi_hat_1: HiHat,
    hi_hat_2: HiHat,
    temp: [[f32; MAX_BLOCK_SIZE]; 2],
    rng: Random,
}

impl HiHatEngine {
    pub fn new(seed: u32) -> Self {
        let mut e = Self {
            hi_hat_1: HiHat::new(true),
            hi_hat_2: HiHat::new(false),
            temp: [[0.0; MAX_BLOCK_SIZE]; 2],
            rng: Random(seed),
        };
        e.init();
        e
    }
}

impl Engine for HiHatEngine {
    fn init(&mut self) {
        self.hi_hat_1.init();
        self.hi_hat_2.init();
    }

    fn reset(&mut self) {}

    fn render(&mut self, p: &EngineParameters, out: &mut [f32], aux: &mut [f32], _: &mut bool) {
        let size = out.len();
        let f0 = note_to_frequency(p.note);
        let (sustain, trigger) = (p.trigger.unpatched(), p.trigger.rising());
        let [t1, t2] = &mut self.temp;
        let (t1, t2) = (&mut t1[..size], &mut t2[..size]);
        self.hi_hat_1.render(
            sustain,
            trigger,
            p.accent,
            f0,
            p.timbre,
            p.morph,
            p.harmonics,
            t1,
            t2,
            out,
            &mut self.rng,
        );
        self.hi_hat_2.render(
            sustain,
            trigger,
            p.accent,
            f0,
            p.timbre,
            p.morph,
            p.harmonics,
            t1,
            t2,
            aux,
            &mut self.rng,
        );
    }
}
