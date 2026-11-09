//! The whipcrack: the sound swept in from the lows to the highs, and then the sound itself at the
//! end of the sweep, at the time. An allpass turned round in time, so the lows come first
//! (calmsynth_dsp::whipcrack), convolved at no latency (calmsynth_dsp::convolve), and the sound
//! delayed by the time beside it. Every attack is led up to by its own spectrum rising into it.
//! Named by Rory, 8 November 2026, after the spectral dispersion's dry at the time. With band
//! only, the sweep is of the band alone, a flat band pass with soft edges: a bass's rise, 40 to
//! 300 Hz, under the whole sound at the time (Rory: "stick a flat bandpass filter over the whip
//! and make it go from 40 to 300 hz or so, then adjust volume to taste").
//!
//! ```text
//! out = sweep(x) * 10^(sweep / 20) + x(t - time) * 10^(dry / 20)
//! ```
//!
//! No latency is declared: the delay is the effect, the sweep sounding before the sound, so a
//! host is not to move it earlier. The response is made when the patch is planned, once for each
//! engine rate, in a cache the module's clones share, so its time, band, and curve are settings;
//! the levels are inputs. Each voice keeps its own convolution, and a delay of the time for the
//! sound, and is held until the response's length has passed since it last heard anything; a
//! voice let go forgets both, so a new note's sweep has nothing of the last's. Once its key is up
//! it listens for one more response's length and no longer, as the string holds for so many of
//! its decays: an envelope's release in that time is swept whole, and a source that gives on
//! after its key, with no envelope to end it, does not hold the voice for ever. A release longer
//! than that loses its last response's length when the envelope lets the voice go, by then
//! nearly silent.
//!
//! Tested in dsp/src/whipcrack.rs and testing/tests/specials.rs.

use std::sync::{Arc, Mutex};

use calmsynth_dsp::convolve::{Convolution, Impulse};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The whipcrack.
#[derive(Clone, Debug)]
pub struct Whipcrack {
    /// When the sound comes, the sweep ending there, in seconds.
    pub time: f64,
    /// The band swept, in hertz: below low all comes first, above high with the sound.
    pub low: f64,
    pub high: f64,
    /// How the sweep moves through the octaves: at 1 evenly, above 1 the lows drawn out and the
    /// highs rushed at the end.
    pub curve: f64,
    /// The sweep of the band alone, flat within it and falling away half an octave beyond.
    pub band: bool,
    /// The response made ready, and the rate it was made for.
    prepared: Arc<Mutex<Option<(f64, Arc<Impulse>)>>>,
}

impl Default for Whipcrack {
    fn default() -> Self {
        Self { time: 0.25, low: 40.0, high: 12_000.0, curve: 2.0, band: false, prepared: Arc::default() }
    }
}

impl PartialEq for Whipcrack {
    fn eq(&self, other: &Self) -> bool {
        (self.time, self.low, self.high, self.curve, self.band)
            == (other.time, other.low, other.high, other.curve, other.band)
    }
}

impl Whipcrack {
    pub const AUDIO: usize = 0;
    pub const SWEEP: usize = 1;
    pub const DRY: usize = 2;
    /// The longest time.
    pub const LONGEST: f64 = 10.0;

    /// A whipcrack of `time`, `low`, `high`, and `curve`.
    pub fn with(time: f64, low: f64, high: f64, curve: f64) -> Self {
        Self { time, low, high, curve, band: false, prepared: Arc::default() }
    }

    fn impulse(&self, rate: f64) -> Arc<Impulse> {
        let mut prepared = self.prepared.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((made_for, impulse)) = &*prepared {
            if *made_for == rate {
                return impulse.clone();
            }
        }
        let h = calmsynth_dsp::whipcrack::response(rate, self.time, self.low, self.high, self.curve, self.band);
        let impulse = Arc::new(Impulse::new(&[&h], rate, rate, false));
        *prepared = Some((rate, impulse.clone()));
        impulse
    }

