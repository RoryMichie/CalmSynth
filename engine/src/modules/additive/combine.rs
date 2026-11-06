//! Two lists of partials made one: the mix, which keeps every partial of both, and the morph, which
//! moves each partial of one towards the same slot of the other.
//!
//! Each hears its second list, and the mix its first too, into slots (`partials::Slots`): every
//! slot as last heard, which the stream says once a frame. So what is read of a list that is not
//! the one the output follows is at most a frame old, and two lists from sources that started at
//! different times still meet slot by slot. A sample's slots are read as they stand after that
//! sample is heard, so the bits are the same in any blocks.
//!
//! **The mix** interleaves: partial slot s of the first goes to slot 2 s, of the second to 2 s + 1,
//! each at its level. So it keeps 512 of each, the first 512 slots of either, which a source
//! fills from its lowest number; it gives its own round of groups. Each partial keeps its number,
//! so a module after it choosing by number chooses from both alike.
//!
//! **The morph** follows the first list's stream and moves each of its partials towards the
//! partial in the same slot of the second, by the morph input times how far the partial is
//! chosen (choose.rs):
//!
//! ```text
//! frequency = fa * (fb / fa)^x       evenly in pitch, where both are above 0; in hertz otherwise
//! amplitude = aa + (ab - aa) x
//! pan       = pa + (pb - pa) x
//! phase     = qa + d x,  d the way from qa to qb the shorter way round the cycle
//! ```
//!
//! A slot empty in one list fades the other's partial in or out where it is. Chosen by frequency,
//! the morph is the way to a sound that is one wave in one band and another elsewhere: a saw
//! into the first, a square into the second, the morph at 1 chosen from 1 to 2 kHz.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    CHUNK, Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};
use crate::partials::{Field, GROUP, Heard, LANES, Partial, Round, Slots, channel, group_of, slot};
use crate::settings::{Setting, SettingChange};

use super::choose::{Choose, Ports};

/// A slot's partial as last heard.
#[inline(always)]
pub(super) fn stored(slots: &Slots, at: usize) -> Partial {
    Partial {
        frequency: slots.frequency[at],
        amplitude: slots.amplitude[at],
        pan: slots.pan[at],
        phase: slots.phase[at],
        number: slots.number[at],
    }
}

fn empty(p: &Partial) -> bool {
    p.amplitude == 0.0 && p.number == 0.0
}

/// What a span's output will be, sample by sample and lane by lane, before it is written out
/// field by field.
pub(super) struct Made {
    pub(super) groups: [f32; CHUNK],
    pub(super) partials: Box<[[Partial; LANES]; CHUNK]>,
}

impl Made {
    pub(super) fn new() -> Self {
        Self { groups: [0.0; CHUNK], partials: Box::new([[Partial::default(); LANES]; CHUNK]) }
    }

    pub(super) const MEMORY: usize = std::mem::size_of::<[[Partial; LANES]; CHUNK]>();

    pub(super) fn write(&self, outputs: &mut VoiceOutputs<'_>, span: usize) {
        outputs.channel(0, GROUP).copy_from_slice(&self.groups[..span]);
        for lane in 0..LANES {
            for field in Field::ALL {
                let out = outputs.channel(0, channel(field, lane));
                for (k, out) in out.iter_mut().enumerate() {
                    let p = &self.partials[k][lane];
                    *out = match field {
                        Field::Frequency => p.frequency,
                        Field::Amplitude => p.amplitude,
                        Field::Pan => p.pan,
                        Field::Phase => p.phase,
                        Field::Number => p.number,
                    };
                }
            }
        }
    }
}

/// Two lists interleaved.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mix;

impl Mix {
    pub const A: usize = 0;
    pub const B: usize = 1;
    pub const A_LEVEL: usize = 2;
    pub const B_LEVEL: usize = 3;
}

struct MixVoice {
    a: Slots,
    b: Slots,
    round: Round,
    made: Made,
}

impl ModuleSpec for Mix {
    fn name(&self) -> &'static str {
        "additive/mix"
    }

    fn short_name(&self) -> &'static str {
        "mix"
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::partials("a"),
            Input::partials("b"),
            Input::parameter("a level", 1.0, Combines::Multiplies).range(0.0, 2.0),
            Input::parameter("b level", 1.0, Combines::Multiplies).range(0.0, 2.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::partials("partials")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<MixVoice>::memory(voices) + voices * (2 * Slots::MEMORY + Made::MEMORY)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || MixVoice {
            a: Slots::default(),
            b: Slots::default(),
            round: Round::default(),
            made: Made::new(),
        })
    }
}

