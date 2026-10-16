//! The bow, which bows a string (filters/string.rs) and has no settings. The player wires the
//! cycle: the bow's output into the string's audio input, the string's output into the bow's
//! "string" input, and the patch delays the closing connection by a sample (docs/engine/graph.md).
//! It bows the string at its end, with the string's places left at 0. It is per voice, bows while
//! the key is held, landing and lifting over the breath's tongue (breath.rs, TONGUE), and holds
//! its voice while it lifts.
//!
//! With the defaults the string sustains at its pitch from 110 to 440 Hz, its harmonics falling as
//! a saw's; 880 Hz wants a velocity of about 0.7. Bowed too slowly or too lightly it whistles on a
//! harmonic, and too fast it slips and falls silent: the sweet spot, about a half at a force of a
//! half, is narrow. patches/bowed.calmsynth, a bow on a stiff string, is in tune within 4 cents
//! and swells over its first second.
//!
//! Tested in testing/tests/wind.rs:
//! `a_bow_sustains_the_string_at_its_note_and_slips_when_too_fast`, within 5 cents at 110, 220,
//! and 440 Hz, falling silent at a velocity of 2, the string ringing down and let go when lifted,
//! and the same in any blocks and as the reference; random patches include bows.
//!
//! Open: a bow at a point along the string. Fed back through the string's combs with its places
//! set, it sustains a harmonic rather than the note; bowing at a point needs the string cut in two
//! at the bow within one loop, which the instrument kit's bowed string does and a separate module
//! cannot. A friction that grips, with an attack to match, would let low notes settle faster.

use super::breath::TONGUE;

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};

/// A bow, which bows a string: it hears the string moving under it at its "string" input and
/// gives what the bow's friction adds to the string's motion, to be put into the string. The
/// string sticks to the bow until the difference between the bow's speed and its own tears it
/// loose, then slips, as Helmholtz found; the friction curve is the Synthesis ToolKit's,
/// `(|difference * slope| + 0.75)^-4` held to 1, the slope set by the force, from 5 at none to 1
/// at full. It bows while the key is held, landing and lifting over 15 ms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bow {
    /// The bow's speed, where 1 is the string's own motion at full scale.
    pub velocity: f32,
    /// How hard the bow presses, from 0 to 1, and held there.
    pub force: f32,
}

impl Bow {
    pub const VELOCITY: usize = 0;
    pub const FORCE: usize = 1;
    pub const STRING: usize = 2;
}

impl Default for Bow {
    fn default() -> Self {
        Self {
            velocity: 0.5,
            force: 0.5,
        }
    }
}

struct BowVoice {
    /// How far the bow is down, from 0 to 1, and how far it moves a sample.
    down: f32,
    step: f32,
}

/// The friction between bow and string for a difference of `difference` in their speeds, by
/// `slope`, as the Synthesis ToolKit's BowTable has it: near 1 for a small difference, where the
/// string grips, and falling away for a large one, where it slips.
#[inline]
fn friction(difference: f32, slope: f32) -> f32 {
    let bent = (difference * slope).abs() + 0.75;
    let bent = bent * bent;
    (1.0 / (bent * bent)).min(1.0)
}

impl ModuleSpec for Bow {
    fn name(&self) -> &'static str {
        "bow"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::parameter("velocity", self.velocity, Combines::Adds)
                .range(0.0, 1.0)
                .depth(0.0, 0.1)
                .nudged_by(0.05),
            Input::parameter("force", self.force, Combines::Adds)
                .depth(0.0, 0.2)
                .nudged_by(0.05),
            Input::audio("string"),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<BowVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, || BowVoice {
            down: 0.0,
            step: 1.0 / (TONGUE * rate).max(1.0),
        })
    }
}

impl Voice for BowVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let velocity = inputs.mono(Bow::VELOCITY);
        let force = inputs.mono(Bow::FORCE);
        let string = inputs.stereo(Bow::STRING);
        let [left, right] = outputs.stereo(0);
        let out = [left, right];
        let target = if note.gate { 1.0 } else { 0.0 };
        for at in 0..velocity.len() {
            self.down += (target - self.down).clamp(-self.step, self.step);
            let finite = |x: f32| if x.is_finite() { x } else { 0.0 };
            let speed = finite(velocity[at]) * self.down;
            let slope = 5.0 - 4.0 * finite(force[at]).clamp(0.0, 1.0);
            for channel in 0..2 {
                let difference = speed - finite(string[channel][at]);
                out[channel][at] = difference * friction(difference, slope) * self.down;
            }
        }
    }

    /// While the bow is still lifting.
    fn holds(&self) -> bool {
        self.down > 0.0
    }

    fn ended(&mut self) {
        self.down = 0.0;
    }
}
