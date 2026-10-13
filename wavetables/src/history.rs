//! What a table records of how it was made: read from how each harmonic moves across the
//! frames, as a resampled table is one period of a sound to a frame (docs/files/wavetables.md,
//! section 2.8).
//!
//! A unison of copies at pitch ratios 1 + d_i adds, at harmonic h of frame k, phasors that turn
//! h d_i cycles a frame:
//!
//! ```text
//! c_h(k) = sum over copies i of A_h exp(2 pi i (h d_i k + h phi_i))
//! ```
//!
//! So the transform of c_h over the frames, its frequencies divided by h, is the copies' pitch
//! offsets, whichever harmonic it is read at; and a harmonic decorrelates from frame to frame
//! at a rate proportional to its number. Every pass of a resample multiplies each harmonic by
//! the unison's sum there, a random factor that the upper harmonics average away over the
//! frames and the lower do not, which leaves the mean spectrum lumpy.

use std::f64::consts::TAU;

/// The harmonics the detune spectrum is read from: high enough that a cent is a fair share of
/// a cycle across the table, low enough to be loud in a table that falls with the harmonic.
pub const DETUNE_HARMONICS: (usize, usize) = (12, 95);

/// The bands coherence is measured in, by their first harmonics: 8 to 15, 16 to 31, and on.
pub const COHERENCE_BANDS: [usize; 5] = [8, 16, 32, 64, 128];

/// The bands the wobble is measured in, by their first harmonics: 2 to 3, 4 to 7, and on to 64
/// to 127.
pub const WOBBLE_BANDS: [usize; 6] = [2, 4, 8, 16, 32, 64];

/// How each harmonic's level and phase wobble across the frames, in one band of
/// [`WOBBLE_BANDS`], each harmonic counted by its share of the band's power.
#[derive(Clone, Debug, PartialEq)]
pub struct Wobble {
    /// The depth: the standard deviation of a harmonic's level across the frames, in dB.
    pub depth: f64,
    /// A harmonic's level's change from one frame to the next, in dB, on average.
    pub step: f64,
    /// A harmonic's phase's change from one frame to the next, its steady drift taken out, in
    /// radians, on average.
    pub phase: f64,
    /// How fast the level wobbles: the centroid of the spectrum of its movement across the
    /// frames, in cycles per 256 frames (a whole table of Serum's).
    pub rate: f64,
    /// The mean correlation between the level series of neighbouring harmonics: near 1 where
    /// they rise and fall together, near 0 where each moves alone.
    pub neighbours: f64,
}

/// How many octave bands the slope is said in, from the fundamental: harmonic 1, 2 to 3, 4 to
/// 7, and on to 512 to 1023.
pub const OCTAVES: usize = 10;

/// What a table's frames say of how it was made. dB are of power; a band or measure the table
/// has nothing in is not a number.
#[derive(Clone, Debug, PartialEq)]
pub struct History {
    /// The frames measured.
    pub frames: usize,
    /// The root mean square of the copies' pitch offsets, in cents, read from the detune
    /// spectrum of [`DETUNE_HARMONICS`], each harmonic counted alike.
    pub detune: f64,
    /// The detune spectrum's mean, in cents: a pitch offset of the whole, not a spread.
    pub centre: f64,
    /// For each of [`COHERENCE_BANDS`], how alike neighbouring frames are: 1 the same, 0
    /// unrelated.
    pub coherence: Vec<f64>,
    /// The mean harmonic, counted by power, frame by frame and averaged.
    pub brightness: f64,
    /// The odd harmonics' share of the power, from 0 to 1.
    pub odd: f64,
    /// The fundamental's power against the frame's, in dB.
    pub fundamental: f64,
    /// How far each harmonic's mean power, from 2 to 128, stands from the mean of its neighbours
    /// within half an octave, in dB, as a root mean square.
    pub lumpiness: f64,
    /// Each octave band's mean power a harmonic, against the fundamental's, in dB.
    pub octaves: Vec<f64>,
    /// The slope fitted through the octave bands after the first, in dB an octave.
    pub slope: f64,
    /// Where the change from one frame to the next is far larger every so many frames than
    /// between: that many frames, and how many times the mean the larger change is.
    pub steps: Option<(usize, f64)>,
    /// For each of [`WOBBLE_BANDS`], how its harmonics wobble across the frames.
    pub wobble: Vec<Wobble>,
}

