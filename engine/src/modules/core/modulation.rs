//! The modulation: a modulator mapped onto an input along a straight line. It is made whenever a
//! modulator is connected to a parameter, and a player never inserts one. Why modulation works so
//! (natural units, adding and multiplying, resting at 0 or at the top) is docs/engine/modulation.md;
//! this is the module.
//!
//! `Document::modulate` makes it, taking the modulator's lowest and highest from the source
//! output's `output_range` where the source's inputs rest, and connecting source to signal and
//! modulation to the target, adding or multiplying as the target input usually does
//! (`Input::usually`), delayed where it would close a cycle. The gestures (engine/src/gestures.rs,
//! `connect`) make one where the output and input are not both sound and the input does not take
//! its signal straight, its minimum and maximum starting at the input's declared depth
//! (`Input::depth`). Deleting one puts nothing back, and deletes with it any modulation of its
//! minimum or maximum left moving nothing (`gestures::remove_module`); one goes with the module at
//! either end. Its voicing follows its inputs.
//!
//! Tested in testing/tests/document.rs (its modulator's ends, what the input usually does, a cycle
//! closed late, a missing port refused), testing/tests/signals.rs (from minimum to maximum,
//! nothing to nothing, a modulation modulated), testing/tests/gestures.rs (made at the input's
//! depth, deleted with its connection), and testing/tests/silence.rs (a muted modulator takes its
//! modulation with it); `ticks` in engine/src/modules.rs holds its tick to its process.
//!
//! Open: a modulation from a source whose range moved before ranges were followed
//! (docs/engine/modulation.md, section 3) keeps the stale ends it was saved with until its source's
//! range moves again; such a patch wants the modulation made again, or the source's range nudged
//! and put back.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, LANES, Module, ModuleSpec, Note, Numbering,
    Output as OutputPort, Voice, VoiceInputs, VoiceOutputs, Voicing,
};
use crate::modules::same;
use crate::settings::{Setting, SettingChange, SettingValue};

/// How far a modulator moves the input it is connected to: a minimum, heard where the modulator
/// is at its lowest, and a maximum, heard where it is at its highest, with a straight line
/// between and beyond. Whether the input adds what arrives or is multiplied by it is the
/// connection's affair, not the modulation's.
///
/// The minimum and maximum are parameters, and may be modulated in their turn. The modulator's
/// lowest and highest are taken from its output when the modulation is made, by
/// [`Document::modulate`](crate::Document::modulate), and kept.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Modulation {
    /// Where the modulator usually lies.
    pub lowest: f32,
    pub highest: f32,
    /// What the minimum and maximum rest at.
    pub minimum: f32,
    pub maximum: f32,
}

impl Modulation {
    /// The modulator.
    pub const SIGNAL: usize = 0;
    /// The parameters.
    pub const MINIMUM: usize = 1;
    pub const MAXIMUM: usize = 2;

    /// One over how far apart the modulator's lowest and highest are, or 0 where they meet.
    pub fn scale(&self) -> f32 {
        let apart = self.highest - self.lowest;
        if apart == 0.0 { 0.0 } else { 1.0 / apart }
    }

    /// What a modulation of `lowest` and `scale` gives for `heard` between `minimum` and
    /// `maximum`: what it gives as it runs, to the bit, and what the plan asks of a gate
    /// (docs/engine/planning.md, section 9.1). The line carries on past the ends: a modulator past
    /// its highest gives past the maximum, and with the lowest at the highest, the minimum.
    #[inline(always)]
    pub fn gives(lowest: f32, scale: f32, heard: f32, minimum: f32, maximum: f32) -> f32 {
        let along = (heard - lowest) * scale;
        minimum + (maximum - minimum) * along
    }
}

struct ModulationVoice {
    lowest: f32,
    /// One over how far apart the modulator's lowest and highest are.
    scale: f32,
}

impl ModuleSpec for Modulation {
    fn name(&self) -> &'static str {
        "modulation"
    }

    fn short_name(&self) -> &'static str {
        "mod"
    }

    fn is_modulation(&self) -> bool {
        true
    }

    fn as_modulation(&self) -> Option<&Modulation> {
        Some(self)
    }

    /// Where the modulator usually lies: what it was made with, and what a saved patch keeps. A
    /// macro whose range changes gives every modulation from it new ends, its minimum and maximum
    /// moved to keep its line (`ModuleSpec::modulations_follow_range`); any other modulator's keep
    /// their minimum and maximum.
    fn settings(&self) -> Vec<Setting> {
        let number = |value| SettingValue::Number {
            value: f64::from(value),
            unit: "",
        };
        vec![
            Setting {
                category: "",
                name: "lowest",
                value: number(self.lowest),
            },
            Setting {
                category: "",
                name: "highest",
                value: number(self.highest),
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        let value = change.number()? as f32;
        if !value.is_finite() {
            return Err(EditError::OutOfRange);
        }
        match name {
            "lowest" => changed.lowest = value,
            "highest" => changed.highest = value,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("signal"),
            Input::parameter("minimum", self.minimum, Combines::Adds),
            Input::parameter("maximum", self.maximum, Combines::Adds),
        ]
    }

    /// From the smaller of the minimum and maximum to the larger, so a modulation made from a
    /// modulation takes those as its ends.
    fn outputs(&self) -> Vec<OutputPort> {
        vec![OutputPort::stereo(
            "modulation",
            self.minimum.min(self.maximum),
            self.minimum.max(self.maximum),
        )]
    }

    fn pure(&self) -> bool {
        true
    }

    fn ticks(&self) -> bool {
        true
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ModulationVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        let scale = self.scale();
        Each::build(voices, || ModulationVoice {
            lowest: self.lowest,
            scale,
        })
    }
}

impl Voice for ModulationVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let minimum = inputs.mono(Modulation::MINIMUM);
        let maximum = inputs.mono(Modulation::MAXIMUM);
        let heard = inputs.stereo(Modulation::SIGNAL);
        let channels = if same(heard[0], heard[1]) { 1 } else { 2 };
        let made = outputs.stereo(0);
        for (made, heard) in made.into_iter().zip(heard).take(channels) {
            let ends = minimum.iter().zip(maximum);
            for ((sample, &heard), (&minimum, &maximum)) in made.iter_mut().zip(heard).zip(ends) {
                *sample = Modulation::gives(self.lowest, self.scale, heard, minimum, maximum);
            }
        }
        if channels == 1 {
            let [left, right] = outputs.stereo(0);
            right.copy_from_slice(left);
        }
    }

    /// Signal left and right, minimum, maximum.
    fn tick(&mut self, _: &Note, inputs: &[[f32; LANES]], lane: usize, outputs: &mut [[f32; LANES]]) {
        let (minimum, maximum) = (inputs[2][lane], inputs[3][lane]);
        outputs[0][lane] = Modulation::gives(self.lowest, self.scale, inputs[0][lane], minimum, maximum);
        outputs[1][lane] = Modulation::gives(self.lowest, self.scale, inputs[1][lane], minimum, maximum);
    }
}
