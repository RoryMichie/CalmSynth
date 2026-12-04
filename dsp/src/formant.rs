//! Serum's formant filters, Formant-I, -II, and -III, as its code builds them (serum-notes/serum-
//! filter.md, section 4): band passes side by side at a vowel's formants, the vowel chosen by the
//! frequency, a second table axis by the voice, each band peaking at the gain, summed. It runs at
//! twice the rate, as Serum's voices do, the two steps of a sample averaged.
//!
//! ```text
//! p = clamp(12 log2(frequency / 8.1758) / 128, 0, 1)        the frequency's note over 128
//! sung:    vowel 4 p (a e i o u), voice 4 (1 - voice) (soprano to bass), five formants
//! spoken:  vowel 5 p, voice 3 voice, three formants
//! shifted: vowel 5 p, every frequency times 0.125 + 1.875 (0.98 voice)
//! each band: its frequency and width blended between the table's neighbours, Q = f / width
//!            (resonance + 0.5), a band pass peaking at the gain (Serum's a biquad, here the
//!            trapezoidal state-variable filter, the same response and steady under modulation)
//! ```

/// The sung table: five voices (soprano, alto, counter-tenor, tenor, bass), each five vowels
/// (a, e, i, o, u), each its five formants' frequencies and then their widths, in hertz:
/// Csound's formant values, as Serum keeps them.
const SUNG: [[[f32; 10]; 5]; 5] = [
    [
        [800.0, 1150.0, 2900.0, 3900.0, 4950.0, 80.0, 90.0, 120.0, 130.0, 140.0],
        [350.0, 2000.0, 2800.0, 3600.0, 4950.0, 60.0, 100.0, 120.0, 150.0, 200.0],
        [270.0, 2140.0, 2950.0, 3900.0, 4950.0, 60.0, 90.0, 100.0, 120.0, 120.0],
        [450.0, 800.0, 2830.0, 3800.0, 4950.0, 70.0, 80.0, 100.0, 130.0, 135.0],
        [325.0, 700.0, 2700.0, 3800.0, 4950.0, 50.0, 60.0, 170.0, 180.0, 200.0],
    ],
    [
        [800.0, 1150.0, 2800.0, 3500.0, 4950.0, 80.0, 90.0, 120.0, 130.0, 140.0],
        [400.0, 1600.0, 2700.0, 3300.0, 4950.0, 60.0, 80.0, 120.0, 150.0, 200.0],
        [350.0, 1700.0, 2700.0, 3700.0, 4950.0, 50.0, 100.0, 120.0, 150.0, 200.0],
        [450.0, 800.0, 2830.0, 3500.0, 4950.0, 70.0, 80.0, 100.0, 130.0, 135.0],
        [325.0, 700.0, 2530.0, 3500.0, 4950.0, 50.0, 60.0, 170.0, 180.0, 200.0],
    ],
    [
        [660.0, 1120.0, 2750.0, 3000.0, 3350.0, 80.0, 90.0, 120.0, 130.0, 140.0],
        [440.0, 1800.0, 2700.0, 3000.0, 3300.0, 70.0, 80.0, 100.0, 120.0, 120.0],
        [270.0, 1850.0, 2900.0, 3350.0, 3590.0, 40.0, 90.0, 100.0, 120.0, 120.0],
        [430.0, 820.0, 2700.0, 3000.0, 3300.0, 40.0, 80.0, 100.0, 120.0, 120.0],
        [370.0, 630.0, 2750.0, 3000.0, 3400.0, 40.0, 60.0, 100.0, 120.0, 120.0],
    ],
    [
        [650.0, 1080.0, 2650.0, 2900.0, 3250.0, 80.0, 90.0, 120.0, 130.0, 140.0],
        [400.0, 1700.0, 2600.0, 3200.0, 3580.0, 70.0, 80.0, 100.0, 120.0, 120.0],
        [290.0, 1870.0, 2800.0, 3250.0, 3540.0, 40.0, 90.0, 100.0, 120.0, 120.0],
        [400.0, 800.0, 2600.0, 2800.0, 3000.0, 40.0, 80.0, 100.0, 120.0, 120.0],
        [350.0, 600.0, 2700.0, 2900.0, 3300.0, 40.0, 60.0, 100.0, 120.0, 120.0],
    ],
    [
        [600.0, 1040.0, 2250.0, 2450.0, 2750.0, 60.0, 70.0, 110.0, 120.0, 130.0],
        [400.0, 1620.0, 2400.0, 2800.0, 3100.0, 40.0, 80.0, 100.0, 120.0, 120.0],
        [250.0, 1750.0, 2600.0, 3050.0, 3340.0, 60.0, 90.0, 100.0, 120.0, 120.0],
        [400.0, 750.0, 2400.0, 2600.0, 2900.0, 40.0, 80.0, 100.0, 120.0, 120.0],
        [350.0, 600.0, 2400.0, 2675.0, 2950.0, 40.0, 80.0, 100.0, 120.0, 120.0],
    ],
];

