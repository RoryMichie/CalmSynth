//! Modules that shape tone: an equalizer's band, a formant filter, and a frequency shifter.

use std::sync::Arc;

use calmsynth_dsp::eq::{Band, Equalizer};
use calmsynth_dsp::hilbert::Shifter;
use calmsynth_dsp::svf::{Svf, fast_tan};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

// ── The equalizer's band ──

/// A band of an equalizer: a bell, the gain at its frequency and 0 dB far from it, as wide as its
/// Q says; a low shelf, the gain below its frequency and half of it there; or a high shelf, the
/// gain above. The frequency is in hertz, the gain in dB, from -36 to 36, both two channels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqBand {
    pub band: Band,
    pub frequency: f32,
    pub gain: f32,
    pub q: f32,
}

impl EqBand {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
    pub const GAIN: usize = 2;
    pub const Q: usize = 3;
}

const BANDS: [Band; 3] = [Band::Bell, Band::LowShelf, Band::HighShelf];

struct EqVoice {
    band: Band,
    period: f32,
    channels: [Equalizer; 2],
}

impl ModuleSpec for EqBand {
    fn name(&self) -> &'static str {
        "EQ band"
    }

    fn short_name(&self) -> &'static str {
        "EQ"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "band",
            value: SettingValue::Choice {
                chosen: BANDS.iter().position(|&b| b == self.band).unwrap_or(0),
                options: options::EQ_BANDS,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "band" => Ok(Arc::new(Self {
                band: BANDS[change.choice(options::EQ_BANDS)?],
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("frequency", self.frequency, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(50.0),
            Input::stereo_parameter("gain", self.gain, Combines::Adds)
                .unit("dB")
                .depth(-6.0, 6.0)
                .nudged_by(1.0),
            Input::parameter("Q", self.q, Combines::Adds).range(0.0, 30.0),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<EqVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || EqVoice {
            band: self.band,
            period: (1.0 / config.sample_rate) as f32,
            channels: [Equalizer::new(); 2],
        })
    }
}

impl Voice for EqVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(EqBand::AUDIO);
        let frequency = inputs.stereo(EqBand::FREQUENCY);
        let gain = inputs.stereo(EqBand::GAIN);
        let q = inputs.mono(EqBand::Q);
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let eq = &mut self.channels[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                *out = eq.next(
                    self.band,
                    sound[channel][at],
                    frequency[channel][at],
                    gain[channel][at],
                    q[at],
                    self.period,
                );
            }
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.channels = [Equalizer::new(); 2];
    }
}

// ── The formant filter ──

/// A tenor's five formants for each vowel, a, e, i, o, u: hertz, bandwidth in hertz, and level in
/// dB, from the tables commonly given for formant synthesis.
const VOWELS: [[(f32, f32, f32); 5]; 5] = [
    [(650.0, 80.0, 0.0), (1080.0, 90.0, -6.0), (2650.0, 120.0, -7.0), (2900.0, 130.0, -8.0), (3250.0, 140.0, -22.0)],
    [(400.0, 70.0, 0.0), (1700.0, 80.0, -14.0), (2600.0, 100.0, -12.0), (3200.0, 120.0, -14.0), (3580.0, 120.0, -20.0)],
    [(290.0, 40.0, 0.0), (1870.0, 90.0, -15.0), (2800.0, 100.0, -18.0), (3250.0, 120.0, -20.0), (3540.0, 120.0, -30.0)],
    [(400.0, 40.0, 0.0), (800.0, 80.0, -10.0), (2600.0, 100.0, -12.0), (2800.0, 120.0, -12.0), (3000.0, 120.0, -26.0)],
    [(350.0, 40.0, 0.0), (600.0, 60.0, -20.0), (2700.0, 100.0, -17.0), (2900.0, 120.0, -14.0), (3300.0, 120.0, -26.0)],
];

/// A formant filter: five band passes in parallel at a vowel's formants, the vowel an input from
/// 0 (a) through 1 (e), 2 (i), and 3 (o) to 4 (u), gliding between them, each formant's
/// frequency in octaves, its bandwidth and level in straight lines; and a shift in semitones,
/// moving every formant, for a smaller or larger throat. A saw through it speaks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Formant {
    pub vowel: f32,
    pub shift: f32,
}

impl Formant {
    pub const AUDIO: usize = 0;
    pub const VOWEL: usize = 1;
    pub const SHIFT: usize = 2;
}

struct FormantVoice {
    bands: [[Svf; 5]; 2],
    period: f32,
}

