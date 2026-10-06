//! CMA-ES, the covariance matrix adaptation evolution strategy, as Hansen's tutorial (2016,
//! "The CMA Evolution Strategy: A Tutorial") gives it with its default constants: a cloud of
//! candidates drawn about a mean, the mean moved toward the best of them, the cloud's size
//! following how far the mean travels, and its shape learning which directions pay, so that
//! parameters that must move together are moved together.

/// A small generator, SplitMix64, so that a fit with one seed is the same on every machine.
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in (0, 1).
    fn uniform(&mut self) -> f64 {
        ((self.next() >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }

    /// A standard normal, by Box and Muller.
    pub fn normal(&mut self) -> f64 {
        let (u, v) = (self.uniform(), self.uniform());
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }
}

/// The eigenvalues and eigenvectors of a symmetric matrix, by Jacobi's rotations: the vectors
/// are the columns of the second, `vectors[row][column]`.
pub fn eigen(matrix: &[Vec<f64>]) -> (Vec<f64>, Vec<Vec<f64>>) {
    let n = matrix.len();
    let mut a: Vec<Vec<f64>> = matrix.to_vec();
    let mut v: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| f64::from(u8::from(i == j))).collect()).collect();
    for _ in 0..100 {
        let off: f64 = (0..n).flat_map(|p| (p + 1..n).map(move |q| (p, q))).map(|(p, q)| a[p][q] * a[p][q]).sum();
        let diagonal: f64 = (0..n).map(|i| a[i][i] * a[i][i]).sum();
        if off <= 1e-30 * diagonal.max(1e-300) {
            break;
        }
        for p in 0..n {
            for q in p + 1..n {
                if a[p][q].abs() < 1e-300 {
                    continue;
                }
                // The rotation that clears a[p][q]: t = tan of its angle, the smaller root of
                // t^2 + 2 theta t - 1 = 0.
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for row in a.iter_mut() {
                    let (kp, kq) = (row[p], row[q]);
                    row[p] = c * kp - s * kq;
                    row[q] = s * kp + c * kq;
                }
                for k in 0..n {
                    let (pk, qk) = (a[p][k], a[q][k]);
                    a[p][k] = c * pk - s * qk;
                    a[q][k] = s * pk + c * qk;
                }
                for row in v.iter_mut() {
                    let (kp, kq) = (row[p], row[q]);
                    row[p] = c * kp - s * kq;
                    row[q] = s * kp + c * kq;
                }
            }
        }
    }
    ((0..n).map(|i| a[i][i]).collect(), v)
}

/// Why a search stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// So many evaluations, as asked.
    Budget,
    /// The cloud has shrunk below the tolerance in every direction.
    Settled,
    /// The best of each generation has not moved for many generations.
    Still,
    /// A candidate met the target exactly.
    Exact,
    /// Told to stop.
    Asked,
}

/// What a generation came to, for progress.
pub struct Generation<'a> {
    pub number: usize,
    pub evaluations: usize,
    pub best: f64,
    /// The cloud's size: the mean's step times the root of the covariance's largest eigenvalue.
    pub spread: f64,
    /// Where the cloud's middle is now, coordinate by coordinate.
    pub mean: &'a [f64],
    /// How far the cloud spreads along each coordinate: the step times the root of the
    /// covariance's diagonal.
    pub spreads: Vec<f64>,
    /// The best candidate met so far.
    pub best_at: &'a [f64],
    /// This generation's candidates and their values.
    pub candidates: &'a [Vec<f64>],
    pub values: &'a [f64],
}

pub struct Found {
    pub best: Vec<f64>,
    /// The best value met, beyond the range's cost and all.
    pub value: f64,
    pub evaluations: usize,
    pub stopped: Stopped,
}

#[derive(Clone)]
pub struct Options {
    /// The cloud's starting size, in the coordinates' own units.
    pub sigma: f64,
    /// The most evaluations.
    pub budget: usize,
    /// Candidates a generation; 4 + 3 ln n where none is given.
    pub population: Option<usize>,
    pub seed: u64,
    /// Stops where the cloud is smaller than this in every direction.
    pub tolerance: f64,
    /// How far the cloud first spreads along each coordinate, as a share of `sigma`; alike
    /// where none is given.
    pub scales: Option<Vec<f64>>,
    /// Stopped from outside: checked after every generation.
    pub stop: Option<&'static std::sync::atomic::AtomicBool>,
}

/// The default number of candidates a generation for n coordinates.
pub fn population(n: usize) -> usize {
    4 + (3.0 * (n as f64).ln()).floor() as usize
}