/// The spoken table: four voices, each ten vowels, each three formants' frequencies and widths,
/// as Serum keeps them.
const SPOKEN: [[[f32; 6]; 10]; 4] = [
    [
        [270.0, 2300.0, 3000.0, 60.0, 100.0, 120.0],
        [400.0, 2000.0, 2550.0, 60.0, 100.0, 120.0],
        [530.0, 1850.0, 2500.0, 60.0, 100.0, 120.0],
        [660.0, 1700.0, 2400.0, 60.0, 100.0, 120.0],
        [730.0, 1100.0, 2450.0, 60.0, 100.0, 120.0],
        [570.0, 850.0, 2400.0, 60.0, 100.0, 120.0],
        [440.0, 1000.0, 2250.0, 60.0, 100.0, 120.0],
        [300.0, 850.0, 2250.0, 60.0, 100.0, 120.0],
        [640.0, 1200.0, 2400.0, 60.0, 100.0, 120.0],
        [490.0, 1350.0, 1700.0, 60.0, 100.0, 120.0],
    ],
    [
        [300.0, 2800.0, 3300.0, 60.0, 100.0, 120.0],
        [430.0, 2500.0, 3100.0, 60.0, 100.0, 120.0],
        [600.0, 2350.0, 3000.0, 60.0, 100.0, 120.0],
        [860.0, 2050.0, 2850.0, 60.0, 100.0, 120.0],
        [850.0, 1200.0, 2800.0, 60.0, 100.0, 120.0],
        [590.0, 900.0, 2700.0, 60.0, 100.0, 120.0],
        [470.0, 1150.0, 2700.0, 60.0, 100.0, 120.0],
        [370.0, 950.0, 2650.0, 60.0, 100.0, 120.0],
        [760.0, 1400.0, 2800.0, 60.0, 100.0, 120.0],
        [500.0, 1650.0, 1950.0, 60.0, 100.0, 120.0],
    ],
    [
        [370.0, 3200.0, 3700.0, 60.0, 100.0, 120.0],
        [530.0, 2750.0, 3600.0, 60.0, 100.0, 120.0],
        [700.0, 2600.0, 3550.0, 60.0, 100.0, 120.0],
        [1000.0, 2300.0, 3300.0, 60.0, 100.0, 120.0],
        [1030.0, 1350.0, 3200.0, 60.0, 100.0, 120.0],
        [680.0, 1050.0, 3200.0, 60.0, 100.0, 120.0],
        [560.0, 1400.0, 3300.0, 60.0, 100.0, 120.0],
        [430.0, 1150.0, 3250.0, 60.0, 100.0, 120.0],
        [850.0, 1600.0, 3350.0, 60.0, 100.0, 120.0],
        [560.0, 1650.0, 2150.0, 60.0, 100.0, 120.0],
    ],
    [
        [555.0, 4800.0, 5550.0, 60.0, 100.0, 120.0],
        [795.0, 4125.0, 5400.0, 60.0, 100.0, 120.0],
        [1050.0, 3900.0, 5325.0, 60.0, 100.0, 120.0],
        [1500.0, 3450.0, 4950.0, 60.0, 100.0, 120.0],
        [1545.0, 2025.0, 4800.0, 60.0, 100.0, 120.0],
        [1020.0, 1575.0, 4800.0, 60.0, 100.0, 120.0],
        [840.0, 2100.0, 4950.0, 60.0, 100.0, 120.0],
        [645.0, 1725.0, 4875.0, 60.0, 100.0, 120.0],
        [1275.0, 2400.0, 5025.0, 60.0, 100.0, 120.0],
        [840.0, 2475.0, 3225.0, 60.0, 100.0, 120.0],
    ],
];

