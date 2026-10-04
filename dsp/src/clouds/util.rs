//! What Clouds takes from stmlib, and Clouds' own tables, worked out from the formulas that
//! made them (clouds/resources/lookup_tables.py, stmlib's units and atan), once for every
//! instance; and sst-basic-blocks' Lanczos resampler, which Surge's Nimbus moves the sound to
//! and from Clouds' 32 kHz with.

use std::sync::OnceLock;

/// Clouds' tables.
pub(crate) struct Tables {
    /// sin(2 pi i / 1024), a quarter cycle over: from 256 on it is the cosine.
    pub sin: Box<[f32]>,
    /// The grain window, a raised cosine's rise, 4097 points.
    pub window: Box<[f32]>,
    pub xfade_in: [f32; 17],
    pub xfade_out: [f32; 17],
    /// The phase vocoder's window, 4096 points.
    pub sine_window: Box<[f32]>,
    /// Grain sizes in samples over the size, 257 points.
    pub grain_size: [f32; 257],
    pitch_high: [f32; 257],
    pitch_low: [f32; 257],
    /// mu-law's decoding.
    pub ulaw: [i16; 256],
    atan: [u16; 513],
}

pub(crate) fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        use std::f64::consts::PI;
        let sin = (0..1281).map(|i| (2.0 * PI * i as f64 / 1024.0).sin() as f32).collect();
        let window = (0..=4096)
            .map(|i| (1.0 - ((i as f64 / 4096.0 * PI).cos() + 1.0) / 2.0) as f32)
            .collect();
        let fade = |i: usize| (1.04 * i as f64 / 16.0 - 0.02).clamp(0.0, 1.0) * PI / 2.0;
        let xfade_in = std::array::from_fn(|i| (fade(i).sin() * 0.5f64.sqrt()) as f32);
        let xfade_out = std::array::from_fn(|i| (fade(i).cos() * 0.5f64.sqrt()) as f32);
        let power: Vec<f64> = (0..4096)
            .map(|i| {
                let t = i as f64 / 4096.0;
                (1.0 - (2.0 * t - 1.0).powi(2)).powf(1.25)
            })
            .collect();
        let sine_window = (0..4096)
            .map(|i| {
                let j = i % 2048;
                let compensation = (power[j].powi(2) + power[j + 2048].powi(2)).sqrt();
                (power[i] / compensation) as f32
            })
            .collect();
        let grain_size = std::array::from_fn(|i| (1024.0 * 2f64.powf(i as f64 / 256.0 * 4.0)).floor() as f32);
        let pitch_high = std::array::from_fn(|i| 2f64.powf((i as f64 - 128.0) / 12.0) as f32);
        let pitch_low = std::array::from_fn(|i| 2f64.powf(i as f64 / 256.0 / 12.0) as f32);
        let ulaw = std::array::from_fn(|i| {
            let u = !(i as u8);
            let mut t = (i32::from(u & 0xf) << 3) + 0x84;
            t <<= (u & 0x70) >> 4;
            (if u & 0x80 != 0 { 0x84 - t } else { t - 0x84 }) as i16
        });
        let atan = std::array::from_fn(|i| (65536.0 / (2.0 * PI) * (i as f64 / 512.0).asin()) as u16);
        Tables {
            sin,
            window,
            xfade_in,
            xfade_out,
            sine_window,
            grain_size,
            pitch_high,
            pitch_low,
            ulaw,
            atan,
        }
    })
}

/// Clouds' 45-point half-band filter for halving and doubling the rate, a Remez design
/// (clouds/resources/src_filters.py), as resources.cc has it.
pub(crate) const SRC_FILTER: [f32; 45] = [
    -6.928606892e-04, -5.894682972e-03, 4.393903915e-04, 5.352009980e-03, 1.833575577e-03,
    -7.103853054e-03, -5.275577768e-03, 7.999060050e-03, 1.029879712e-02, -7.191125897e-03,
    -1.675763381e-02, 3.628265970e-03, 2.423749384e-02, 4.020326715e-03, -3.208822586e-02,
    -1.775516900e-02, 3.947412082e-02, 4.200610725e-02, -4.553678524e-02, -9.270618476e-02,
    4.952442102e-02, 3.157869177e-01, 4.528032253e-01, 3.157869177e-01, 4.952442102e-02,
    -9.270618476e-02, -4.553678524e-02, 4.200610725e-02, 3.947412082e-02, -1.775516900e-02,
    -3.208822586e-02, 4.020326715e-03, 2.423749384e-02, 3.628265970e-03, -1.675763381e-02,
    -7.191125897e-03, 1.029879712e-02, 7.999060050e-03, -5.275577768e-03, -7.103853054e-03,
    1.833575577e-03, 5.352009980e-03, 4.393903915e-04, -5.894682972e-03, -6.928606892e-04,
];

