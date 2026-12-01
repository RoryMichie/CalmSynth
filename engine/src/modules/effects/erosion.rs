//! The erosion: the sound read from a very short delay line whose delay is moved at audio rate, by
//! filtered noise, a sine, or another sound. It is Ableton's Erosion, with four more modes, key
//! tracking, and a mix added. Moving the delay is phase modulation of whatever passes through: a
//! partial at f hertz, its delay moved by a sine of F hertz reaching `amount` seconds either way,
//! becomes
//!
//! ```text
//! sin(2 pi f (t - d(t))),  d(t) = amount (2 + m(t)),  m(t) = sin(2 pi F t)
//!   = sum over n of J_n(beta) sin(2 pi (f - n F) t - 4 pi f amount),  beta = 2 pi f amount
//! ```
//!
//! so sidebands F apart whose depth, beta, rises with the partial's own frequency: the top of a
//! sound is worn away long before its bass. Moved by noise, each partial is smeared into a band of
//! noise instead.
//!
//! Each sample, for each channel:
//!
//! ```text
//! push(x)
//! m     = the modulator, times the drive where it is sound, held from -2 to 2
//! delay = 1 + amount (2 + m) rate / 1000        samples; the amount in milliseconds
//! wet   = read(delay)                           the line's cubic, or a straight line when rough
//! out   = x (1 - mix) + wet mix
//! ```
//!
//! The delay rests at twice the amount, so that a modulator may reach twice its usual size before
//! the delay stops at nothing: the wet sound is that much late, at most 20 ms, which is not
//! reported as latency.
//!
//! In the input, self, and feedback modes the modulator is sound, and how far it moves the delay
//! is by how loud it is: after the voice sum, at a quarter, two sines fed back could not be brought
//! to more than a dull buzz at any amount it then had (Rory, 2 December 2026: "even at its maximum setting it seems quite
//! tame"). The drive, in dB, is a gain on that sound before it is held, so a quiet sound can be
//! driven to the whole of the swing, and past it into the hold, which squares the modulator off.
//!
//! The modulators:
//!
//! * **noise**, and **wide noise** with noise of its own for each channel: white noise through the
//!   state-variable band pass (calmsynth_dsp::svf) at the frequency, `width` octaves wide, its
//!   damping k = 2 sinh(ln 2 / 2 * width). The band is brought to a sine's loudness, a root mean
//!   square of 1 / sqrt(2), so that the amount means the same in every mode and at every
//!   frequency and width. White noise of variance 1/3 through that band pass has exactly
//!   alpha / (1 + alpha) of its variance left, alpha = g k / (1 + g^2), g = tan(pi f / rate):
//!   the band pass is (1 - A) / 2 for a second-order allpass A whose first sample is
//!   (1 - alpha) / (1 + alpha), and the mean of |1 - A|^2 over all frequencies is 2 less twice
//!   that sample.
//! * **sine**: a sine at the frequency, the same for both channels.
//! * **input**: the modulator input, each channel moving its own side.
//! * **self**: the sound itself, each channel moving its own side, as the input mode with the
//!   sound connected to both: a distortion that takes hold from the top of the sound down. A
//!   ramp is only scaled by it, x = s t giving s (1 - amount s) t less a constant, and likewise
//!   by feedback, so a saw alone comes through all but unchanged between its edges.
//! * **feedback**: what the erosion gave out a sample before, m = wet[n - 1]: the delay read moves
//!   where it is read from next, as an FM operator fed back does, from a rasp through to noise as
//!   the amount rises. It cannot run away, as the delay is held and the line only ever holds the
//!   sound.
//! * **steps**: a new random number from -1 to 1, the same for both channels, `frequency` times a
//!   second, held between: the delay jumps, and every jump is a click in whatever is passing.
//!
//! The frequency is multiplied by (note / 440 Hz)^(key tracking). Voice v draws its noise from
//! random streams 2v + STREAMS and the one after (modules/random.rs), apart from the noise
//! oscillator's. Its voicing follows its inputs.
//!
//! Tested in testing/tests/effects.rs: a sine through the sine mode has the carrier and sidebands
//! the Bessel functions give, within 0.1 dB (`erosion_by_a_sine_makes_the_sidebands_bessel_gives`);
//! mixed to nothing it is the sound to the bit, with no amount it is the sound a sample late, the
//! input mode with a sine connected is the sine mode's sound, rough differs from smooth, and wide
//! noise differs between the channels where noise does not (`erosion_at_its_ends_and_in_each_mode`);
//! the self mode is the input mode with the sound connected, to the bit, and feedback and steps
//! change the sound, stay within it, and are the same in any blocks
//! (`erosion_by_itself_fed_back_and_in_steps`), which also holds the drive to the modes whose
//! modulator is sound, and has two quiet sines an octave apart, fed back, dull at 2.5 ms and bright to the top driven 12 dB or at 10 ms.
//! And below, the band of noise at a sine's loudness within 3 percent.

