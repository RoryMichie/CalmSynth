//! What a module is, to the engine.

use std::fmt::Debug;

/// The most samples a module is ever asked for at once.
pub const CHUNK: usize = 32;

/// One port's samples for one chunk.
pub type Buffer = [f32; CHUNK];

/// What the engine is running at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineConfig {
    /// Samples per second inside the engine: the host's rate times the oversampling factor.
    pub sample_rate: f64,
}

/// The input ports of a module for one span. Every port is as long as the span.
pub struct Inputs<'a> {
    buffers: &'a [Buffer],
    from: usize,
    to: usize,
}

impl<'a> Inputs<'a> {
    /// The span `from..to` of `buffers`, one buffer to a port.
    pub fn new(buffers: &'a [Buffer], from: usize, to: usize) -> Self {
        Self { buffers, from, to }
    }

    /// The number of samples in the span.
    pub fn span(&self) -> usize {
        self.to - self.from
    }

    pub fn port(&self, port: usize) -> &'a [f32] {
        &self.buffers[port][self.from..self.to]
    }
}

/// The output ports of a module for one span. Every port is as long as the span.
pub struct Outputs<'a> {
    buffers: &'a mut [Buffer],
    from: usize,
    to: usize,
}

impl<'a> Outputs<'a> {
    /// The span `from..to` of `buffers`, one buffer to a port.
    pub fn new(buffers: &'a mut [Buffer], from: usize, to: usize) -> Self {
        Self { buffers, from, to }
    }

    /// The number of samples in the span.
    pub fn span(&self) -> usize {
        self.to - self.from
    }

    pub fn port(&mut self, port: usize) -> &mut [f32] {
        &mut self.buffers[port][self.from..self.to]
    }
}

/// A running module: its state, and the code that advances it.
pub trait Module: Send {
    /// Advances the module by one span of between 1 and [`CHUNK`] samples.
    ///
    /// Three rules, each of which the test suite holds every module to:
    ///
    /// * The samples produced must not depend on how the stream is cut into spans. A span of 32
    ///   and 32 spans of 1 give the same bits.
    /// * Every sample of every output port is written. What the ports hold beforehand is
    ///   leftover from an earlier span.
    /// * Nothing is allocated, freed, locked, or waited for.
    fn process(&mut self, inputs: Inputs<'_>, outputs: Outputs<'_>);
}

/// What a document holds for each module: what it costs, known before it is built, and the means
/// to build it.
pub trait ModuleSpec: Debug + Send + Sync {
    fn name(&self) -> &'static str;

    fn inputs(&self) -> usize;

    fn outputs(&self) -> usize;

    /// How many samples late the module's output is, for the life of the module.
    fn latency(&self, config: &EngineConfig) -> usize;

    /// How many bytes [`ModuleSpec::build`] allocates. Anything sized by a parameter is sized by
    /// the most that parameter can reach.
    fn memory(&self, config: &EngineConfig) -> usize;

    fn build(&self, config: &EngineConfig) -> Box<dyn Module>;
}
