//! The wavetable oscillator.

use std::sync::Arc;

use calmsynth_dsp::fft::{Complex, RealInverse};
use calmsynth_dsp::oscillator::{Phase, offset_of, phase_of_cycles, sin_of_phase, step_of};
use calmsynth_dsp::pitch;
use calmsynth_dsp::spectral::{SpectralScratch, SpectralWarp, warped_spectrum};
use calmsynth_dsp::warp::{PhaseWarp, Warp};
use calmsynth_dsp::wavetable::{BINS, FRAME_BITS, MOST_HARMONICS, Wave, Wavetable};

use super::random::{draw, seed};
use super::{Retrigger, same};
use crate::document::EditError;
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// The phase warps, in the order the warp setting lists them.
const PHASE_WARPS_IN_ORDER: [PhaseWarp; 7] = [
    PhaseWarp::None,
    PhaseWarp::Sync,
    PhaseWarp::Formant,
    PhaseWarp::Quantize,
    PhaseWarp::Bend,
    PhaseWarp::Squeeze,
    PhaseWarp::PulseWidth,
];

/// The spectral warps, in the order the spectral warp setting lists them.
const SPECTRAL_WARPS_IN_ORDER: [SpectralWarp; 11] = [
    SpectralWarp::None,
    SpectralWarp::Vocode,
    SpectralWarp::FormantScale,
    SpectralWarp::HarmonicStretch,
    SpectralWarp::InharmonicStretch,
    SpectralWarp::Smear,
    SpectralWarp::RandomAmplitudes,
    SpectralWarp::LowPass,
    SpectralWarp::HighPass,
    SpectralWarp::PhaseDisperse,
    SpectralWarp::Skew,
];
use crate::module::{
    Combines, EngineConfig, Input, Inputs, Module, ModuleSpec, Numbering, Output, Outputs, Voices,
    Voicing,
};

