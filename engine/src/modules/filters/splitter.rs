//! The band splitter: sound in, so many bands out, lowest first, that add up to the sound again.
//! How they add up is a setting, the three sums of calmsynth_dsp::crossover: exact, one-pole bands
//! adding up to the sound to rounding; Linkwitz-Riley, 24 dB an octave, adding up in level with the
//! phase turned; and linear phase, steep and in phase, adding up exactly a latency late. No filter
//! without latency can be both steep and exact, hence three. Its voicing follows its inputs; the
//! linear phase's latency is declared, and the plan pads the rest of the patch by it
//! (docs/engine/planning.md). The multiband compressor splits by the same code, [`Splitting`].
//!
//! The player's list shows it as three shortcuts, the exact, Linkwitz-Riley, and linear-phase
//! splitters, each this kind with its sum chosen; the kind itself is not listed.
//!
//! Tested in testing/tests/splitter.rs: each sum's bands added up against the saw they split, for
//! 2 to 40 bands, the linear phase a latency late and declaring it; the latency setting; saving;
//! moving tops in any blocks and as the reference; the bands changed and refused while in use;
//! and the crossovers themselves in dsp/src/crossover.rs. The ignored test `cost` measures the
//! linear phase: a saw through four bands at 0.02 s is 3.3 percent of real time for one voice
//! and 25 for eight; at 0.1 s and eight voices 195 percent, as eight voices' kernels and history,
//! 300 KB each, no longer fit a core's cache. A long linear-phase splitter belongs after the
//! summed voices, where it costs as one voice.
//!
//! Open: a partitioned FFT convolution would cut the long linear-phase kernels several times
//! over; a Kaiser window would trade the Blackman's 74 dB of stopband for a narrower transition.

use std::sync::Arc;

use calmsynth_dsp::crossover::{self, LinearPhase, Section, Split};