impl ModuleSpec for Formant {
    fn name(&self) -> &'static str {
        "formant filter"
    }

    fn short_name(&self) -> &'static str {
        "formant"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("vowel", self.vowel, Combines::Adds)
                .range(0.0, 4.0)
                .depth(0.0, 1.0)
                .nudged_by(0.25),
            Input::parameter("shift", self.shift, Combines::Adds)
                .unit("semitones")
                .depth(-1.0, 1.0)
                .nudged_by(1.0),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<FormantVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || FormantVoice {
            bands: [[Svf::new(); 5]; 2],
            period: (1.0 / config.sample_rate) as f32,
        })
    }
}

/// The five formants between vowels, as hertz, damping, and level, moved by `shift` semitones.
fn formants(vowel: f32, shift: f32) -> [(f32, f32, f32); 5] {
    let vowel = if vowel.is_finite() { vowel.clamp(0.0, 4.0) } else { 0.0 };
    let (from, t) = ((vowel.floor() as usize).min(3), vowel - (vowel.floor()).min(3.0));
    let scale = libm::exp2f(if shift.is_finite() { shift.clamp(-48.0, 48.0) } else { 0.0 } / 12.0);
    std::array::from_fn(|k| {
        let (f0, b0, l0) = VOWELS[from][k];
        let (f1, b1, l1) = VOWELS[from + 1][k];
        let hertz = f0 * libm::powf(f1 / f0, t) * scale;
        let width = (b0 + (b1 - b0) * t) * scale;
        let level = libm::powf(10.0, (l0 + (l1 - l0) * t) / 20.0);
        (hertz, width / hertz, level)
    })
}

impl Voice for FormantVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Formant::AUDIO);
        let vowel = inputs.mono(Formant::VOWEL);
        let shift = inputs.mono(Formant::SHIFT);
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let bands = formants(vowel[at], shift[at]);
            let mut out = [0.0f32; 2];
            for (channel, out) in out.iter_mut().enumerate() {
                for (svf, &(hertz, k, level)) in self.bands[channel].iter_mut().zip(&bands) {
                    let g = fast_tan(std::f32::consts::PI * (hertz * self.period).clamp(0.0, 0.499));
                    let (v1, _) = svf.tick(sound[channel][at], g, k.clamp(0.002, 10.0));
                    // The band pass, 0 dB at its centre.
                    *out += level * k * v1;
                }
            }
            left[at] = out[0];
            right[at] = out[1];
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.bands = [[Svf::new(); 5]; 2];
    }
}

// ── The frequency shifter ──

/// Moves every frequency in the sound up by the shift, in hertz, or down where it is below
/// nothing, by a Hilbert transformer; the harmonics move by the same hertz and cease to be
/// harmonic. Mixed with the sound by the mix. The two channels may be shifted apart, for a slow
/// swirl.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrequencyShifter {
    pub shift: f32,
    pub mix: f32,
}

impl FrequencyShifter {
    pub const AUDIO: usize = 0;
    pub const SHIFT: usize = 1;
    pub const MIX: usize = 2;
}

struct ShifterVoice {
    channels: [Shifter; 2],
    period: f64,
}

impl ModuleSpec for FrequencyShifter {
    fn name(&self) -> &'static str {
        "frequency shifter"
    }

    fn short_name(&self) -> &'static str {
        "shifter"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("shift", self.shift, Combines::Adds)
                .range(-5000.0, 5000.0)
                .unit("Hz")
                .depth(-10.0, 10.0)
                .nudged_by(1.0),
            Input::parameter("mix", self.mix, Combines::Adds),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ShifterVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || ShifterVoice {
            channels: [Shifter::new(); 2],
            period: 1.0 / config.sample_rate,
        })
    }
}

impl Voice for ShifterVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(FrequencyShifter::AUDIO);
        let shift = inputs.stereo(FrequencyShifter::SHIFT);
        let mix = inputs.mono(FrequencyShifter::MIX);
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let shifter = &mut self.channels[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                let x = sound[channel][at];
                let wet = shifter.next(x, shift[channel][at], self.period);
                let m = mix[at].clamp(0.0, 1.0);
                *out = x * (1.0 - m) + wet * m;
            }
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.channels = [Shifter::new(); 2];
    }
}

// ── The vocoder ──

