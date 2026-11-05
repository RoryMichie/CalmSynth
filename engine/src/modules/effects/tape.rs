//! The tape: a tape machine's record and playback, for saturation, wow and flutter, and the dark,
//! soft top of a worn or slow tape. The sound times its drive is recorded with hysteresis, carried
//! by a transport whose speed wanders, and read back by a head that loses the short wavelengths,
//! with the head bump's swell in the bass: calmsynth_dsp::tape, the Jiles-Atherton model as Jatin
//! Chowdhury made it a tape saturator (ChowTape), from its equations. It is global when made, as
//! its transport keeps a third of a second for each voice. A new one is drive 0 dB, bias 0.5, 7.5
//! inches a second, the head a micrometre from the tape, a bump of 3 dB, wow 0.15 percent at
//! 0.5 Hz and flutter 0.05 percent at 10 Hz, oversampled twice, as a studio machine in good order.
//!
//! The hysteresis runs at the oversampled rate, by the distortion's halfbands; its magnetisation
//! is its own state, so a loud sound leaves the tape magnetised after it, which a playback head
//! does not hear: a 5 Hz high pass after it takes that out, as the DC blocker does. The head loss
//! is a linear-phase FIR 0.67 ms long, made again every 32 samples counted from the voice's start
//! where the speed or spacing has moved, so that the same sound comes out whatever the host's
//! blocks; a speed swept faster than that steps. Its half length and the transport's one sample
//! are the module's latency, which the engine matches on every other path.
//!
//! A quiet sound comes through at its own level at the middle bias, by a makeup of 1.32 (2.4 dB)
//! on the magnetisation, as only its reversible part, 0.76 of it, follows a small field. So
//! driven to saturation it reaches 1.32, not 1, and the halfbands and the head loss ring at the
//! corners of the near square it makes: a 1 kHz sine at full level, driven 24 dB, peaks at 1.47.
//! A limiter after it holds a ceiling.
//!
//! Tested in testing/tests/tape.rs: a quiet sine through at its own level; driven, louder
//! harmonics, more with less bias, and the ceiling; the spacing and gap losing what the head's response says at
//! 10 kHz, less at a faster speed; the bump at its frequency; the wow's and flutter's pitch within
//! their depths; an impulse heard at the latency; the same in any blocks; loud noise kept finite.
//!
//! One tape costs 2.2 percent of real time with no oversampling, 3.9 at 2 times, 7.3 at 4, and
//! 13.8 at 8 (the ignored `cost` in testing/tests/tape.rs), nearly all of it the hysteresis: four
//! slopes a step, each an exponential.
//!
//! Open: below the bump a real head's response falls away, which this has only as the 5 Hz high
//! pass; the record head's own losses and pre-emphasis, and the noise of the tape, are not here.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Oversampler};
use calmsynth_dsp::tape::{HeadLoss, Hysteresis, INCH, MAKEUP, Transport, reversible};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::modules::random::seed;
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// The oversampling factors, in the order the oversampling setting lists them.
const FACTORS: [Factor; 4] = [Factor::One, Factor::Two, Factor::Four, Factor::Eight];

/// How often the head loss is made again, in samples.
const REMADE_EVERY: u32 = 32;

/// Where the bump is: at the wavelength on the tape of the playback head's face, 7 mm, which
/// puts it near 27 Hz at 7.5 inches a second and near 55 Hz at 15.
const BUMP_WAVELENGTH: f64 = 7e-3;
/// How broad the bump is.
const BUMP_Q: f32 = 1.2;

/// A tape machine, record to playback.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TapeMachine {
    /// In dB: what is connected adds in dB, and the module is given the gain.
    pub drive: f32,
    /// From 0, the widest loop and the grittiest, to 1, all but a smooth saturator.
    pub bias: f32,
    /// In inches a second.
    pub speed: f32,
    /// How far the playback head is from the tape, in micrometres.
    pub spacing: f32,
    /// The bump's height, in dB.
    pub bump: f32,
    /// The wow and flutter, in percent of the speed, and their rates in hertz.
    pub wow: f32,
    pub wow_rate: f32,
    pub flutter: f32,
    pub flutter_rate: f32,
    pub oversampling: Factor,
}

impl TapeMachine {
    pub const AUDIO: usize = 0;
    pub const DRIVE: usize = 1;
    pub const BIAS: usize = 2;
    pub const SPEED: usize = 3;
    pub const SPACING: usize = 4;
    pub const BUMP: usize = 5;
    pub const WOW: usize = 6;
    pub const WOW_RATE: usize = 7;
    pub const FLUTTER: usize = 8;
    pub const FLUTTER_RATE: usize = 9;
}

impl Default for TapeMachine {
    fn default() -> Self {
        Self {
            drive: 0.0,
            bias: 0.5,
            speed: 7.5,
            spacing: 1.0,
            bump: 3.0,
            wow: 0.15,
            wow_rate: 0.5,
            flutter: 0.05,
            flutter_rate: 10.0,
            oversampling: Factor::Two,
        }
    }
}

struct TapeVoice {
    factor: Factor,
    channels: [Hysteresis; 2],
    oversamplers: [Oversampler; 2],
    /// The high pass after the hysteresis: each side's last input and output.
    last_in: [f64; 2],
    last_out: [f64; 2],
    /// The high pass's pole.
    pole: f64,
    transport: Transport,
    loss: HeadLoss,
    bumps: [calmsynth_dsp::eq::Equalizer; 2],
    /// Samples since the voice began, for when the head loss is made again.
    counted: u32,
    seed: u64,
    period: f32,
}