/// The shifted table: six vowels, each four formants' frequencies and widths, as Serum keeps them.
const SHIFTED: [[f32; 8]; 6] = [
    [519.0, 1407.0, 5233.0, 6128.0, 60.0, 100.0, 120.0, 120.0],
    [715.0, 1421.0, 5130.0, 5841.0, 60.0, 100.0, 120.0, 120.0],
    [895.0, 1475.0, 5369.0, 5950.0, 60.0, 100.0, 120.0, 120.0],
    [1072.0, 1614.0, 5451.0, 5895.0, 60.0, 100.0, 120.0, 120.0],
    [1190.0, 1773.0, 5160.0, 5700.0, 60.0, 100.0, 120.0, 120.0],
    [1407.0, 1988.0, 4666.0, 5226.0, 60.0, 100.0, 120.0, 120.0],
];

/// Which of Serum's three tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormantTable {
    /// Formant-I: five voices of five vowels.
    Sung,
    /// Formant-II: four voices of ten vowels, the first six reached.
    Spoken,
    /// Formant-III: six vowels, shifted together by the voice.
    Shifted,
}

#[derive(Clone, Copy, Debug)]
pub struct FormantSettings {
    /// Hertz: its note over 128 chooses the vowel.
    pub frequency: f32,
    /// 0 to 1: the table's second axis.
    pub voice: f32,
    /// 0 to 1: each band's Q is its frequency over its width times this plus a half.
    pub resonance: f32,
    /// Each band's peak, a plain multiplier.
    pub gain: f32,
    pub dry: f32,
    pub wet: f32,
}

/// One band's frequency and width, blended between neighbours along one axis, `along` from 0.
fn blend<const N: usize>(rows: &[[f32; N]], along: f32, k: usize, width: usize) -> (f32, f32) {
    let last = rows.len() - 1;
    let at = along.clamp(0.0, last as f32);
    let i = (at.floor() as usize).min(last);
    let j = (i + 1).min(last);
    let t = at - i as f32;
    let f = rows[i][k] + (rows[j][k] - rows[i][k]) * t;
    let w = rows[i][k + width] + (rows[j][k + width] - rows[i][k + width]) * t;
    (f, w)
}

/// The bands' frequencies and widths for a table at a place, a voice: up to five.
pub fn bands(table: FormantTable, place: f32, voice: f32) -> ([(f32, f32); 5], usize) {
    let mut out = [(0.0f32, 1.0f32); 5];
    let voice = voice.clamp(0.0, 1.0);
    match table {
        FormantTable::Sung => {
            let y = 4.0 * (1.0 - voice);
            let (i, t) = ((y.floor() as usize).min(4), y - y.floor().min(4.0));
            let j = (i + 1).min(4);
            for (k, band) in out.iter_mut().enumerate() {
                let (f0, w0) = blend(&SUNG[i], 4.0 * place, k, 5);
                let (f1, w1) = blend(&SUNG[j], 4.0 * place, k, 5);
                *band = (f0 + (f1 - f0) * t, w0 + (w1 - w0) * t);
            }
            (out, 5)
        }
        FormantTable::Spoken => {
            let y = 3.0 * voice;
            let (i, t) = ((y.floor() as usize).min(3), y - y.floor().min(3.0));
            let j = (i + 1).min(3);
            for (k, band) in out.iter_mut().take(3).enumerate() {
                let (f0, w0) = blend(&SPOKEN[i][..6], 5.0 * place, k, 3);
                let (f1, w1) = blend(&SPOKEN[j][..6], 5.0 * place, k, 3);
                *band = (f0 + (f1 - f0) * t, w0 + (w1 - w0) * t);
            }
            (out, 3)
        }
        FormantTable::Shifted => {
            let shift = 0.125 + 1.875 * 0.98 * voice;
            for (k, band) in out.iter_mut().take(4).enumerate() {
                let (f, w) = blend(&SHIFTED, 5.0 * place, k, 4);
                *band = (f * shift, w);
            }
            (out, 4)
        }
    }
}

/// A band pass peaking at its gain, the trapezoidal state-variable filter's (as dsp/src/svf.rs
/// solves it): the same response as Serum's biquad, and steady however fast it is moved.
#[derive(Clone, Copy, Debug, Default)]
struct Band {
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
    gain: f32,
    ic1: f32,
    ic2: f32,
}

