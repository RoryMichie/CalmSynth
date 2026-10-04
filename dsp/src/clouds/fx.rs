//! Clouds' effects engine and its three effects (clouds/dsp/fx): a reverb in Griesinger's
//! topology as Dattorro describes it, kept in 12 bits; a diffuser of four allpasses a side; and
//! a pitch shifter of two crossfaded delay taps, kept in 16 bits.

use super::FloatFrame;
use super::util::{CosineOscillator, clip16};

/// How an engine keeps its samples: as 12 or 16 bits, which Clouds' memory called for and its
/// sound has, or as they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Bits12,
    Bits16,
    Float,
}

/// A delay line in an engine's memory: where it begins and how long it is.
#[derive(Clone, Copy, Debug)]
struct Line {
    base: i32,
    length: i32,
}

/// The lines of `lengths` laid end to end with a sample between each, as Clouds' Reserve does.
fn lines<const N: usize>(lengths: [i32; N]) -> [Line; N] {
    let mut base = 0;
    lengths.map(|length| {
        let line = Line { base, length };
        base += length + 1;
        line
    })
}

/// Clouds' FxEngine: a ring of memory read and written at offsets from a pointer that moves back
/// a sample each time, and two slow LFOs, worked out once every 32 samples.
pub(crate) struct Engine {
    buffer: Box<[f32]>,
    mask: i32,
    format: Format,
    write_ptr: i32,
    lfo: [CosineOscillator; 2],
}

/// A sample's work in an engine: what is being summed, and the last read, for allpasses.
struct Context {
    accumulator: f32,
    previous_read: f32,
    lfo: [f32; 2],
    write_ptr: i32,
}

impl Engine {
    pub fn new(size: usize, format: Format) -> Self {
        Self {
            buffer: vec![0.0; size].into_boxed_slice(),
            mask: size as i32 - 1,
            format,
            write_ptr: 0,
            lfo: [CosineOscillator::default(); 2],
        }
    }

    pub const fn memory(size: usize) -> usize {
        size * size_of::<f32>()
    }

    pub fn clear(&mut self) {
        self.buffer.fill(0.0);
        self.write_ptr = 0;
    }

    pub fn set_lfo_frequency(&mut self, index: usize, frequency: f32) {
        self.lfo[index].init(frequency * 32.0);
    }

    /// A value as the memory keeps it.
    #[inline(always)]
    fn kept(&self, x: f32) -> f32 {
        match self.format {
            Format::Bits12 => clip16((x * 4096.0) as i32) as i16 as f32 / 4096.0,
            Format::Bits16 => clip16((x * 32768.0) as i32) as i16 as f32 / 32768.0,
            Format::Float => x,
        }
    }

    #[inline(always)]
    fn start(&mut self) -> Context {
        self.write_ptr -= 1;
        if self.write_ptr < 0 {
            self.write_ptr += self.mask + 1;
        }
        let lfo = if self.write_ptr & 31 == 0 {
            [self.lfo[0].next(), self.lfo[1].next()]
        } else {
            [self.lfo[0].value(), self.lfo[1].value()]
        };
        Context { accumulator: 0.0, previous_read: 0.0, lfo, write_ptr: self.write_ptr }
    }

    #[inline(always)]
    fn index(&self, c: &Context, line: Line, offset: i32) -> usize {
        let offset = if offset == -1 { line.length - 1 } else { offset };
        ((c.write_ptr + line.base + offset) & self.mask) as usize
    }

    #[inline(always)]
    fn write(&mut self, c: &mut Context, line: Line, offset: i32, scale: f32) {
        let i = self.index(c, line, offset);
        self.buffer[i] = self.kept(c.accumulator);
        c.accumulator *= scale;
    }

    #[inline(always)]
    fn write_all_pass(&mut self, c: &mut Context, line: Line, offset: i32, scale: f32) {
        self.write(c, line, offset, scale);
        c.accumulator += c.previous_read;
    }

    #[inline(always)]
    fn read(&self, c: &mut Context, line: Line, offset: i32, scale: f32) {
        let r = self.buffer[self.index(c, line, offset)];
        c.previous_read = r;
        c.accumulator += r * scale;
    }

    #[inline(always)]
    fn interpolate(&self, c: &mut Context, line: Line, offset: f32, scale: f32) {
        let integral = offset as i32;
        let fractional = offset - integral as f32;
        let at = |k: i32| self.buffer[((c.write_ptr + integral + line.base + k) & self.mask) as usize];
        let (a, b) = (at(0), at(1));
        let x = a + (b - a) * fractional;
        c.previous_read = x;
        c.accumulator += x * scale;
    }

    #[inline(always)]
    fn interpolate_lfo(&self, c: &mut Context, line: Line, offset: f32, lfo: usize, amplitude: f32, scale: f32) {
        let offset = offset + amplitude * c.lfo[lfo];
        self.interpolate(c, line, offset, scale);
    }
}

#[inline(always)]
fn lp(c: &mut Context, state: &mut f32, coefficient: f32) {
    *state += coefficient * (c.accumulator - *state);
    c.accumulator = *state;
}

/// Clouds' reverb.
pub(crate) struct Reverb {
    engine: Engine,
    pub amount: f32,
    pub input_gain: f32,
    pub time: f32,
    pub diffusion: f32,
    pub lp: f32,
    lp_decay: [f32; 2],
}

const REVERB_LINES: [i32; 10] = [113, 162, 241, 399, 1653, 2038, 3411, 1913, 1663, 4782];

impl Reverb {
    pub const SIZE: usize = 16384;

    pub fn new() -> Self {
        Self {
            engine: Engine::new(Self::SIZE, Format::Bits12),
            amount: 0.0,
            input_gain: 0.0,
            time: 0.0,
            diffusion: 0.625,
            lp: 0.7,
            lp_decay: [0.0; 2],
        }
    }

