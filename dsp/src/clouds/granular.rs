//! Clouds' grains and its granular player (clouds/dsp/grain.h, granular_sample_player.h).

use super::buffer::{AudioBuffer, Quality};
use super::util::{Random, interpolate, semitones_to_ratio, tables};
use super::{MAX_BLOCK, Parameters};

pub(crate) const MAX_GRAINS: usize = 64;

#[derive(Clone, Copy, Debug)]
struct Grain {
    first_sample: i32,
    phase: i32,
    phase_increment: i32,
    pre_delay: i32,
    envelope_smoothness: f32,
    envelope_slope: f32,
    envelope_phase: f32,
    envelope_phase_increment: f32,
    gain_l: f32,
    gain_r: f32,
    active: bool,
    quality: Quality,
}

impl Default for Grain {
    fn default() -> Self {
        Self {
            first_sample: 0,
            phase: 0,
            phase_increment: 0,
            pre_delay: 0,
            envelope_smoothness: 0.0,
            envelope_slope: 0.0,
            envelope_phase: 2.0,
            envelope_phase_increment: 0.0,
            gain_l: 0.0,
            gain_r: 0.0,
            active: false,
            quality: Quality::Low,
        }
    }
}

impl Grain {
    #[allow(clippy::too_many_arguments)]
    fn start(
        &mut self,
        pre_delay: i32,
        buffer_size: i32,
        start: i32,
        width: i32,
        phase_increment: i32,
        window_shape: f32,
        gains: (f32, f32),
        quality: Quality,
    ) {
        self.pre_delay = pre_delay;
        self.first_sample = (start + buffer_size).rem_euclid(buffer_size);
        self.phase_increment = phase_increment;
        self.phase = 0;
        self.envelope_phase = 0.0;
        self.envelope_phase_increment = 2.0 / width as f32;
        if window_shape >= 0.5 {
            self.envelope_smoothness = (window_shape - 0.5) * 2.0;
            self.envelope_slope = 0.0;
        } else {
            self.envelope_smoothness = 0.0;
            self.envelope_slope = 0.5 / (window_shape + 0.01);
        }
        self.active = true;
        (self.gain_l, self.gain_r) = gains;
        self.quality = quality;
    }

    /// The envelope over `envelope`, -1 where the grain ends.
    fn render_envelope(&mut self, envelope: &mut [f32]) {
        let lut = self.envelope_smoothness != 0.0;
        let window = &tables().window;
        let mut phase = self.envelope_phase;
        for out in envelope.iter_mut() {
            let mut gain = phase;
            gain = if gain >= 1.0 { 2.0 - gain } else { gain };
            if lut {
                if self.quality == Quality::High {
                    let w = interpolate(window, gain, 4096.0);
                    gain += self.envelope_smoothness * (w - gain);
                }
            } else if self.quality >= Quality::Medium {
                gain *= self.envelope_slope;
                if gain >= 1.0 {
                    gain = 1.0;
                }
            }
            phase += self.envelope_phase_increment;
            if phase >= 2.0 {
                *out = -1.0;
                break;
            }
            *out = gain;
        }
        self.envelope_phase = phase;
    }

    fn overlap_add(
        &mut self,
        buffers: &[AudioBuffer],
        channels: usize,
        out: &mut [f32],
        envelope: &mut [f32],
        size: usize,
    ) {
        if !self.active {
            return;
        }
        let mut at = 0;
        let mut size = size;
        while self.pre_delay > 0 && size > 0 {
            at += 1;
            size -= 1;
            self.pre_delay -= 1;
        }
        self.render_envelope(&mut envelope[..size]);
        let mut phase = self.phase;
        for e in 0..size {
            let index = self.first_sample + (phase >> 16);
            let gain = envelope[e];
            if gain == -1.0 {
                self.active = false;
                break;
            }
            let fractional = (phase & 65535) as u16;
            let l = buffers[0].read(self.quality, index, fractional) * gain;
            let o = &mut out[2 * (at + e)..2 * (at + e) + 2];
            if channels == 1 {
                o[0] += l * self.gain_l;
                o[1] += l * self.gain_r;
            } else {
                let r = buffers[1].read(self.quality, index, fractional) * gain;
                o[0] += l * self.gain_l + r * (1.0 - self.gain_r);
                o[1] += r * self.gain_r + l * (1.0 - self.gain_l);
            }
            phase = phase.wrapping_add(self.phase_increment);
        }
        self.phase = phase;
    }
}

/// Clouds' granular player.
pub(crate) struct GranularPlayer {
    max_grains: usize,
    midfi_grains: usize,
    channels: usize,
    num_grains: f32,
    gain_normalization: f32,
    grain_size_hint: f32,
    grain_rate_phasor: f32,
    grains: [Grain; MAX_GRAINS],
    available: [usize; MAX_GRAINS],
    envelope: [f32; MAX_BLOCK],
}