impl Band {
    #[inline(always)]
    fn next(&mut self, x: f32) -> f32 {
        let v3 = x - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        self.gain * self.k * v1
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Formant {
    bands: [Band; 5],
    count: usize,
    asked: [u32; 4],
}

impl Formant {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn next(&mut self, x: f32, s: &FormantSettings, table: FormantTable, rate: f32) -> f32 {
        let asked = [s.frequency.to_bits(), s.voice.to_bits(), s.resonance.to_bits(), s.gain.to_bits()];
        if asked != self.asked || self.count == 0 {
            self.asked = asked;
            let note = 12.0 * (s.frequency.max(1e-3) / 8.175_8).log2();
            let place = (note / 128.0).clamp(0.0, 1.0);
            let (bands, count) = bands(table, place, s.voice);
            self.count = count;
            let steps = 2.0 * rate;
            for (band, &(f, width)) in self.bands.iter_mut().zip(&bands).take(count) {
                let q = f / width.max(1e-3) * (s.resonance.clamp(0.0, 1.0) + 0.5);
                let g = (std::f32::consts::PI * f.clamp(1.0, 0.49 * steps) / steps).tan();
                let k = 1.0 / q.max(1e-3);
                band.a1 = 1.0 / (1.0 + g * (g + k));
                band.a2 = g * band.a1;
                band.a3 = g * band.a2;
                band.k = k;
                band.gain = s.gain;
            }
        }
        let mut sum = 0.0;
        for _ in 0..2 {
            let mut wet = 0.0;
            for band in &mut self.bands[..self.count] {
                wet += band.next(x);
            }
            sum += s.wet * wet + s.dry * x;
        }
        0.5 * sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_give_what_serum_gave() {
        // Copied from Serum at a cutoff knob of 0.5 played at middle C with key tracking (the note
        // 96.4, a place of 0.7517) and Var a half: Formant-I 429.2 Hz Q 10.73 first; Formant-III
        // 1213.2 Hz Q 20.22 first, as section 4 of serum-notes/serum-filter.md has it.
        let place = 0.7517;
        let (sung, _) = bands(FormantTable::Sung, place, 0.5);
        assert!((sung[0].0 - 429.2).abs() < 2.0 && (sung[0].0 / sung[0].1 - 10.73).abs() < 0.1, "{:?}", sung[0]);
        let (shifted, _) = bands(FormantTable::Shifted, place, 0.5);
        assert!(
            (shifted[0].0 - 1213.2).abs() < 6.0 && (shifted[0].0 / shifted[0].1 - 20.22).abs() < 0.2,
            "{:?}",
            shifted[0]
        );
    }

    #[test]
    fn a_band_peaks_at_the_gain_at_its_frequency() {
        // The shifted table's first band alone dominates near its frequency at a high resonance.
        let rate = 48_000.0;
        let s = FormantSettings {
            frequency: 8.1758 * 2f32.powf(0.75 * 128.0 / 12.0),
            voice: 0.5,
            resonance: 1.0,
            gain: 1.0,
            dry: 0.0,
            wet: 1.0,
        };
        let (b, _) = bands(FormantTable::Shifted, 0.75, 0.5);
        let mut f = Formant::new();
        let hz = b[0].0;
        let mut e = 0.0f32;
        for i in 0..48_000 {
            let y = f.next(0.1 * (std::f32::consts::TAU * hz * i as f32 / rate).sin(), &s, FormantTable::Shifted, rate);
            if i >= 24_000 {
                e += y * y;
            }
        }
        let level = (e / 24_000.0).sqrt() / (0.1 / 2f32.sqrt());
        assert!((level - 1.0).abs() < 0.1, "{level}");
    }

    #[test]
    fn it_stays_finite_everywhere() {
        for table in [FormantTable::Sung, FormantTable::Spoken, FormantTable::Shifted] {
            let mut f = Formant::new();
            for i in 0..20_000 {
                let s = FormantSettings {
                    frequency: 20.0 * 1.0005f32.powi(i),
                    voice: (i % 100) as f32 / 99.0,
                    resonance: 1.0,
                    gain: 16.0,
                    dry: 1.0,
                    wet: 1.0,
                };
                let y = f.next(if i % 37 < 18 { 1.0 } else { -1.0 }, &s, table, 44_100.0);
                assert!(y.is_finite(), "{table:?} at {i}");
            }
        }
    }
}
