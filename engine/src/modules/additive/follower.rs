//! The follower: partials read as signals, so a spectrum can move the rest of a patch. Of the
//! chosen partials, each weighed by how far it is chosen:
//!
//! ```text
//! level    = sqrt(sum of w a^2 / 2)              the RMS they would have rendered, from 0
//! centroid = sum of w f a^2 / sum of w a^2       where their power is centred, in hertz
//! ```
//!
//! worked out once a frame, and moved to in a straight line over the frame, so both are smooth.
//! The level of partials 2 to 5 chosen by number, or of what lies between 2 and 4 kHz chosen by
//! frequency, opening a filter after the render or moving a reverb's mix, is the kind of thing it
//! is for. The centroid is what a brightness is heard as; it is 0 with nothing sounding.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::partials::{Context, FRAME, List, Unit, alone, alone_memory};
use crate::settings::{Setting, SettingChange};

use super::choose::Choose;

/// Partials read as a level and a centroid.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Follower {
    pub choose: Choose,
}

impl Follower {
    pub const PARTIALS: usize = 0;
    pub const LEVEL: usize = 0;
    pub const CENTROID: usize = 1;
}

struct FollowerUnit {
    choose: Choose,
    /// Each output where it is and its step a sample, to where the last frame said.
    now: [f32; 2],
    step: [f32; 2],
}

impl ModuleSpec for Follower {
    fn name(&self) -> &'static str {
        "additive/follower"
    }

    fn short_name(&self) -> &'static str {
        "follower"
    }

    fn settings(&self) -> Vec<Setting> {
        self.choose.settings()
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        self.choose.unused()
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match self.choose.with(name, change) {
            Some(choose) => Ok(Arc::new(Self { choose: choose? })),
            None => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        let mut inputs = vec![Input::partials("partials")];
        inputs.extend(self.choose.inputs());
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::mono("level", 0.0, 1.0).sound(), Output::mono("centroid", 0.0, 20_000.0).sound()]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        alone_memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        alone(numbering)
    }

    fn partial_unit(&self, _: &EngineConfig, _: usize) -> Option<Box<dyn Unit>> {
        Some(Box::new(FollowerUnit { choose: self.choose.clone(), now: [0.0; 2], step: [0.0; 2] }))
    }

    fn partial_unit_memory(&self, _: &EngineConfig, _: usize) -> usize {
        std::mem::size_of::<FollowerUnit>() + self.choose.memory()
    }
}

impl Unit for FollowerUnit {
    fn frame(&mut self, context: &Context<'_>, _: &mut List) {
        let heard = context.list();
        let [from, to, edge] = [0, 1, 2].map(|at| context.values[at]);
        let (mut power, mut centred) = (0.0f64, 0.0f64);
        for at in 0..heard.len {
            let p = heard.get(at);
            if p.empty() {
                continue;
            }
            let weight = f64::from(self.choose.weight(&p, from, to, edge));
            let share = weight * f64::from(p.amplitude) * f64::from(p.amplitude);
            power += share;
            centred += share * f64::from(p.frequency.abs());
        }
        let level = (power / 2.0).sqrt() as f32;
        let centroid = if power > 0.0 { (centred / power) as f32 } else { 0.0 };
        for (output, target) in [level, centroid].into_iter().enumerate() {
            self.step[output] = (target - self.now[output]) / FRAME as f32;
        }
    }

    fn sample(&mut self, _: &[f32], out: &mut [f32]) {
        for output in 0..2 {
            self.now[output] += self.step[output];
            out[output] = self.now[output];
        }
    }
}