/// stmlib's Interpolate: `table` read at `index` times `size`, in a line.
#[inline(always)]
pub(crate) fn interpolate(table: &[f32], index: f32, size: f32) -> f32 {
    let index = index * size;
    let integral = index as i32;
    let fractional = index - integral as f32;
    let i = integral.max(0) as usize;
    let a = table[i.min(table.len() - 1)];
    let b = table[(i + 1).min(table.len() - 1)];
    a + (b - a) * fractional
}

#[inline(always)]
pub(crate) fn soft_limit(x: f32) -> f32 {
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

#[inline(always)]
pub(crate) fn clip16(x: i32) -> i32 {
    x.clamp(-32768, 32767)
}

/// stmlib's SoftConvert: a soft limit of half, to 16 bits.
#[inline(always)]
pub(crate) fn soft_convert(x: f32) -> i16 {
    clip16((soft_limit(x * 0.5) * 32768.0) as i32) as i16
}

/// stmlib's SemitonesToRatio, by its two tables.
#[inline(always)]
pub(crate) fn semitones_to_ratio(semitones: f32) -> f32 {
    let t = tables();
    let pitch = semitones + 128.0;
    let integral = (pitch as i32).clamp(0, 256);
    let fractional = pitch - pitch as i32 as f32;
    t.pitch_high[integral as usize] * t.pitch_low[((fractional * 256.0) as i32).clamp(0, 256) as usize]
}

/// stmlib's Carmack inverse square root.
#[inline(always)]
pub(crate) fn fast_rsqrt(x: f32) -> f32 {
    let i = 0x5f37_59df_u32.wrapping_sub(x.to_bits() >> 1);
    let y = f32::from_bits(i);
    y * (1.5 - (x * 0.5 * y * y))
}

/// stmlib's fast_atan2r: the angle of (x, y) as a 16-bit fraction of a turn, and its length.
#[inline(always)]
pub(crate) fn fast_atan2r(y: f32, x: f32) -> (u16, f32) {
    let squared = x * x + y * y;
    if squared == 0.0 {
        return (0, 0.0);
    }
    let rinv = fast_rsqrt(squared);
    let r = rinv * squared;
    let sign = 0x8000_0000u32;
    let ux = sign & x.to_bits();
    let uy = sign & y.to_bits();
    let quadrant = ((!ux & uy) >> 29) | (ux >> 30);
    let atan = &tables().atan;
    let (ax, ay) = (x.abs(), y.abs());
    let look = |v: f32| atan[((v * rinv * 512.0 + 0.5) as u32).min(512) as usize];
    let mut angle = if ay > ax { 16384u16.wrapping_sub(look(ax)) } else { look(ay) };
    if ux ^ uy != 0 {
        angle = angle.wrapping_neg();
    }
    (angle.wrapping_add((quadrant << 14) as u16), r)
}

/// stmlib's Random, one stream to each instance where stmlib's is one for the program.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Random(pub u32);

impl Random {
    #[inline(always)]
    pub fn word(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0
    }

    #[inline(always)]
    pub fn sample(&mut self) -> i16 {
        (self.word() >> 16) as i16
    }

    #[inline(always)]
    pub fn float(&mut self) -> f32 {
        self.word() as f32 / 4_294_967_296.0
    }
}

/// stmlib's state-variable filter.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Svf {
    g: f32,
    r: f32,
    h: f32,
    state_1: f32,
    state_2: f32,
}

impl Svf {
    pub fn init(&mut self) {
        // FREQUENCY_DIRTY at 0.01 and a resonance of 100.
        let f = 0.01f32;
        let a = 3.736e-01 * std::f32::consts::PI.powi(3);
        self.set_g_q(f * (std::f32::consts::PI + a * f * f), 100.0);
        self.state_1 = 0.0;
        self.state_2 = 0.0;
    }

    fn set_g_q(&mut self, g: f32, resonance: f32) {
        self.g = g;
        self.r = 1.0 / resonance;
        self.h = 1.0 / (1.0 + self.r * self.g + self.g * self.g);
    }

    /// set_f_q<FREQUENCY_FAST>: `f` a share of the rate.
    pub fn set_f_q(&mut self, f: f32, resonance: f32) {
        use std::f32::consts::PI;
        let a = 3.260e-01 * PI.powi(3);
        let b = 1.823e-01 * PI.powi(5);
        let f2 = f * f;
        self.set_g_q(f * (PI + f2 * (a + b * f2)), resonance);
    }

    /// Takes another's coefficients.
    pub fn set(&mut self, other: &Svf) {
        (self.g, self.r, self.h) = (other.g, other.r, other.h);
    }

    #[inline(always)]
    fn step(&mut self, x: f32) -> (f32, f32) {
        let hp = (x - self.r * self.state_1 - self.g * self.state_1 - self.state_2) * self.h;
        let bp = self.g * hp + self.state_1;
        self.state_1 = self.g * hp + bp;
        let lp = self.g * bp + self.state_2;
        self.state_2 = self.g * bp + lp;
        (hp, lp)
    }

    #[inline(always)]
    pub fn high_pass(&mut self, x: f32) -> f32 {
        self.step(x).0
    }

    #[inline(always)]
    pub fn low_pass(&mut self, x: f32) -> f32 {
        self.step(x).1
    }
}