/// An oscillator that plays a wavetable, for sound and for modulating alike. Its output swings
/// from -1 to 1 as far as the table does.
///
/// Its parameters are its pitch, in semitones, and its phase, in cycles, as the
/// [`Oscillator`](super::Oscillator)'s are, with two channels each; and the frame, where in the
/// table it plays, from 0 at the first frame to 1 at the last, with one.
///
/// It plays each voice from a wave it builds for that voice, as Vital does: the table's spectrum
/// where the frame is, between two frames bin by bin in a straight line, with the harmonics that
/// would pass half the sample rate at the voice's pitch left out, made into one cycle by the
/// inverse Fourier transform. The wave is built at the note's first sample, and again every 7 ms,
/// counted in samples from the note's start and staggered by the voice's number, from the pitch
/// and frame at that sample, so that when it is built does not depend on how the host cuts its
/// blocks and the voices of a chord do not all build at once; and over the 7 ms after, the voice
/// fades from the wave before to the new one. Where neither the frame nor the number of harmonics
/// has changed, the wave would be the same, and it is not built again.
///
/// # Unison
///
/// It plays up to 16 copies of its wave at once, as Vital does, detuned from one another and
/// spread across the two channels; reference/vital-oscillator.md, section 5, has Vital's
/// formulas, which these are. The copies go in pairs, each a lane on the left and a lane on the
/// right, the one flat and the other sharp, alternating pair by pair; with an odd number, the
/// first pair is the copy in the middle, at no detune, in both channels. A lane on the left
/// follows the left channel of the pitch and phase, and one on the right the right. Pair p of
/// P is detuned by its share of the way out, bent by a curve:
///
/// ```text
/// t  = (2p + (1 if the copies are even, else 0)) / max(1, copies - 1)
/// t' = (e^(power t) - 1) / (e^power - 1)
/// ratio = 2^(t' * detune / 12), the flat lane of the pair taking 1 / ratio
/// ```
///
/// With more than two copies, the first pair is heard at a gain c and the rest at d, from the
/// blend b, so that their power stays the same:
///
/// ```text
/// c = 1 - 0.6 b,  d = 0.6 (1 - (1 - b)^2),  g = 1 / sqrt(c^2 + d^2 (P - 1))
/// ```
///
/// and then the two channels are spread: with x = (1 + spread) / 2, each channel is itself times
/// sin(pi x / 2) plus the other times cos(pi x / 2), so that a spread of 1 leaves them as they
/// are and 0 makes both the same. Every lane starts a note at a phase of its own, at random
/// within half the random amount of a cycle either way; the voice's number seeds the draw, so it
/// is the same whatever the host's blocks. All the copies play one wave, built for the sharpest
/// of them, where Vital's is built for the middle and its sharpest copies may fold back a little.
///
/// # Warps
///
/// The phase of every copy may be warped before its wave is read, by one of Vital's phase
/// distortions, which [`PhaseWarp`] describes: the warp is a setting, and its amount and its own
/// phase offset are inputs. Sync and formant play the wave faster than the phase goes, so the
/// wave is built with fewer harmonics for them. Vital's FM and RM warps are not here, as the
/// patch has them already: a modulation into the phase is FM, and a multiplying connection RM.
///
/// Its spectrum may be warped too, by one of Vital's spectral morphs, which [`SpectralWarp`]
/// describes: a setting, with its amount an input. A spectral warp is done when a wave is built,
/// with the amount at that sample, and the fade to the next wave smooths its changes; a change of
/// amount, or for vocode of pitch, is a reason to build a wave again.
#[derive(Clone, Debug)]
pub struct WavetableOscillator {
    pub table: Arc<Wavetable>,
    /// What the table is called, as the player knows it: a file's name, or a built-in table's.
    pub table_name: String,
    /// Where the pitch rests, in semitones: from the note played with a key tracking of 1, and
    /// from 440 Hz with one of 0.
    pub pitch: f32,
    /// How far the pitch follows the keyboard, from 0 to 1.
    pub tracking: f64,
    /// Where the frequency rests, in hertz, for a key tracking of 0, when the pitch is not used.
    pub frequency: f32,
    /// When the wave goes back to its start; free running, it carries on from where it was.
    pub retrigger: Retrigger,
    /// Where the frame rests, from 0 to 1.
    pub frame: f32,
    /// How many copies play, from 1 to [`MOST_COPIES`].
    pub unison: usize,
    /// Where the detune rests: how far, in semitones, the outermost copies are from the note.
    pub detune: f32,
    /// How the copies between are spaced out towards the outermost: 0 evenly, and more bunches
    /// them towards the middle. Vital's is 1.5.
    pub detune_power: f64,
    /// Where the blend rests, from 0, the middle pair alone, to 1, the rest alone.
    pub blend: f32,
    /// Where the spread rests, from 0, both channels the same, to 1, each copy on its own side.
    pub spread: f32,
    /// How much of a cycle each lane's phase is drawn from at a note's start, from 0, none, to
    /// 1, a whole cycle. Only where the wave goes back to its start with a note.
    pub random_phase: f32,
    /// Which phase warp.
    pub warp: PhaseWarp,
    /// Where the warp's amount rests, from 0 to 1.
    pub warp_amount: f32,
    /// Which spectral warp.
    pub spectral: SpectralWarp,
    /// Where the spectral warp's amount rests, from 0 to 1.
    pub spectral_amount: f32,
    /// How finely the harmonics a wave keeps follow the pitch: in so many steps an octave, the
    /// count rounded down to the step below, or exactly with 0. A wave is built again whenever
    /// the count changes, so a pitch, detune, or sync that moves all the time builds one at every
    /// look where the count is exact, and only at a step with steps. The cost is treble: with
    /// 8 steps an octave, the highest harmonic kept may be as low as 2^(-1/8) of the limit, 22
    /// kHz in place of 24 at 48 kHz.
    pub steps_an_octave: u32,
}

/// The steps an octave the quality setting offers, in its order, 0 for exact.
const QUALITIES_IN_ORDER: [u32; 4] = [0, 16, 8, 4];

/// The most steps an octave, and so the most counts, [`MOST_HARMONICS`] being 2^10, that a
/// voice's wave may be built with.
const MOST_STEPS: usize = 16 * 10 + 1;

/// The most copies a wavetable oscillator plays at once.
pub const MOST_COPIES: usize = 16;

/// How many lanes of unison are worked side by side. [`MOST_COPIES`] is a whole number of them,
/// so a group never runs past the lanes a voice keeps.
const GROUP: usize = 8;