/// Lumpiness of a saw resampled with fresh random phases under a falling ramp of 2 bars, eight
/// copies 4 cents out (Vital's blend, the copies evenly spaced), measured by this module at
/// passes 1 to 6, the mean of three sets of seeds (each within 0.4 dB of it): what a table's
/// lumpiness is set against to say roughly how many passes made it.
pub const PASSES: [f64; 6] = [0.2, 1.1, 1.5, 2.0, 2.6, 3.3];

impl History {
    /// The pass of [`PASSES`] whose lumpiness is nearest.
    pub fn passes(&self) -> usize {
        PASSES
            .iter()
            .enumerate()
            .min_by(|a, b| (a.1 - self.lumpiness).abs().total_cmp(&(b.1 - self.lumpiness).abs()))
            .map_or(1, |(place, _)| place + 1)
    }

    /// How far this table's wobble stands from another's: the root mean square, over the bands
    /// from harmonic 4 to 127, of the natural log of the ratio of each of the depth, step,
    /// phase, and rate (each held to at least 0.001), and four times the difference of the
    /// neighbours' correlation, summed in a band and averaged over the bands. 0 the same.
    pub fn wobble_distance(&self, other: &History) -> f64 {
        let (mut sum, mut bands) = (0.0, 0);
        for (a, b) in self.wobble.iter().zip(&other.wobble).skip(1) {
            let mut band = 0.0;
            let mut any = false;
            for (x, y) in [(a.depth, b.depth), (a.step, b.step), (a.phase, b.phase), (a.rate, b.rate)] {
                if x.is_finite() && y.is_finite() {
                    band += libm::log(x.max(1e-3) / y.max(1e-3)).powi(2);
                    any = true;
                }
            }
            if a.neighbours.is_finite() && b.neighbours.is_finite() {
                band += 4.0 * (a.neighbours - b.neighbours).powi(2);
                any = true;
            }
            if any {
                sum += band;
                bands += 1;
            }
        }
        if bands == 0 { f64::NAN } else { libm::sqrt(sum / bands as f64) }
    }

    /// For `copies` copies spaced evenly at one level, how far the outermost would be, in cents,
    /// to give this detune: rms = outer sqrt((n + 1) / (3 (n - 1))).
    pub fn outermost(&self, copies: usize) -> f64 {
        let n = copies.max(2) as f64;
        self.detune * libm::sqrt(3.0 * (n - 1.0) / (n + 1.0))
    }
}

#[derive(Clone, Copy)]
struct C(f64, f64);

impl C {
    fn of(amplitude: f64, phase: f64) -> Self {
        Self(amplitude * libm::cos(TAU * phase), amplitude * libm::sin(TAU * phase))
    }
    fn norm(self) -> f64 {
        self.0 * self.0 + self.1 * self.1
    }
}

