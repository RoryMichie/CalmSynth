//! The convolution: Surge XT's Convolution, the sound convolved with an impulse response
//! loaded from a WAV file, with Surge's pre-delay, size, start, reverse, tilt, low and high cuts,
//! and mix. The arithmetic is calmsynth_dsp::surge::effects::convolution, its convolving
//! CalmSynth's own at no latency. It is global when made, and not late.
//!
//! The response is chosen, found, embedded, and saved as the convolver's and the sampler's are
//! (a `sample` setting), so `calmsynth sample`, the controller's file dialog, and a missing or
//! changed file all work for it unchanged. It is made ready once for each engine rate in a cache
//! the module's clones share, and afresh when the size, start, or reverse change, as Surge
//! remakes it when they do. With no response the sound passes as it is, as Surge's does.
//!
//! Its controls, and how Surge's stored values become them:
//!
//! * pre-delay, seconds, Surge's Pre-Delay as it is (0 to 1 s);
//! * tilt center, Hz: Surge's semitones from 440 Hz, s, as 440 * 2^(s / 12) (-60 to 70, 13.75 Hz
//!   to 25,087.71 Hz); the setting tilt is on where Surge's Tilt Center is not deactivated;
//! * tilt slope, dB, Surge's as it is (-12 to 12);
//! * low cut and high cut, Hz, from Surge's semitones as the tilt centre is; the settings low cut
//!   and high cut are on where Surge's are not deactivated;
//! * mix, 0 to 1, Surge's Mix percent over 100;
//! * the settings size (Surge's Size, 0.5 to 2, its percent over 100), start (Surge's Start, 0 to
//!   0.9), reverse (on where Surge's Reverse From is not deactivated) and reverse from (0 to 0.5).
//!
//! Where it differs from Surge: the response is resampled by CalmSynth's windowed sinc rather
//! than r8brain, and cut at 30 seconds (the dsp file has the rest).
//!
//! Tested in dsp/src/surge/effects/convolution.rs (an impulse is the response, normalized as
//! Surge normalizes it; the pre-delay; reverse; the tilt) and testing/tests/surge_effects_vocoder.rs
//! (the same whatever the blocks with its inputs moved; with no response the sound as it is).

use std::sync::{Arc, Mutex};

use calmsynth_dsp::convolve::Impulse;
use calmsynth_dsp::surge::effects::convolution::{Controls, Shaping, SurgeConvolution as Dsp, Switches, prepare};

use super::ports::cut_input;
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::samples::{CarriedSample, SampleAudio, SampleReference};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Surge XT's convolution.
#[derive(Clone, Debug)]
pub struct SurgeConvolution {
    pub reference: SampleReference,
    pub audio: Option<Arc<SampleAudio>>,
    pub embedded: bool,
    pub changed: bool,
    pub size: f64,
    pub start: f64,
    pub reverse: bool,
    pub reverse_from: f64,
    pub switches: Switches,
    pub pre_delay: f32,
    pub tilt_center: f32,
    pub tilt_slope: f32,
    pub low_cut: f32,
    pub high_cut: f32,
    pub mix: f32,
    /// The response made ready, and the rate it was made for.
    prepared: Arc<Mutex<Option<(f64, Option<Arc<Impulse>>)>>>,
}

impl SurgeConvolution {
    pub const AUDIO: usize = 0;
    pub const PRE_DELAY: usize = 1;
    pub const TILT_CENTER: usize = 2;
    pub const TILT_SLOPE: usize = 3;
    pub const LOW_CUT: usize = 4;
    pub const HIGH_CUT: usize = 5;
    pub const MIX: usize = 6;

    /// With no response, Surge's defaults.
    pub fn empty() -> Self {
        Self {
            reference: SampleReference { name: "no impulse response".into(), ..SampleReference::default() },
            audio: None,
            embedded: false,
            changed: false,
            size: 1.0,
            start: 0.0,
            reverse: false,
            reverse_from: 0.0,
            switches: Switches::default(),
            pre_delay: 0.0,
            tilt_center: 523.25,
            tilt_slope: 0.0,
            low_cut: 13.75,
            high_cut: 25_087.707,
            mix: 1.0,
            prepared: Arc::default(),
        }
    }

    /// With `audio`, found at `reference`, as its response.
    pub fn with(audio: Arc<SampleAudio>, reference: SampleReference) -> Self {
        let mut convolution = Self::empty();
        convolution.take(Some(audio), reference, true);
        convolution
    }

    /// Takes a response, as the convolver does.
    fn take(&mut self, audio: Option<Arc<SampleAudio>>, reference: SampleReference, fresh: bool) {
        self.prepared = Arc::default();
        self.changed = false;
        let Some(audio) = audio else {
            self.reference = reference;
            self.audio = None;
            return;
        };
        if !fresh {
            if let Some(expected) = reference.hash.or(self.reference.hash) {
                self.changed = expected != audio.hash;
            }
        }
        self.reference = SampleReference { hash: Some(audio.hash), ..reference };
        self.audio = Some(audio);
    }

    fn shaping(&self) -> Shaping {
        Shaping { size: self.size, start: self.start, reverse: self.reverse.then_some(self.reverse_from) }
    }