impl WavetableOscillator {
    /// The pitch.
    pub const PITCH: usize = 0;
    /// The phase.
    pub const PHASE: usize = 1;
    /// Where in the table it plays.
    pub const FRAME: usize = 2;
    /// How far the outermost copies are detuned, in semitones.
    pub const DETUNE: usize = 3;
    /// How much of the middle pair against the rest.
    pub const BLEND: usize = 4;
    /// How far the copies are spread between the channels.
    pub const SPREAD: usize = 5;
    /// How far the phase is warped.
    pub const WARP: usize = 6;
    /// Where the warp sits in the cycle, in cycles.
    pub const WARP_PHASE: usize = 7;
    /// How far the spectrum is warped.
    pub const SPECTRAL: usize = 8;
    /// The frequency, used instead of the pitch with a key tracking of 0.
    pub const FREQUENCY: usize = 9;

    /// How long a wave is played before the next is built, and how long the fade to it takes.
    const REBUILT_EVERY_SECONDS: f64 = 0.007;

    /// A wavetable at a multiple of the note's frequency, which starts its wave with the note and
    /// rests at its first frame.
    pub fn ratio(table: Arc<Wavetable>, ratio: f64) -> Self {
        Self {
            pitch: pitch::semitones_between(1.0, ratio) as f32,
            tracking: 1.0,
            retrigger: Retrigger::EveryNote,
            ..Self::alone(table)
        }
    }

    /// A wavetable at a fixed frequency, which notes do not disturb.
    pub fn hertz(table: Arc<Wavetable>, frequency: f64) -> Self {
        Self {
            pitch: 0.0,
            tracking: 0.0,
            frequency: frequency as f32,
            retrigger: Retrigger::Never,
            ..Self::alone(table)
        }
    }

    /// One copy, at the first frame, at 440 Hz, going back to its start with every note; and,
    /// for when there are more copies, Vital's detune curve and blend, a detune of a fifth of a
    /// semitone, a full spread, and no random phase.
    fn alone(table: Arc<Wavetable>) -> Self {
        Self {
            table,
            table_name: "wavetable".into(),
            pitch: 0.0,
            tracking: 0.0,
            frequency: 440.0,
            retrigger: Retrigger::EveryNote,
            frame: 0.0,
            unison: 1,
            detune: 0.2,
            detune_power: 1.5,
            blend: 0.8,
            spread: 1.0,
            random_phase: 0.0,
            warp: PhaseWarp::None,
            warp_amount: 0.0,
            spectral: SpectralWarp::None,
            spectral_amount: 0.0,
            steps_an_octave: 8,
        }
    }

    /// The same oscillator with a spectral warp, at the amount where it leaves the spectrum as
    /// it is.
    pub fn spectrally(self, spectral: SpectralWarp) -> Self {
        Self {
            spectral,
            spectral_amount: spectral.neutral(),
            ..self
        }
    }

    /// The same oscillator with a phase warp, at the amount where it leaves the phase as it is.
    pub fn warped(self, warp: PhaseWarp) -> Self {
        Self {
            warp,
            warp_amount: warp.neutral(),
            ..self
        }
    }

    /// The same oscillator with so many copies.
    pub fn copies(self, unison: usize) -> Self {
        Self { unison, ..self }
    }

    fn pairs(&self) -> usize {
        self.unison.clamp(1, MOST_COPIES).div_ceil(2)
    }

    fn every(config: &EngineConfig) -> u32 {
        ((Self::REBUILT_EVERY_SECONDS * config.sample_rate).round() as u32).max(1)
    }
}

/// What a wave was built from: where in the table, to the bit, how many harmonics, the spectral
/// warp's amount, to the bit, and, for vocode, the pitch.
type Built = (u32, usize, u32, u64);

