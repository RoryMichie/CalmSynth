//! The band splitter: sound in, so many bands out, lowest first, that add up to the sound again.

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
/// only while no connection uses a band that would go. Each top is an input, in hertz.
#[derive(Clone, Debug, PartialEq)]
pub struct Splitter {
    pub bands: usize,
    pub split: Split,
    /// Where each band's top rests, one for each band but the last.
    pub tops: Vec<f32>,
    /// How late the linear-phase bands are, in seconds; the length of their kernels is twice it.
    pub latency: f64,
}

const SPLITS: [Split; 3] = [Split::Exact, Split::LinkwitzRiley, Split::LinearPhase];

/// The latency a linear-phase splitter starts with, and the least and most it may have.
pub const LATENCY: f64 = 0.02;
pub const LEAST_LATENCY: f64 = 0.001;
pub const MOST_LATENCY: f64 = 0.1;

/// The most bands the setting takes. Nothing in the splitter needs a most: this is a guard
/// against a slip of the keyboard asking for a million, which the Linkwitz-Riley allpasses,
/// one for each band under each crossover, would turn into terabytes.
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

    /// How late the linear-phase bands are in samples, at least one.
    fn late_by(&self, config: &EngineConfig) -> usize {
        ((self.latency * config.sample_rate).round() as usize).max(1)
    }

    /// The scratch a voice keeps, in floats: the warped tops, a sample of every band, and then
    /// a chunk of every band for each channel, gathered before the outputs are written.
    fn scratch_len(&self) -> usize {
        (self.bands - 1) + self.bands + 2 * self.bands * CHUNK
    }
}

struct SplitterVoice {
    split: Split,
    bands: usize,
    period: f32,
    channels: [crossover::Splitter; 2],
    /// The linear-phase channels, where the split is linear phase.
    linear: Option<[LinearPhase; 2]>,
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
            Split::LinearPhase => self.late_by(config),
            _ => 0,
        }
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let crossovers = self.bands - 1;
        let linear = match self.split {
            Split::LinearPhase => {
                2 * LinearPhase::storage_len(self.late_by(config), crossovers) * size_of::<f32>()
            }
            _ => 0,
        };
        let sections = 2 * crossover::Splitter::storage_len(crossovers) * size_of::<Section>();
        let scratch = self.scratch_len() * size_of::<f32>();
        Each::<SplitterVoice>::memory(voices) + voices * (sections + linear + scratch)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (m, crossovers) = (self.late_by(config), self.bands - 1);
        Each::build(numbering.count, || SplitterVoice {
            split: self.split,
            bands: self.bands,
            period: (1.0 / config.sample_rate) as f32,
            channels: [(); 2].map(|()| {
                let storage = vec![Section::default(); crossover::Splitter::storage_len(crossovers)];
                crossover::Splitter::new(storage.into_boxed_slice(), crossovers)
            }),
            linear: (self.split == Split::LinearPhase).then(|| {
                [(); 2].map(|()| {
                    let storage = vec![0.0; LinearPhase::storage_len(m, crossovers)].into_boxed_slice();
                    LinearPhase::new(storage, m, crossovers, config.sample_rate as f32, &self.tops)
                })
            }),
            scratch: vec![0.0; self.scratch_len()].into_boxed_slice(),
        })
    }
}

impl Voice for SplitterVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (bands, crossovers) = (self.bands, self.bands - 1);
        let span = inputs.span();
        let sound = inputs.stereo(Splitter::AUDIO);
        let (g, rest) = self.scratch.split_at_mut(crossovers);
        let (here, split) = rest.split_at_mut(bands);
        for channel in 0..2 {
            for at in 0..span {
                if let Some(linear) = &mut self.linear {
                    for (k, g) in g.iter_mut().enumerate() {
                        *g = inputs.channel(Splitter::top(k), channel)[at];
                    }
                    linear[channel].split(sound[channel][at], g, here);
                } else {
                    for (k, g) in g.iter_mut().enumerate() {
                        let top = inputs.channel(Splitter::top(k), channel)[at];
                        *g = crossover::warped(top, self.period);
                    }
                    self.channels[channel].split(self.split, sound[channel][at], g, here);
                }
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
}