use std::sync::Arc;

use calmsynth_dsp::crossover::warped;
use calmsynth_dsp::line::Line;
use calmsynth_dsp::svf::Svf;

use super::lines::{lines_memory, samples, sine};
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::modules::filters::{tracked, tracking_setting};
use crate::modules::oscillators::{NoiseColour, NoiseStream};
use crate::settings::{Setting, SettingChange, SettingValue};

/// What moves the delay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErosionMode {
    Noise,
    WideNoise,
    Sine,
    Input,
    /// The sound itself.
    Own,
    Feedback,
    Steps,
}

const MODES: [ErosionMode; 7] = [
    ErosionMode::Noise,
    ErosionMode::WideNoise,
    ErosionMode::Sine,
    ErosionMode::Input,
    ErosionMode::Own,
    ErosionMode::Feedback,
    ErosionMode::Steps,
];
const MODE_NAMES: &[&str] = &["noise", "wide noise", "sine", "input", "self", "feedback", "steps"];
const INTERPOLATIONS: &[&str] = &["smooth", "rough"];

/// The erosion: the amount in milliseconds, the frequency in hertz, and the width in octaves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Erosion {
    pub mode: ErosionMode,
    pub frequency: f32,
    pub width: f32,
    pub amount: f32,
    pub mix: f32,
    /// The gain on a modulator that is sound, in dB.
    pub drive: f32,
    pub tracking: f64,
    /// Whether the line is read by a straight line between samples, in place of the cubic.
    pub rough: bool,
}

impl Erosion {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
    pub const WIDTH: usize = 2;
    pub const AMOUNT: usize = 3;
    pub const MIX: usize = 4;
    pub const MODULATOR: usize = 5;
    pub const DRIVE: usize = 6;
    /// The most the amount is, in milliseconds; a host's lane and Randomize stop at a quarter
    /// of it, where the grit is.
    pub const MOST_MS: f32 = 10.0;
    /// What the line keeps: four times the most amount, and the sample before it.
    const KEPT_SECONDS: f64 = 0.0405;
    /// Where its voices' noise streams begin, apart from the noise oscillator's.
    const STREAMS: usize = 0x4552_0000;
}

impl Default for Erosion {
    fn default() -> Self {
        Self {
            mode: ErosionMode::Noise,
            frequency: 3000.0,
            width: 1.0,
            amount: 0.1,
            mix: 1.0,
            drive: 0.0,
            tracking: 0.0,
            rough: false,
        }
    }
}

/// A band of white noise as loud as a sine, for one channel: its stream and its band pass.
struct Band {
    stream: NoiseStream,
    filter: Svf,
}

/// What the band pass needs of its frequency and width, and what brings its noise to a sine's
/// loudness: worked out when either changes.
#[derive(Clone, Copy)]
struct BandShape {
    heard: [f32; 2],
    g: f32,
    k: f32,
    gain: f32,
}

impl BandShape {
    const fn new() -> Self {
        Self { heard: [f32::NAN; 2], g: 0.0, k: 1.0, gain: 0.0 }
    }