/// Minimises `evaluate`, which is given a generation's candidates at once, so that it can
/// measure them side by side, and answers each with its value.
pub fn minimise(
    start: &[f64],
    options: &Options,
    mut evaluate: impl FnMut(&[Vec<f64>]) -> Vec<f64>,
    mut progress: impl FnMut(&Generation),
) -> Found {
    let n = start.len();
    let nf = n as f64;
    let lambda = options.population.unwrap_or_else(|| population(n)).max(2);
    let mu = lambda / 2;
    let raw: Vec<f64> = (1..=mu).map(|i| ((lambda as f64 + 1.0) / 2.0).ln() - (i as f64).ln()).collect();
    let total: f64 = raw.iter().sum();
    let weights: Vec<f64> = raw.iter().map(|w| w / total).collect();
    let mu_eff = 1.0 / weights.iter().map(|w| w * w).sum::<f64>();
    let c_sigma = (mu_eff + 2.0) / (nf + mu_eff + 5.0);
    let d_sigma = 1.0 + 2.0 * (((mu_eff - 1.0) / (nf + 1.0)).sqrt() - 1.0).max(0.0) + c_sigma;
    let c_c = (4.0 + mu_eff / nf) / (nf + 4.0 + 2.0 * mu_eff / nf);
    let c_1 = 2.0 / ((nf + 1.3).powi(2) + mu_eff);
    let c_mu = (1.0 - c_1).min(2.0 * (mu_eff - 2.0 + 1.0 / mu_eff) / ((nf + 2.0).powi(2) + mu_eff));
    // The expected length of a standard normal vector of n.
    let chi_n = nf.sqrt() * (1.0 - 1.0 / (4.0 * nf) + 1.0 / (21.0 * nf * nf));

    let mut random = Random::new(options.seed);
    let mut mean = start.to_vec();
    let mut sigma = options.sigma;
    // A spread of its own along each coordinate, where given, is the covariance's diagonal.
    let first: Vec<f64> = options.scales.clone().filter(|s| s.len() == n).unwrap_or_else(|| vec![1.0; n]);
    let mut covariance: Vec<Vec<f64>> = (0..n)
        .map(|i| (0..n).map(|j| if i == j { first[i] * first[i] } else { 0.0 }).collect())
        .collect();
    let mut basis: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| f64::from(u8::from(i == j))).collect()).collect();
    let mut scales = first.clone();
    let (mut p_sigma, mut p_c) = (vec![0.0; n], vec![0.0; n]);
    let mut best = (start.to_vec(), f64::INFINITY);
    let mut evaluations = 0;
    let mut history: Vec<f64> = Vec::new();
    let still_after = 10 + (30.0 * nf / lambda as f64).ceil() as usize;

    for generation in 0.. {
        // Draw: y = B D z, x = m + sigma y.
        let steps: Vec<Vec<f64>> = (0..lambda)
            .map(|_| {
                let z: Vec<f64> = (0..n).map(|_| random.normal()).collect();
                (0..n).map(|i| (0..n).map(|j| basis[i][j] * scales[j] * z[j]).sum()).collect()
            })
            .collect();
        let candidates: Vec<Vec<f64>> = steps
            .iter()
            .map(|y| mean.iter().zip(y).map(|(m, y)| m + sigma * y).collect())
            .collect();
        let values: Vec<f64> = evaluate(&candidates)
            .into_iter()
            .map(|v| if v.is_nan() { f64::INFINITY } else { v })
            .collect();
        evaluations += lambda;
        let mut order: Vec<usize> = (0..lambda).collect();
        order.sort_by(|&a, &b| values[a].total_cmp(&values[b]));
        if values[order[0]] < best.1 {
            best = (candidates[order[0]].clone(), values[order[0]]);
        }

        // The mean moves by the weighted step of the best mu.
        let y_w: Vec<f64> = (0..n).map(|i| (0..mu).map(|k| weights[k] * steps[order[k]][i]).sum()).collect();
        for i in 0..n {
            mean[i] += sigma * y_w[i];
        }
        // C^(-1/2) y_w = B D^-1 B^T y_w.
        let bt_y: Vec<f64> = (0..n).map(|j| (0..n).map(|i| basis[i][j] * y_w[i]).sum::<f64>() / scales[j]).collect();
        let whitened: Vec<f64> = (0..n).map(|i| (0..n).map(|j| basis[i][j] * bt_y[j]).sum()).collect();
        let a = (c_sigma * (2.0 - c_sigma) * mu_eff).sqrt();
        for i in 0..n {
            p_sigma[i] = (1.0 - c_sigma) * p_sigma[i] + a * whitened[i];
        }
        let p_sigma_length = p_sigma.iter().map(|p| p * p).sum::<f64>().sqrt();
        let h_sigma = p_sigma_length / (1.0 - (1.0 - c_sigma).powi(2 * (generation as i32 + 1))).sqrt()
            < (1.4 + 2.0 / (nf + 1.0)) * chi_n;
        let h = f64::from(u8::from(h_sigma));
        let b = (c_c * (2.0 - c_c) * mu_eff).sqrt();
        for i in 0..n {
            p_c[i] = (1.0 - c_c) * p_c[i] + h * b * y_w[i];
        }
        let lost = (1.0 - h) * c_c * (2.0 - c_c);
        for i in 0..n {
            for j in 0..=i {
                let rank_mu: f64 = (0..mu).map(|k| weights[k] * steps[order[k]][i] * steps[order[k]][j]).sum();
                let value = (1.0 - c_1 - c_mu) * covariance[i][j]
                    + c_1 * (p_c[i] * p_c[j] + lost * covariance[i][j])
                    + c_mu * rank_mu;
                covariance[i][j] = value;
                covariance[j][i] = value;
            }
        }
        sigma *= ((c_sigma / d_sigma) * (p_sigma_length / chi_n - 1.0)).exp();
        let (values_c, vectors) = eigen(&covariance);
        scales = values_c.iter().map(|v| v.max(1e-20).sqrt()).collect();
        basis = vectors;

        let spread = sigma * scales.iter().copied().fold(0.0, f64::max);
        progress(&Generation {
            number: generation + 1,
            evaluations,
            best: best.1,
            spread,
            mean: &mean,
            spreads: (0..n).map(|i| sigma * covariance[i][i].max(0.0).sqrt()).collect(),
            best_at: &best.0,
            candidates: &candidates,
            values: &values,
        });
        history.push(values[order[0]]);
        let stopped = if best.1 <= 0.0 {
            Some(Stopped::Exact)
        } else if options.stop.is_some_and(|s| s.load(std::sync::atomic::Ordering::Relaxed)) {
            Some(Stopped::Asked)
        } else if spread < options.tolerance {
            Some(Stopped::Settled)
        } else if history.len() > still_after && {
            let recent = &history[history.len() - still_after..];
            let high = recent.iter().copied().fold(f64::MIN, f64::max);
            let low = recent.iter().copied().fold(f64::MAX, f64::min);
            high - low < 1e-9 * best.1.abs().max(1e-12)
        } {
            Some(Stopped::Still)
        } else if evaluations + lambda > options.budget {
            Some(Stopped::Budget)
        } else {
            None
        };
        if let Some(stopped) = stopped {
            return Found {
                best: best.0,
                value: best.1,
                evaluations,
                stopped,
            };
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eigen_takes_a_symmetric_matrix_apart() {
        let m = vec![vec![4.0, 1.0, 0.5], vec![1.0, 3.0, 0.2], vec![0.5, 0.2, 1.0]];
        let (values, vectors) = eigen(&m);
        for k in 0..3 {
            for i in 0..3 {
                let mv: f64 = (0..3).map(|j| m[i][j] * vectors[j][k]).sum();
                assert!((mv - values[k] * vectors[i][k]).abs() < 1e-10, "{values:?}");
            }
        }
    }

    fn options(budget: usize) -> Options {
        Options {
            sigma: 0.5,
            budget,
            population: None,
            seed: 1,
            tolerance: 1e-9,
            scales: None,
            stop: None,
        }
    }

    #[test]
    fn a_bowl_is_found_to_its_bottom() {
        let aim = [0.3, -1.2, 2.0, 0.7, 0.0];
        let found = minimise(
            &[0.0; 5],
            &options(20_000),
            |xs| xs.iter().map(|x| x.iter().zip(&aim).map(|(x, a)| (x - a) * (x - a)).sum()).collect(),
            |_| {},
        );
        for (x, a) in found.best.iter().zip(&aim) {
            assert!((x - a).abs() < 1e-4, "{:?}", found.best);
        }
        assert_eq!(found.stopped, Stopped::Settled);
    }

    #[test]
    fn a_narrow_curved_valley_is_followed() {
        // Rosenbrock's, in four: its least at (1, 1, 1, 1), at the end of a bending valley that
        // only a cloud that learns its shape follows quickly.
        let rosenbrock = |x: &[f64]| -> f64 {
            x.windows(2).map(|w| 100.0 * (w[1] - w[0] * w[0]).powi(2) + (1.0 - w[0]).powi(2)).sum()
        };
        let found = minimise(&[-1.0, 0.0, 0.5, -0.5], &options(40_000), |xs| xs.iter().map(|x| rosenbrock(x)).collect(), |_| {});
        assert!(found.value < 1e-8, "{} after {}", found.value, found.evaluations);
        assert!(found.evaluations < 20_000, "{}", found.evaluations);
    }

    #[test]
    fn a_coordinate_held_surer_starts_narrower() {
        let mut widths = (0.0, 0.0);
        let opts = Options { scales: Some(vec![1.0, 0.1]), population: Some(400), ..options(400) };
        minimise(&[0.0, 0.0], &opts, |xs| xs.iter().map(|x| x[0] * x[0] + x[1] * x[1]).collect(), |g| {
            if g.number == 1 {
                let width = |i: usize| (g.candidates.iter().map(|c| c[i] * c[i]).sum::<f64>() / g.candidates.len() as f64).sqrt();
                widths = (width(0), width(1));
            }
        });
        let ratio = widths.1 / widths.0;
        assert!((ratio - 0.1).abs() < 0.02, "{widths:?}");
    }

    #[test]
    fn one_seed_finds_the_same() {
        let f = |xs: &[Vec<f64>]| xs.iter().map(|x| (x[0] - 0.2).powi(2) + (x[1] + 0.4).abs()).collect();
        let a = minimise(&[0.0, 0.0], &options(500), f, |_| {});
        let b = minimise(&[0.0, 0.0], &options(500), f, |_| {});
        assert_eq!(a.best, b.best);
    }
}