impl ModuleSpec for TapeMachine {
    fn name(&self) -> &'static str {
        "effects/tape"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "oversampling",
            value: SettingValue::Choice {
                chosen: FACTORS.iter().position(|&f| f == self.oversampling).unwrap_or(0),
                options: options::OVERSAMPLING,
            },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "oversampling" => {
                Ok(Arc::new(Self { oversampling: FACTORS[change.choice(options::OVERSAMPLING)?], ..*self }))
            }
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::decibels("drive", self.drive).range(-24.0, 36.0),
            Input::parameter("bias", self.bias, Combines::Adds),
            Input::parameter("speed", self.speed, Combines::Multiplies)
                .unit("inches a second")
                .range(1.875, 30.0)
                .depth(1.0, 2.0),
            Input::parameter("spacing", self.spacing, Combines::Adds)
                .unit("micrometres")
                .range(0.0, 20.0)
                .depth(0.0, 5.0)
                .nudged_by(0.5),
            Input::parameter("head bump", self.bump, Combines::Adds).unit("dB").range(0.0, 12.0).nudged_by(1.0),
            Input::parameter("wow", self.wow, Combines::Adds).unit("percent").range(0.0, 5.0).nudged_by(0.05),
            Input::parameter("wow rate", self.wow_rate, Combines::Multiplies).unit("Hz").range(0.05, 5.0),
            Input::parameter("flutter", self.flutter, Combines::Adds).unit("percent").range(0.0, 2.0).nudged_by(0.01),
            Input::parameter("flutter rate", self.flutter_rate, Combines::Multiplies).unit("Hz").range(0.5, 40.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, config: &EngineConfig) -> usize {
        HeadLoss::half(config.sample_rate) + 1
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<TapeVoice>::memory(voices)
            + voices
                * (2 * Transport::storage_len(config.sample_rate) + HeadLoss::floats(config.sample_rate))
                * size_of::<f32>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate;
        let mut voice = 0;
        Each::build(numbering.count, || {
            let seed = seed(numbering.number(voice));
            voice += 1;
            TapeVoice {
                factor: config.beyond(self.oversampling),
                channels: [Hysteresis::new(); 2],
                oversamplers: [Oversampler::new(); 2],
                last_in: [0.0; 2],
                last_out: [0.0; 2],
                pole: (-std::f64::consts::TAU * 5.0 / rate).exp(),
                transport: Transport::new(rate, seed),
                loss: HeadLoss::new(rate),
                bumps: [calmsynth_dsp::eq::Equalizer::new(); 2],
                counted: 0,
                seed,
                period: (1.0 / rate) as f32,
            }
        })
    }
}

impl Voice for TapeVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(TapeMachine::AUDIO);
        let [drive, bias, speed, spacing, bump, wow, wow_rate, flutter, flutter_rate] = [
            TapeMachine::DRIVE,
            TapeMachine::BIAS,
            TapeMachine::SPEED,
            TapeMachine::SPACING,
            TapeMachine::BUMP,
            TapeMachine::WOW,
            TapeMachine::WOW_RATE,
            TapeMachine::FLUTTER,
            TapeMachine::FLUTTER_RATE,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            // Inches a second, from the slowest machine's to the fastest's.
            let inches = f64::from(speed[at]).clamp(1.875 / 2.0, 60.0);
            if self.counted.is_multiple_of(REMADE_EVERY) {
                self.loss.set(inches * INCH, f64::from(spacing[at]).max(0.0) * 1e-6);
            }
            self.counted = self.counted.wrapping_add(1);
            let c = reversible(bias[at]);
            let recorded = [0, 1].map(|channel| {
                let hysteresis = &mut self.channels[channel];
                let h = sound[channel][at] * drive[at];
                let m = self.oversamplers[channel]
                    .run(self.factor, h, |h| (hysteresis.next(f64::from(h), c) * MAKEUP) as f32);
                // The magnetisation left on the tape is not heard back.
                let x = f64::from(m);
                let y = x - self.last_in[channel] + self.pole * self.last_out[channel];
                self.last_in[channel] = x;
                self.last_out[channel] = y;
                y as f32
            });
            let carried = self.transport.next(
                recorded,
                f64::from(wow[at]) / 100.0,
                f64::from(wow_rate[at]),
                f64::from(flutter[at]) / 100.0,
                f64::from(flutter_rate[at]),
            );
            let played = self.loss.next(carried);
            let hertz = (inches * INCH / BUMP_WAVELENGTH) as f32;
            let height = bump[at].clamp(0.0, 24.0);
            left[at] = self.bumps[0].next(calmsynth_dsp::eq::Band::Bell, played[0], hertz, height, BUMP_Q, self.period);
            right[at] =
                self.bumps[1].next(calmsynth_dsp::eq::Band::Bell, played[1], hertz, height, BUMP_Q, self.period);
        }
    }

    /// A voice let go, or heard again after standing still, forgets its tape.
    fn ended(&mut self) {
        self.channels = [Hysteresis::new(); 2];
        self.oversamplers = [Oversampler::new(); 2];
        self.last_in = [0.0; 2];
        self.last_out = [0.0; 2];
        self.transport.clear(self.seed);
        self.loss.clear();
        self.bumps = [calmsynth_dsp::eq::Equalizer::new(); 2];
        self.counted = 0;
    }
}
