//! The band splitter: sound in, so many bands out, lowest first, that add up to the sound again.

use std::sync::Arc;

use calmsynth_dsp::crossover::{self, MOST_BANDS, MOST_CROSSOVERS, Split};

use crate::document::EditError;
use crate::module::{
    CHUNK, Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output,
    Voice, VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// Splits sound into bands, lowest first, each up to its top, the last up to half the sample
/// rate: exactly, so the bands add up to the sound, or Linkwitz-Riley, steeper, adding up to it
/// in level with its phase turned. The number of bands is a setting, from 2 to 8, and fewer may
/// be set only while no connection uses a band that would go. Each top is an input, in hertz.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Splitter {
    pub bands: usize,
    pub split: Split,
    /// Where each band's top rests, for as many as there may be.
    pub tops: [f32; MOST_CROSSOVERS],
}

const SPLITS: [Split; 2] = [Split::Exact, Split::LinkwitzRiley];

/// The names of the tops and the bands, which must be `'static`.
const TOPS: [&str; MOST_CROSSOVERS] = [
    "band 1 up to",
    "band 2 up to",
    "band 3 up to",
    "band 4 up to",
    "band 5 up to",
    "band 6 up to",
    "band 7 up to",
];
const BANDS: [&str; MOST_BANDS] = [
    "band 1", "band 2", "band 3", "band 4", "band 5", "band 6", "band 7", "band 8",
];

impl Splitter {
    pub const AUDIO: usize = 0;

    /// The input of band `band`'s top, from 0.
    pub const fn top(band: usize) -> usize {
        1 + band
    }

    /// So many bands, exact, with tops spread evenly in octaves from 200 Hz to 5 kHz; two bands
    /// split at 1 kHz. Tops for bands beyond carry on the same way, to 20 kHz at most.
    pub fn new(bands: usize) -> Self {
        let bands = bands.clamp(2, MOST_BANDS);
        let crossovers = bands - 1;
        let mut tops = [0.0; MOST_CROSSOVERS];
        for (k, top) in tops.iter_mut().enumerate() {
            let top_here = if crossovers == 1 {
                1000.0 * 4f32.powi(k as i32)
            } else {
                200.0 * 25f32.powf(k as f32 / (crossovers - 1) as f32)
            };
            *top = top_here.min(20_000.0);
        }
        Self {
            bands,
            split: Split::Exact,
            tops,
        }
    }
}

struct SplitterVoice {
    split: Split,
    bands: usize,
    period: f32,
    channels: [crossover::Splitter; 2],
}

impl ModuleSpec for Splitter {
    fn name(&self) -> &'static str {
        "band splitter"
    }

    fn short_name(&self) -> &'static str {
        "split"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                name: "bands",
                value: SettingValue::Whole {
                    value: self.bands as i64,
                    least: 2,
                    most: MOST_BANDS as i64,
                },
            },
            Setting {
                name: "sum",
                value: SettingValue::Choice {
                    chosen: SPLITS.iter().position(|&s| s == self.split).unwrap_or(0),
                    options: options::SPLITS,
                },
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "bands" => {
                let bands = change.whole(2, MOST_BANDS as i64)? as usize;
                // A top that is new starts two octaves above the one below it.
                for k in self.bands - 1..bands - 1 {
                    if k > 0 {
                        changed.tops[k] = (changed.tops[k - 1] * 4.0).min(20_000.0);
                    }
                }
                changed.bands = bands;
            }
            "sum" => changed.split = SPLITS[change.choice(options::SPLITS)?],
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        let mut inputs = vec![Input::audio("audio")];
        inputs.extend((0..self.bands - 1).map(|k| {
            Input::stereo_parameter(TOPS[k], self.tops[k], Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(50.0)
        }));
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        (0..self.bands).map(|k| Output::audio(BANDS[k])).collect()
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<SplitterVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || SplitterVoice {
            split: self.split,
            bands: self.bands,
            period: (1.0 / config.sample_rate) as f32,
            channels: [crossover::Splitter::new(); 2],
        })
    }
}

impl Voice for SplitterVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (bands, crossovers) = (self.bands, self.bands - 1);
        let sound = inputs.stereo(Splitter::AUDIO);
        let tops: [[&[f32]; 2]; MOST_CROSSOVERS] = std::array::from_fn(|k| {
            if k < crossovers {
                inputs.stereo(Splitter::top(k))
            } else {
                [&[][..], &[][..]]
            }
        });
        let mut split = [[[0.0f32; CHUNK]; MOST_BANDS]; 2];
        let mut g = [0.0f32; MOST_CROSSOVERS];
        let mut here = [0.0f32; MOST_BANDS];
        for channel in 0..2 {
            for at in 0..inputs.span() {
                for (k, g) in g[..crossovers].iter_mut().enumerate() {
                    *g = crossover::warped(tops[k][channel][at], self.period);
                }
                self.channels[channel].split(
                    self.split,
                    sound[channel][at],
                    &g[..crossovers],
                    &mut here[..bands],
                );
                for (band, &value) in here[..bands].iter().enumerate() {
                    split[channel][band][at] = value;
                }
            }
        }
        let span = inputs.span();
        for band in 0..bands {
            let [left, right] = outputs.stereo(band);
            left.copy_from_slice(&split[0][band][..span]);
            right.copy_from_slice(&split[1][band][..span]);
        }
    }
}
