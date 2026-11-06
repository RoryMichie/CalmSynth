//! What every module that changes partials one at a time shares: partials in, its own inputs, the
//! choosing inputs (choose.rs), partials out. A kind says only what it does to one partial
//! ([`Shape`]); this makes it a module, weighs each partial by how far it is chosen, and moves it
//! that share of the way to what the kind made of it. An empty slot, number 0 at no amplitude, is
//! passed on untouched.

use std::fmt::Debug;
use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs, Voicing,
};
use crate::partials::{Heard, Partial, reshape};
use crate::settings::{Setting, SettingChange};

use super::choose::{Choose, Ports};

/// The most inputs a kind has of its own.
pub const MOST_OWN: usize = 8;

/// What a kind does to one partial.
pub trait Shape: Clone + Debug + PartialEq + Send + Sync + 'static {
    /// Its shortname, and its name in a patch.
    const NAME: &'static str;
    const SHORT: &'static str;
    /// What it keeps for each voice.
    type State: Send + 'static;

    /// Its own inputs, every one mono, after the partials and before the choosing.
    fn inputs(&self) -> Vec<Input>;

    fn settings(&self) -> Vec<Setting> {
        Vec::new()
    }

    /// This kind with a setting of its own changed; nothing where the setting is not its own.
    fn with(&self, name: &str, change: &SettingChange) -> Option<Result<Self, EditError>> {
        let _ = (name, change);
        None
    }

    fn unused(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn state(&self, config: &EngineConfig) -> Self::State;

    /// Bytes [`Shape::state`] allocates beyond its own size.
    fn state_memory(&self, _config: &EngineConfig) -> usize {
        0
    }

    /// A span begins: what is the same for every partial of a sample may be worked out here, once.
    /// `own` is what its own inputs hear.
    fn begin(&self, state: &mut Self::State, note: &Note, own: &[&[f32]], span: usize) {
        let _ = (state, note, own, span);
    }

    /// What it makes of partial `p` at sample `k`, in slot `slot`.
    fn change(&self, state: &Self::State, own: &[&[f32]], k: usize, slot: usize, p: &mut Partial);

    /// A key is pressed for this voice.
    fn note_on(&self, state: &mut Self::State, first: bool) {
        let _ = (state, first);
    }

    /// Whether the voice has more to say after its key is up (docs/engine/voices.md, section 4).
    fn holds(&self, state: &Self::State) -> bool {
        let _ = state;
        false
    }
}

/// A kind of shape, with its choosing: the module.
#[derive(Clone, Debug, PartialEq)]
pub struct Shaper<S: Shape> {
    pub shape: S,
    pub choose: Choose,
}

impl<S: Shape + Default> Default for Shaper<S> {
    fn default() -> Self {
        Self { shape: S::default(), choose: Choose::default() }
    }
}

impl<S: Shape> Shaper<S> {
    /// The partials in.
    pub const PARTIALS: usize = 0;
    /// The first of its own inputs.
    pub const OWN: usize = 1;

    pub fn new(shape: S) -> Self {
        Self { shape, choose: Choose::default() }
    }

    /// The same, choosing as `choose` says.
    pub fn choosing(self, choose: Choose) -> Self {
        Self { choose, ..self }
    }
}

struct ShaperVoice<S: Shape> {
    shape: S,
    choose: Choose,
    own: usize,
    state: S::State,
}

impl<S: Shape> ModuleSpec for Shaper<S> {
    fn name(&self) -> &'static str {
        S::NAME
    }

    fn short_name(&self) -> &'static str {
        S::SHORT
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = self.shape.settings();
        settings.extend(self.choose.settings());
        settings
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        let mut unused = self.shape.unused();
        unused.extend(self.choose.unused());
        unused
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        if let Some(choose) = self.choose.with(name, change) {
            return Ok(Arc::new(Self { choose: choose?, ..self.clone() }));
        }
        match self.shape.with(name, change) {
            Some(shape) => Ok(Arc::new(Self { shape: shape?, ..self.clone() })),
            None => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        let own = self.shape.inputs();
        debug_assert!(own.len() <= MOST_OWN);
        let mut inputs = vec![Input::partials("partials")];
        inputs.extend(own);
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<ShaperVoice<S>>::memory(voices) + voices * self.shape.state_memory(config)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let own = self.shape.inputs().len();
        Each::build(numbering.count, || ShaperVoice {
            shape: self.shape.clone(),
            choose: self.choose.clone(),
            own,
            state: self.shape.state(config),
        })
    }
}

impl<S: Shape> Voice for ShaperVoice<S> {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let heard = Heard::new(&inputs, Shaper::<S>::PARTIALS);
        let span = heard.span();
        let mut own: [&[f32]; MOST_OWN] = [&[]; MOST_OWN];
        for (at, own) in own.iter_mut().enumerate().take(self.own) {
            *own = inputs.mono(Shaper::<S>::OWN + at);
        }
        let own = &own[..self.own];
        let ports = Ports::after(Shaper::<S>::OWN + self.own);
        let (from, to, edge) = (inputs.mono(ports.from), inputs.mono(ports.to), inputs.mono(ports.edge));
        self.shape.begin(&mut self.state, note, own, span);
        let (shape, choose, state) = (&self.shape, &self.choose, &self.state);
        reshape(&heard, &mut outputs, 0, |k, _, slot, p| {
            if p.number == 0.0 && p.amplitude == 0.0 {
                return;
            }
            let weight = choose.weight(p, from[k], to[k], edge[k]);
            if weight <= 0.0 {
                return;
            }
            let mut made = *p;
            shape.change(state, own, k, slot, &mut made);
            *p = p.towards(made, weight);
        });
    }

    fn note_on(&mut self, first: bool) {
        self.shape.note_on(&mut self.state, first);
    }

    fn holds(&self) -> bool {
        self.shape.holds(&self.state)
    }
}
