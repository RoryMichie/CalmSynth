//! Plaits' diffuser (fx/diffuser.h, on fx/fx_engine.h in its 12-bit format), with stmlib's
//! approximate cosine oscillator (dsp/cosine_oscillator.h) for its LFO: four allpasses, a delay
//! swung by the LFO, a low pass, and two more allpasses, in a ring of 8192 16-bit words holding
//! samples at 12 bits.

use super::stmlib::{clip16, integral_fractional, to_i32};

/// stmlib's CosineOscillator in its approximate mode.
#[derive(Clone, Copy, Debug, Default)]
pub struct CosineOscillator {
    y1: f32,
    y0: f32,
    iir_coefficient: f32,
    initial_amplitude: f32,
}

impl CosineOscillator {
    pub fn init_approximate(&mut self, frequency: f32) {
        let mut sign = 16.0f32;
        let mut frequency = frequency - 0.25;
        if frequency < 0.0 {
            frequency = -frequency;
        } else if frequency > 0.5 {
            frequency -= 0.5;
        } else {
            sign = -16.0;
        }
        self.iir_coefficient = sign * frequency * (1.0 - 2.0 * frequency);
        self.initial_amplitude = self.iir_coefficient * 0.25;
        self.start();
    }

    pub fn start(&mut self) {
        self.y1 = self.initial_amplitude;
        self.y0 = 0.5;
    }

    #[inline(always)]
    pub fn value(&self) -> f32 {
        self.y1 + 0.5
    }

    #[inline(always)]
    pub fn next(&mut self) -> f32 {
        let temp = self.y0;
        self.y0 = self.iir_coefficient * self.y0 - self.y1;
        self.y1 = temp;
        temp + 0.5
    }
}

const SIZE: usize = 8192;
const MASK: i32 = SIZE as i32 - 1;

// The delays' bases and lengths, each line a word past the last.
const AP1: (i32, i32) = (0, 126);
const AP2: (i32, i32) = (127, 180);
const AP3: (i32, i32) = (308, 269);
const AP4: (i32, i32) = (578, 444);
const DAPA: (i32, i32) = (1023, 1653);
const DAPB: (i32, i32) = (2677, 2010);
const DEL: (i32, i32) = (4688, 3411);

#[inline(always)]
fn decompress(v: u16) -> f32 {
    f32::from(v as i16) / 4096.0
}

#[inline(always)]
fn compress(v: f32) -> u16 {
    clip16(to_i32(v * 4096.0)) as i16 as u16
}

/// Plaits' Diffuser.
pub struct Diffuser {
    buffer: Box<[u16]>,
    write_ptr: i32,
    lfo: CosineOscillator,
    lp_decay: f32,
}

impl Diffuser {
    /// Bytes it allocates.
    pub const MEMORY: usize = SIZE * size_of::<u16>();

    pub fn new() -> Self {
        let mut d = Self {
            buffer: vec![0; SIZE].into_boxed_slice(),
            write_ptr: 0,
            lfo: CosineOscillator::default(),
            lp_decay: 0.0,
        };
        d.init();
        d
    }

    pub fn init(&mut self) {
        self.lfo.init_approximate(0.3 / 48_000.0 * 32.0);
        self.lp_decay = 0.0;
    }

    pub fn clear(&mut self) {
        self.buffer.fill(0);
        self.write_ptr = 0;
    }

    pub fn process(&mut self, amount: f32, rt: f32, in_out: &mut [f32]) {
        const KAP: f32 = 0.625;
        const KLP: f32 = 0.75;
        let mut lp = self.lp_decay;
        for x in in_out.iter_mut() {
            self.write_ptr -= 1;
            if self.write_ptr < 0 {
                self.write_ptr += SIZE as i32;
            }
            let wp = self.write_ptr;
            let lfo = if wp & 31 == 0 { self.lfo.next() } else { self.lfo.value() };
            let buf = &mut self.buffer;
            let mut acc = 0.0f32;
            let mut previous_read = 0.0f32;
            let read_tail = |buf: &[u16], (base, length): (i32, i32), scale: f32, acc: &mut f32, pr: &mut f32| {
                let r = decompress(buf[((wp + base + length - 1) & MASK) as usize]);
                *pr = r;
                *acc += r * scale;
            };
            let write_all_pass = |buf: &mut [u16], (base, _): (i32, i32), scale: f32, acc: &mut f32, pr: f32| {
                buf[((wp + base) & MASK) as usize] = compress(*acc);
                *acc *= scale;
                *acc += pr;
            };
            let interpolate = |buf: &[u16],
                               (base, _): (i32, i32),
                               offset: f32,
                               amplitude: f32,
                               scale: f32,
                               acc: &mut f32,
                               pr: &mut f32| {
                let (oi, of) = integral_fractional(offset + amplitude * lfo);
                let a = decompress(buf[((wp + oi + base) & MASK) as usize]);
                let b = decompress(buf[((wp + oi + base + 1) & MASK) as usize]);
                let v = a + (b - a) * of;
                *pr = v;
                *acc += v * scale;
            };
            acc += *x;
            read_tail(buf, AP1, KAP, &mut acc, &mut previous_read);
            write_all_pass(buf, AP1, -KAP, &mut acc, previous_read);
            read_tail(buf, AP2, KAP, &mut acc, &mut previous_read);
            write_all_pass(buf, AP2, -KAP, &mut acc, previous_read);
            read_tail(buf, AP3, KAP, &mut acc, &mut previous_read);
            write_all_pass(buf, AP3, -KAP, &mut acc, previous_read);
            interpolate(buf, AP4, 400.0, 43.0, KAP, &mut acc, &mut previous_read);
            write_all_pass(buf, AP4, -KAP, &mut acc, previous_read);
            interpolate(buf, DEL, 3070.0, 340.0, rt, &mut acc, &mut previous_read);
            lp += KLP * (acc - lp);
            acc = lp;
            read_tail(buf, DAPA, -KAP, &mut acc, &mut previous_read);
            write_all_pass(buf, DAPA, KAP, &mut acc, previous_read);
            read_tail(buf, DAPB, KAP, &mut acc, &mut previous_read);
            write_all_pass(buf, DAPB, -KAP, &mut acc, previous_read);
            buf[((wp + DEL.0) & MASK) as usize] = compress(acc);
            acc *= 2.0;
            let wet = acc;
            *x += amount * (wet - *x);
        }
        self.lp_decay = lp;
    }
}

impl Default for Diffuser {
    fn default() -> Self {
        Self::new()
    }
}