    #[inline]
    fn set(&mut self, hertz: f32, width: f32, period: f32) {
        if hertz.to_bits() == self.heard[0].to_bits() && width.to_bits() == self.heard[1].to_bits() {
            return;
        }
        self.heard = [hertz, width];
        let hertz = if hertz.is_finite() { hertz.clamp(1.0, 0.45 / period) } else { 1.0 };
        let width = if width.is_finite() { width.clamp(0.05, 8.0) } else { 1.0 };
        self.g = warped(hertz, period);
        self.k = 2.0 * libm::sinhf(std::f32::consts::LN_2 / 2.0 * width);
        let alpha = self.g * self.k / (1.0 + self.g * self.g);
        // White noise's variance is 1/3; a sine's is 1/2.
        self.gain = libm::sqrtf(1.5 * (1.0 + alpha) / alpha);
    }
}

impl Band {
    fn new(stream: usize) -> Self {
        Self { stream: NoiseStream::new(stream), filter: Svf::new() }
    }

    #[inline(always)]
    fn next(&mut self, shape: &BandShape) -> f32 {
        let white = self.stream.next(NoiseColour::White);
        let (band, _) = self.filter.tick(white, shape.g, shape.k);
        shape.k * band * shape.gain
    }
}

struct ErosionVoice {
    mode: ErosionMode,
    rough: bool,
    tracking: f64,
    lines: [Line; 2],
    bands: [Band; 2],
    shape: BandShape,
    phase: f64,
    /// The step held, and what each channel gave out a sample before.
    held: f32,
    back: [f32; 2],
    period: f64,
    rate: f32,
}

/// What was pushed `delay` samples before the newest, held from 1 to the longest, by a straight
/// line between the two samples about it.
#[inline(always)]
fn read_rough(line: &Line, delay: f32) -> f32 {
    let delay = if delay.is_nan() { 1.0 } else { delay.clamp(1.0, line.longest()) };
    let whole = delay as usize;
    let t = delay - whole as f32;
    let (near, far) = (line.at(whole), line.at(whole + 1));
    near + t * (far - near)
}

impl ModuleSpec for Erosion {
    fn name(&self) -> &'static str {
        "erosion"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "mode",
                value: SettingValue::Choice {
                    chosen: MODES.iter().position(|&mode| mode == self.mode).unwrap_or(0),
                    options: MODE_NAMES,
                },
            },
            tracking_setting(self.tracking),
            Setting {
                category: "",
                name: "interpolation",
                value: SettingValue::Choice { chosen: usize::from(self.rough), options: INTERPOLATIONS },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "mode" => changed.mode = MODES[change.choice(MODE_NAMES)?],
            "key tracking" => changed.tracking = change.number()?,
            "interpolation" => changed.rough = change.choice(INTERPOLATIONS)? == 1,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let noise = matches!(self.mode, ErosionMode::Noise | ErosionMode::WideNoise);
        vec![
            Input::audio("audio"),
            Input::parameter("frequency", self.frequency, Combines::Adds)
                .unit("Hz")
                .range(20.0, 18_000.0)
                .depth(0.0, 1000.0)
                .nudged_by(50.0)
                .pitched()
                .used(noise || matches!(self.mode, ErosionMode::Sine | ErosionMode::Steps)),
            Input::parameter("width", self.width, Combines::Adds)
                .unit("octaves")
                .range(0.1, 4.0)
                .depth(0.0, 1.0)
                .nudged_by(0.1)
                .used(noise),
            Input::parameter("amount", self.amount, Combines::Adds)
                .unit("milliseconds")
                .range(0.0, Self::MOST_MS / 4.0)
                .depth(0.0, 0.2)
                .nudged_by(0.02),
            Input::parameter("mix", self.mix, Combines::Adds),
            Input::audio("modulator").used(self.mode == ErosionMode::Input),
            Input::decibels("drive", self.drive)
                .range(-24.0, 36.0)
                .used(matches!(self.mode, ErosionMode::Input | ErosionMode::Own | ErosionMode::Feedback)),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<ErosionVoice>::memory(voices) + voices * lines_memory(Self::KEPT_SECONDS, config)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let kept = samples(Self::KEPT_SECONDS, config);
        let mut voice = 0;
        Each::build(numbering.count, || {
            let stream = Self::STREAMS + 2 * (numbering.number(voice) + 1);
            voice += 1;
            ErosionVoice {
                mode: self.mode,
                rough: self.rough,
                tracking: self.tracking,
                lines: [Line::new(kept), Line::new(kept)],
                bands: [Band::new(stream), Band::new(stream + 1)],
                shape: BandShape::new(),
                phase: 0.0,
                held: 0.0,
                back: [0.0; 2],
                period: 1.0 / config.sample_rate,
                rate: config.sample_rate as f32,
            }
        })
    }
}

