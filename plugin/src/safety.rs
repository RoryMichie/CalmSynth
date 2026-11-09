//! The instance's safety as the controller's safety dialog sets it (docs/engine/safety.md,
//! sections 4 and 5): whether the limiter limits, and the level tone, a sine whose pitch says how
//! loud the instance's output is (Rory, 9 November 2026: "a sine wave whose pitch rises with the
//! volume", "as you approached silence ... it would fade away", "if you went above 0, it would
//! wobble unhappily ... the speed of the wobble would tell you how badly you had clipped").
//!
//! The tone hears the final output before the limiter, the loudest of each block, and is never
//! itself heard by it. Its pitch is the level in dB laid straight onto semitones, 3 dB a
//! semitone: dB and semitones are both logarithms already, of amplitude and of frequency, so a
//! straight line between them keeps every ratio of amplitude the same interval wherever it
//! falls. From C4 at -36 dB to C5 at full scale: -18 dB is F sharp 4, -9 dB A4, -3 dB B4.
//! Under -36 dB it stays at C4 and fades, silent at -48 dB. Over full scale it wobbles from C5
//! to E5 and back, at 3 wobbles a second just over, twice as fast for every 6 dB over (every
//! doubling of the peak), at most 24 a second; the worst over is held for 0.75 s so that a
//! single blast is a wobble long enough to hear.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use calmsynth_protocol::Tone;

/// What the controller set, read by the audio thread at each block: the limiter on and the tone
/// off until it says otherwise.
#[derive(Debug)]
pub struct Settings {
    limiting: AtomicBool,
    tone: AtomicU8,
}

impl Default for Settings {
    fn default() -> Self {
        Self { limiting: AtomicBool::new(true), tone: AtomicU8::new(0) }
    }
}

impl Settings {
    pub fn set(&self, limiting: bool, tone: Tone) {
        self.limiting.store(limiting, Ordering::Relaxed);
        self.tone.store(
            match tone {
                Tone::Off => 0,
                Tone::Main => 1,
                Tone::Own => 2,
            },
            Ordering::Relaxed,
        );
    }

    pub fn limiting(&self) -> bool {
        self.limiting.load(Ordering::Relaxed)
    }

    pub fn tone(&self) -> Tone {
        match self.tone.load(Ordering::Relaxed) {
            1 => Tone::Main,
            2 => Tone::Own,
            _ => Tone::Off,
        }
    }
}

/// The level the tone is at its lowest pitch, C4, and the dB a semitone above it.
pub const LOWEST_DB: f32 = -36.0;
pub const DB_PER_SEMITONE: f32 = 3.0;
/// Where the tone has faded to nothing, under the lowest.
pub const SILENT_DB: f32 = -48.0;
/// How fast the level the tone follows falls when the output does, in dB a second; it rises at
/// once.
pub const FALL_DB_PER_SECOND: f32 = 24.0;
/// How long the worst over is held, wobbling, after the output was last over full scale.
pub const OVER_HELD_SECONDS: f32 = 0.75;
/// How loud the tone is, -18 dB.
pub const LEVEL: f32 = 0.125;

const C4: f64 = 261.625_565_300_598_6;
/// The time constant of the glide of the tone's pitch, its gain, and the wobble's depth.
const GLIDE_SECONDS: f64 = 0.01;
/// How far the wobble goes above C5, in semitones: to E5.
const WOBBLE_SEMITONES: f32 = 4.0;

/// Wobbles a second at `over` dB over full scale.
pub fn wobble_rate(over: f32) -> f32 {
    (3.0 * 2f32.powf(over / 6.0)).clamp(3.0, 24.0)
}

/// Semitones above C4 the tone sits at for a level in dB.
pub fn semitones(level: f32) -> f32 {
    ((level - LOWEST_DB) / DB_PER_SEMITONE).clamp(0.0, 12.0)
}

/// The tone's gain, from 0 to 1, for a level in dB.
pub fn fade(level: f32) -> f32 {
    ((level - SILENT_DB) / (LOWEST_DB - SILENT_DB)).clamp(0.0, 1.0)
}

/// The tone as it runs from block to block.
#[derive(Debug)]
pub struct LevelTone {
    /// The level followed, in dB.
    level: f32,
    /// The worst over held, in dB, and for how much longer, in seconds; 0 when not over.
    over: f32,
    over_left: f32,
    /// The sine's phase and the wobble's, in cycles.
    phase: f64,
    wobble: f64,
    /// The pitch in semitones above C4, the wobble's depth, and the gain, each gliding.
    pitch: f64,
    depth: f64,
    gain: f64,
}

impl Default for LevelTone {
    fn default() -> Self {
        Self { level: -200.0, over: 0.0, over_left: 0.0, phase: 0.0, wobble: 0.0, pitch: 0.0, depth: 0.0, gain: 0.0 }
    }
}