    pub fn init(&mut self) {
        self.engine.clear();
        self.engine.set_lfo_frequency(0, 0.5 / 32000.0);
        self.engine.set_lfo_frequency(1, 0.3 / 32000.0);
        self.lp = 0.7;
        self.diffusion = 0.625;
    }

    pub fn process(&mut self, frames: &mut [FloatFrame]) {
        let [ap1, ap2, ap3, ap4, dap1a, dap1b, del1, dap2a, dap2b, del2] = lines(REVERB_LINES);
        let (kap, klp, krt, amount, gain) = (self.diffusion, self.lp, self.time, self.amount, self.input_gain);
        let [mut lp_1, mut lp_2] = self.lp_decay;
        let e = &mut self.engine;
        for frame in frames.iter_mut() {
            let mut c = e.start();
            // Smear AP1 inside the loop.
            e.interpolate_lfo(&mut c, ap1, 10.0, 0, 60.0, 1.0);
            e.write(&mut c, ap1, 100, 0.0);
            c.accumulator += (frame.l + frame.r) * gain;
            for ap in [ap1, ap2, ap3, ap4] {
                e.read(&mut c, ap, -1, kap);
                e.write_all_pass(&mut c, ap, 0, -kap);
            }
            let apout = c.accumulator;
            // The loop.
            c.accumulator = apout;
            e.interpolate_lfo(&mut c, del2, 4680.0, 1, 100.0, krt);
            lp(&mut c, &mut lp_1, klp);
            e.read(&mut c, dap1a, -1, -kap);
            e.write_all_pass(&mut c, dap1a, 0, kap);
            e.read(&mut c, dap1b, -1, kap);
            e.write_all_pass(&mut c, dap1b, 0, -kap);
            e.write(&mut c, del1, 0, 2.0);
            let wet = c.accumulator;
            c.accumulator = 0.0;
            frame.l += (wet - frame.l) * amount;
            c.accumulator = apout;
            e.read(&mut c, del1, -1, krt);
            lp(&mut c, &mut lp_2, klp);
            e.read(&mut c, dap2a, -1, kap);
            e.write_all_pass(&mut c, dap2a, 0, -kap);
            e.read(&mut c, dap2b, -1, -kap);
            e.write_all_pass(&mut c, dap2b, 0, kap);
            e.write(&mut c, del2, 0, 2.0);
            let wet = c.accumulator;
            frame.r += (wet - frame.r) * amount;
        }
        self.lp_decay = [lp_1, lp_2];
    }
}

/// Clouds' diffuser.
pub(crate) struct Diffuser {
    engine: Engine,
    pub amount: f32,
}

const DIFFUSER_LINES: [i32; 8] = [126, 180, 269, 444, 151, 205, 245, 405];

impl Diffuser {
    pub const SIZE: usize = 2048;

    pub fn new() -> Self {
        Self { engine: Engine::new(Self::SIZE, Format::Float), amount: 0.0 }
    }

    pub fn init(&mut self) {
        self.engine.clear();
    }

    pub fn process(&mut self, frames: &mut [FloatFrame]) {
        let l = lines(DIFFUSER_LINES);
        let kap = 0.625;
        let amount = self.amount;
        let e = &mut self.engine;
        for frame in frames.iter_mut() {
            let mut c = e.start();
            for (side, aps) in [&l[0..4], &l[4..8]].into_iter().enumerate() {
                let x = if side == 0 { frame.l } else { frame.r };
                c.accumulator += x;
                for &ap in aps {
                    e.read(&mut c, ap, -1, kap);
                    e.write_all_pass(&mut c, ap, 0, -kap);
                }
                let wet = c.accumulator;
                c.accumulator = 0.0;
                if side == 0 {
                    frame.l += amount * (wet - frame.l);
                } else {
                    frame.r += amount * (wet - frame.r);
                }
            }
        }
    }
}

/// Clouds' pitch shifter.
pub(crate) struct PitchShifter {
    engine: Engine,
    phase: f32,
    pub ratio: f32,
    size: f32,
}

impl PitchShifter {
    pub const SIZE: usize = 4096;

    pub fn new() -> Self {
        Self { engine: Engine::new(Self::SIZE, Format::Bits16), phase: 0.0, ratio: 1.0, size: 2047.0 }
    }

    pub fn init(&mut self) {
        self.engine.clear();
        self.phase = 0.0;
        self.size = 2047.0;
    }

    pub fn clear(&mut self) {
        self.engine.clear();
    }

    pub fn set_size(&mut self, size: f32) {
        let target = 128.0 + (2047.0 - 128.0) * size * size * size;
        self.size += 0.05 * (target - self.size);
    }

    pub fn process(&mut self, frames: &mut [FloatFrame]) {
        let [left, right] = lines([2047, 2047]);
        for frame in frames.iter_mut() {
            let e = &mut self.engine;
            let mut c = e.start();
            self.phase += (1.0 - self.ratio) / self.size;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            if self.phase <= 0.0 {
                self.phase += 1.0;
            }
            let tri = 2.0 * if self.phase >= 0.5 { 1.0 - self.phase } else { self.phase };
            let phase = self.phase * self.size;
            let mut half = phase + self.size * 0.5;
            if half >= self.size {
                half -= self.size;
            }
            for (line, x) in [(left, &mut frame.l), (right, &mut frame.r)] {
                c.accumulator += *x;
                e.write(&mut c, line, 0, 0.0);
                e.interpolate(&mut c, line, phase, tri);
                e.interpolate(&mut c, line, half, 1.0 - tri);
                *x = c.accumulator;
                c.accumulator = 0.0;
            }
        }
    }
}
