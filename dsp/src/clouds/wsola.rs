//! Clouds' time stretcher and pitch shifter by WSOLA (clouds/dsp/wsola_sample_player.h,
//! window.h, correlator.h): two windows overlapping by half, each placed where the signs of the
//! sound best match what the other leaves off, found 32 samples a word by XOR and a count of bits.

use super::Parameters;
use super::buffer::AudioBuffer;
use super::util::semitones_to_ratio;

pub(crate) const MAX_WSOLA: i32 = 4096;
/// Words of each block of the correlator's data.
pub(crate) const CORRELATOR_BLOCK: usize = (MAX_WSOLA as usize / 32) + 2;

/// The correlator: the source's signs, and the target's, twice as long, to slide it along.
pub(crate) struct Correlator {
    source: [u32; CORRELATOR_BLOCK],
    destination: [u32; 2 * CORRELATOR_BLOCK],
    offset: i32,
    increment: i32,
    size: i32,
    candidate: i32,
    best_score: u32,
    best_match: i32,
    done: bool,
}

impl Correlator {
    pub fn new() -> Self {
        Self {
            source: [0; CORRELATOR_BLOCK],
            destination: [0; 2 * CORRELATOR_BLOCK],
            offset: 0,
            increment: 0,
            size: 0,
            candidate: 0,
            best_score: 0,
            best_match: 0,
            done: true,
        }
    }

    pub fn init(&mut self) {
        self.offset = 0;
        self.best_match = 0;
        self.done = true;
    }

    fn start_search(&mut self, size: i32, offset: i32, increment: i32) {
        self.offset = offset;
        self.increment = increment;
        self.best_score = 0;
        self.best_match = 0;
        self.candidate = 0;
        self.size = size;
        self.done = false;
    }

    fn best_match(&self) -> i32 {
        self.offset + ((self.best_match * (self.increment >> 4)) >> 12)
    }

    pub fn evaluate_some_candidates(&mut self) {
        let candidates = (self.size >> 2) + 16;
        for _ in 0..candidates {
            self.evaluate_next_candidate();
        }
    }

    fn evaluate_next_candidate(&mut self) {
        if self.done {
            return;
        }
        let words = (self.size >> 5) as usize;
        let offset_words = (self.candidate >> 5) as usize;
        let offset_bits = (self.candidate & 0x1f) as u32;
        let mut xcorr = 0u32;
        for i in 0..words {
            let d0 = self.destination[(offset_words + i).min(2 * CORRELATOR_BLOCK - 1)];
            let d1 = self.destination[(offset_words + i + 1).min(2 * CORRELATOR_BLOCK - 1)];
            // A shift by 32 is no shift on the x86 Surge runs on, which this keeps.
            let destination_bits = d0.wrapping_shl(offset_bits) | d1.wrapping_shr(32 - offset_bits);
            xcorr += (!(self.source[i] ^ destination_bits)).count_ones();
        }
        if xcorr > self.best_score {
            self.best_match = self.candidate;
            self.best_score = xcorr;
        }
        self.candidate += 1;
        self.done = self.candidate >= self.size;
    }
}

/// A window of the sound read at a pitch, a triangle over its width.
#[derive(Clone, Copy, Debug)]
struct Window {
    first_sample: i32,
    phase: i32,
    phase_increment: i32,
    envelope_phase_increment: f32,
    done: bool,
    half: bool,
    regenerated: bool,
}

impl Window {
    fn new() -> Self {
        Self {
            first_sample: 0,
            phase: 0,
            phase_increment: 0,
            envelope_phase_increment: 0.0,
            done: true,
            half: false,
            regenerated: false,
        }
    }

    fn start(&mut self, buffer_size: i32, start: i32, width: i32, phase_increment: i32) {
        self.first_sample = (start + buffer_size).rem_euclid(buffer_size);
        self.phase_increment = phase_increment;
        self.phase = 0;
        self.done = false;
        self.regenerated = false;
        self.envelope_phase_increment = 2.0 / width as f32;
    }

