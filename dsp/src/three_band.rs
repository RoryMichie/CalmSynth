//! Serum's multiband compressor, as its code builds it (serum-notes/serum-compressor.md): the sound
//! split at 128.3 Hz and 2.5 kHz by Linkwitz-Riley crossovers of Simper's state-variable filters,
//! each band squashed down above its threshold and lifted 4:1 below a second one, the two sides
//! linked, the bands summed, the low and high at +4.6 dB, through the gain, held to 2. A band all
//! but empty is lifted too, up to 36 dB, so a sine in one band brings the others' leakage up with
//! it, as Serum's does. Each band,
//! of its left and right l, r:
//!
//! ```text
//! ms = p + (ms - p) e^(-1000 / (5 rate)),  p = l^2 + r^2:  a 5 ms average of the power
//! env: up to sqrt(ms) at once, by its attack, or down by its release toward nothing
//! above the threshold t:          gain = 10^((1 / ratio - 1)(env dB - t) / 20), at least 0.01
//! below the upward threshold u:   gain = 10^(min(0.75 (u - env dB), 36) / 20)
//! ```

/// The crossovers, hertz.
const LOW: f64 = 128.3;
const HIGH: f64 = 2500.0;
/// What the low and high bands are lifted by when summed: +4.6 dB.
const OUTER: f64 = 1.698_243_975_639_343_3;
/// Each band's attack and release against the module's: the low's attack 2.13392 times as long,
/// the high's 0.6026785, and its release 0.468.
const ATTACKS: [f64; 3] = [2.133_92, 1.0, 0.602_678_5];
const RELEASES: [f64; 3] = [1.0, 1.0, 0.468];
/// Each band's upward threshold below its downward one, dB.
pub const UPWARD: [f64; 3] = [7.0, 11.6, 5.3];

/// Simper's state-variable filter, its low and high pass.
#[derive(Clone, Copy, Default)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    #[inline(always)]
    fn run(&mut self, x: f32, (a1, a2, a3, k): (f32, f32, f32, f32)) -> (f32, f32) {
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v2, x - k * v1 - v2)
    }
}

fn coefficients(hertz: f64, rate: f64) -> (f32, f32, f32, f32) {
    let g = (std::f64::consts::PI * hertz / rate).tan() as f32;
    let k = std::f32::consts::SQRT_2;
    let a1 = 1.0 / (1.0 + g * (g + k));
    (a1, g * a1, g * g * a1, k)
}

/// One band's detector, linked over the two sides: its mean square and its level, which begins
/// at -96 dB.
#[derive(Clone, Copy)]
struct Band {
    ms: f64,
    env: f64,
}

impl Default for Band {
    fn default() -> Self {
        Self { ms: 0.0, env: 1.584_893_192_461_111_3e-5 }
    }
}

/// What the compressor is given for a sample.
#[derive(Clone, Copy, Debug)]
pub struct ThreeBandSettings {
    /// Each band's downward threshold, dB.
    pub thresholds: [f64; 3],
    pub ratio: f64,
    /// Seconds.
    pub attack: f64,
    pub release: f64,
    /// The gain after, as a plain multiplier.
    pub gain: f64,
}

pub struct ThreeBand {
    filters: [[Svf; 8]; 2],
    /// The same crossover for a sidechain, so that each band listens to that band of it.
    key_filters: [[Svf; 8]; 2],
    bands: [Band; 3],
    /// Each band's detector on the sidechain.
    key_bands: [Band; 3],
    gain: f64,
    started: bool,
    low: (f32, f32, f32, f32),
    high: (f32, f32, f32, f32),
    rms: f64,
    rate: f64,
    /// The attack and release the coefficients were last worked out for, and each band's.
    times: [f64; 2],
    keeps: [[f64; 2]; 3],
}