use crate::document::EditError;
use crate::module::{
    CHUNK, Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output,
    Voice, VoiceInputs, VoiceOutputs, Voicing, lasting,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// Splits sound into bands, lowest first, each up to its top, the last up to half the sample
/// rate: exactly, so the bands add up to the sound; Linkwitz-Riley, steeper, adding up to it in
/// level with its phase turned; or linear phase, steep and adding up to the sound a latency late.
/// The number of bands is a setting, 2 or more with no most of its own, and fewer may be set
/// only while no connection uses a band that would go. Each top is an input, in hertz; the tops
/// need not be in order, and out of order the bands are odd and still add up.
#[derive(Clone, Debug, PartialEq)]
pub struct Splitter {
    pub bands: usize,
    pub split: Split,
    /// Where each band's top rests, one for each band but the last.
    pub tops: Vec<f32>,
    /// How late the linear-phase bands are, in seconds; the length of their kernels is twice it.
    /// It is also their sharpness: a Blackman window's transition is a width, 2.75 / latency
    /// hertz, 140 Hz at 0.02 s, whatever the crossover, so a low crossover needs a long latency.
    pub latency: f64,
}

pub(crate) const SPLITS: [Split; 3] = [Split::Exact, Split::LinkwitzRiley, Split::LinearPhase];

/// The latency a linear-phase splitter starts with, and the least and most it may have.
pub const LATENCY: f64 = 0.02;
pub const LEAST_LATENCY: f64 = 0.001;
pub const MOST_LATENCY: f64 = 0.1;

/// The most bands the setting takes. Nothing in the splitter needs a most: this is a guard
/// against a slip of the keyboard asking for a million, which the Linkwitz-Riley allpasses,
/// one for each band under each crossover, would turn into terabytes; at 1024 they are 8 MB a
/// voice.
pub const MOST_BANDS: usize = 1024;

impl Splitter {
    pub const AUDIO: usize = 0;

    /// The input of band `band`'s top, from 0.
    pub const fn top(band: usize) -> usize {
        1 + band
    }

    /// So many bands, exact, with tops spread evenly in octaves from 200 Hz to 5 kHz; two bands
    /// split at 1 kHz.
    pub fn new(bands: usize) -> Self {
        let bands = bands.clamp(2, MOST_BANDS);
        let crossovers = bands - 1;
        let tops = (0..crossovers)
            .map(|k| {
                if crossovers == 1 {
                    1000.0
                } else {
                    200.0 * 25f32.powf(k as f32 / (crossovers - 1) as f32)
                }
            })
            .collect();
        Self {
            bands,
            split: Split::Exact,
            tops,
            latency: LATENCY,
        }
    }

    /// The same, split as `split` says.
    pub fn summed(self, split: Split) -> Self {
        Self { split, ..self }
    }

    /// The scratch a voice keeps beyond its splitting, in floats: a chunk of every band for each
    /// channel, gathered before the outputs are written.
    fn scratch_len(&self) -> usize {
        2 * self.bands * CHUNK
    }
}

/// How late linear-phase bands are in samples, at least one, for a latency in seconds.
pub(crate) fn late_by(latency: f64, config: &EngineConfig) -> usize {
    ((latency * config.sample_rate).round() as usize).max(1)
}

/// The splitting of a voice's two channels, a sample at a time, shared by the splitter and the
/// multiband compressor: the filters of both channels, and the scratch of the warped tops and of
/// a sample of every band.
pub(crate) struct Splitting {
    split: Split,
    period: f32,
    channels: [crossover::Splitter; 2],
    /// The linear-phase channels, where the split is linear phase.
    linear: Option<[LinearPhase; 2]>,
    g: Box<[f32]>,
    here: Box<[f32]>,
}

impl Splitting {
    /// The bytes [`Splitting::new`] allocates, for so many bands, split so, `m` samples late
    /// where linear phase.
    pub(crate) fn memory(split: Split, bands: usize, m: usize) -> usize {
        let crossovers = bands - 1;
        let linear = match split {
            Split::LinearPhase => 2 * LinearPhase::storage_len(m, crossovers) * size_of::<f32>(),
            _ => 0,
        };
        let sections = 2 * crossover::Splitter::storage_len(crossovers) * size_of::<Section>();
        linear + sections + (crossovers + bands) * size_of::<f32>()
    }

    /// For as many bands as one more than the tops, linear-phase kernels built for the tops,
    /// which are gathered in its own scratch so that nothing else is allocated.
    pub(crate) fn new(
        split: Split,
        tops: impl ExactSizeIterator<Item = f32>,
        m: usize,
        config: &EngineConfig,
    ) -> Self {
        let crossovers = tops.len();
        let mut g = vec![0.0; crossovers].into_boxed_slice();
        for (g, top) in g.iter_mut().zip(tops) {
            *g = top;
        }
        Self {
            split,
            period: (1.0 / config.sample_rate) as f32,
            channels: [(); 2].map(|()| {
                let storage = vec![Section::default(); crossover::Splitter::storage_len(crossovers)];
                crossover::Splitter::new(storage.into_boxed_slice(), crossovers)
            }),
            linear: (split == Split::LinearPhase).then(|| {
                [(); 2].map(|()| {
                    let storage = vec![0.0; LinearPhase::storage_len(m, crossovers)].into_boxed_slice();
                    LinearPhase::new(storage, m, crossovers, config.sample_rate as f32, &g)
                })
            }),
            g,
            here: vec![0.0; crossovers + 1].into_boxed_slice(),
        }
    }

    /// Forgets the sound it holds, as when it was made.
    pub(crate) fn clear(&mut self) {
        for channel in &mut self.channels {
            channel.clear();
        }
        if let Some(linear) = &mut self.linear {
            for channel in linear {
                channel.clear();
            }
        }
    }

    /// Splits a sample `x` of `channel`, each band's top in hertz as `top` gives it, and gives
    /// every band's sample, lowest first.
    #[inline]
    pub(crate) fn split(&mut self, channel: usize, x: f32, top: impl Fn(usize) -> f32) -> &[f32] {
        if let Some(linear) = &mut self.linear {
            for (k, g) in self.g.iter_mut().enumerate() {
                *g = top(k);
            }
            linear[channel].split(x, &self.g, &mut self.here);
        } else {
            for (k, g) in self.g.iter_mut().enumerate() {
                *g = crossover::warped(top(k), self.period);
            }
            self.channels[channel].split(self.split, x, &self.g, &mut self.here);
        }
        &self.here
    }
}

struct SplitterVoice {
    bands: usize,
    splitting: Splitting,
    scratch: Box<[f32]>,
}

impl ModuleSpec for Splitter {
    fn name(&self) -> &'static str {
        "band splitter"
    }

    fn short_name(&self) -> &'static str {
        "split"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![
            Setting {
                category: "",
                name: "bands",
                value: SettingValue::Whole {
                    value: self.bands as i64,
                    least: 2,
                    most: MOST_BANDS as i64,
                },
            },
            Setting {
                category: "",
                name: "sum",
                value: SettingValue::Choice {
                    chosen: SPLITS.iter().position(|&s| s == self.split).unwrap_or(0),
                    options: options::SPLITS,
                },
            },
        ];
        // The latency is the linear-phase split's alone, and is offered only then; it is kept,
        // and may be set, whatever the split, so that a saved patch loads in any order.
        if self.split == Split::LinearPhase {
            settings.push(Setting {
                category: "",
                name: "latency",
                value: SettingValue::Number {
                    value: self.latency,
                    unit: "seconds",
                },
            });
        }
        settings
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "bands" => {
                let bands = change.whole(2, MOST_BANDS as i64)? as usize;
                // A top that is new starts two octaves above the one below it; one that goes
                // is forgotten with its band.
                changed.tops.truncate(bands - 1);
                while changed.tops.len() < bands - 1 {
                    let below = changed.tops.last().copied().unwrap_or(250.0);
                    changed.tops.push((below * 4.0).min(20_000.0));
                }
                changed.bands = bands;
            }
            "sum" => changed.split = SPLITS[change.choice(options::SPLITS)?],
            "latency" => changed.latency = change.number()?.clamp(LEAST_LATENCY, MOST_LATENCY),
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        let mut inputs = vec![Input::audio("audio")];
        inputs.extend(self.tops.iter().enumerate().map(|(k, &top)| {
            Input::stereo_parameter(lasting(&format!("band {} up to", k + 1)), top, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(50.0)
        }));
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        (0..self.bands)
            .map(|k| Output::audio(lasting(&format!("band {}", k + 1))))
            .collect()
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, config: &EngineConfig) -> usize {
        match self.split {
            Split::LinearPhase => late_by(self.latency, config),
            _ => 0,
        }
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let splitting = Splitting::memory(self.split, self.bands, late_by(self.latency, config));
        let scratch = self.scratch_len() * size_of::<f32>();
        Each::<SplitterVoice>::memory(voices) + voices * (splitting + scratch)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let m = late_by(self.latency, config);
        Each::build(numbering.count, || SplitterVoice {
            bands: self.bands,
            splitting: Splitting::new(self.split, self.tops.iter().copied(), m, config),
            scratch: vec![0.0; self.scratch_len()].into_boxed_slice(),
        })
    }
}

impl Voice for SplitterVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let bands = self.bands;
        let span = inputs.span();
        let sound = inputs.stereo(Splitter::AUDIO);
        let split = &mut self.scratch;
        for channel in 0..2 {
            for at in 0..span {
                let top = |k| inputs.channel(Splitter::top(k), channel)[at];
                let here = self.splitting.split(channel, sound[channel][at], top);
                for (band, &value) in here.iter().enumerate() {
                    split[(channel * bands + band) * CHUNK + at] = value;
                }
            }
        }
        for band in 0..bands {
            let [left, right] = outputs.stereo(band);
            let (l, r) = (band * CHUNK, (bands + band) * CHUNK);
            left.copy_from_slice(&split[l..l + span]);
            right.copy_from_slice(&split[r..r + span]);
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.splitting.clear();
    }
}
