//! Clouds' looping delay (clouds/dsp/looping_sample_player.h): a delay that glides to its
//! position, or, frozen, a loop of the recording crossfaded at its ends; a trigger taps a tempo.

use super::Parameters;
use super::buffer::AudioBuffer;
use super::util::semitones_to_ratio;

const CROSSFADE_DURATION: f32 = 64.0;

pub(crate) struct LoopingPlayer {
    phase: f32,
    current_delay: f32,
    loop_point: f32,
    loop_duration: f32,
    tail_start: f32,
    tail_duration: f32,
    loop_reset: f32,
    synchronized: bool,
    channels: usize,
    tap_delay: i32,
    tap_delay_counter: i32,
}

/// Reads at a position in 4096ths of a sample, as Clouds keeps them.
#[inline(always)]
fn hermite(buffer: &AudioBuffer, position: i32) -> f32 {
    buffer.read_hermite(position >> 12, (position << 4) as u16)
}

impl LoopingPlayer {
    pub fn new() -> Self {
        Self {
            phase: 0.0,
            current_delay: 0.0,
            loop_point: 0.0,
            loop_duration: 0.0,
            tail_start: 0.0,
            tail_duration: 1.0,
            loop_reset: 0.0,
            synchronized: false,
            channels: 2,
            tap_delay: 0,
            tap_delay_counter: 0,
        }
    }

    pub fn init(&mut self, channels: usize) {
        let loop_reset = self.loop_reset;
        let tail_start = self.tail_start;
        *self = Self { channels, loop_reset, tail_start, ..Self::new() };
    }

    pub fn synchronized(&self) -> bool {
        self.synchronized
    }

    pub fn play(&mut self, buffers: &[AudioBuffer], p: &Parameters, out: &mut [f32], size: usize) {
        let buffer_size = buffers[0].size();
        let head = buffers[0].head();
        let max_delay = buffer_size - CROSSFADE_DURATION as i32;
        self.tap_delay_counter += size as i32;
        if self.tap_delay_counter > max_delay {
            self.tap_delay = 0;
            self.tap_delay_counter = 0;
            self.synchronized = false;
        }
        if p.trigger {
            self.tap_delay = self.tap_delay_counter;
            self.tap_delay_counter = 0;
            self.synchronized = self.tap_delay > 128;
            self.loop_reset = self.phase;
            self.phase = 0.0;
        }
        let max_delay = max_delay as f32;
        if !p.freeze {
            for (i, o) in out[..2 * size].chunks_exact_mut(2).enumerate() {
                let remaining = (size - 1 - i) as i32;
                let target_delay = if self.synchronized { self.tap_delay as f32 } else { p.position * max_delay };
                let error = target_delay - self.current_delay;
                let delay = self.current_delay + 0.00005 * error;
                self.current_delay = delay;
                let mut position = (head - 4 - remaining + buffer_size) << 12;
                position -= (delay * 4096.0) as i32;
                let l = hermite(&buffers[0], position);
                o[0] = l;
                o[1] = if self.channels == 1 { l } else { hermite(&buffers[1], position) };
            }
            self.phase = 0.0;
        } else {
            let mut loop_point = p.position * max_delay * 15.0 / 16.0;
            loop_point += CROSSFADE_DURATION;
            let d = p.size;
            let mut loop_duration = (0.01 + 0.99 * d * d * d) * max_delay;
            if self.synchronized {
                loop_duration = self.tap_delay as f32;
            }
            if loop_point + loop_duration >= max_delay {
                loop_point = max_delay - loop_duration;
            }
            let phase_increment = if self.synchronized { 1.0 } else { semitones_to_ratio(p.pitch) };
            for o in out[..2 * size].chunks_exact_mut(2) {
                if self.phase >= self.loop_duration || self.phase == 0.0 {
                    if self.phase >= self.loop_duration {
                        self.loop_reset = self.loop_duration;
                    }
                    if self.loop_reset >= self.loop_duration {
                        self.loop_reset = self.loop_duration;
                    }
                    self.tail_start = self.loop_duration - self.loop_reset + self.loop_point;
                    self.phase = 0.0;
                    self.tail_duration = CROSSFADE_DURATION.min(CROSSFADE_DURATION * phase_increment);
                    self.loop_point = loop_point;
                    self.loop_duration = loop_duration;
                }
                self.phase += phase_increment;
                let mut gain = 1.0;
                if self.tail_duration != 0.0 {
                    gain = (self.phase / self.tail_duration).clamp(0.0, 1.0);
                }
                let delay_int = (head - 4 + buffer_size) << 12;
                let position = delay_int - ((self.loop_duration - self.phase + self.loop_point) * 4096.0) as i32;
                let l = hermite(&buffers[0], position);
                let r = if self.channels == 1 { l } else { hermite(&buffers[1], position) };
                o[0] = l * gain;
                o[1] = r * gain;
                if gain != 1.0 {
                    let gain = 1.0 - gain;
                    let position = delay_int - ((-self.phase + self.tail_start) * 4096.0) as i32;
                    let l = hermite(&buffers[0], position);
                    let r = if self.channels == 1 { l } else { hermite(&buffers[1], position) };
                    o[0] += l * gain;
                    o[1] += r * gain;
                }
            }
        }
    }
}
