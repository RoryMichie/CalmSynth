//! Clouds' recording buffer (clouds/dsp/audio_buffer.h), 16-bit or 8-bit mu-law, with its
//! crossfade back into recording after a freeze and its three ways of reading between samples.

use super::util::{clip16, tables};

pub(crate) const CROSSFADE: i32 = 256;
const TAIL: i32 = 8;

/// mu-law's encoding of a 16-bit sample, Clouds' Lin2MuLaw.
fn lin_to_mu_law(pcm: i16) -> u8 {
    let mut pcm = i32::from(pcm) >> 2;
    let mask: i32 = if pcm < 0 {
        pcm = -pcm;
        0x7f
    } else {
        0xff
    };
    pcm = pcm.min(8159) + (0x84 >> 2);
    let seg = match pcm {
        ..=0x3f => 0,
        ..=0x7f => 1,
        ..=0xff => 2,
        ..=0x1ff => 3,
        ..=0x3ff => 4,
        ..=0x7ff => 5,
        ..=0xfff => 6,
        ..=0x1fff => 7,
        _ => 8,
    };
    if seg >= 8 {
        (0x7f ^ mask) as u8
    } else {
        let uval = (seg << 4) | ((pcm >> (seg + 1)) & 0x0f);
        (uval ^ mask) as u8
    }
}

/// How a grain reads between samples, Clouds' InterpolationMethod, as its quality.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Quality {
    /// The sample before.
    Low,
    /// A line.
    Medium,
    /// de Soras's Hermite.
    High,
}

/// One channel of the recording.
pub(crate) struct AudioBuffer {
    s16: Box<[i16]>,
    s8: Box<[u8]>,
    mu_law: bool,
    size: i32,
    write_head: i32,
    tail: [i16; CROSSFADE as usize],
    crossfade_counter: i32,
}

impl AudioBuffer {
    /// One that can hold `samples16` 16-bit samples or `samples8` 8-bit ones.
    pub fn new(samples16: usize, samples8: usize) -> Self {
        Self {
            s16: vec![0; samples16].into_boxed_slice(),
            s8: vec![127; samples8].into_boxed_slice(),
            mu_law: false,
            size: 1,
            write_head: 0,
            tail: [0; CROSSFADE as usize],
            crossfade_counter: 0,
        }
    }

    /// Bytes it allocates.
    pub const fn memory(samples16: usize, samples8: usize) -> usize {
        samples16 * 2 + samples8
    }

    /// Readied over `bytes` of memory, in mu-law or 16 bits.
    pub fn init(&mut self, bytes: usize, mu_law: bool) {
        self.mu_law = mu_law;
        let samples = if mu_law { bytes } else { bytes >> 1 };
        self.size = samples as i32 - TAIL;
        self.write_head = 0;
        self.crossfade_counter = 0;
        if mu_law {
            self.s8[..samples].fill(127);
        } else {
            self.s16[..samples].fill(0);
        }
    }

    pub fn size(&self) -> i32 {
        self.size
    }

    pub fn head(&self) -> i32 {
        self.write_head
    }

    #[inline(always)]
    fn write(&mut self, x: f32) {
        let head = self.write_head as usize;
        let sample = clip16((x * 32768.0) as i32) as i16;
        if self.mu_law {
            self.s8[head] = lin_to_mu_law(sample);
            if self.write_head < TAIL {
                self.s8[head + self.size as usize] = self.s8[head];
            }
        } else {
            self.s16[head] = sample;
            if self.write_head < TAIL {
                self.s16[head + self.size as usize] = self.s16[head];
            }
        }
        self.write_head += 1;
        if self.write_head >= self.size {
            self.write_head = 0;
        }
    }

    /// Records the samples of `input` at `stride`, `count` of them, or, not recording, keeps them
    /// to crossfade from when it records again.
    pub fn write_fade(&mut self, input: &[f32], stride: usize, count: usize, record: bool) {
        if !record {
            if self.crossfade_counter < CROSSFADE {
                let mut at = 0;
                for _ in 0..count {
                    if self.crossfade_counter < CROSSFADE {
                        self.tail[self.crossfade_counter as usize] = clip16((input[at] * 32767.0) as i32) as i16;
                        self.crossfade_counter += 1;
                        at += stride;
                    }
                }
            }
        } else if self.crossfade_counter == 0
            && !self.mu_law
            && self.write_head >= TAIL
            && self.write_head < self.size - count as i32
        {
            for i in 0..count {
                self.s16[self.write_head as usize] = clip16((input[i * stride] * 32767.0) as i32) as i16;
                self.write_head += 1;
            }
        } else {
            for i in 0..count {
                let mut sample = input[i * stride];
                if self.crossfade_counter > 0 {
                    self.crossfade_counter -= 1;
                    // Clouds reads one past its tail as the counter reaches nothing, where the
                    // gain is nothing too; held to the tail.
                    let tail = f32::from(self.tail[((CROSSFADE - self.crossfade_counter) as usize).min(255)]);
                    let gain = self.crossfade_counter as f32 * (1.0 / CROSSFADE as f32);
                    sample += (tail / 32768.0 - sample) * gain;
                }
                self.write(sample);
            }
        }
    }

    #[inline(always)]
    fn at(&self, index: i32) -> (f32, f32) {
        let i = index as usize;
        if self.mu_law {
            (f32::from(tables().ulaw[usize::from(self.s8[i])]), 1.0 / 32768.0)
        } else {
            (f32::from(self.s16[i]), 1.0 / 32768.0)
        }
    }

    /// Clouds takes the size away once where the index is past it; brought round fully, which
    /// is the same for every index Clouds makes and keeps a stray one inside the buffer.
    #[inline(always)]
    fn wrapped(&self, integral: i32) -> i32 {
        integral.rem_euclid(self.size)
    }

    #[inline(always)]
    pub fn read(&self, quality: Quality, integral: i32, fractional: u16) -> f32 {
        match quality {
            Quality::Low => self.read_zoh(integral),
            Quality::Medium => self.read_linear(integral, fractional),
            Quality::High => self.read_hermite(integral, fractional),
        }
    }

    #[inline(always)]
    pub fn read_zoh(&self, integral: i32) -> f32 {
        let (x0, scale) = self.at(self.wrapped(integral));
        x0 * scale
    }

    #[inline(always)]
    pub fn read_linear(&self, integral: i32, fractional: u16) -> f32 {
        let integral = self.wrapped(integral);
        let t = f32::from(fractional) / 65536.0;
        let (x0, scale) = self.at(integral);
        let (x1, _) = self.at(integral + 1);
        (x0 + (x1 - x0) * t) * scale
    }

    #[inline(always)]
    pub fn read_hermite(&self, integral: i32, fractional: u16) -> f32 {
        let integral = self.wrapped(integral);
        let t = f32::from(fractional) / 65536.0;
        let (xm1, scale) = self.at(integral);
        let (x0, _) = self.at(integral + 1);
        let (x1, _) = self.at(integral + 2);
        let (x2, _) = self.at(integral + 3);
        let c = (x1 - xm1) * 0.5;
        let v = x0 - x1;
        let w = c + v;
        let a = w + v + (x2 - x0) * 0.5;
        let b_neg = w + a;
        ((((a * t) - b_neg) * t + c) * t + x0) * scale
    }
}