/// A vocoder: the modulator, a voice or a drum, split into bands spread evenly in octaves from
/// low to high, how loud each band is followed as a follower follows, with an attack and release
/// in seconds to go 60 dB of the way; and the carrier, a saw or a chord, split into the same
/// bands, each turned up and down by the modulator's. The bands, 4 to 1024 since 4 October 2026
/// (Rory; the most a guard, as the splitter's is), are a setting; each is as wide as the spacing,
/// so they meet at their -3 dB points, and so many bands are narrow and ring: a band's Q is about
/// 1.44 over its width in octaves, and it rings for about Q / (pi f) seconds. Their
/// filters are boxed with the voice. The modulator is heard as one channel, the carrier in two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vocoder {
    pub bands: usize,
    pub low: f32,
    pub high: f32,
    pub attack: f32,
    pub release: f32,
}

impl Vocoder {
    pub const CARRIER: usize = 0;
    pub const MODULATOR: usize = 1;
    pub const LOW: usize = 2;
    pub const HIGH: usize = 3;
    pub const ATTACK: usize = 4;
    pub const RELEASE: usize = 5;
    pub const MOST_BANDS: usize = 1024;
}

impl Default for Vocoder {
    fn default() -> Self {
        Self {
            bands: 16,
            low: 100.0,
            high: 8000.0,
            attack: 0.01,
            release: 0.1,
        }
    }
}

struct VocoderVoice {
    bands: usize,
    /// Each band's modulator filter, its carrier filters, a channel each, and its level.
    each: Box<[VocoderBand]>,
    period: f32,
    rate: f32,
}

#[derive(Clone, Copy, Default)]
struct VocoderBand {
    modulator: Svf,
    carriers: [Svf; 2],
    level: f32,
}

impl ModuleSpec for Vocoder {
    fn name(&self) -> &'static str {
        "vocoder"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "bands",
            value: SettingValue::Whole {
                value: self.bands as i64,
                least: 4,
                most: Self::MOST_BANDS as i64,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "bands" => Ok(Arc::new(Self {
                bands: change.whole(4, Self::MOST_BANDS as i64)? as usize,
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        let seconds = |name, rest| {
            Input::parameter(name, rest, Combines::Adds)
                .unit("seconds")
                .depth(0.0, 0.1)
                .nudged_by(0.005)
        };
        vec![
            Input::audio("carrier"),
            Input::audio("modulator"),
            Input::parameter("low", self.low, Combines::Multiplies).unit("Hz").nudged_by(10.0),
            Input::parameter("high", self.high, Combines::Multiplies).unit("Hz").nudged_by(100.0),
            seconds("attack", self.attack),
            seconds("release", self.release),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<VocoderVoice>::memory(voices) + voices * self.bands * size_of::<VocoderBand>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || VocoderVoice {
            bands: self.bands,
            each: vec![VocoderBand::default(); self.bands].into_boxed_slice(),
            period: (1.0 / config.sample_rate) as f32,
            rate: config.sample_rate as f32,
        })
    }
}

impl Voice for VocoderVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let carrier = inputs.stereo(Vocoder::CARRIER);
        let [ml, mr] = inputs.stereo(Vocoder::MODULATOR);
        let [low, high, attack, release] =
            [Vocoder::LOW, Vocoder::HIGH, Vocoder::ATTACK, Vocoder::RELEASE]
                .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        let bands = self.bands;
        let left_each = |seconds: f32| {
            if seconds.is_nan() || seconds <= 0.0 {
                0.0
            } else {
                libm::powf(10.0, -3.0 / (seconds * self.rate))
            }
        };
        for at in 0..carrier[0].len() {
            let (lo, hi) = (low[at].max(10.0), high[at].max(20.0));
            let step = libm::powf(hi / lo, 1.0 / (bands - 1) as f32);
            // A band as wide as the spacing: its edges half a step either side, in octaves.
            let k = step.sqrt() - 1.0 / step.sqrt();
            let (rise, fall) = (left_each(attack[at]), left_each(release[at]));
            let modulator = 0.5 * (ml[at] + mr[at]);
            let mut out = [0.0f32; 2];
            let mut hertz = lo;
            for band in self.each.iter_mut() {
                let g = fast_tan(std::f32::consts::PI * (hertz * self.period).clamp(0.0, 0.499));
                let (v1, _) = band.modulator.tick(modulator, g, k);
                let size = (k * v1).abs();
                let level = &mut band.level;
                let left = if size > *level { rise } else { fall };
                *level = size + (*level - size) * left;
                for (channel, out) in out.iter_mut().enumerate() {
                    let (c1, _) = band.carriers[channel].tick(carrier[channel][at], g, k);
                    *out += k * c1 * *level;
                }
                hertz *= step;
            }
            // Each band's level is a mean size, about 2 / pi of its peak: brought back up.
            let scale = std::f32::consts::FRAC_PI_2;
            left[at] = out[0] * scale;
            right[at] = out[1] * scale;
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.each.fill(VocoderBand::default());
    }
}
