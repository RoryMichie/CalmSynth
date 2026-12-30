//! The filter (Electra X): Electra X's filter types, each fitted to Electra's own response across
//! its cutoff and resonance. The arithmetic is calmsynth_dsp::electra::filter, which says what was
//! measured; here are the module's ports.
//!
//! Its cutoff is Electra's control, 0 to 1, which Electra shows as 50 Hz times 400 to its power:
//! 50 Hz at 0, 1 kHz at 0.5, 20 kHz at 1. What modulates it adds to the control, so an octave is
//! the same distance anywhere, as Electra's matrix moves it.
//!
//! Tested in dsp/src/electra/filter.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::filter::{ElectraFilter as Filter, TYPES, numbers};
use calmsynth_dsp::electra::special::{SPECIAL, Special};
use calmsynth_dsp::electra::string::PhysString;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The types' names, in the order the setting offers them.
fn type_names() -> &'static [&'static str] {
    static NAMES: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| TYPES.iter().map(|&(_, name, _)| name).chain(SPECIAL.iter().map(|&(_, name)| name)).collect())
}

/// Electra X's filter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraFilter {
    /// Its place in calmsynth_dsp::electra::filter::TYPES, or past them, in
    /// calmsynth_dsp::electra::special::SPECIAL.
    pub kind: usize,
    pub cutoff: f32,
    pub resonance: f32,
    pub analog: f32,
}

impl ElectraFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const RESONANCE: usize = 2;
    pub const ANALOG: usize = 3;
}

impl Default for ElectraFilter {
    fn default() -> Self {
        Self { kind: 2, cutoff: 0.5, resonance: 0.0, analog: 0.0 }
    }
}

struct FilterVoice {
    filters: [Filter; 2],
    specials: [Special; 2],
    /// Phys Str's strings or Phys Flu's pipes, a side each, only where it is the type.
    strings: Vec<PhysString>,
    kind: usize,
}

impl ElectraFilter {
    /// Electra's index of a special type, if it is one.
    fn special(&self) -> Option<usize> {
        self.kind.checked_sub(TYPES.len()).and_then(|k| SPECIAL.get(k)).map(|&(i, _)| i)
    }

    /// Whether the type is Phys Str or Phys Flu, a string or pipe with a line of its own.
    fn is_string(&self) -> bool {
        matches!(self.special(), Some(47 | 48))
    }
}

impl ModuleSpec for ElectraFilter {
    fn name(&self) -> &'static str {
        "filter (Electra X)"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "type",
            value: SettingValue::Choice { chosen: self.kind, options: type_names() },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "type" => changed.kind = change.choice(type_names())?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("cutoff", self.cutoff, Combines::Adds).depth(-1.0, 1.0).nudged_by(0.01),
            Input::parameter("resonance", self.resonance, Combines::Adds).nudged_by(0.01),
            Input::parameter("analog", self.analog, Combines::Adds).nudged_by(0.01),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<FilterVoice>::memory(voices) + if self.is_string() { voices * 2 * PhysString::bytes(config.sample_rate) } else { 0 }
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || FilterVoice {
            filters: [Filter::new(config.sample_rate), Filter::new(config.sample_rate)],
            specials: [Special::new(config.sample_rate), Special::new(config.sample_rate)],
            strings: match self.special() {
                Some(47) => vec![PhysString::new(config.sample_rate), PhysString::new(config.sample_rate)],
                Some(48) => vec![PhysString::closed(config.sample_rate), PhysString::closed(config.sample_rate)],
                _ => Vec::new(),
            },
            kind: self.kind.min(TYPES.len() + SPECIAL.len() - 1),
        })
    }
}

impl Voice for FilterVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type F = ElectraFilter;
        let [in_l, in_r] = inputs.stereo(F::AUDIO);
        let cutoff = inputs.mono(F::CUTOFF);
        let resonance = inputs.mono(F::RESONANCE);
        let analog = inputs.mono(F::ANALOG);
        let [left, right] = outputs.stereo(0);
        if let [l, r] = &mut self.strings[..] {
            for at in 0..left.len() {
                left[at] = l.next(in_l[at], cutoff[at], resonance[at], analog[at]);
                right[at] = r.next(in_r[at], cutoff[at], resonance[at], analog[at]);
            }
            return;
        }
        if self.kind >= TYPES.len() {
            let t = self.kind - TYPES.len();
            for at in 0..left.len() {
                left[at] = self.specials[0].next(t, in_l[at], cutoff[at], resonance[at]);
                right[at] = self.specials[1].next(t, in_r[at], cutoff[at], resonance[at]);
            }
            return;
        }
        let mut n = numbers(self.kind, cutoff[0].clamp(0.0, 1.0), resonance[0].clamp(0.0, 1.0));
        let mut was = (f32::NAN, f32::NAN);
        for at in 0..left.len() {
            let (c, r) = (cutoff[at].clamp(0.0, 1.0), resonance[at].clamp(0.0, 1.0));
            if (c, r) != was {
                n = numbers(self.kind, c, r);
                was = (c, r);
            }
            let hertz = 50.0 * libm::powf(400.0, c);
            left[at] = self.filters[0].next(self.kind, in_l[at], hertz, &n);
            right[at] = self.filters[1].next(self.kind, in_r[at], hertz, &n);
        }
    }

    fn ended(&mut self) {
        for f in &mut self.filters {
            f.reset();
        }
        for f in &mut self.specials {
            f.reset();
        }
        for s in &mut self.strings {
            s.reset();
        }
    }
}
