//! What every module that changes partials one at a time shares: partials in, its own inputs, the
//! choosing inputs (choose.rs), partials out. A kind says only what it does to one partial
//! ([`Shape`]); this makes it a module, weighs each partial by how far it is chosen, and moves it
//! that share of the way to what the kind made of it. An empty slot, number 0 at no amplitude, is
//! passed on untouched.

use std::fmt::Debug;
use std::sync::Arc;

use crate::document::EditError;
use crate::module::{EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voicing};
use crate::partials::{Context, List, Partial, Unit, alone};
use crate::settings::{Setting, SettingChange};

use super::choose::Choose;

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

    /// Its state for one voice, for a chain whose lists hold `capacity` slots.
    fn state(&self, config: &EngineConfig, capacity: usize) -> Self::State;

    /// Bytes [`Shape::state`] allocates beyond its own size.
    fn state_memory(&self, _config: &EngineConfig, _capacity: usize) -> usize {
        0
    }

    /// A frame begins: what is the same for every partial of it may be worked out here, once.
    /// `own` is what its own inputs hear at the frame, and a frame lasts `seconds`.
    fn begin(&self, state: &mut Self::State, note: &Note, own: &[f32], seconds: f32) {
        let _ = (state, note, own, seconds);
    }

    /// A frame begins, after [`Shape::begin`]: the whole list it hears, for a shape that weighs
    /// one partial against the rest.
    fn survey(&self, state: &mut Self::State, heard: &List) {
        let _ = (state, heard);
    }

    /// What it makes of partial `p`, in slot `at` of the list.
    fn change(&self, state: &mut Self::State, own: &[f32], at: usize, p: &mut Partial);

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

struct ShaperUnit<S: Shape> {
    shape: S,
    choose: Choose,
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
        let mut inputs = vec![Input::partials("partials")];
        inputs.extend(self.shape.inputs());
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
        crate::partials::alone_memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        alone(numbering)
    }

    fn partial_unit(&self, config: &EngineConfig, capacity: usize) -> Option<Box<dyn Unit>> {
        Some(Box::new(ShaperUnit {
            shape: self.shape.clone(),
            choose: self.choose.clone(),
            state: self.shape.state(config, capacity),
        }))
    }

    fn partial_unit_memory(&self, config: &EngineConfig, capacity: usize) -> usize {
        std::mem::size_of::<ShaperUnit<S>>() + self.shape.state_memory(config, capacity) + self.choose.memory()
    }
}

impl<S: Shape> Unit for ShaperUnit<S> {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        let heard = context.list();
        // Its own inputs, then the three that choose: from, to, and edge.
        let (own, choosing) = context.values.split_at(context.values.len() - 3);
        let (from, to, edge) = (choosing[0], choosing[1], choosing[2]);
        self.shape.begin(&mut self.state, context.note, own, context.seconds);
        self.shape.survey(&mut self.state, heard);
        let (shape, choose, state) = (&self.shape, &self.choose, &mut self.state);
        for at in 0..heard.len {
            let p = heard.get(at);
            if p.empty() {
                out.set(at, p);
                continue;
            }
            let weight = choose.weight(&p, from, to, edge);
            if weight <= 0.0 {
                out.set(at, p);
                continue;
            }
            let mut made = p;
            shape.change(state, own, at, &mut made);
            out.set(at, p.towards(made, weight));
        }
        out.len = heard.len;
    }

    fn note_on(&mut self, first: bool) {
        self.shape.note_on(&mut self.state, first);
    }

    fn holds(&self) -> bool {
        self.shape.holds(&self.state)
    }
}