    /// The response made ready for `rate`, made once for each rate asked.
    fn impulse(&self, rate: f64) -> Option<Arc<Impulse>> {
        let audio = self.audio.as_ref()?;
        let mut prepared = self.prepared.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((made_for, impulse)) = &*prepared {
            if *made_for == rate {
                return impulse.clone();
            }
        }
        let channels: Vec<&[f32]> = audio.channels.iter().map(Vec::as_slice).collect();
        let impulse = prepare(&channels, audio.rate, rate, self.shaping());
        *prepared = Some((rate, impulse.clone()));
        impulse
    }
}

impl Default for SurgeConvolution {
    fn default() -> Self {
        Self::empty()
    }
}

struct ConvolutionVoice(Dsp);

impl ModuleSpec for SurgeConvolution {
    fn name(&self) -> &'static str {
        "effects/surge xt/convolution"
    }

    fn samples(&self) -> Vec<CarriedSample> {
        vec![CarriedSample {
            setting: "sample",
            reference: self.reference.clone(),
            audio: self.audio.clone(),
            embedded: self.embedded,
        }]
    }

    fn settings(&self) -> Vec<Setting> {
        let number = |name: &'static str, value: f64| Setting {
            category: "",
            name,
            value: SettingValue::Number { value, unit: "" },
        };
        let switch = |name: &'static str, on: bool| Setting { category: "", name, value: SettingValue::Switch(on) };
        vec![
            Setting {
                category: "",
                name: "sample",
                value: SettingValue::Sample {
                    name: self.reference.name.clone(),
                    missing: self.audio.is_none() && self.reference.hash.is_some(),
                    changed: self.changed,
                    absolute: self.reference.absolute.clone(),
                    relative: self.reference.relative.clone(),
                },
            },
            switch("embedded", self.embedded),
            number("size", self.size),
            number("start", self.start),
            switch("reverse", self.reverse),
            number("reverse from", self.reverse_from),
            switch("tilt", self.switches.tilt),
            switch("low cut on", self.switches.low_cut),
            switch("high cut on", self.switches.high_cut),
        ]
    }

    /// Reverse from is the reverse's point, nothing with reverse off.
    fn unused_settings(&self) -> Vec<&'static str> {
        if self.reverse { Vec::new() } else { vec!["reverse from"] }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        let within = |value: f64, low: f64, high: f64| {
            if (low..=high).contains(&value) { Ok(value) } else { Err(EditError::OutOfRange) }
        };
        match name {
            "sample" => match change {
                SettingChange::Sample(sample) => {
                    changed.take(sample.audio.clone(), sample.reference.clone(), sample.fresh)
                }
                _ => return Err(EditError::WrongKindOfValue),
            },
            "embedded" => changed.embedded = change.switch()?,
            "size" => changed.size = within(change.number()?, 0.5, 2.0)?,
            "start" => changed.start = within(change.number()?, 0.0, 0.9)?,
            "reverse" => changed.reverse = change.switch()?,
            "reverse from" => changed.reverse_from = within(change.number()?, 0.0, 0.5)?,
            "tilt" => changed.switches.tilt = change.switch()?,
            "low cut on" => changed.switches.low_cut = change.switch()?,
            "high cut on" => changed.switches.high_cut = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        if matches!(name, "size" | "start" | "reverse" | "reverse from") {
            changed.prepared = Arc::default();
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("pre-delay", self.pre_delay, Combines::Adds)
                .unit("seconds")
                .range(0.0, 1.0)
                .depth(0.0, 0.1)
                .nudged_by(0.005),
            cut_input("tilt center", self.tilt_center).used(self.switches.tilt),
            Input::parameter("tilt slope", self.tilt_slope, Combines::Adds)
                .unit("dB")
                .range(-12.0, 12.0)
                .nudged_by(0.5)
                .used(self.switches.tilt),
            cut_input("low cut", self.low_cut).used(self.switches.low_cut),
            cut_input("high cut", self.high_cut).used(self.switches.high_cut),
            Input::parameter("mix", self.mix, Combines::Adds),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let impulse = self.impulse(config.sample_rate);
        let state = impulse.as_ref().map_or(0, |i| i.state_memory());
        Each::<ConvolutionVoice>::memory(voices) + voices * (state + Dsp::memory(impulse.is_some()))
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let impulse = self.impulse(config.sample_rate);
        let switches = self.switches;
        Each::build(numbering.count, || ConvolutionVoice(Dsp::new(impulse.clone(), switches, config.sample_rate)))
    }
}

impl Voice for ConvolutionVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type C = SurgeConvolution;
        let sound = inputs.stereo(C::AUDIO);
        let [delay, center, slope, low, high, mix] =
            [C::PRE_DELAY, C::TILT_CENTER, C::TILT_SLOPE, C::LOW_CUT, C::HIGH_CUT, C::MIX]
                .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let controls = Controls {
                delay: delay[at],
                tilt_center: center[at],
                tilt_slope: slope[at],
                low_cut: low[at],
                high_cut: high[at],
                mix: mix[at],
            };
            let y = self.0.next([sound[0][at], sound[1][at]], &controls);
            left[at] = y[0];
            right[at] = y[1];
        }
    }
}
