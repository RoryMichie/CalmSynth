//! The band reject (Rory, 2 December 2026: "we don't have a bandreject apparently, so we should
//! add one"): a band taken out of the sound, nothing at its centre and 3 dB down at its two
//! edges, with everything outside left as it was. The notch of the core filter is the same
//! thing with one pair of poles, its width a Q; this one is given a width in octaves, and
//! steeper edges at will, so that a wide band is rejected flat and not as a narrow hole with
//! long skirts.
//!
//! It is a Butterworth band stop, a low pass of 1, 2, or 4 poles turned inside out
//! (dsp/src/band_reject.rs has the algebra and the level at every frequency): as many of the
//! core filter's state-variable sections in a row (dsp/src/svf.rs), each with its zero at the
//! centre. The centre and the width are read at every sample, and the right's centre may differ
//! from the left's; the sections are worked out anew only at a sample where the width has moved,
//! a few square roots, so a width swept at audio rate costs several times one that rests. The
//! edges are
//! placed in the filter's warped frequency, exactly at the centre and within a hundredth of an
//! octave below 5 kHz at 48 kHz. Its voicing follows its inputs.
//!
//! Tested in testing/tests/filter.rs: a sine at the centre gone, sines at the edges 3 dB down,
//! and sines an octave outside them at the formula's level, for each slope.

use std::sync::Arc;

use calmsynth_dsp::band_reject::{MOST_POLES, Section, bandwidth, sections};
use calmsynth_dsp::svf::{Svf, fast_tan};

use super::{tracked, tracking_setting};
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// The poles of the low pass each slope is made from, in the order of
/// [`options::BAND_REJECT_SLOPES`].
const POLES: [usize; 3] = [1, 2, 4];

/// The least and most width, in octaves.
pub const LEAST_WIDTH: f32 = 0.01;
pub const MOST_WIDTH: f32 = 10.0;

/// The band reject. Its cutoff is the band's centre in hertz, held from 0 to 0.499 of the rate;
/// its width is from edge to edge in octaves, half to each side of the centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandReject {
    pub cutoff: f32,
    pub width: f32,
    /// The poles of the low pass it is made from, 1, 2, or 4: how steep its edges are.
    pub poles: usize,
    /// How far the centre follows the keyboard, as the core filter's cutoff does.
    pub tracking: f64,
}

impl Default for BandReject {
    fn default() -> Self {
        Self { cutoff: 1000.0, width: 1.0, poles: 2, tracking: 0.0 }
    }
}

impl BandReject {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const WIDTH: usize = 2;
}

struct BandRejectVoice {
    poles: usize,
    tracking: f64,
    period: f32,
    /// The width the sections were last worked out for, as its bits, and the sections.
    width: u32,
    sections: [Section; MOST_POLES],
    channels: [[Svf; MOST_POLES]; 2],
}

impl ModuleSpec for BandReject {
    fn name(&self) -> &'static str {
        "band reject"
    }

    fn short_name(&self) -> &'static str {
        "reject"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "slope",
                value: SettingValue::Choice {
                    chosen: POLES.iter().position(|&poles| poles == self.poles).unwrap_or(1),
                    options: options::BAND_REJECT_SLOPES,
                },
            },
            tracking_setting(self.tracking),
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "slope" => changed.poles = POLES[change.choice(options::BAND_REJECT_SLOPES)?],
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("cutoff", self.cutoff, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(50.0),
            Input::parameter("width", self.width, Combines::Adds)
                .unit("octaves")
                .range(LEAST_WIDTH, MOST_WIDTH)
                .depth(0.0, 1.0)
                .nudged_by(0.1),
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
        Each::<BandRejectVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || BandRejectVoice {
            poles: self.poles.clamp(1, MOST_POLES),
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            // No width's bits: the first chunk works the sections out.
            width: f32::NAN.to_bits(),
            sections: [Section::default(); MOST_POLES],
            channels: [[Svf::new(); MOST_POLES]; 2],
        })
    }
}

impl Voice for BandRejectVoice {
    /// A voice let go, or heard again after standing still, forgets what its sections hold.
    fn ended(&mut self) {
        self.channels = [[Svf::new(); MOST_POLES]; 2];
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(BandReject::AUDIO);
        let cutoff = inputs.stereo(BandReject::CUTOFF);
        let width = inputs.mono(BandReject::WIDTH);
        let scale = tracked(note, self.tracking);
        let [left, right] = outputs.stereo(0);
        let mut made = [left, right];
        for (at, &width) in width.iter().enumerate() {
            // The sections are worked out only where the width has moved: at every sample it
            // moves, so that the sound is the same however it is cut into blocks.
            if width.to_bits() != self.width {
                self.width = width.to_bits();
                let octaves = if width.is_finite() { width.clamp(LEAST_WIDTH, MOST_WIDTH) } else { 1.0 };
                self.sections = sections(self.poles, bandwidth(f64::from(octaves)));
            }
            for channel in 0..2 {
                let along = (cutoff[channel][at] * scale * self.period).clamp(0.0, 0.499);
                let centre = fast_tan(std::f32::consts::PI * along);
                let mut x = audio[channel][at];
                for (section, stage) in self.sections[..self.poles].iter().zip(self.channels[channel].iter_mut()) {
                    let (v1, v2) = stage.tick(x, centre * section.ratio, section.k);
                    // The high pass, and so much of the low pass: the zero at the centre.
                    x = x - section.k * v1 - v2 + section.low * v2;
                }
                made[channel][at] = x;
            }
        }
    }
}