    fn overlap_add(&mut self, buffers: &[AudioBuffer], out: &mut [f32], channels: usize) {
        if self.done {
            return;
        }
        let integral = self.phase >> 16;
        let fractional = (self.phase & 0xffff) as u16;
        let index = self.first_sample + integral;
        let envelope_phase = integral as f32 * self.envelope_phase_increment;
        self.done = envelope_phase >= 2.0;
        self.half = envelope_phase >= 1.0;
        let gain = if envelope_phase >= 1.0 { 2.0 - envelope_phase } else { envelope_phase };
        let l = buffers[0].read_hermite(index, fractional) * gain;
        if channels == 1 {
            out[0] += l;
            out[1] += l;
        } else {
            out[0] += l;
            out[1] += buffers[1].read_hermite(index, fractional) * gain;
        }
        self.phase = self.phase.wrapping_add(self.phase_increment);
    }

    fn needs_regeneration(&self) -> bool {
        self.half && !self.regenerated
    }
}

/// Clouds' WSOLA player.
pub(crate) struct WsolaPlayer {
    windows: [Window; 2],
    window_size: i32,
    channels: usize,
    pitch: f32,
    smoothed_pitch: f32,
    position: f32,
    size_factor: f32,
    next_pitch_ratio: f32,
    correlator_loaded: bool,
    search_source: i32,
    search_target: i32,
    env_phase: f32,
    env_phase_increment: f32,
    elapsed: i32,
}

impl WsolaPlayer {
    pub fn new() -> Self {
        Self {
            windows: [Window::new(); 2],
            window_size: MAX_WSOLA / 2,
            channels: 2,
            pitch: 0.0,
            smoothed_pitch: 0.0,
            position: 0.0,
            size_factor: 0.0,
            next_pitch_ratio: 1.0,
            correlator_loaded: true,
            search_source: 0,
            search_target: 0,
            env_phase: 0.0,
            env_phase_increment: 0.5,
            elapsed: 0,
        }
    }

    pub fn init(&mut self, channels: usize) {
        *self = Self { channels, ..Self::new() };
    }

    pub fn play(
        &mut self,
        buffers: &[AudioBuffer],
        correlator: &mut Correlator,
        p: &Parameters,
        out: &mut [f32],
        size: usize,
    ) {
        self.elapsed += 1;
        if p.trigger {
            self.env_phase = 0.0;
            self.env_phase_increment = (1.0 / self.elapsed as f32).clamp(0.0001, 0.1);
            self.elapsed = 0;
        }
        self.env_phase += self.env_phase_increment;
        if self.env_phase >= 1.0 {
            self.env_phase = 1.0;
        }
        self.position = p.position;
        self.position += (1.0 - self.env_phase) * (1.0 - self.position);
        self.pitch = p.pitch;
        self.size_factor = p.size;
        if self.windows[0].done && self.windows[1].done {
            self.windows[1].regenerated = true;
            self.schedule(buffers, correlator, 0);
        }
        for t in 0..size {
            let o = &mut out[2 * t..2 * t + 2];
            o.fill(0.0);
            for i in 0..2 {
                self.windows[i].overlap_add(buffers, o, self.channels);
            }
            for i in 0..2 {
                if self.windows[i].needs_regeneration() {
                    self.windows[i].regenerated = true;
                    self.schedule(buffers, correlator, 1 - i);
                    self.windows[1 - i].overlap_add(buffers, o, self.channels);
                }
            }
        }
    }