    /// The sound's delay in samples at `rate`.
    fn delay(&self, rate: f64) -> usize {
        (self.time.max(0.001) * rate).round() as usize
    }
}

struct WhipcrackVoice {
    convolution: Convolution,
    /// The sound, the two channels side by side, kept for the time; and where to write next.
    line: Box<[[f32; 2]]>,
    at: usize,
    /// Samples since anything was heard, since the key came up, and how many hold the voice.
    quiet: usize,
    released: usize,
    tail: usize,
}

impl ModuleSpec for Whipcrack {
    fn name(&self) -> &'static str {
        "rory's specials/whipcrack"
    }

    fn settings(&self) -> Vec<Setting> {
        let number = |name, value, unit| Setting { category: "", name, value: SettingValue::Number { value, unit } };
        vec![
            number("time", self.time, "seconds"),
            number("low", self.low, "Hz"),
            number("high", self.high, "Hz"),
            number("curve", self.curve, ""),
            Setting { category: "", name: "band only", value: SettingValue::Switch(self.band) },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = Self { band: self.band, ..Self::with(self.time, self.low, self.high, self.curve) };
        match name {
            "time" => changed.time = change.number()?.clamp(0.001, Self::LONGEST),
            "low" => changed.low = change.number()?.clamp(1.0, 20_000.0),
            "high" => changed.high = change.number()?.clamp(1.0, 24_000.0),
            "curve" => changed.curve = change.number()?.clamp(0.05, 20.0),
            "band only" => changed.band = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("sweep", 0.0, Combines::Adds)
                .unit("dB")
                .range(-60.0, 12.0)
                .depth(-6.0, 6.0)
                .nudged_by(1.0),
            Input::parameter("dry", 0.0, Combines::Adds).unit("dB").range(-60.0, 12.0).depth(-6.0, 6.0).nudged_by(1.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    /// None: the sweep sounds before the sound, and is the point.
    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let state = self.impulse(config.sample_rate).state_memory();
        Each::<WhipcrackVoice>::memory(voices)
            + voices * (state + (self.delay(config.sample_rate) + 1) * size_of::<[f32; 2]>())
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let impulse = self.impulse(config.sample_rate);
        let length = self.delay(config.sample_rate) + 1;
        let tail = impulse.taps().max(length);
        Each::build(numbering.count, || WhipcrackVoice {
            convolution: Convolution::new(impulse.clone()),
            line: vec![[0.0; 2]; length].into_boxed_slice(),
            at: 0,
            quiet: usize::MAX,
            released: 0,
            tail,
        })
    }
}

impl Voice for WhipcrackVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Whipcrack::AUDIO);
        let sweep = inputs.mono(Whipcrack::SWEEP);
        let dry = inputs.mono(Whipcrack::DRY);
        let [left, right] = outputs.stereo(0);
        let length = self.line.len();
        for n in 0..sound[0].len() {
            let x = [sound[0][n], sound[1][n]];
            self.released = if note.gate { 0 } else { self.released.saturating_add(1) };
            let heard = x != [0.0; 2] && self.released < self.tail;
            self.quiet = if heard { 0 } else { self.quiet.saturating_add(1) };
            let swept = self.convolution.next(x);
            // The line holds the time and one more: written, then read the time back.
            self.line[self.at] = x;
            let late = self.line[(self.at + 1) % length];
            self.at = (self.at + 1) % length;
            let (s, d) = (libm::powf(10.0, sweep[n] / 20.0), libm::powf(10.0, dry[n] / 20.0));
            left[n] = swept[0] * s + late[0] * d;
            right[n] = swept[1] * s + late[1] * d;
        }
    }

    /// Held until the sweep and the sound have passed since anything was heard.
    fn holds(&self) -> bool {
        self.quiet < self.tail
    }

    fn ended(&mut self) {
        self.convolution.clear();
        self.line.fill([0.0; 2]);
        self.at = 0;
        self.quiet = usize::MAX;
        self.released = 0;
    }
}
