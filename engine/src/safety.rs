//! What keeps the engine's sound safe to hear, whatever the patch does (Rory, 21 October 2026:
//! some of the object-based kit's blows peaked 22 dB over full scale, enough to hurt hearing
//! where nothing after the plugin catches it).
//!
//! * **A limiter** on the final output, always on: both channels by one gain, which falls at once
//!   to what keeps the louder at full scale and comes back over [`RELEASE_SECONDS`]. It looks
//!   ahead at nothing, so it adds no latency, and it never touches a sound that stays under full
//!   scale. A sample that is not a number is made silence.
//! * **Telling the player** when the patch's own sound went over full scale, before the limiter,
//!   by how much at its loudest: [`GATHERED_SECONDS`] after it first goes over, the loudest in
//!   that time, so that a blast is told by its peak and not by the first chunk of its rise; then
//!   at most once in [`TOLD_EVERY_SECONDS`], the loudest since it was last told, so that one
//!   blast is one message and a loud patch is not a stream of them. Each stage's own level is not told, only the final output's (Rory).
//!
//! The limiter may be turned off, as the controller's safety dialog does ([`Safety::set_limiting`]):
//! the output is then the patch's own, over full scale as it may be, and is still told of, and
//! what is not a number is still made silence. The loudest the output was before the limiter is
//! kept for the plugin's level tone ([`Safety::take_peak`]).
//!
//! Tested below, and in testing/tests/safety.rs, a patch too loud limited and told of.

/// How long the limiter's gain takes to come most of the way back, in seconds: a time constant.
pub const RELEASE_SECONDS: f64 = 0.1;

/// How long after telling of the output going over full scale it is not told of again.
pub const TOLD_EVERY_SECONDS: f64 = 1.0;

/// How long the loudest is gathered for once the output first goes over, before it is told.
pub const GATHERED_SECONDS: f64 = 0.1;

/// What a reading reads where the output went over full scale; its value is the loudest peak in
/// dB over full scale, the same in both channels.
pub const OVER: &str = "over full scale";

/// The limiter's state and what is still to be told, carried from block to block.
#[derive(Debug)]
pub struct Safety {
    gain: f32,
    /// The loudest sample over full scale not yet told of; when it began to be gathered; and
    /// when it was last told.
    loudest: f32,
    gathering: Option<u64>,
    told_at: Option<u64>,
    /// Whether the limiter limits; off, only what is not a number is touched.
    limiting: bool,
    /// The loudest sample before the limiter since the peak was last taken.
    peak: f32,
}

impl Default for Safety {
    fn default() -> Self {
        Self { gain: 1.0, loudest: 0.0, gathering: None, told_at: None, limiting: true, peak: 0.0 }
    }
}

impl Safety {
    /// Turns the limiting on or off; on until turned off. Turned on again, it starts from no
    /// gain reduction, as the sound it last saw was not the one to come.
    pub fn set_limiting(&mut self, on: bool) {
        if on && !self.limiting {
            self.gain = 1.0;
        }
        self.limiting = on;
    }

    /// The loudest sample of either channel before the limiter since this was last asked, 0
    /// for silence; what is not a number is not counted.
    pub fn take_peak(&mut self) -> f32 {
        std::mem::take(&mut self.peak)
    }

