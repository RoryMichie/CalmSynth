//! The eigenvalues and eigenvectors of a small complex matrix, for the strings of one note joined
//! at the bridge (crate::piano::strings).
//!
//! The matrix is first brought to an upper triangle by the QR algorithm, a unitary Q with A = Q T
//! Q^H: each step takes a shift mu from the trailing two by two (Wilkinson's, the one of its two
//! eigenvalues nearer the last diagonal entry), factors A - mu I into a unitary and a triangle
//! by plane rotations, and multiplies them back the other way round, which is a similarity; the
//! last row's entries off the diagonal fall to nothing, the last diagonal entry is then an
//! eigenvalue, and the work goes on with the matrix one smaller. The matrices here are at most six
//! by six, so nothing is done to save arithmetic: the rotations are applied to the whole matrix.
//!
//! The eigenvectors are the triangle's own, by substitution upward, turned by Q. The matrix of
//! strings is symmetric (not Hermitian), so its eigenvectors are orthogonal without conjugating,
//! v_j^T v_k = 0, and each is scaled so that v^T v = 1: then the matrix of them, V, has V^T for its
//! inverse, which is what puts a force onto the modes and reads the strings back from them.
//! Where two eigenvalues and their vectors run together (a defective matrix, which two strings
//! tuned and coupled exactly so can make), v^T v is nothing and there is no such scaling;
//! [`symmetric`] then says so, and the caller moves the strings a hair apart.

// Matrices and lists side by side are clearer by their indices.
#![allow(clippy::needless_range_loop)]

use std::ops::{Add, Div, Mul, Neg, Sub};

/// The largest matrix worked: three strings, each moving two ways.
pub const MOST: usize = 6;

/// A complex number in double precision.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}

impl Complex {
    pub const ZERO: Self = Self { re: 0.0, im: 0.0 };
    pub const ONE: Self = Self { re: 1.0, im: 0.0 };
    pub const I: Self = Self { re: 0.0, im: 1.0 };

    pub const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    pub fn conj(self) -> Self {
        Self { re: self.re, im: -self.im }
    }

    /// The square of its size.
    pub fn norm(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    pub fn abs(self) -> f64 {
        self.norm().sqrt()
    }

    pub fn scale(self, by: f64) -> Self {
        Self { re: self.re * by, im: self.im * by }
    }

    /// The square root with a real part of 0 or more.
    pub fn sqrt(self) -> Self {
        let size = self.abs();
        if size == 0.0 {
            return Self::ZERO;
        }
        let re = ((size + self.re.abs()) * 0.5).sqrt();
        let im = self.im / (2.0 * re);
        if self.re >= 0.0 { Self { re, im } } else { Self { re: im.abs(), im: if self.im < 0.0 { -re } else { re } } }
    }

    pub fn is_finite(self) -> bool {
        self.re.is_finite() && self.im.is_finite()
    }
}

impl Add for Complex {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self { re: self.re + other.re, im: self.im + other.im }
    }
}

impl Sub for Complex {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self { re: self.re - other.re, im: self.im - other.im }
    }
}

impl Mul for Complex {
    type Output = Self;
    fn mul(self, other: Self) -> Self {
        Self { re: self.re * other.re - self.im * other.im, im: self.re * other.im + self.im * other.re }
    }
}

impl Div for Complex {
    type Output = Self;
    fn div(self, other: Self) -> Self {
        let under = other.norm();
        let over = self * other.conj();
        Self { re: over.re / under, im: over.im / under }
    }
}

impl Neg for Complex {
    type Output = Self;
    fn neg(self) -> Self {
        Self { re: -self.re, im: -self.im }
    }
}

/// A matrix of up to [`MOST`] rows and columns; only the first n of each are used.
pub type Matrix = [[Complex; MOST]; MOST];

/// The matrix of nothing.
pub const NOTHING: Matrix = [[Complex::ZERO; MOST]; MOST];

fn identity() -> Matrix {
    let mut m = NOTHING;
    for (k, row) in m.iter_mut().enumerate() {
        row[k] = Complex::ONE;
    }
    m
}

/// The sum of the sizes of every entry of the first `n` rows and columns: the scale against
/// which an entry is as good as nothing.
fn scale_of(a: &Matrix, n: usize) -> f64 {
    let mut sum = 0.0;
    for row in a.iter().take(n) {
        for entry in row.iter().take(n) {
            sum += entry.abs();
        }
    }
    sum
}