/// Measures a table from its frames, each its harmonics from the first as amplitude and phase
/// in cycles, as [`crate::Table::harmonic`] gives them; a harmonic past a frame's end is
/// silent.
pub fn history(frames: &[Vec<(f64, f64)>]) -> History {
    let count = frames.len();
    let width = frames.iter().map(Vec::len).max().unwrap_or(0);
    let at = |k: usize, h: usize| -> C {
        frames[k].get(h - 1).map_or(C(0.0, 0.0), |&(a, p)| C::of(a, p))
    };
    let power = |k: usize, h: usize| at(k, h).norm();
    let (detune, centre) = detune_spectrum(count, width, &at);
    let coherence = COHERENCE_BANDS
        .iter()
        .map(|&first| {
            let last = (2 * first - 1).min(width);
            let (mut sum, mut magnitudes) = (C(0.0, 0.0), 0.0);
            for k in 0..count.saturating_sub(1) {
                for h in first..=last {
                    let (a, b) = (at(k, h), at(k + 1, h));
                    // a times b's conjugate.
                    sum.0 += a.0 * b.0 + a.1 * b.1;
                    sum.1 += a.1 * b.0 - a.0 * b.1;
                    magnitudes += libm::sqrt(a.norm() * b.norm());
                }
            }
            libm::sqrt(sum.norm()) / magnitudes
        })
        .collect();
    let (mut brightness, mut odd, mut fundamental, mut counted) = (0.0, 0.0, 0.0, 0);
    let mut mean = vec![0.0; width + 1];
    for k in 0..count {
        let (mut total, mut weighted, mut odds) = (0.0, 0.0, 0.0);
        for h in 1..=width {
            let p = power(k, h);
            mean[h] += p / count as f64;
            total += p;
            weighted += h as f64 * p;
            if h % 2 == 1 {
                odds += p;
            }
        }
        if total > 0.0 {
            brightness += weighted / total;
            odd += odds / total;
            fundamental += power(k, 1) / total;
            counted += 1;
        }
    }
    let counted = counted.max(1) as f64;
    let loudest = mean.iter().copied().fold(0.0, f64::max);
    // Within 80 dB of the loudest: what a transform's rounding or a slow drift leaves in a
    // harmonic a wave has not (a square's even ones) is no lump.
    let heard = |h: usize| h <= width && mean[h] > loudest * 1e-8;
    let db = |p: f64| 10.0 * libm::log10(p);
    let (mut squares, mut lumps) = (0.0, 0);
    for h in 2..=128.min(width) {
        if !heard(h) {
            continue;
        }
        let neighbours: Vec<f64> = (1..=width)
            .filter(|&j| j != h && heard(j) && libm::fabs(libm::log2(j as f64 / h as f64)) <= 0.25)
            .map(|j| db(mean[j]))
            .collect();
        if neighbours.len() >= 2 {
            let around = neighbours.iter().sum::<f64>() / neighbours.len() as f64;
            squares += (db(mean[h]) - around).powi(2);
            lumps += 1;
        }
    }
    let lumpiness = if lumps == 0 { f64::NAN } else { libm::sqrt(squares / lumps as f64) };
    let octaves: Vec<f64> = (0..OCTAVES)
        .map(|j| {
            let (first, last) = (1usize << j, ((1usize << (j + 1)) - 1).min(width));
            if first > width {
                return f64::NAN;
            }
            let band = mean[first..=last].iter().sum::<f64>() / (last - first + 1) as f64;
            db(band) - db(mean[1])
        })
        .collect();
    let fitted: Vec<(f64, f64)> = octaves
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, v)| v.is_finite())
        .map(|(j, &v)| (j as f64, v))
        .collect();
    let slope = if fitted.len() < 2 {
        f64::NAN
    } else {
        let n = fitted.len() as f64;
        let (mx, my) = (
            fitted.iter().map(|p| p.0).sum::<f64>() / n,
            fitted.iter().map(|p| p.1).sum::<f64>() / n,
        );
        fitted.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>()
            / fitted.iter().map(|p| (p.0 - mx).powi(2)).sum::<f64>()
    };
    History {
        frames: count,
        detune,
        centre,
        coherence,
        brightness: brightness / counted,
        odd: odd / counted,
        fundamental: db(fundamental / counted),
        lumpiness,
        octaves,
        slope,
        steps: steps(count, width, &at),
        wobble: wobble(count, width, &at),
    }
}