impl ThreeBand {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            filters: [[Svf::default(); 8]; 2],
            key_filters: [[Svf::default(); 8]; 2],
            bands: [Band::default(); 3],
            key_bands: [Band::default(); 3],
            gain: 1.0,
            started: false,
            low: coefficients(LOW, sample_rate),
            high: coefficients(HIGH, sample_rate),
            rms: (-1000.0 / (5.0 * sample_rate)).exp(),
            rate: sample_rate,
            times: [-1.0; 2],
            keeps: [[0.0; 2]; 3],
        }
    }

    /// Forgets the sound it holds, as when it was made.
    pub fn clear(&mut self) {
        *self = Self::new(self.rate);
    }

    /// The compressed sound of a sample, held to 2 either way.
    pub fn next(&mut self, x: [f32; 2], s: &ThreeBandSettings) -> [f32; 2] {
        self.next_keyed(x, None, s)
    }

    /// Each side split: the low, and above it the mid and the high.
    fn split(filters: &mut [[Svf; 8]; 2], x: [f32; 2], low: (f32, f32, f32, f32), high: (f32, f32, f32, f32)) -> [[f64; 2]; 3] {
        let mut split = [[0.0f64; 2]; 3];
        for side in 0..2 {
            let f = &mut filters[side];
            let (low1, _) = f[0].run(x[side], low);
            let (lows, _) = f[1].run(low1, low);
            let (_, up1) = f[2].run(x[side], low);
            let (_, up) = f[3].run(up1, low);
            let (mid1, _) = f[4].run(up, high);
            let (mid, _) = f[5].run(mid1, high);
            let (_, high1) = f[6].run(up, high);
            let (_, highs) = f[7].run(high1, high);
            split[0][side] = f64::from(lows);
            split[1][side] = f64::from(mid);
            split[2][side] = f64::from(highs);
        }
        split
    }

    /// As [`ThreeBand::next`], each band turned down by the level of that band of a `key`, a
    /// sidechain, where one is given, and not by its own: the key is split as the sound is, by a
    /// crossover of its own. A band is still brought up by its own level, and only while the key
    /// is not turning it down: brought up by the key's, it would be 36 dB louder whenever the key
    /// fell silent.
    pub fn next_keyed(&mut self, x: [f32; 2], key: Option<[f32; 2]>, s: &ThreeBandSettings) -> [f32; 2] {
        let mut split = Self::split(&mut self.filters, x, self.low, self.high);
        let heard = key.map(|key| Self::split(&mut self.key_filters, key, self.low, self.high));
        let slope = (1.0 / s.ratio.max(1.0)).clamp(1e-5, 1.0);
        if self.times != [s.attack, s.release] {
            self.times = [s.attack, s.release];
            let attack_ms = (s.attack * 1000.0).max(1e-3);
            let release_ms = (s.release * 1000.0).max(1e-3);
            let keep = |ms: f64| f64::from((-1000.0 / (ms * self.rate)).exp() as f32);
            for b in 0..3 {
                self.keeps[b] = [keep(attack_ms * ATTACKS[b]), keep(release_ms * RELEASES[b])];
            }
        }
        let rms_keep = self.rms;
        for b in 0..3 {
            let [attack, release] = self.keeps[b];
            // A band's level followed, in dB; None while it is silence.
            let mut follow = |band: &mut Band, [l, r]: [f64; 2]| {
                let p = l * l + r * r + 1e-25;
                band.ms = p + (band.ms - p) * rms_keep;
                let rms = band.ms.sqrt();
                // Serum's attack is its coefficient the other way round: a long attack keeps next
                // to nothing of the level before.
                let env = if rms > band.env { band.env + (rms - band.env) * attack } else { band.env * release };
                band.env = if env < 1e-10 { 0.0 } else { env };
                (band.env != 0.0).then(|| 20.0 * band.env.log10())
            };
            let own = follow(&mut self.bands[b], split[b]);
            // What turns it down: the key's band where there is a key, and its own otherwise.
            let down = match heard {
                Some(heard) => follow(&mut self.key_bands[b], heard[b]),
                None => own,
            };
            let t = s.thresholds[b];
            let up = t - UPWARD[b];
            let gain = match (down, own) {
                (Some(db), _) if db > t => (10f64.powf((slope - 1.0) * (db - t) / 20.0)).max(0.01),
                (_, Some(db)) if db < up && db > -496.0 => 10f64.powf(((up - db) * 0.75).min(36.0) / 20.0),
                _ => 1.0,
            };
            split[b][0] *= gain;
            split[b][1] *= gain;
        }
        // The gain glides to its knob by a hundredth a sample.
        if !self.started {
            self.gain = s.gain;
            self.started = true;
        }
        self.gain = if (s.gain - self.gain).abs() < 1e-5 { s.gain } else { 0.99 * self.gain + 0.01 * s.gain };
        [0, 1].map(|side| {
            ((OUTER * split[0][side] + split[1][side] + OUTER * split[2][side]) * self.gain).clamp(-2.0, 2.0) as f32
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> ThreeBandSettings {
        ThreeBandSettings { thresholds: [-30.0, -30.0, -30.0], ratio: 4.0, attack: 0.01, release: 0.1, gain: 1.0 }
    }

    fn level(c: &mut ThreeBand, hertz: f32, amplitude: f32, s: &ThreeBandSettings) -> f32 {
        let n = 44_100;
        let out: Vec<f32> = (0..n)
            .map(|i| {
                let x = amplitude * (std::f32::consts::TAU * hertz * i as f32 / 44_100.0).sin();
                c.next([x, x], s)[0]
            })
            .collect();
        (out[n / 2..].iter().map(|v| v * v).sum::<f32>() / (n / 2) as f32).sqrt()
    }

    #[test]
    fn silence_stays_silent() {
        // Every band below its upward threshold is lifted, but nothing lifted is nothing.
        let mut c = ThreeBand::new(44_100.0);
        for _ in 0..4410 {
            assert_eq!(c.next([0.0, 0.0], &settings()), [0.0, 0.0]);
        }
    }

    #[test]
    fn loud_is_brought_down_and_quiet_is_lifted() {
        let s = settings();
        let loud_in = 0.5f32;
        let loud = level(&mut ThreeBand::new(44_100.0), 600.0, loud_in, &s);
        assert!(loud < 0.6 * loud_in / std::f32::consts::SQRT_2, "{loud}");
        let quiet_in = 0.001f32;
        let quiet = level(&mut ThreeBand::new(44_100.0), 600.0, quiet_in, &s);
        assert!(quiet > 3.0 * quiet_in / std::f32::consts::SQRT_2, "{quiet}");
    }

    #[test]
    fn the_low_and_high_bands_sum_louder_than_the_mid() {
        // Far below every upward threshold each band is lifted the most, 36 dB, so a low and a
        // high sine come out 4.6 dB over a mid one.
        let s = ThreeBandSettings { thresholds: [100.0; 3], ..settings() };
        let low = level(&mut ThreeBand::new(44_100.0), 40.0, 0.001, &s);
        let high = level(&mut ThreeBand::new(44_100.0), 9000.0, 0.001, &s);
        let mid = level(&mut ThreeBand::new(44_100.0), 600.0, 0.001, &s);
        assert!((20.0 * (mid / (0.001 / std::f32::consts::SQRT_2)).log10() - 36.0).abs() < 0.5, "{mid}");
        for (band, v) in [("low", low), ("high", high)] {
            let db = 20.0 * (v / mid).log10();
            assert!((db - 4.6).abs() < 0.5, "{band}: {db}");
        }
    }

    #[test]
    fn a_key_decides_in_place_of_the_sound() {
        let s = settings();
        // A mid sine at -20 dB: under a loud key in the mids it comes out lower than under a
        // quiet one, and a loud key in the lows alone leaves it as a silent key does.
        let through = |key_hertz: f32, key_amplitude: f32| {
            let mut c = ThreeBand::new(48_000.0);
            let mut peak = 0.0f32;
            for n in 0..48_000 {
                let t = n as f32 / 48_000.0;
                let x = 0.1 * (std::f32::consts::TAU * 1000.0 * t).sin();
                let k = key_amplitude * (std::f32::consts::TAU * key_hertz * t).sin();
                let y = c.next_keyed([x, x], Some([k, k]), &s);
                if n > 24_000 {
                    peak = peak.max(y[0].abs());
                }
            }
            peak
        };
        let (silent, loud_mid, loud_low) = (through(1000.0, 0.0), through(1000.0, 1.0), through(40.0, 1.0));
        assert!(loud_mid < 0.5 * silent, "{loud_mid} against {silent}");
        assert!((loud_low / silent - 1.0).abs() < 0.1, "{loud_low} against {silent}");
    }

    #[test]
    fn finite_and_held_to_two() {
        let mut c = ThreeBand::new(96_000.0);
        let s =
            ThreeBandSettings { thresholds: [-60.0, 0.0, -200.0], ratio: 100.0, attack: 0.0, release: 0.0, gain: 64.0 };
        for i in 0..20_000 {
            let x = if i % 300 < 150 { 1.0 } else { -1.0 };
            let o = c.next([x, -x], &s);
            assert!(o[0].is_finite() && o[0].abs() <= 2.0);
        }
    }
}
