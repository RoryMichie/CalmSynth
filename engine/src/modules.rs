//! The modules a patch is made of.

use calmsynth_dsp::sine;

use crate::module::{EngineConfig, Inputs, Module, ModuleSpec, Outputs};

/// A sine oscillator. Its one input is phase modulation, in cycles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sine {
    /// In hertz.
    pub frequency: f64,
}

struct SineModule {
    oscillator: sine::Sine,
    increment: f64,
}

impl ModuleSpec for Sine {
    fn name(&self) -> &'static str {
        "sine"
    }

    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        1
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig) -> usize {
        size_of::<SineModule>()
    }

    fn build(&self, config: &EngineConfig) -> Box<dyn Module> {
        Box::new(SineModule {
            oscillator: sine::Sine::new(),
            increment: self.frequency / config.sample_rate,
        })
    }
}

impl Module for SineModule {
    fn process(&mut self, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        let modulation = inputs.port(0);
        for (sample, &modulation) in outputs.port(0).iter_mut().zip(modulation) {
            *sample = self.oscillator.next(self.increment, f64::from(modulation));
        }
    }
}

/// Multiplies its input by a fixed amount.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gain {
    pub amount: f32,
}

struct GainModule {
    amount: f32,
}

impl ModuleSpec for Gain {
    fn name(&self) -> &'static str {
        "gain"
    }

    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        1
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig) -> usize {
        size_of::<GainModule>()
    }

    fn build(&self, _: &EngineConfig) -> Box<dyn Module> {
        Box::new(GainModule {
            amount: self.amount,
        })
    }
}

impl Module for GainModule {
    fn process(&mut self, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        let input = inputs.port(0);
        for (sample, &input) in outputs.port(0).iter_mut().zip(input) {
            *sample = input * self.amount;
        }
    }
}

/// Where the patch's sound leaves it. A document has exactly one, made with the document, and
/// what arrives at its input is what the engine gives the host.
#[derive(Debug)]
pub struct Output {
    pub(crate) _made_by_the_document: (),
}

struct OutputModule;

impl ModuleSpec for Output {
    fn name(&self) -> &'static str {
        "output"
    }

    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        0
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig) -> usize {
        size_of::<OutputModule>()
    }

    fn build(&self, _: &EngineConfig) -> Box<dyn Module> {
        Box::new(OutputModule)
    }
}

impl Module for OutputModule {
    fn process(&mut self, _: Inputs<'_>, _: Outputs<'_>) {}
}
