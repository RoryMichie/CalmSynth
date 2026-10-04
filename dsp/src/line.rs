//! A delay line read at any delay of a sample or more, between samples by a cubic: what echoes,
//! choruses, flangers, combs, and reverbs are made of.

/// A delay line over storage made once, of a length a power of two.
///
/// A sample is pushed, then the line is read at so many samples before it: a delay of 1 is the
/// sample pushed before the newest, and a delay between whole numbers is read by the Catmull-Rom
/// cubic through the four samples around it, which passes through every sample, so that a whole
/// delay reads a sample exactly. A delay is held from 1 to the longest the line keeps.
pub struct Line {
    storage: Box<[f32]>,
    mask: usize,
    /// Where the newest sample is.
    newest: usize,
}

impl Line {
    /// How many samples of storage a line that keeps a delay of `longest` samples takes: a power
    /// of two, with room for the cubic's samples either side.
    pub fn storage_len(longest: usize) -> usize {
        (longest + 4).next_power_of_two()
    }

    /// A silent line that keeps delays up to `longest` samples, allocating
    /// [`Line::storage_len`] of `longest` samples of storage once.
    pub fn new(longest: usize) -> Self {
        let len = Self::storage_len(longest);
        Self {
            storage: vec![0.0; len].into_boxed_slice(),
            mask: len - 1,
            newest: 0,
        }
    }

    /// The longest delay it keeps, in samples.
    pub fn longest(&self) -> f32 {
        (self.storage.len() - 4) as f32
    }

    /// Becomes what `other` is, sample for sample, allocating nothing: `other` must keep as
    /// much as this.
    pub fn copy_from(&mut self, other: &Self) {
        self.storage.copy_from_slice(&other.storage);
        self.newest = other.newest;
    }

    /// Silence, as when it was made.
    pub fn clear(&mut self) {
        self.storage.fill(0.0);
    }

    #[inline(always)]
    pub fn push(&mut self, sample: f32) {
        self.newest = (self.newest + 1) & self.mask;
        self.storage[self.newest] = sample;
    }

    /// The sample `ago` samples before the newest, 0 being the newest.
    #[inline(always)]
    pub fn at(&self, ago: usize) -> f32 {
        self.storage[self.newest.wrapping_sub(ago) & self.mask]
    }

    /// What was pushed `delay` samples before the newest, held from 1 to the longest; between
    /// samples, the cubic through the four around it.
    #[inline(always)]
    pub fn read(&self, delay: f32) -> f32 {
        let delay = if delay.is_nan() {
            1.0
        } else {
            delay.clamp(1.0, self.longest())
        };
        let whole = delay as usize;
        let t = delay - whole as f32;
        let (p0, p1, p2, p3) = (
            self.at(whole - 1),
            self.at(whole),
            self.at(whole + 1),
            self.at(whole + 2),
        );
        p1 + 0.5
            * t
            * (p2 - p0 + t * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + t * (3.0 * (p1 - p2) + p3 - p0)))
    }

    /// As [`Line::read`], the delay in double precision: a delay of seconds at 48 kHz is millions
    /// of samples, where single precision keeps only an eighth of a sample, which a grain moving
    /// through a long buffer would hear as noise.
    #[inline(always)]
    pub fn read_far(&self, delay: f64) -> f32 {
        let delay = if delay.is_nan() {
            1.0
        } else {
            delay.clamp(1.0, f64::from(self.longest()))
        };
        let whole = delay as usize;
        let t = (delay - whole as f64) as f32;
        let (p0, p1, p2, p3) = (
            self.at(whole - 1),
            self.at(whole),
            self.at(whole + 1),
            self.at(whole + 2),
        );
        p1 + 0.5
            * t
            * (p2 - p0 + t * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + t * (3.0 * (p1 - p2) + p3 - p0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_delay_reads_the_sample_exactly() {
        let mut line = Line::new(100);
        for n in 0..50 {
            line.push(n as f32 * 0.37);
        }
        // The newest is 49; a delay of 5 is 44.
        assert_eq!(line.read(5.0), 44.0 * 0.37);
        assert_eq!(line.read(1.0), 48.0 * 0.37);
    }

    #[test]
    fn between_samples_a_straight_line_is_read_straight_and_a_sine_nearly() {
        let mut line = Line::new(100);
        for n in 0..50 {
            line.push(n as f32);
        }
        // The cubic through points on a line is the line.
        assert!((line.read(7.25) - (49.0 - 7.25)).abs() < 1e-4);
        let mut line = Line::new(100);
        let w = 2.0 * std::f64::consts::PI * 1000.0 / 48_000.0;
        for n in 0..60 {
            line.push((w * n as f64).sin() as f32);
        }
        let expected = (w * (59.0 - 10.5)).sin() as f32;
        assert!((line.read(10.5) - expected).abs() < 1e-3, "{}", line.read(10.5));
    }

    #[test]
    fn a_delay_is_held_to_what_the_line_keeps() {
        let mut line = Line::new(10);
        for n in 0..40 {
            line.push(n as f32);
        }
        assert_eq!(line.read(0.0), 38.0);
        assert_eq!(line.read(f32::NAN), 38.0);
        assert_eq!(line.read(1000.0), 39.0 - line.longest());
    }
}