/// Brings the first `n` rows and columns of `a` to an upper triangle, T, in place, and gives the
/// unitary Q with a = Q T Q^H; nothing where the steps did not settle, which for these matrices
/// has not been seen.
fn schur(a: &mut Matrix, n: usize) -> Option<Matrix> {
    let mut q = identity();
    let scale = scale_of(a, n).max(f64::MIN_POSITIVE);
    let mut size = n;
    let mut steps = 0;
    while size > 1 {
        let last = size - 1;
        let off: f64 = (0..last).map(|j| a[last][j].abs()).sum();
        if off <= 1e-15 * scale {
            for j in 0..last {
                a[last][j] = Complex::ZERO;
            }
            size -= 1;
            steps = 0;
            continue;
        }
        steps += 1;
        if steps > 200 {
            return None;
        }
        // Wilkinson's shift; every tenth step one that is not, which frees a step that goes round.
        let (p, q_, r, s) = (a[last - 1][last - 1], a[last - 1][last], a[last][last - 1], a[last][last]);
        let half = (p - s).scale(0.5);
        let root = (half * half + q_ * r).sqrt();
        let (plus, minus) = (s + half + root, s + half - root);
        let mut mu = if (plus - s).norm() <= (minus - s).norm() { plus } else { minus };
        if steps % 10 == 0 {
            mu = mu + Complex::new(a[last][last - 1].abs(), 0.5 * a[last][last - 1].abs());
        }
        // The rotations that bring a - mu I, in its first `size` rows and columns, to a
        // triangle, multiplied together: g (a - mu I) = R.
        let mut b = *a;
        for (k, row) in b.iter_mut().enumerate().take(size) {
            row[k] = row[k] - mu;
        }
        let mut g = identity();
        for column in 0..size - 1 {
            for row in column + 1..size {
                let (x, y) = (b[column][column], b[row][column]);
                let length = (x.norm() + y.norm()).sqrt();
                if y.norm() == 0.0 || length == 0.0 {
                    continue;
                }
                let (c, s) = (x.scale(1.0 / length), y.scale(1.0 / length));
                // Rows `column` and `row` become c^* top + s^* bottom, and -s top + c bottom.
                for matrix in [&mut b, &mut g] {
                    for k in 0..MOST {
                        let (top, bottom) = (matrix[column][k], matrix[row][k]);
                        matrix[column][k] = c.conj() * top + s.conj() * bottom;
                        matrix[row][k] = c * bottom - s * top;
                    }
                }
            }
        }
        // a' = g a g^H and Q' = Q g^H, over the whole matrix, so that what lies beside the part
        // being worked is carried with it.
        *a = multiply(&multiply(&g, a, n), &adjoint(&g, n), n);
        q = multiply(&q, &adjoint(&g, n), n);
    }
    Some(q)
}

fn multiply(a: &Matrix, b: &Matrix, n: usize) -> Matrix {
    let mut out = NOTHING;
    for i in 0..n {
        for j in 0..n {
            let mut sum = Complex::ZERO;
            for k in 0..n {
                sum = sum + a[i][k] * b[k][j];
            }
            out[i][j] = sum;
        }
    }
    out
}

fn adjoint(a: &Matrix, n: usize) -> Matrix {
    let mut out = identity();
    for i in 0..n {
        for j in 0..n {
            out[i][j] = a[j][i].conj();
        }
    }
    out
}

/// What [`symmetric`] gives: the eigenvalues, and with each the eigenvector, the column
/// `vectors[..][j]`, scaled so that v^T v = 1.
#[derive(Clone, Copy, Debug)]
pub struct Eigen {
    pub values: [Complex; MOST],
    pub vectors: Matrix,
}