/// The wobble of each of [`WOBBLE_BANDS`]: for each harmonic, its level in dB frame by frame
/// (held to 120 dB under the loudest harmonic of the table) and its phase, and from them the
/// measures of [`Wobble`]; each band's harmonics within 80 dB of the loudest, weighted by their
/// mean power. The rate is the centroid of the level's movement, its mean taken out and under a
/// Hann window, transformed over the frames, in cycles per 256 frames. The neighbours'
/// correlation is over each harmonic and the next one heard in the band, so that an odd-only
/// table pairs its odd harmonics; a harmonic whose level does not move is left out of it.
fn wobble(count: usize, width: usize, at: &dyn Fn(usize, usize) -> C) -> Vec<Wobble> {
    let none = Wobble { depth: f64::NAN, step: f64::NAN, phase: f64::NAN, rate: f64::NAN, neighbours: f64::NAN };
    if count < 8 {
        return WOBBLE_BANDS.iter().map(|_| none.clone()).collect();
    }
    let mean_power: Vec<f64> = (1..=width).map(|h| (0..count).map(|k| at(k, h).norm()).sum::<f64>() / count as f64).collect();
    let loudest_power = mean_power.iter().copied().fold(0.0, f64::max);
    let loudest = (0..count)
        .flat_map(|k| (1..=width).map(move |h| (k, h)))
        .map(|(k, h)| at(k, h).norm())
        .fold(0.0, f64::max);
    let floor = loudest * 1e-12;
    let window: Vec<f64> = (0..count)
        .map(|k| 0.5 - 0.5 * libm::cos(TAU * k as f64 / (count - 1) as f64))
        .collect();
    WOBBLE_BANDS
        .iter()
        .map(|&first| {
            let last = (2 * first - 1).min(width);
            let heard: Vec<usize> = (first..=last).filter(|&h| loudest_power > 0.0 && mean_power[h - 1] > loudest_power * 1e-8).collect();
            if heard.is_empty() {
                return none.clone();
            }
            let total: f64 = heard.iter().map(|&h| mean_power[h - 1]).sum();
            let (mut depth, mut step, mut phase) = (0.0, 0.0, 0.0);
            let (mut rate, mut rate_weight) = (0.0, 0.0);
            let mut moving: Vec<(usize, Vec<f64>)> = Vec::new();
            for &h in &heard {
                let share = mean_power[h - 1] / total;
                let levels: Vec<f64> = (0..count).map(|k| 10.0 * libm::log10(at(k, h).norm().max(floor))).collect();
                let mean = levels.iter().sum::<f64>() / count as f64;
                let deviations: Vec<f64> = levels.iter().map(|l| l - mean).collect();
                let spread = libm::sqrt(deviations.iter().map(|d| d * d).sum::<f64>() / count as f64);
                depth += share * spread;
                step += share * levels.windows(2).map(|pair| (pair[1] - pair[0]).abs()).sum::<f64>() / (count - 1) as f64;
                // The phase's turn from each frame to the next, as the shortest way round.
                let turns: Vec<f64> = (0..count - 1)
                    .map(|k| {
                        let (a, b) = (at(k, h), at(k + 1, h));
                        // b times a's conjugate.
                        libm::atan2(b.1 * a.0 - b.0 * a.1, b.0 * a.0 + b.1 * a.1)
                    })
                    .collect();
                let drift = turns.iter().sum::<f64>() / turns.len() as f64;
                phase += share * turns.iter().map(|t| (t - drift).abs()).sum::<f64>() / turns.len() as f64;
                let (mut power, mut moment) = (0.0, 0.0);
                for j in 0..=count / 2 {
                    let mut sum = C(0.0, 0.0);
                    for (k, d) in deviations.iter().enumerate() {
                        let (s, c) = libm::sincos(-TAU * (j * k) as f64 / count as f64);
                        sum.0 += d * window[k] * c;
                        sum.1 += d * window[k] * s;
                    }
                    power += sum.norm();
                    moment += sum.norm() * j as f64 * 256.0 / count as f64;
                }
                if spread > 1e-6 && power > 0.0 {
                    rate += share * moment / power;
                    rate_weight += share;
                }
                if spread > 1e-6 {
                    moving.push((h, deviations.iter().map(|d| d / spread).collect()));
                }
            }
            // Each heard harmonic with the next heard one, where both move.
            let mut correlations = Vec::new();
            for pair in heard.windows(2) {
                let find = |h: usize| moving.iter().find(|(m, _)| *m == h).map(|(_, v)| v);
                if let (Some(a), Some(b)) = (find(pair[0]), find(pair[1])) {
                    correlations.push(a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>() / count as f64);
                }
            }
            Wobble {
                depth,
                step,
                phase,
                rate: if rate_weight > 0.0 { rate / rate_weight } else { f64::NAN },
                neighbours: if correlations.is_empty() {
                    f64::NAN
                } else {
                    correlations.iter().sum::<f64>() / correlations.len() as f64
                },
            }
        })
        .collect()
}