impl LevelTone {
    /// Writes a block of the tone into `out`, mono, at `rate`, for an output whose loudest
    /// sample before the limiter over the block was `peak`.
    pub fn run(&mut self, peak: f32, out: &mut [f32], rate: f64) {
        let seconds = out.len() as f32 / rate as f32;
        let heard = if peak > 0.0 && peak.is_finite() { 20.0 * peak.log10() } else { -200.0 };
        self.level = heard.max(self.level - FALL_DB_PER_SECOND * seconds).max(-200.0);
        if heard > 0.0 {
            self.over = if self.over_left > 0.0 { self.over.max(heard) } else { heard };
            self.over_left = OVER_HELD_SECONDS;
        } else {
            self.over_left = (self.over_left - seconds).max(0.0);
            if self.over_left == 0.0 {
                self.over = 0.0;
            }
        }
        let over = self.over_left > 0.0;
        let pitch_to = f64::from(if over { 12.0 } else { semitones(self.level) });
        let depth_to = if over { f64::from(WOBBLE_SEMITONES) } else { 0.0 };
        let gain_to = f64::from(fade(self.level));
        let wobble_step = if over { f64::from(wobble_rate(self.over)) / rate } else { 0.0 };
        let glide = 1.0 - (-1.0 / (GLIDE_SECONDS * rate)).exp();
        let tau = std::f64::consts::TAU;
        for sample in out.iter_mut() {
            self.pitch += (pitch_to - self.pitch) * glide;
            self.depth += (depth_to - self.depth) * glide;
            self.gain += (gain_to - self.gain) * glide;
            self.wobble = (self.wobble + wobble_step).fract();
            // From the bottom of the wobble, C5, up to E5 and back.
            let above = self.depth * 0.5 * (1.0 - (tau * self.wobble).cos());
            let frequency = C4 * ((self.pitch + above) / 12.0).exp2();
            self.phase = (self.phase + frequency / rate).fract();
            *sample = (f64::from(LEVEL) * self.gain * (tau * self.phase).sin()) as f32;
        }
        if !over {
            self.wobble = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// The tone's frequency over a stretch, by its zero crossings.
    fn frequency(out: &[f32]) -> f64 {
        let crossings = out.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        crossings as f64 * RATE / out.len() as f64
    }

    /// Runs the tone for `seconds` of blocks of 512 at a steady peak, and gives the last.
    fn steady(tone: &mut LevelTone, peak: f32, seconds: f64) -> Vec<f32> {
        let mut out = vec![0.0; 512];
        let mut all = Vec::new();
        for _ in 0..(seconds * RATE / 512.0) as usize {
            tone.run(peak, &mut out, RATE);
            all.extend_from_slice(&out);
        }
        all[all.len() - (0.25 * RATE) as usize..].to_vec()
    }

    #[test]
    fn the_level_is_laid_on_an_octave_three_db_a_semitone() {
        assert_eq!(semitones(0.0), 12.0);
        assert_eq!(semitones(-18.0), 6.0);
        assert_eq!(semitones(-36.0), 0.0);
        assert_eq!(semitones(-60.0), 0.0);
        assert_eq!(semitones(6.0), 12.0);
        assert_eq!(fade(-36.0), 1.0);
        assert_eq!(fade(-42.0), 0.5);
        assert_eq!(fade(-48.0), 0.0);
    }

    #[test]
    fn a_steady_output_is_a_steady_pitch() {
        for (db, hz) in [(-18.0f32, 369.99), (-9.0, 440.0), (-3.0, 493.88)] {
            let mut tone = LevelTone::default();
            let out = steady(&mut tone, 10f32.powf(db / 20.0), 1.0);
            let heard = frequency(&out);
            assert!((heard / hz - 1.0).abs() < 0.02, "{db} dB: {heard} Hz, not {hz}");
            let peak = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!((peak - LEVEL).abs() < 0.001, "{peak}");
        }
    }

    #[test]
    fn silence_fades_it_away_and_it_falls_at_its_rate() {
        let mut tone = LevelTone::default();
        steady(&mut tone, 1.0, 0.5);
        // 24 dB a second: a second on, gliding down from F sharp 4 to E4 at full level ...
        let falling = steady(&mut tone, 0.0, 1.0);
        let heard = frequency(&falling);
        assert!(heard > 325.0 && heard < 372.0, "{heard}");
        assert!(falling.iter().fold(0.0f32, |m, x| m.max(x.abs())) > 0.12);
        // ... and 48 dB down, two seconds on, silent.
        let out = steady(&mut tone, 0.0, 1.5);
        assert!(out.iter().all(|x| x.abs() < 1e-4));
        let mut tone = LevelTone::default();
        assert!(steady(&mut tone, 0.0, 0.5).iter().all(|x| *x == 0.0), "never heard, never sounds");
    }

    #[test]
    fn over_full_scale_it_wobbles_faster_the_further_over_and_is_held() {
        assert_eq!(wobble_rate(0.1), 3.0f32 * 2f32.powf(0.1 / 6.0));
        assert!((wobble_rate(6.0) - 6.0).abs() < 1e-4);
        assert!((wobble_rate(12.0) - 12.0).abs() < 1e-4);
        assert_eq!(wobble_rate(40.0), 24.0);
        let mut tone = LevelTone::default();
        // 12 dB over: 12 wobbles a second between C5 and E5, averaging about D5.
        let out = steady(&mut tone, 4.0, 1.0);
        let heard = frequency(&out);
        assert!(heard > 523.0 && heard < 660.0, "{heard}");
        // One block over, then quiet at -18 dB: still wobbling half a second on, and back on
        // F sharp 4 once the hold is past.
        let mut tone = LevelTone::default();
        let mut out = vec![0.0; 480];
        tone.run(2.0, &mut out, RATE);
        let held = steady(&mut tone, 10f32.powf(-18.0 / 20.0), 0.5);
        assert!(frequency(&held) > 523.0, "{}", frequency(&held));
        let after = steady(&mut tone, 10f32.powf(-18.0 / 20.0), 2.0);
        assert!((frequency(&after) / 369.99 - 1.0).abs() < 0.02, "{}", frequency(&after));
    }
}