impl GranularPlayer {
    pub fn new() -> Self {
        Self {
            max_grains: 0,
            midfi_grains: 0,
            channels: 2,
            num_grains: 0.0,
            gain_normalization: 1.0,
            grain_size_hint: 1024.0,
            grain_rate_phasor: 0.0,
            grains: [Grain::default(); MAX_GRAINS],
            available: [0; MAX_GRAINS],
            envelope: [0.0; MAX_BLOCK],
        }
    }

    pub fn init(&mut self, channels: usize, max_grains: usize) {
        self.max_grains = max_grains;
        self.midfi_grains = 3 * max_grains / 4;
        self.gain_normalization = 1.0;
        self.grains = [Grain::default(); MAX_GRAINS];
        self.num_grains = 0.0;
        self.channels = channels;
        self.grain_size_hint = 1024.0;
    }

    pub fn play(&mut self, buffers: &[AudioBuffer], p: &Parameters, random: &mut Random, out: &mut [f32], size: usize) {
        let overlap = p.granular.overlap;
        let overlap = overlap * overlap * overlap;
        let target_num_grains = self.max_grains as f32 * overlap;
        let mut probability = target_num_grains / self.grain_size_hint;
        let space_between_grains = self.grain_size_hint / target_num_grains;
        if p.granular.use_deterministic_seed {
            probability = -1.0;
        } else {
            self.grain_rate_phasor = -1000.0;
        }
        let mut num_available = 0;
        for i in 0..self.max_grains {
            if !self.grains[i].active {
                self.available[num_available] = i;
                num_available += 1;
            }
        }
        let mut seed_trigger = p.trigger;
        for t in 0..size {
            self.grain_rate_phasor += 1.0;
            let seed_probabilistic = random.float() < probability && target_num_grains > self.num_grains;
            let seed_deterministic = self.grain_rate_phasor >= space_between_grains;
            let seed = seed_probabilistic || seed_deterministic || seed_trigger;
            if num_available > 0 && seed {
                num_available -= 1;
                let index = self.available[num_available];
                let quality = if num_available < self.midfi_grains { Quality::Medium } else { Quality::High };
                let head = buffers[0].head() - size as i32 + t as i32;
                self.schedule(index, p, random, t as i32, buffers[0].size(), head, quality);
                self.grain_rate_phasor = 0.0;
                seed_trigger = false;
            }
        }
        out[..size * 2].fill(0.0);
        for i in 0..self.max_grains {
            self.grains[i].overlap_add(buffers, self.channels, out, &mut self.envelope, size);
        }
        let active = (self.max_grains - num_available) as f32;
        let error = active - self.num_grains;
        self.num_grains += if error > 0.0 { 0.9 } else { 0.2 } * error;
        let mut gain_normalization =
            if self.num_grains > 2.0 { super::util::fast_rsqrt(self.num_grains - 1.0) } else { 1.0 };
        let window_gain = (1.0 + 2.0 * p.granular.window_shape).clamp(1.0, 2.0);
        gain_normalization *= 1.0 + (window_gain - 1.0) * p.granular.overlap;
        for t in 0..size {
            self.gain_normalization += 0.01 * (gain_normalization - self.gain_normalization);
            out[2 * t] *= self.gain_normalization;
            out[2 * t + 1] *= self.gain_normalization;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn schedule(
        &mut self,
        index: usize,
        p: &Parameters,
        random: &mut Random,
        pre_delay: i32,
        buffer_size: i32,
        buffer_head: i32,
        quality: Quality,
    ) {
        let t = tables();
        let mut grain_size = interpolate(&t.grain_size, p.size, 256.0);
        let pitch_ratio = semitones_to_ratio(p.pitch);
        let inv_pitch_ratio = semitones_to_ratio(-p.pitch);
        let pan = 0.5 + p.stereo_spread * (random.float() - 0.5);
        let gains = if self.channels == 1 {
            (interpolate(&t.sin, pan, 256.0), interpolate(&t.sin[256..], pan, 256.0))
        } else if pan < 0.5 {
            (1.0, 2.0 * pan)
        } else {
            (2.0 * (1.0 - pan), 1.0)
        };
        if pitch_ratio > 1.0 {
            grain_size = grain_size.min(buffer_size as f32 * 0.25 * inv_pitch_ratio);
        }
        let eaten_by_play_head = grain_size * pitch_ratio;
        let eaten_by_recording_head = grain_size;
        let available = buffer_size as f32 - eaten_by_play_head - eaten_by_recording_head;
        let size = (grain_size as i32) & !1;
        let start = buffer_head - (p.position * available + eaten_by_play_head) as i32;
        self.grains[index].start(
            pre_delay,
            buffer_size,
            start,
            size,
            (pitch_ratio * 65536.0) as u32 as i32,
            p.granular.window_shape,
            gains,
            quality,
        );
        self.grain_size_hint += 0.1 * (grain_size - self.grain_size_hint);
    }
}