/// The eigenvalues and eigenvectors of the first `n` rows and columns of the complex symmetric
/// matrix `a`, the vectors scaled so that v^T v = 1; or nothing where the matrix is too near
/// defective for that, or is not made of numbers. What is given has been checked: a v = lambda v
/// and V V^T = I, each to a part in a million of the matrix's scale.
pub fn symmetric(a: &Matrix, n: usize) -> Option<Eigen> {
    let n = n.clamp(1, MOST);
    if !a.iter().take(n).all(|row| row.iter().take(n).all(|entry| entry.is_finite())) {
        return None;
    }
    let mut t = *a;
    let q = schur(&mut t, n)?;
    let scale = scale_of(a, n).max(f64::MIN_POSITIVE);
    let mut eigen = Eigen { values: [Complex::ZERO; MOST], vectors: NOTHING };
    for k in 0..n {
        let lambda = t[k][k];
        eigen.values[k] = lambda;
        // The triangle's own vector for its kth diagonal entry: 1 at k, nothing below, and
        // upward by substitution.
        let mut x = [Complex::ZERO; MOST];
        x[k] = Complex::ONE;
        for i in (0..k).rev() {
            let mut sum = Complex::ZERO;
            for j in i + 1..=k {
                sum = sum + t[i][j] * x[j];
            }
            let under = t[i][i] - lambda;
            if under.abs() <= 1e-13 * scale {
                return None;
            }
            x[i] = -sum / under;
        }
        let mut v = [Complex::ZERO; MOST];
        for (i, entry) in v.iter_mut().enumerate().take(n) {
            for (j, &part) in x.iter().enumerate().take(k + 1) {
                *entry = *entry + q[i][j] * part;
            }
        }
        let (mut squared, mut size) = (Complex::ZERO, 0.0);
        for &entry in v.iter().take(n) {
            squared = squared + entry * entry;
            size += entry.norm();
        }
        // Near a defective matrix the vector is all but orthogonal to itself.
        if squared.abs() <= 1e-6 * size {
            return None;
        }
        let by = Complex::ONE / squared.sqrt();
        for i in 0..n {
            eigen.vectors[i][k] = v[i] * by;
        }
    }
    // Checked, as a matrix this small costs nothing to check.
    for k in 0..n {
        for i in 0..n {
            let mut sum = Complex::ZERO;
            for j in 0..n {
                sum = sum + a[i][j] * eigen.vectors[j][k];
            }
            if (sum - eigen.values[k] * eigen.vectors[i][k]).abs() > 1e-6 * scale {
                return None;
            }
        }
    }
    for i in 0..n {
        for j in 0..n {
            let mut sum = Complex::ZERO;
            for k in 0..n {
                sum = sum + eigen.vectors[i][k] * eigen.vectors[j][k];
            }
            let wanted = if i == j { Complex::ONE } else { Complex::ZERO };
            if (sum - wanted).abs() > 1e-6 {
                return None;
            }
        }
    }
    Some(eigen)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Complex, b: Complex, within: f64) -> bool {
        (a - b).abs() <= within
    }

    #[test]
    fn a_square_root_squared_is_the_number() {
        for (re, im) in [(4.0, 0.0), (-4.0, 0.0), (0.0, 2.0), (3.0, -4.0), (-3.0, 4.0), (-1.0, -1e-9)] {
            let z = Complex::new(re, im);
            let root = z.sqrt();
            assert!(close(root * root, z, 1e-12), "{z:?}: {root:?}");
            assert!(root.re >= 0.0);
        }
    }

    /// Two strings alike, joined by a bridge that takes sound: together they fall twice as
    /// fast as one alone would, and against one another not at all.
    #[test]
    fn two_strings_alike_ring_together_and_against() {
        let (w, loss, bridge) = (1000.0, 0.5, 2.0);
        let mut a = NOTHING;
        for i in 0..2 {
            for j in 0..2 {
                a[i][j] = Complex::new(-bridge, 0.0);
            }
            a[i][i] = a[i][i] + Complex::new(-loss, w);
        }
        let eigen = symmetric(&a, 2).expect("not defective");
        let mut rates: Vec<f64> = (0..2).map(|k| -eigen.values[k].re).collect();
        rates.sort_by(f64::total_cmp);
        assert!((rates[0] - loss).abs() < 1e-9 && (rates[1] - (loss + 2.0 * bridge)).abs() < 1e-9, "{rates:?}");
        // The fast one moves both strings alike, the slow one against one another.
        for k in 0..2 {
            let (top, bottom) = (eigen.vectors[0][k], eigen.vectors[1][k]);
            let together = (-eigen.values[k].re - loss) > bridge;
            let sum = if together { top - bottom } else { top + bottom };
            assert!(sum.abs() < 1e-9, "{top:?} {bottom:?}");
        }
    }

    /// Six by six, as three strings moving two ways are, out of tune with one another and
    /// joined by a bridge that both takes sound and shifts it: checked inside, and the
    /// eigenvalues add up to the diagonal's sum.
    #[test]
    fn three_strings_two_ways_are_found_and_checked() {
        let mut a = NOTHING;
        let bridge = [[Complex::new(1.3, 0.4), Complex::new(0.2, -0.1)], [Complex::new(0.2, -0.1), Complex::new(0.1, 0.05)]];
        for string in 0..3 {
            for way in 0..2 {
                for other in 0..3 {
                    for other_way in 0..2 {
                        a[2 * string + way][2 * other + other_way] = -bridge[way][other_way];
                    }
                }
                let at = 2 * string + way;
                let detune = [0.0, 1.7, -2.3][string] + [0.0, 0.6][way];
                a[at][at] = a[at][at] + Complex::new(-0.3, 1650.0 + detune);
            }
        }
        let eigen = symmetric(&a, 6).expect("not defective");
        let (mut sum, mut trace) = (Complex::ZERO, Complex::ZERO);
        for k in 0..6 {
            sum = sum + eigen.values[k];
            trace = trace + a[k][k];
            // Nothing grows: every mode falls.
            assert!(eigen.values[k].re < 0.0, "{:?}", eigen.values[k]);
        }
        assert!(close(sum, trace, 1e-8), "{sum:?} {trace:?}");
    }

    /// Two strings tuned and coupled so that their modes run together have no such vectors,
    /// and that is said, not got wrong.
    #[test]
    fn a_defective_matrix_is_refused() {
        // [[i w - g, -g], [-g, i (w + 2 g) - g]]... the textbook's: detuned by twice the coupling,
        // with a coupling that only takes sound.
        let g = 1.0;
        let mut a = NOTHING;
        a[0][0] = Complex::new(-g, 100.0 - g);
        a[1][1] = Complex::new(-g, 100.0 + g);
        a[0][1] = Complex::new(-g, 0.0);
        a[1][0] = Complex::new(-g, 0.0);
        assert!(symmetric(&a, 2).is_none());
        let mut nan = NOTHING;
        nan[0][0] = Complex::new(f64::NAN, 0.0);
        assert!(symmetric(&nan, 1).is_none());
    }
}