impl Voice for MixVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (a, b) = (Heard::new(&inputs, Mix::A), Heard::new(&inputs, Mix::B));
        let (a_level, b_level) = (inputs.mono(Mix::A_LEVEL), inputs.mono(Mix::B_LEVEL));
        let span = a.span();
        let first = self.round.first();
        self.round.write(&mut self.made.groups[..span]);
        for k in 0..span {
            self.a.hear(&a, k);
            self.b.hear(&b, k);
            let group = (first + k) % crate::partials::GROUPS;
            for lane in 0..LANES {
                let at = slot(group, lane);
                let (from, level) = if at % 2 == 0 { (&self.a, a_level[k]) } else { (&self.b, b_level[k]) };
                let mut p = stored(from, at / 2);
                p.amplitude *= level;
                self.made.partials[k][lane] = p;
            }
        }
        self.made.write(&mut outputs, span);
    }

    fn forget(&mut self) {
        self.a.clear();
        self.b.clear();
    }
}

/// One list moved towards another, slot by slot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Morph {
    pub choose: Choose,
}

impl Morph {
    pub const A: usize = 0;
    pub const B: usize = 1;
    pub const MORPH: usize = 2;
    const OWN: usize = 3;
}

struct MorphVoice {
    choose: Choose,
    b: Slots,
    made: Made,
}

impl ModuleSpec for Morph {
    fn name(&self) -> &'static str {
        "additive/morph"
    }

    fn short_name(&self) -> &'static str {
        "morph"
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
        let mut inputs = vec![
            Input::partials("a"),
            Input::partials("b"),
            Input::parameter("morph", 0.5, Combines::Adds).range(0.0, 1.0),
        ];
        inputs.extend(self.choose.inputs());
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::partials("partials")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<MorphVoice>::memory(voices) + voices * (Slots::MEMORY + Made::MEMORY)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || MorphVoice { choose: self.choose.clone(), b: Slots::default(), made: Made::new() })
    }
}

/// Partial `a` moved `x` of the way towards `b`.
#[inline]
fn morphed(a: Partial, b: Partial, x: f32) -> Partial {
    match (empty(&a), empty(&b)) {
        (true, true) => a,
        (true, false) => Partial { amplitude: b.amplitude * x, ..b },
        (false, true) => Partial { amplitude: a.amplitude * (1.0 - x), ..a },
        (false, false) => {
            let frequency = if a.frequency > 0.0 && b.frequency > 0.0 {
                a.frequency * libm::exp2f(x * libm::log2f(b.frequency / a.frequency))
            } else {
                a.frequency + (b.frequency - a.frequency) * x
            };
            let way = (b.phase - a.phase + 0.5).rem_euclid(1.0) - 0.5;
            Partial {
                frequency,
                amplitude: a.amplitude + (b.amplitude - a.amplitude) * x,
                pan: a.pan + (b.pan - a.pan) * x,
                phase: a.phase + way * x,
                number: a.number,
            }
        }
    }
}

impl Voice for MorphVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (a, b) = (Heard::new(&inputs, Morph::A), Heard::new(&inputs, Morph::B));
        let amount = inputs.mono(Morph::MORPH);
        let ports = Ports::after(Morph::OWN);
        let (from, to, edge) = (inputs.mono(ports.from), inputs.mono(ports.to), inputs.mono(ports.edge));
        let span = a.span();
        self.made.groups[..span].copy_from_slice(a.group);
        for k in 0..span {
            self.b.hear(&b, k);
            let group = group_of(a.group[k]);
            for lane in 0..LANES {
                let here = Partial::of(&a, lane, k);
                let there = stored(&self.b, slot(group, lane));
                // Chosen by the partial of the first list, or where it is empty by the second's.
                let judged = if empty(&here) { &there } else { &here };
                let x = (amount[k].clamp(0.0, 1.0) * self.choose.weight(judged, from[k], to[k], edge[k])).clamp(0.0, 1.0);
                self.made.partials[k][lane] = if x == 0.0 { here } else { morphed(here, there, x) };
            }
        }
        self.made.write(&mut outputs, span);
    }

    fn forget(&mut self) {
        self.b.clear();
    }
}
