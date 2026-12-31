//! The LFO (Electra X): Electra X's LFO, its waves, start, fade, and modes. The arithmetic is
//! calmsynth_dsp::electra::lfo, which says what was measured; here are the module's ports.
//!
//! Its two outputs are Electra's two sources of it: "Lfo+-" from -1 to 1, and "Lfo+" from 0 to 1.
//! Its speed is in hertz, which tempo sync, as for any module, holds to the host's tempo, so that
//! Electra's BPM modes are a beat multiple at 120 beats a minute, synced. Electra's Trigger and Key
//! modes begin it again with each note; its Free and Mono modes run on. A key mode's speed follows
//! the key by its share, from key 60.
//!
//! Tested in dsp/src/electra/lfo.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::lfo::{ElectraLfo, Wave};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const WAVES: &[&str] = &[
    "off",
    "sine",
    "triangle",
    "saw up",
    "saw down",
    "square",
    "random",
    "smooth random",
    "fade out",
    "fade in",
    "fade in and out",
    "fade step",
    "digital",
    "band-limited random",
    "fade step 2",
    "square 1/8",
    "square 1/4",
    "square 1/3",
    "square 1/2",
    "square 2/3",
    "square 3/4",
    "square 7/8",
    "stairs 4 up",
    "stairs 8 up",
    "stairs 4 down",
    "stairs 8 down",
    "stairs 4 up and down",
    "stairs 8 up and down",
];

/// Electra X's LFO.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraLfoModule {
    pub wave: usize,
    pub hertz: f32,
    pub fade: f32,
    /// Each note begins it again at the start.
    pub retrigger: bool,
    pub start: f32,
    /// How far its speed follows the key, from key 60: 0 not at all, 1 an octave an octave.
    pub key_follow: f64,
}

impl ElectraLfoModule {
    pub const RATE: usize = 0;
    pub const FADE: usize = 1;
}

impl Default for ElectraLfoModule {
    fn default() -> Self {
        Self { wave: 1, hertz: 5.29, fade: 0.0, retrigger: false, start: 0.0, key_follow: 0.0 }
    }
}

struct LfoVoice {
    lfo: ElectraLfo,
    wave: Wave,
    retrigger: bool,
    start: f32,
    key_follow: f32,
    begin: bool,
}

impl ModuleSpec for ElectraLfoModule {
    fn name(&self) -> &'static str {
        "LFO (Electra X)"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting { category: "", name: "wave", value: SettingValue::Choice { chosen: self.wave, options: WAVES } },
            Setting { category: "", name: "retrigger", value: SettingValue::Switch(self.retrigger) },
            Setting { category: "", name: "start", value: SettingValue::Number { value: f64::from(self.start), unit: "" } },
            Setting { category: "", name: "key follow", value: SettingValue::Number { value: self.key_follow, unit: "" } },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "wave" => changed.wave = change.choice(WAVES)?,
            "retrigger" => changed.retrigger = change.switch()?,
            "start" => changed.start = (change.number()? as f32).rem_euclid(1.0),
            "key follow" => changed.key_follow = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::parameter("rate", self.hertz, Combines::Adds).unit("Hz").range(0.0, 440.0).depth(0.0, 5.0).nudged_by(0.1),
            Input::parameter("fade", self.fade, Combines::Adds).unit("seconds").range(0.0, 21.0).depth(0.0, 0.5).nudged_by(0.01),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::mono("bipolar", -1.0, 1.0), Output::mono("unipolar", 0.0, 1.0)]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<LfoVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let mut own = 0;
        Each::build(numbering.count, || {
            let seed = numbering.seed(own) as u32 + 1;
            own += 1;
            let mut lfo = ElectraLfo::new(config.sample_rate, seed);
            lfo.restart(self.start);
            LfoVoice {
                lfo,
                wave: Wave::ALL[self.wave.min(Wave::ALL.len() - 1)],
                retrigger: self.retrigger,
                start: self.start,
                key_follow: self.key_follow as f32,
                begin: true,
            }
        })
    }
}

impl Voice for LfoVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type L = ElectraLfoModule;
        if self.begin {
            // Electra's fades start again with each note, in any mode.
            if self.retrigger {
                self.lfo.restart(self.start);
            } else {
                self.lfo.refade();
            }
        }
        self.begin = false;
        let follow = libm::exp2f(self.key_follow * (note.key as f32 - 60.0) / 12.0);
        let rate = inputs.mono(L::RATE);
        let fade = inputs.mono(L::FADE);
        let [bipolar, unipolar] = outputs.mono_pair(0, 1);
        for at in 0..bipolar.len() {
            let y = self.lfo.next(self.wave, rate[at] * follow, fade[at]);
            bipolar[at] = y;
            unipolar[at] = 0.5 * (y + 1.0);
        }
    }

    fn note_on(&mut self, _: bool) {
        self.begin = true;
    }
}