    /// Limits `left` and `right`, the samples from `now`, at `rate` samples a second; and gives
    /// the loudest peak over full scale, in dB, where it is time to tell of it.
    pub fn limit(&mut self, left: &mut [f32], right: &mut [f32], rate: f64, now: u64) -> Option<f32> {
        let back = (1.0 - (-1.0 / (RELEASE_SECONDS * rate)).exp()) as f32;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if !l.is_finite() {
                *l = 0.0;
            }
            if !r.is_finite() {
                *r = 0.0;
            }
            let peak = l.abs().max(r.abs());
            self.loudest = self.loudest.max(peak);
            self.peak = self.peak.max(peak);
            if !self.limiting {
                continue;
            }
            let most = if peak > 1.0 { 1.0 / peak } else { 1.0 };
            self.gain = (self.gain + (1.0 - self.gain) * back).min(most);
            *l *= self.gain;
            *r *= self.gain;
        }
        if self.loudest <= 1.0 {
            self.loudest = 0.0;
            return None;
        }
        let hold = (TOLD_EVERY_SECONDS * rate) as u64;
        if self.told_at.is_some_and(|at| now.saturating_sub(at) < hold) {
            return None;
        }
        let end = now + left.len() as u64;
        let from = *self.gathering.get_or_insert(now);
        if end.saturating_sub(from) < (GATHERED_SECONDS * rate) as u64 {
            return None;
        }
        self.gathering = None;
        self.told_at = Some(now);
        let loudest = std::mem::take(&mut self.loudest);
        Some(20.0 * loudest.log10())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    #[test]
    fn what_stays_under_full_scale_is_untouched() {
        let mut safety = Safety::default();
        let mut left: Vec<f32> = (0..4800).map(|i| 0.99 * (i as f32 * 0.05).sin()).collect();
        let mut right = left.clone();
        let (was_left, was_right) = (left.clone(), right.clone());
        assert_eq!(safety.limit(&mut left, &mut right, RATE, 0), None);
        assert_eq!(left, was_left);
        assert_eq!(right, was_right);
    }

    #[test]
    fn a_blast_is_held_to_full_scale_told_once_and_let_go() {
        let mut safety = Safety::default();
        // A blow 22 dB over in the left channel alone, then quiet.
        let mut left = vec![0.5f32; 9600];
        left[100] = 12.6;
        let mut right = vec![0.5f32; 9600];
        let told = safety.limit(&mut left, &mut right, RATE, 0);
        assert!(told.is_some_and(|db| (db - 22.0).abs() < 0.1), "{told:?}");
        assert!(left.iter().chain(&right).all(|x| x.abs() <= 1.0));
        // Both channels by the one gain, which comes back.
        assert!((left[101] - right[101]).abs() < 1e-6 && right[101] < 0.1);
        // Two time constants on, most of the way.
        assert!(right[9599] > 0.4, "{}", right[9599]);
        // Again within the second it is not told; after it, the loudest since is, once gathered.
        let mut left = vec![2.0f32; 480];
        let mut right = vec![0.0f32; 480];
        assert_eq!(safety.limit(&mut left, &mut right, RATE, 9600), None);
        let mut left = vec![0.0f32; 4800];
        let mut right = vec![0.0f32; 4800];
        let told = safety.limit(&mut left, &mut right, RATE, 48_000);
        assert!(told.is_some_and(|db| (db - 6.02).abs() < 0.1), "{told:?}");
    }

    #[test]
    fn turned_off_it_tells_but_does_not_limit() {
        let mut safety = Safety::default();
        safety.set_limiting(false);
        let mut left = vec![0.5f32; 9600];
        left[100] = 4.0;
        left[200] = f32::NAN;
        let mut right = vec![0.5f32; 9600];
        let was_right = right.clone();
        let told = safety.limit(&mut left, &mut right, RATE, 0);
        assert!(told.is_some_and(|db| (db - 12.04).abs() < 0.1), "{told:?}");
        assert_eq!(left[100], 4.0);
        assert_eq!(left[200], 0.0);
        assert_eq!(right, was_right);
        assert_eq!(safety.take_peak(), 4.0);
        assert_eq!(safety.take_peak(), 0.0);
    }

    #[test]
    fn what_is_not_a_number_is_silence() {
        let mut safety = Safety::default();
        let mut left = vec![f32::NAN, f32::INFINITY, 0.5];
        let mut right = vec![0.0, f32::NEG_INFINITY, 0.5];
        safety.limit(&mut left, &mut right, RATE, 0);
        assert_eq!(left, [0.0, 0.0, 0.5]);
        assert_eq!(right, [0.0, 0.0, 0.5]);
    }
}