struct WaveVoice {
    /// The phase of each lane: pair by pair, left then right.
    phases: [Phase; MOST_COPIES],
    /// Each lane's step, and the pitch of each channel and the detune it was worked out from.
    steps: [Phase; MOST_COPIES],
    hertz_was: [u32; 2],
    /// Each lane's ratio to the voice's pitch, the greatest of them, and the detune they are for.
    ratios: [f64; MOST_COPIES],
    sharpest: f64,
    detune_was: u32,
    /// The gains of the middle pair and the rest, and the blend they are for.
    gains: (f32, f32),
    /// The same gains lane by lane, and nothing for the lanes beyond the copies.
    lane_gains: [f32; MOST_COPIES],
    blend_was: u32,
    /// How much of each channel stays and how much of the other joins it, and the spread.
    spreading: (f32, f32),
    spread_was: u32,
    /// Drawn from for the phases at a note's start.
    random: u64,
    /// The warp at the amount it was last worked out for, and that amount.
    warp: Warp,
    warp_was: u32,
    /// The wave being faded to, or played, and the one before it.
    waves: [Wave; 2],
    /// Which of the two is being faded to.
    current: usize,
    built: Option<Built>,
    /// Samples until the next wave is looked at: at 0, it is looked at before the next sample.
    until: u32,
    /// Samples of the fade done; at the length of a fade or beyond, there is none.
    faded: u32,
}

struct Wavetables {
    table: Arc<Wavetable>,
    copies: usize,
    pairs: usize,
    /// Each pair's share of the way out, bent by the curve.
    outward: [f64; MOST_COPIES / 2],
    random_phase: f32,
    warping: PhaseWarp,
    spectral: SpectralWarp,
    /// What a spectral warp works in.
    warping_room: SpectralScratch,
    voices: Vec<WaveVoice>,
    inverse: RealInverse,
    spectrum: Box<[Complex]>,
    scratch: Box<[f32]>,
    /// One over the sample rate.
    period: f64,
    every: u32,
    retrigger: Retrigger,
    /// Which input gives the frequency: the pitch, or the frequency itself.
    by: usize,
    /// Which of the patch's voices these are.
    numbering: Numbering,
    /// The counts of harmonics a wave may be built with, rising, of which the first `counts`
    /// are used; none, for exactly as many as the pitch allows.
    steps: [u16; MOST_STEPS],
    counts: usize,
}