    /// The signs of the sound from `source` over `size` samples at `phase_increment`, into
    /// `destination`, 32 to a word; how many samples were whole words.
    fn read_sign_bits(
        &self,
        buffers: &[AudioBuffer],
        phase_increment: i32,
        source: i32,
        size: i32,
        destination: &mut [u32],
    ) -> i32 {
        let mut phase: i32 = 0;
        let mut bits: u32 = 0;
        let mut bit_counter: u32 = 0;
        let mut num_samples = 0;
        let source = if source < 0 { source + buffers[0].size() } else { source };
        let store = |counter: u32, bits: u32, destination: &mut [u32]| {
            let word = (counter >> 5) as usize;
            if word < destination.len() {
                destination[word] = bits;
            }
        };
        while (phase >> 16) < size {
            let integral = source + (phase >> 16);
            let fractional = (phase & 0xffff) as u16;
            let mut s = buffers[0].read_linear(integral, fractional);
            if self.channels == 2 {
                s += buffers[1].read_linear(integral, fractional);
            }
            bits |= u32::from(s > 0.0);
            if bit_counter & 0x1f == 0x1f {
                store(bit_counter, bits, destination);
                num_samples += 32;
            }
            bit_counter += 1;
            bits <<= 1;
            phase = phase.wrapping_add(phase_increment);
        }
        while bit_counter & 0x1f != 0 {
            if bit_counter & 0x1f == 0x1f {
                store(bit_counter, bits, destination);
                num_samples += 32;
            }
            bit_counter += 1;
            bits <<= 1;
        }
        num_samples
    }

    pub fn load_correlator(&mut self, buffers: &[AudioBuffer], correlator: &mut Correlator) {
        if self.correlator_loaded {
            return;
        }
        let stride = (self.window_size as f32 / 2048.0).clamp(1.0, 2.0) * 65536.0;
        let increment = (stride * if self.next_pitch_ratio < 1.25 { 1.25 } else { self.next_pitch_ratio }) as i32;
        let num_samples =
            self.read_sign_bits(buffers, increment, self.search_source, self.window_size, &mut correlator.source);
        self.read_sign_bits(
            buffers,
            increment,
            self.search_target - self.window_size,
            self.window_size * 2,
            &mut correlator.destination,
        );
        correlator.start_search(
            num_samples,
            self.search_target - self.window_size + (self.window_size >> 1),
            increment,
        );
        self.correlator_loaded = true;
    }

    fn schedule(&mut self, buffers: &[AudioBuffer], correlator: &Correlator, window: usize) {
        let next_window_position = correlator.best_match();
        self.correlator_loaded = false;
        self.windows[window].start(
            buffers[0].size(),
            next_window_position - (self.window_size >> 1),
            self.window_size,
            (self.next_pitch_ratio * 65536.0) as u32 as i32,
        );
        let mut pitch_error = self.pitch - self.smoothed_pitch;
        let sign = if pitch_error < 0.0 { -1.0 } else { 1.0 };
        pitch_error *= sign;
        if pitch_error >= 12.0 {
            pitch_error = 12.0;
        }
        self.smoothed_pitch += pitch_error * sign;
        let pitch_ratio = semitones_to_ratio(self.smoothed_pitch);
        let inv_pitch_ratio = semitones_to_ratio(-self.smoothed_pitch);
        self.next_pitch_ratio = pitch_ratio;
        let size_factor = semitones_to_ratio((self.size_factor - 1.0) * 60.0);
        let new_window_size = (size_factor * MAX_WSOLA as f32) as i32;
        if (new_window_size - self.window_size).abs() > 64 {
            let error = (new_window_size - self.window_size) >> 5;
            let new_window_size = self.window_size + error;
            self.window_size = new_window_size - (new_window_size % 4);
        }
        let mut limit = buffers[0].size();
        limit -= (2.0 * self.window_size as f32 * inv_pitch_ratio) as i32;
        limit -= 2 * self.window_size;
        if limit < 0 {
            limit = 0;
        }
        let mut target_position = buffers[0].head();
        target_position -= (limit as f32 * self.position) as i32;
        target_position -= self.window_size;
        self.search_source = next_window_position;
        self.search_target = target_position;
    }
}