/// stmlib's approximate cosine oscillator, a second-order recursion.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CosineOscillator {
    y1: f32,
    y0: f32,
    coefficient: f32,
}

impl CosineOscillator {
    pub fn init(&mut self, frequency: f32) {
        let mut sign = 16.0f32;
        let mut frequency = frequency - 0.25;
        if frequency < 0.0 {
            frequency = -frequency;
        } else if frequency > 0.5 {
            frequency -= 0.5;
        } else {
            sign = -16.0;
        }
        self.coefficient = sign * frequency * (1.0 - 2.0 * frequency);
        self.y1 = self.coefficient * 0.25;
        self.y0 = 0.5;
    }

    #[inline(always)]
    pub fn value(&self) -> f32 {
        self.y1 + 0.5
    }

    #[inline(always)]
    pub fn next(&mut self) -> f32 {
        let temp = self.y0;
        self.y0 = self.coefficient * self.y0 - self.y1;
        self.y1 = temp;
        temp + 0.5
    }
}

// ── The Lanczos resampler ──

const A: usize = 4;
const WIDTH: usize = 2 * A;
const TABLE_POINTS: usize = 8192;
const BUFFER: usize = 4096;

/// The Lanczos kernel of four lobes, tabled at 8192 points between samples, and the step to the
/// next point, as sst-basic-blocks keeps them for every resampler.
fn lanczos() -> &'static (Box<[[f32; WIDTH]]>, Box<[[f32; WIDTH]]>) {
    static TABLE: OnceLock<(Box<[[f32; WIDTH]]>, Box<[[f32; WIDTH]]>)> = OnceLock::new();
    TABLE.get_or_init(|| {
        use std::f64::consts::PI;
        let kernel = |x: f64| {
            if x.abs() < 1e-7 {
                1.0
            } else {
                A as f64 * (PI * x).sin() * (PI * x / A as f64).sin() / (PI * PI * x * x)
            }
        };
        let table: Vec<[f32; WIDTH]> = (0..=TABLE_POINTS)
            .map(|t| {
                let x0 = t as f64 / TABLE_POINTS as f64;
                std::array::from_fn(|i| kernel(x0 + i as f64 - A as f64) as f32)
            })
            .collect();
        let mut dx: Vec<[f32; WIDTH]> = (0..TABLE_POINTS)
            .map(|t| std::array::from_fn(|i| table[t + 1][i] - table[t][i]))
            .collect();
        dx.push(dx[0]);
        (table.into_boxed_slice(), dx.into_boxed_slice())
    })
}

/// sst-basic-blocks' Lanczos resampler of two channels, from one rate to another.
pub(crate) struct Lanczos {
    input: [Box<[f32]>; 2],
    write: usize,
    phase_in: f64,
    phase_out: f64,
    step_out: f64,
}

impl Lanczos {
    /// Bytes it allocates.
    pub const MEMORY: usize = 2 * 2 * BUFFER * size_of::<f32>();

    pub fn new(from: f64, to: f64) -> Self {
        Self {
            input: [0, 1].map(|_| vec![0.0; 2 * BUFFER].into_boxed_slice()),
            write: 0,
            phase_in: 0.0,
            phase_out: 0.0,
            step_out: from / to,
        }
    }

    #[inline(always)]
    pub fn push(&mut self, l: f32, r: f32) {
        for (channel, x) in [l, r].into_iter().enumerate() {
            self.input[channel][self.write] = x;
            self.input[channel][self.write + BUFFER] = x;
        }
        self.write = (self.write + 1) & (BUFFER - 1);
        self.phase_in += 1.0;
    }

    /// How far behind the newest input the next output is, in input samples.
    #[inline(always)]
    pub fn behind(&self) -> f64 {
        self.phase_in - self.phase_out
    }

    /// The next output, if enough has come in for it, as populateNext gives one.
    #[inline(always)]
    pub fn next(&mut self) -> Option<(f32, f32)> {
        if self.behind() <= (A + 1) as f64 {
            return None;
        }
        let out = self.read(self.behind());
        self.phase_out += self.step_out;
        Some(out)
    }

    fn read(&self, back: f64) -> (f32, f32) {
        let (table, dx) = lanczos();
        let p0 = self.write as f64 - back;
        let floor = p0.floor();
        let offset = 1.0 - (p0 - floor);
        let mut index = ((floor as i64 + BUFFER as i64) as usize) & (BUFFER - 1);
        if index <= A {
            index += BUFFER;
        }
        let scaled = offset * TABLE_POINTS as f64;
        let t = (scaled as usize).min(TABLE_POINTS);
        let share = (scaled - t as f64) as f32;
        let weights: [f32; WIDTH] = std::array::from_fn(|i| table[t][i] + dx[t][i] * share);
        let sum = |channel: usize| {
            let data = &self.input[channel][index - A..index + A];
            weights.iter().zip(data).map(|(w, x)| w * x).sum::<f32>()
        };
        (sum(0), sum(1))
    }
}
