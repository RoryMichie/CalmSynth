//! A delay of a whole number of samples.

/// A delay of a whole number of samples, over storage supplied by the caller.
///
/// Writing and reading are separate, and each end counts its own samples from the start of the
/// stream. So the two ends need not move together within a span: the writer may put a whole span
/// in before the reader takes any of it out, and, where the delay is at least one sample, the
/// reader may take a sample out before the writer has put the matching one in. The second case is
/// what lets a connection close a cycle.
///
/// What is read before the stream is `delay` samples old is silence.
pub struct DelayRing {
    storage: Box<[f32]>,
    mask: u64,
    delay: u64,
    written: u64,
    read: u64,
}

impl DelayRing {
    /// The length of storage needed for a delay of `delay` samples where the writer is never more
    /// than `longest_span` samples ahead of the reader.
    pub fn storage_len(delay: usize, longest_span: usize) -> usize {
        (delay + longest_span).next_power_of_two()
    }

    /// Makes a ring over `storage`, whose length must come from [`DelayRing::storage_len`].
    pub fn new(storage: Box<[f32]>, delay: usize) -> Self {
        assert!(
            storage.len().is_power_of_two(),
            "the length of a ring's storage is a power of two"
        );
        assert!(storage.len() >= delay, "a ring's storage holds its delay");
        Self {
            mask: storage.len() as u64 - 1,
            storage,
            delay: delay as u64,
            written: 0,
            read: 0,
        }
    }

    pub fn delay(&self) -> usize {
        self.delay as usize
    }

    /// Starts the stream afresh: what is read next is silence, as it was when the ring was made.
    pub fn restart(&mut self) {
        self.written = 0;
        self.read = 0;
    }

    /// Puts the next samples of the stream in.
    pub fn write(&mut self, samples: &[f32]) {
        for &sample in samples {
            self.storage[(self.written & self.mask) as usize] = sample;
            self.written += 1;
        }
    }

    /// Takes the next samples of the delayed stream out into `samples`, as they were written, to
    /// the sign of a zero.
    pub fn read(&mut self, samples: &mut [f32]) {
        for sample in samples {
            *sample = if self.read >= self.delay {
                let at = self.read - self.delay;
                debug_assert!(at < self.written, "read before it was written");
                debug_assert!(
                    self.written - at <= self.storage.len() as u64,
                    "read after it was overwritten"
                );
                self.storage[(at & self.mask) as usize]
            } else {
                0.0
            };
            self.read += 1;
        }
    }

    /// Takes the next samples of the delayed stream out, adding each to what `sum` already holds.
    pub fn read_add(&mut self, sum: &mut [f32]) {
        for sum in sum {
            if self.read >= self.delay {
                let at = self.read - self.delay;
                debug_assert!(at < self.written, "read before it was written");
                debug_assert!(
                    self.written - at <= self.storage.len() as u64,
                    "read after it was overwritten"
                );
                *sum += self.storage[(at & self.mask) as usize];
            }
            self.read += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(delay: usize, longest_span: usize) -> DelayRing {
        let storage = vec![0.0; DelayRing::storage_len(delay, longest_span)];
        DelayRing::new(storage.into_boxed_slice(), delay)
    }

    fn ramp(from: usize, to: usize) -> Vec<f32> {
        (from..to).map(|n| n as f32 + 1.0).collect()
    }

    #[test]
    fn delays_by_the_number_of_samples_asked_for() {
        let mut ring = ring(5, 8);
        let mut out = Vec::new();
        for span in 0..10 {
            ring.write(&ramp(span * 8, span * 8 + 8));
            let mut sum = [0.0; 8];
            ring.read_add(&mut sum);
            out.extend(sum);
        }
        assert!(out[..5].iter().all(|&sample| sample == 0.0));
        assert_eq!(out[5..], ramp(0, 75)[..]);
    }

    #[test]
    fn a_delay_of_one_may_be_read_before_it_is_written() {
        let mut ring = ring(1, 1);
        let mut out = Vec::new();
        for sample in ramp(0, 20) {
            let mut sum = [0.0];
            ring.read_add(&mut sum);
            ring.write(&[sample]);
            out.push(sum[0]);
        }
        assert_eq!(out[0], 0.0);
        assert_eq!(out[1..], ramp(0, 19)[..]);
    }

    #[test]
    fn reading_adds_to_what_is_there() {
        let mut ring = ring(0, 4);
        ring.write(&[1.0, 2.0]);
        let mut sum = [10.0, 20.0];
        ring.read_add(&mut sum);
        assert_eq!(sum, [11.0, 22.0]);
    }

    #[test]
    fn reading_keeps_the_sign_of_a_zero() {
        let mut ring = DelayRing::new(
            vec![0.0; DelayRing::storage_len(1, 4)].into_boxed_slice(),
            1,
        );
        ring.write(&[-0.0, 1.0]);
        let mut samples = [7.0; 2];
        ring.read(&mut samples);
        assert_eq!(samples[0].to_bits(), 0.0f32.to_bits());
        assert_eq!(samples[1].to_bits(), (-0.0f32).to_bits());
    }
}