/// The detune spectrum's root mean square and mean, in cents: each harmonic's movement across
/// the frames, under a Hann window, transformed at a quarter of a bin's spacing, its
/// frequencies made cents by dividing by the harmonic, its power brought to one so that each
/// harmonic counts alike. The window's own spread, which a still table would show (0.58 of a
/// bin, 1.3 cents at harmonic 12 over 64 frames), is taken out of each harmonic's variance.
fn detune_spectrum(count: usize, width: usize, at: &dyn Fn(usize, usize) -> C) -> (f64, f64) {
    if count < 8 {
        return (f64::NAN, f64::NAN);
    }
    let window: Vec<f64> = (0..count)
        .map(|k| 0.5 - 0.5 * libm::cos(TAU * (k as f64 + 0.5) / count as f64))
        .collect();
    let steps = 4 * count;
    let spectrum = |moved: &[C]| -> Vec<(f64, f64)> {
        (0..steps)
            .map(|m| {
                // From -half a cycle a frame to just under half.
                let f = m as f64 / steps as f64 - 0.5;
                let mut sum = C(0.0, 0.0);
                for (k, c) in moved.iter().enumerate() {
                    let (s, co) = libm::sincos(-TAU * f * k as f64);
                    sum.0 += c.0 * co - c.1 * s;
                    sum.1 += c.0 * s + c.1 * co;
                }
                (f, sum.norm())
            })
            .collect()
    };
    // The window's variance, in cycles a frame squared.
    let alone: Vec<C> = window.iter().map(|&w| C(w, 0.0)).collect();
    let own = spectrum(&alone);
    let own_total: f64 = own.iter().map(|p| p.1).sum();
    let spread = own.iter().map(|&(f, p)| p * f * f).sum::<f64>() / own_total;
    let (mut weight, mut first, mut second) = (0.0, 0.0, 0.0);
    let (low, high) = DETUNE_HARMONICS;
    for h in low..=high.min(width) {
        let moved: Vec<C> = (0..count)
            .map(|k| {
                let c = at(k, h);
                C(c.0 * window[k], c.1 * window[k])
            })
            .collect();
        let powers = spectrum(&moved);
        let total: f64 = powers.iter().map(|p| p.1).sum();
        if total <= 0.0 {
            continue;
        }
        let (mut mean, mut square) = (0.0, 0.0);
        for (f, p) in powers {
            let cents = 1200.0 * libm::log2(1.0 + f / h as f64);
            let share = p / total;
            mean += share * cents;
            square += share * cents * cents;
        }
        let window_cents = 1200.0 / std::f64::consts::LN_2 / h as f64;
        first += mean;
        second += (square - spread * window_cents * window_cents).max(mean * mean);
        weight += 1.0;
    }
    if weight == 0.0 {
        return (f64::NAN, f64::NAN);
    }
    (libm::sqrt(second / weight), first / weight)
}