impl Voice for ErosionVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Erosion::AUDIO);
        let modulator = inputs.stereo(Erosion::MODULATOR);
        let [frequency, width, amount, mix, drive] =
            [Erosion::FREQUENCY, Erosion::WIDTH, Erosion::AMOUNT, Erosion::MIX, Erosion::DRIVE]
                .map(|port| inputs.mono(port));
        let driven = matches!(self.mode, ErosionMode::Input | ErosionMode::Own | ErosionMode::Feedback);
        let scale = tracked(note, self.tracking);
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let moved = match self.mode {
                ErosionMode::Sine => {
                    let m = sine(self.phase);
                    let step = f64::from(frequency[at] * scale) * self.period;
                    if step.is_finite() {
                        self.phase += step;
                        self.phase -= self.phase.floor();
                    }
                    [m, m]
                }
                ErosionMode::Noise | ErosionMode::WideNoise => {
                    self.shape.set(frequency[at] * scale, width[at], self.period as f32);
                    let [first, second] = &mut self.bands;
                    let m = first.next(&self.shape);
                    // Both are drawn in either mode, so that a mode changed is the same noise.
                    let other = second.next(&self.shape);
                    if self.mode == ErosionMode::WideNoise { [m, other] } else { [m, m] }
                }
                ErosionMode::Input => [modulator[0][at], modulator[1][at]],
                ErosionMode::Own => [sound[0][at], sound[1][at]],
                ErosionMode::Feedback => self.back,
                ErosionMode::Steps => {
                    let step = f64::from(frequency[at] * scale).abs() * self.period;
                    if step.is_finite() {
                        self.phase += step;
                        if self.phase >= 1.0 {
                            self.phase -= self.phase.floor();
                            self.held = self.bands[0].stream.next(NoiseColour::White);
                        }
                    }
                    [self.held, self.held]
                }
            };
            let most = amount[at].clamp(0.0, Erosion::MOST_MS) * 0.001 * self.rate;
            let m = mix[at].clamp(0.0, 1.0);
            let x = [sound[0][at], sound[1][at]];
            let mut heard = [0.0; 2];
            for channel in 0..2 {
                let line = &mut self.lines[channel];
                line.push(x[channel]);
                let by = if driven { moved[channel] * drive[at] } else { moved[channel] };
                let by = if by.is_finite() { by.clamp(-2.0, 2.0) } else { 0.0 };
                let delay = 1.0 + most * (2.0 + by);
                let wet = if self.rough { read_rough(line, delay) } else { line.read(delay) };
                self.back[channel] = wet;
                heard[channel] = x[channel] * (1.0 - m) + wet * m;
            }
            left[at] = heard[0];
            right[at] = heard[1];
        }
    }

    /// A voice let go, or heard again after standing still, forgets what its lines and band
    /// passes hold and what it gave out, and its sine and steps begin again; its noise carries on.
    fn ended(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        for band in &mut self.bands {
            band.filter = Svf::new();
        }
        self.phase = 0.0;
        self.held = 0.0;
        self.back = [0.0; 2];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_band_of_noise_is_as_loud_as_a_sine_at_any_frequency_and_width() {
        let period = 1.0 / 48_000.0;
        for (hertz, width) in [(200.0f32, 1.0f32), (3000.0, 0.1), (3000.0, 1.0), (3000.0, 4.0), (15_000.0, 2.0)] {
            let mut shape = BandShape::new();
            shape.set(hertz, width, period);
            let mut band = Band::new(7);
            // The narrowest takes longest to settle and to average.
            let samples = 960_000;
            let power = (0..samples).map(|_| f64::from(band.next(&shape)).powi(2)).sum::<f64>() / samples as f64;
            let rms = power.sqrt();
            assert!((rms * std::f64::consts::SQRT_2 - 1.0).abs() < 0.03, "{hertz} Hz, {width} octaves: {rms}");
        }
    }
}