impl ModuleSpec for WavetableOscillator {
    fn name(&self) -> &'static str {
        "wavetable oscillator"
    }

    fn short_name(&self) -> &'static str {
        "wavetable"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn freed(&self) -> Option<Arc<dyn ModuleSpec>> {
        Some(Arc::new(Self {
            tracking: 0.0,
            frequency: 2.0,
            retrigger: Retrigger::Never,
            ..self.clone()
        }))
    }

    fn tables(&self) -> Vec<(&'static str, Arc<Wavetable>)> {
        vec![("table", Arc::clone(&self.table))]
    }

    fn settings(&self) -> Vec<Setting> {
        let choice = |chosen, options| SettingValue::Choice { chosen, options };
        vec![
            Setting {
                category: "",
                name: "table",
                value: SettingValue::Table {
                    name: self.table_name.clone(),
                },
            },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Number {
                    value: self.tracking,
                    unit: "",
                },
            },
            Setting {
                category: "",
                name: "retrigger",
                value: choice(
                    self.retrigger.oscillator_choice(),
                    options::OSCILLATOR_RETRIGGERS,
                ),
            },
            Setting {
                category: "",
                name: "unison",
                value: SettingValue::Whole {
                    value: self.unison as i64,
                    least: 1,
                    most: MOST_COPIES as i64,
                },
            },
            Setting {
                category: "",
                name: "detune curve",
                value: SettingValue::Number {
                    value: self.detune_power,
                    unit: "",
                },
            },
            Setting {
                category: "",
                name: "random phase",
                value: SettingValue::Number {
                    value: f64::from(self.random_phase),
                    unit: "",
                },
            },
            Setting {
                category: "",
                name: "warp",
                value: choice(
                    PHASE_WARPS_IN_ORDER
                        .iter()
                        .position(|&warp| warp == self.warp)
                        .unwrap_or(0),
                    options::PHASE_WARPS,
                ),
            },
            Setting {
                category: "",
                name: "spectral warp",
                value: choice(
                    SPECTRAL_WARPS_IN_ORDER
                        .iter()
                        .position(|&warp| warp == self.spectral)
                        .unwrap_or(0),
                    options::SPECTRAL_WARPS,
                ),
            },
            Setting {
                category: "",
                name: "quality",
                value: choice(
                    QUALITIES_IN_ORDER
                        .iter()
                        .position(|&steps| steps == self.steps_an_octave)
                        .unwrap_or(0),
                    options::QUALITIES,
                ),
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "table" => match change {
                SettingChange::Table(table, name) => {
                    changed.table = Arc::clone(table);
                    changed.table_name = name.clone();
                }
                _ => return Err(EditError::WrongKindOfValue),
            },
            "key tracking" => changed.tracking = change.number()?,
            "retrigger" => {
                changed.retrigger =
                    Retrigger::for_oscillator(change.choice(options::OSCILLATOR_RETRIGGERS)?)
            }
            "unison" => changed.unison = change.whole(1, MOST_COPIES as i64)? as usize,
            "detune curve" => changed.detune_power = change.number()?,
            "random phase" => {
                let amount = change.number()?;
                if !(0.0..=1.0).contains(&amount) {
                    return Err(EditError::OutOfRange);
                }
                changed.random_phase = amount as f32;
            }
            "warp" => {
                changed =
                    changed.warped(PHASE_WARPS_IN_ORDER[change.choice(options::PHASE_WARPS)?]);
            }
            "spectral warp" => {
                changed = changed
                    .spectrally(SPECTRAL_WARPS_IN_ORDER[change.choice(options::SPECTRAL_WARPS)?]);
            }
            "quality" => {
                changed.steps_an_octave = QUALITIES_IN_ORDER[change.choice(options::QUALITIES)?];
            }
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::pitch("pitch", self.pitch, self.tracking).used(self.tracking != 0.0),
            Input::stereo_parameter("phase", 0.0, Combines::Adds).unit("cycles"),
            Input::parameter("frame", self.frame, Combines::Adds),
            Input::parameter("detune", self.detune, Combines::Adds).unit("semitones").range(0.0, 12.0),
            Input::parameter("blend", self.blend, Combines::Adds),
            Input::parameter("spread", self.spread, Combines::Adds),
            Input::parameter("warp", self.warp_amount, Combines::Adds),
            Input::parameter("warp phase", 0.0, Combines::Adds),
            Input::parameter("spectral warp", self.spectral_amount, Combines::Adds),
            Input::frequency("frequency", self.frequency).used(self.tracking == 0.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        if self.tracking == 0.0 {
            Voicing::Global
        } else {
            Voicing::PerVoice
        }
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        size_of::<Wavetables>()
            + voices * (size_of::<WaveVoice>() + 2 * Wave::MEMORY)
            + BINS * size_of::<Complex>()
            + SpectralScratch::MEMORY
            + Wave::SCRATCH * size_of::<f32>()
            + RealInverse::memory(FRAME_BITS)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        let every = WavetableOscillator::every(config);
        let copies = self.unison.clamp(1, MOST_COPIES);
        let pairs = self.pairs();
        let bump = if copies % 2 == 0 { 1.0 } else { 0.0 };
        let power = self.detune_power;
        let outward = std::array::from_fn(|pair| {
            let t = (2.0 * pair as f64 + bump) / (copies.max(2) - 1) as f64;
            if power.abs() < 0.005 {
                t
            } else {
                libm::expm1(power * t) / libm::expm1(power)
            }
        });
        // Nothing is ever the NaN with every bit set, so every cache starts stale.
        const STALE: u32 = u32::MAX;
        let mut voices_made = Vec::with_capacity(voices);
        voices_made.extend((0..voices).map(|voice| WaveVoice {
            phases: [0; MOST_COPIES],
            steps: [0; MOST_COPIES],
            hertz_was: [STALE; 2],
            ratios: [1.0; MOST_COPIES],
            sharpest: 1.0,
            detune_was: STALE,
            gains: (1.0, 0.0),
            lane_gains: [0.0; MOST_COPIES],
            blend_was: STALE,
            spreading: (1.0, 0.0),
            spread_was: STALE,
            random: seed(numbering.number(voice)),
            warp: Warp::new(self.warp, self.warp_amount),
            warp_was: STALE,
            waves: [Wave::new(), Wave::new()],
            current: 0,
            built: None,
            until: 0,
            faded: every,
        }));
        // floor(2^(k / n)) for k from 0 to 10 n, by our own exp2 so that every machine has the
        // same steps; 2^10 is exact, so the last is all the harmonics there are.
        let mut steps = [0u16; MOST_STEPS];
        let n = self.steps_an_octave.min(16) as usize;
        let counts = if n == 0 { 0 } else { 10 * n + 1 };
        for (k, step) in steps.iter_mut().take(counts).enumerate() {
            *step = pitch::semitones_from(1.0, 12.0 * k as f64 / n as f64).floor() as u16;
        }
        Box::new(Wavetables {
            table: Arc::clone(&self.table),
            copies,
            pairs,
            outward,
            random_phase: self.random_phase,
            warping: self.warp,
            spectral: self.spectral,
            warping_room: SpectralScratch::new(),
            voices: voices_made,
            inverse: RealInverse::new(FRAME_BITS),
            spectrum: vec![Complex::ZERO; BINS].into_boxed_slice(),
            scratch: vec![0.0; Wave::SCRATCH].into_boxed_slice(),
            period: 1.0 / config.sample_rate,
            every,
            retrigger: self.retrigger,
            numbering,
            by: if self.tracking == 0.0 {
                WavetableOscillator::FREQUENCY
            } else {
                WavetableOscillator::PITCH
            },
            steps,
            counts,
        })
    }
}

/// sin(pi x / 2) and cos(pi x / 2), for x from 0 to 1, by the oscillator's sine.
fn quarter_turn(x: f32) -> (f32, f32) {
    let x = f64::from(x);
    (
        sin_of_phase(phase_of_cycles(x / 4.0)),
        sin_of_phase(phase_of_cycles((1.0 - x) / 4.0)),
    )
}

impl Wavetables {
    /// How far into the 7 ms a voice looks again at its wave, after its note's first: spread
    /// evenly over the patch's voices, by the patch's number for the voice.
    fn stagger(&self, voice: usize) -> u32 {
        let number = self.numbering.number(voice) as u64;
        (number * u64::from(self.every) / self.numbering.patch as u64) as u32
    }

    /// Builds the voice's wave again if what it would be built from has changed: `position` in
    /// the table, `fastest`, the greatest step of any lane in cycles a sample, the spectral warp's
    /// `amount`, and, for vocode, `hertz`, the voice's pitch. The first wave a voice has since its
    /// note is played at once; any after, faded to.
    fn look_again(&mut self, voice: usize, position: f32, fastest: f64, amount: f32, hertz: f64) {
        let harmonics = if fastest > 0.0 {
            (0.5 / fastest).min(MOST_HARMONICS as f64) as usize
        } else {
            MOST_HARMONICS
        };
        let steps = &self.steps[..self.counts];
        let harmonics = match steps.partition_point(|&step| usize::from(step) <= harmonics) {
            _ if steps.is_empty() => harmonics,
            0 => 0,
            below => usize::from(steps[below - 1]),
        };
        let position = position.clamp(0.0, 1.0);
        let hertz = if self.spectral == SpectralWarp::Vocode {
            hertz
        } else {
            0.0
        };
        let built = (
            position.to_bits(),
            harmonics,
            amount.to_bits(),
            hertz.to_bits(),
        );
        let playing = &mut self.voices[voice];
        if playing.built == Some(built) {
            return;
        }
        playing.faded = if playing.built.is_some() {
            0
        } else {
            self.every
        };
        playing.built = Some(built);
        playing.current = 1 - playing.current;
        warped_spectrum(
            &self.table,
            position,
            harmonics,
            self.spectral,
            amount,
            hertz,
            &mut self.spectrum,
            &mut self.warping_room,
        );
        playing.waves[playing.current].build(&self.spectrum, &self.inverse, &mut self.scratch);
    }

    /// Brings a voice's ratios, steps, gains, and spreading up to date with the detune, pitch,
    /// blend, and spread it hears, working out again only what has changed.
    fn keep_up(
        &mut self,
        voice: usize,
        detune: f32,
        hertz: [f32; 2],
        blend: f32,
        spread: f32,
        warp: f32,
    ) {
        let (pairs, period) = (self.pairs, self.period);
        let playing = &mut self.voices[voice];
        if warp.to_bits() != playing.warp_was {
            playing.warp_was = warp.to_bits();
            playing.warp = Warp::new(self.warping, warp);
        }
        let mut steps_stale = false;
        if detune.to_bits() != playing.detune_was {
            playing.detune_was = detune.to_bits();
            // As pitch::semitones_from(1.0, ...) for each pair, all pairs at once.
            let ups = pitch::exp2_many(&std::array::from_fn::<f64, { MOST_COPIES / 2 }, _>(
                |pair| self.outward[pair] * f64::from(detune) / 12.0,
            ));
            let mut sharper = [1.0f64; MOST_COPIES / 2];
            for pair in 0..pairs {
                let up = 1.0 * ups[pair];
                // Pair by pair, the left is flat and the right sharp, and then the other way.
                let (left, right) = if pair % 2 == 0 {
                    (1.0 / up, up)
                } else {
                    (up, 1.0 / up)
                };
                playing.ratios[2 * pair] = left;
                playing.ratios[2 * pair + 1] = right;
                sharper[pair] = left.max(right);
            }
            // The greatest by halves, where one after another made a chain of sixteen that each
            // waited on the last; a maximum is the same whichever order it is taken in.
            let mut width = MOST_COPIES / 2;
            while width > 1 {
                width /= 2;
                for k in 0..width {
                    sharper[k] = sharper[k].max(sharper[k + width]);
                }
            }
            playing.sharpest = sharper[0];
            steps_stale = true;
        }
        for side in 0..2 {
            if steps_stale || hertz[side].to_bits() != playing.hertz_was[side] {
                playing.hertz_was[side] = hertz[side].to_bits();
                let step = f64::from(hertz[side]) * period;
                for pair in 0..pairs {
                    let lane = 2 * pair + side;
                    playing.steps[lane] = step_of(step * playing.ratios[lane]);
                }
            }
        }
        if blend.to_bits() != playing.blend_was {
            playing.blend_was = blend.to_bits();
            playing.gains = if self.copies <= 2 {
                (1.0, 0.0)
            } else {
                let b = blend.clamp(0.0, 1.0);
                let middle = 1.0 - 0.6 * b;
                let rest = 0.6 * (1.0 - (1.0 - b) * (1.0 - b));
                let rest_pairs = (pairs - 1) as f32;
                let gain = 1.0 / (middle * middle + rest * rest * rest_pairs).sqrt();
                (gain * middle, gain * rest)
            };
            let (middle, rest) = playing.gains;
            playing.lane_gains = std::array::from_fn(|lane| match lane {
                0 | 1 => middle,
                _ if lane < 2 * pairs => rest,
                _ => 0.0,
            });
        }
        if spread.to_bits() != playing.spread_was {
            playing.spread_was = spread.to_bits();
            let x = 0.5 + 0.5 * spread.clamp(0.0, 1.0);
            playing.spreading = if x >= 1.0 {
                (1.0, 0.0)
            } else {
                quarter_turn(x)
            };
        }
    }
}

impl Module for Wavetables {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        for &voice in voices.sounding() {
            let pitch = inputs.stereo(self.by, voice);
            let phase = inputs.stereo(WavetableOscillator::PHASE, voice);
            let frame = inputs.mono(WavetableOscillator::FRAME, voice);
            let detune = inputs.mono(WavetableOscillator::DETUNE, voice);
            let blend = inputs.mono(WavetableOscillator::BLEND, voice);
            let spread = inputs.mono(WavetableOscillator::SPREAD, voice);
            let warp = inputs.mono(WavetableOscillator::WARP, voice);
            let warp_phase = inputs.mono(WavetableOscillator::WARP_PHASE, voice);
            let spectral = inputs.mono(WavetableOscillator::SPECTRAL, voice);
            let [left, right] = outputs.stereo(0, voice);
            // One copy whose two channels hear alike and are in step is made once and copied.
            let alike = self.copies == 1
                && same(pitch[0], pitch[1])
                && same(phase[0], phase[1])
                && self.voices[voice].phases[0] == self.voices[voice].phases[1];
            let lanes = if alike { 1 } else { 2 * self.pairs };
            for n in 0..left.len() {
                let hertz = [pitch[0][n], pitch[1][n]];
                self.keep_up(voice, detune[n], hertz, blend[n], spread[n], warp[n]);
                if self.voices[voice].until == 0 {
                    let first = self.voices[voice].built.is_none();
                    let playing = &self.voices[voice];
                    let pitch_hertz = f64::from(hertz[0]).abs().max(f64::from(hertz[1]).abs());
                    let fastest =
                        pitch_hertz * self.period * playing.sharpest * playing.warp.speed();
                    self.look_again(voice, frame[n], fastest, spectral[n], pitch_hertz);
                    // After a note's first wave, each voice looks again at a different point of
                    // the 7 ms, by its number, so that a chord struck at once does not build
                    // all its waves in the same block for as long as it is held.
                    self.voices[voice].until = if first {
                        self.every - self.stagger(voice)
                    } else {
                        self.every
                    };
                }
                let every = self.every;
                let playing = &mut self.voices[voice];
                playing.until -= 1;
                let fade = (playing.faded < every).then(|| {
                    playing.faded += 1;
                    playing.faded as f32 / every as f32
                });
                let (now, before) = (
                    &playing.waves[playing.current],
                    &playing.waves[1 - playing.current],
                );
                let offsets = [offset_of(phase[0][n]), offset_of(phase[1][n])];
                let warp_offset = offset_of(warp_phase[n]);
                let (middle, rest) = playing.gains;
                let mut sides = [0.0f32; 2];
                if lanes >= 4 {
                    // Eight lanes at a time, side by side, the last group filled out with lanes
                    // at no gain. Each lane's sample is what the loop below makes it; they are
                    // summed lane by lane across the groups, then each side's in order.
                    let warping = self.warping != PhaseWarp::None;
                    let mut sums = [0.0f32; GROUP];
                    for start in (0..lanes).step_by(GROUP) {
                        let mut at: [Phase; GROUP] = std::array::from_fn(|k| {
                            playing.phases[start + k].wrapping_add(offsets[k % 2])
                        });
                        let mut loud = [1.0f32; GROUP];
                        if warping {
                            for k in 0..GROUP {
                                (at[k], loud[k]) = playing.warp.apply(at[k], warp_offset);
                            }
                        }
                        let mut samples = now.read_many(&at);
                        if let Some(share) = fade {
                            let was = before.read_many(&at);
                            for k in 0..GROUP {
                                samples[k] = was[k] + (samples[k] - was[k]) * share;
                            }
                        }
                        let gains = &playing.lane_gains[start..start + GROUP];
                        for k in 0..GROUP {
                            sums[k] += gains[k] * (samples[k] * loud[k]);
                        }
                        let (phases, steps) = (
                            &mut playing.phases[start..start + GROUP],
                            &playing.steps[start..start + GROUP],
                        );
                        for k in 0..GROUP {
                            phases[k] = phases[k].wrapping_add(steps[k]);
                        }
                    }
                    for (k, &sum) in sums.iter().enumerate() {
                        sides[k % 2] += sum;
                    }
                }
                for lane in (0..lanes).take_while(|_| lanes < 4) {
                    let at = playing.phases[lane].wrapping_add(offsets[lane % 2]);
                    let (at, loud) = playing.warp.apply(at, warp_offset);
                    let sample = now.read(at);
                    let sample = match fade {
                        Some(share) => {
                            let was = before.read(at);
                            was + (sample - was) * share
                        }
                        None => sample,
                    } * loud;
                    let gain = if lane < 2 { middle } else { rest };
                    sides[lane % 2] += gain * sample;
                    playing.phases[lane] = playing.phases[lane].wrapping_add(playing.steps[lane]);
                }
                if alike {
                    sides[1] = sides[0];
                    playing.phases[1] = playing.phases[0];
                }
                let (stay, cross) = playing.spreading;
                if cross == 0.0 && stay == 1.0 {
                    left[n] = sides[0];
                    right[n] = sides[1];
                } else {
                    left[n] = sides[0] * stay + sides[1] * cross;
                    right[n] = sides[1] * stay + sides[0] * cross;
                }
            }
        }
    }

    fn note_on(&mut self, voice: usize, first: bool) {
        let (lanes, amount) = (2 * self.pairs, self.random_phase);
        let odd = self.copies % 2 == 1;
        let playing = &mut self.voices[voice];
        playing.until = 0;
        if self.retrigger.restarts(first) {
            playing.built = None;
            for lane in 0..lanes {
                playing.phases[lane] = if amount == 0.0 {
                    0
                } else {
                    phase_of_cycles(draw(&mut playing.random) * 0.5 * f64::from(amount))
                };
            }
            // The copy in the middle is the same in both channels.
            if odd {
                playing.phases[0] = playing.phases[1];
            }
        }
    }
}