/// Steps: the change from frame k to k + 1, summed over the harmonics, for each period m of 2
/// to 8, the largest of its m phases against the mean of the rest; the period whose ratio is
/// largest, where it passes 2.
fn steps(count: usize, width: usize, at: &dyn Fn(usize, usize) -> C) -> Option<(usize, f64)> {
    if count < 16 {
        return None;
    }
    let change: Vec<f64> = (0..count - 1)
        .map(|k| {
            (1..=width)
                .map(|h| {
                    let (a, b) = (at(k, h), at(k + 1, h));
                    C(a.0 - b.0, a.1 - b.1).norm()
                })
                .sum()
        })
        .collect();
    let mean = change.iter().sum::<f64>() / change.len() as f64;
    if mean <= 0.0 {
        return None;
    }
    // A step every m frames puts the change at one of m phases, m times the mean; every 2m,
    // the same m times at one of 2m; every m / 2, half as much. So the period is the one whose
    // largest phase is the most times the mean, the shortest where two are near.
    let mut best: Option<(usize, f64)> = None;
    for m in 2..=8 {
        let phases: Vec<f64> = (0..m)
            .map(|r| {
                let picked: Vec<f64> = change.iter().skip(r).step_by(m).copied().collect();
                picked.iter().sum::<f64>() / picked.len() as f64
            })
            .collect();
        let (place, &top) = phases
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .expect("two phases at least");
        let rest = phases.iter().enumerate().filter(|&(r, _)| r != place).map(|(_, v)| v).sum::<f64>() / (m - 1) as f64;
        let times = top / mean;
        if times > 2.0 && top > 2.0 * rest && best.is_none_or(|(_, was)| times > 1.1 * was) {
            best = Some((m, times));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table of `frames` frames of a saw (or only its odd harmonics), as copies at the given
    /// cents with the given starting phases, each at the given level, harmonic h of frame k
    /// the sum of the copies' phasors.
    fn unison(frames: usize, cents: &[f64], phases: &[f64], odd_only: bool) -> Vec<Vec<(f64, f64)>> {
        (0..frames)
            .map(|k| {
                (1..=256)
                    .map(|h| {
                        if odd_only && h % 2 == 0 {
                            return (0.0, 0.0);
                        }
                        let (mut re, mut im) = (0.0, 0.0);
                        for (c, phi) in cents.iter().zip(phases) {
                            let d = libm::exp2(c / 1200.0) - 1.0;
                            let turn = TAU * (h as f64 * d * k as f64 + h as f64 * phi);
                            re += libm::cos(turn) / h as f64;
                            im += libm::sin(turn) / h as f64;
                        }
                        (libm::sqrt(re * re + im * im), libm::atan2(im, re) / TAU)
                    })
                    .collect()
            })
            .collect()
    }

    /// A table of `frames` frames of a saw through Serum's Hyper resampled, a period to a
    /// frame: the saw at 4/9 and seven copies of it, each delayed by `depth` periods times
    /// |p - 1/2| as its phase p turns at its own multiple of `rate` cycles per 256 frames, from
    /// the phases Serum's begin at (docs/modules/effects/unison-effect.md, section 3).
    fn chorus(frames: usize, depth: f64, rate: f64) -> Vec<Vec<(f64, f64)>> {
        const RATES: [f64; 7] = [0.980476, 1.062165, 0.889977, 1.296840, 0.707107, 1.542211, 0.594604];
        const PHASES: [f64; 7] = [0.995, 0.942, 0.827, 0.436, 0.391, 0.604, 0.902];
        (0..frames)
            .map(|k| {
                (1..=256)
                    .map(|h| {
                        let (mut re, mut im) = (4.0 / 9.0 / h as f64, 0.0);
                        for (multiple, start) in RATES.iter().zip(PHASES) {
                            let p = (start + multiple * rate * k as f64 / 256.0) % 1.0;
                            let delay = depth * (p - 0.5).abs();
                            re += libm::cos(-TAU * h as f64 * delay) / h as f64;
                            im += libm::sin(-TAU * h as f64 * delay) / h as f64;
                        }
                        (libm::sqrt(re * re + im * im), libm::atan2(im, re) / TAU)
                    })
                    .collect()
            })
            .collect()
    }

    /// Eight copies spaced evenly within 4 cents either way, their phases at random.
    fn spread_unison(frames: usize, seed: u64) -> Vec<Vec<(f64, f64)>> {
        let mut state = seed;
        let cents: Vec<f64> = (0..8).map(|i| -4.0 + 8.0 * i as f64 / 7.0).collect();
        let phases: Vec<f64> = (0..8)
            .map(|_| {
                state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                (state >> 11) as f64 / (1u64 << 53) as f64
            })
            .collect();
        unison(frames, &cents, &phases, false)
    }

    #[test]
    fn a_chorus_slides_broad_shapes_where_a_unison_flickers_harmonics_alone() {
        // Hyper's seven copies 0.43 periods deep (20 ms at the resample's F0) at 0.09 Hz, about a
        // cycle a table; eight unison copies 4 cents out at random phases.
        let sliding = history(&chorus(248, 0.43, 1.0));
        let flickering = history(&spread_unison(248, 7));
        for band in 3..6 {
            assert!(sliding.wobble[band].neighbours > 0.6, "{:?}", sliding.wobble);
            assert!(flickering.wobble[band].neighbours.abs() < 0.2, "{:?}", flickering.wobble);
        }
        // Twice as fast, the top band's level and phase step further from frame to frame, and
        // its wobble is quicker.
        let faster = history(&chorus(248, 0.43, 2.0));
        let (slow, fast) = (&sliding.wobble[5], &faster.wobble[5]);
        assert!(fast.step > 1.1 * slow.step && fast.phase > 1.1 * slow.phase && fast.rate > 1.1 * slow.rate, "{slow:?} {fast:?}");
        // A table stands nowhere from itself, near another unison like it, and far from a
        // chorus.
        assert_eq!(sliding.wobble_distance(&sliding), 0.0);
        let near = flickering.wobble_distance(&history(&spread_unison(248, 99)));
        let far = sliding.wobble_distance(&flickering);
        assert!(near < 0.5 && far > 1.2 && far > 3.0 * near, "{near} {far}");
        assert!(sliding.wobble_distance(&faster) > 0.8, "{}", sliding.wobble_distance(&faster));
    }

    #[test]
    fn a_still_table_does_not_wobble() {
        let still = history(&unison(64, &[0.0], &[0.0], false));
        for band in &still.wobble {
            assert!(band.depth < 1e-9 && band.step < 1e-9 && band.phase < 1e-9, "{band:?}");
            assert!(band.rate.is_nan() && band.neighbours.is_nan(), "{band:?}");
        }
    }

    fn close(a: f64, b: f64, within: f64) -> bool {
        (a - b).abs() <= within
    }

    #[test]
    fn a_still_saw_has_no_detune_full_coherence_and_falls_six_db_an_octave() {
        let h = history(&unison(64, &[0.0], &[0.0], false));
        assert!(close(h.detune, 0.0, 0.05), "{h:?}");
        assert!(h.coherence.iter().all(|&c| close(c, 1.0, 1e-9)), "{h:?}");
        assert!(close(h.lumpiness, 0.0, 0.15), "{h:?}");
        assert!(close(h.slope, -6.0, 0.4), "{h:?}");
        // A saw's power 1 / h^2: the fundamental 10 log10(6 / pi^2) of it, its odd share 3/4.
        assert!(close(h.fundamental, 10.0 * libm::log10(6.0 / (std::f64::consts::PI * std::f64::consts::PI)), 0.05), "{h:?}");
        assert!(close(h.odd, 0.75, 0.01), "{h:?}");
        assert_eq!(h.steps, None);
    }

    #[test]
    fn two_copies_apart_read_as_their_detune_and_one_off_pitch_as_a_centre() {
        // Two copies 5 cents either way: a root mean square of 5, centred.
        let h = history(&unison(248, &[-5.0, 5.0], &[0.1, 0.6], false));
        assert!(close(h.detune, 5.0, 0.25), "{h:?}");
        assert!(close(h.centre, 0.0, 0.1), "{h:?}");
        // Eight copies spaced evenly within 4 cents either way: sqrt(mean of squares).
        let cents: Vec<f64> = (0..8).map(|i| -4.0 + 8.0 * i as f64 / 7.0).collect();
        let phases: Vec<f64> = (0..8).map(|i| (i as f64 * 0.618_034) % 1.0).collect();
        let expected = libm::sqrt(cents.iter().map(|c| c * c).sum::<f64>() / 8.0);
        let h = history(&unison(248, &cents, &phases, false));
        assert!(close(h.detune, expected, 0.3), "{} against {expected}", h.detune);
        assert!(close(h.outermost(8), 4.0, 0.5), "{}", h.outermost(8));
        // One copy 2 cents flat: all centre.
        let h = history(&unison(248, &[-2.0], &[0.0], false));
        assert!(close(h.centre, -2.0, 0.1), "{h:?}");
        // The upper bands decorrelate faster than the lower.
        let h = history(&unison(248, &[-5.0, 5.0], &[0.1, 0.6], false));
        // (Past 128, 5 cents turns a harmonic most of a cycle a frame, and it comes round.)
        assert!(h.coherence[..4].windows(2).all(|pair| pair[1] < pair[0]), "{h:?}");
    }

    #[test]
    fn an_odd_table_is_all_odd_and_steps_are_found() {
        let h = history(&unison(64, &[3.0, -3.0], &[0.0, 0.3], true));
        assert!(close(h.odd, 1.0, 1e-9), "{h:?}");
        // Each frame held for four: the change is all at every fourth.
        let moving = unison(256, &[-20.0, 20.0], &[0.0, 0.5], false);
        let held: Vec<_> = (0..256).map(|k| moving[k / 4 * 4].clone()).collect();
        let h = history(&held);
        assert_eq!(h.steps.map(|s| s.0), Some(4), "{h:?}");
    }

    #[test]
    fn lumps_in_the_mean_spectrum_are_measured() {
        // A saw with every harmonic from 2 to 128 3 dB up or down at random: lumpiness near the
        // spread less what the neighbours' mean takes.
        let mut table = unison(16, &[0.0], &[0.0], false);
        let mut state = 12345u64;
        for h in 2..=256 {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let up = if state >> 63 == 1 { 3.0 } else { -3.0 };
            for frame in &mut table {
                frame[h - 1].0 *= libm::exp10(up / 20.0);
            }
        }
        let h = history(&table);
        assert!(h.lumpiness > 2.0 && h.lumpiness < 3.6, "{h:?}");
    }
}
