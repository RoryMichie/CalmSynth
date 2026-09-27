//! Running what is handed over, on the audio side.

use crate::module::CHUNK;
use crate::plan::Handover;

/// Runs the plan it was last handed, on the state handed on with it. Nothing here allocates or
/// frees.
///
/// Time is cut into chunks of [`CHUNK`] samples counted from the start of the stream, whatever
/// the sizes of the host's blocks, and a span never crosses from one chunk into the next.
#[derive(Default)]
pub struct Engine {
    running: Option<Box<Handover>>,
    /// How far into the present chunk the stream is.
    into_chunk: usize,
}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes up a handover in place of the one before, moving into it the state it carries over,
    /// and gives the one before back to be dropped on the editing side. What that one still holds
    /// is the state of what the edit removed.
    pub fn install(&mut self, mut handover: Box<Handover>) -> Option<Box<Handover>> {
        if let Some(before) = self.running.as_mut() {
            let places = handover
                .state
                .modules
                .iter_mut()
                .zip(&handover.carried.modules);
            for (place, &from) in places {
                if let Some(from) = from {
                    *place = before.state.modules[from].take();
                }
            }
            let places = handover.state.rings.iter_mut().zip(&handover.carried.rings);
            for (place, &from) in places {
                if let Some(from) = from {
                    *place = before.state.rings[from].take();
                }
            }
        }
        self.running.replace(handover)
    }

    /// How many samples late the output is.
    pub fn latency(&self) -> usize {
        self.running
            .as_ref()
            .map_or(0, |running| running.plan().latency())
    }

    /// Fills one block of the host's, of any length.
    pub fn process(&mut self, block: &mut [f32]) {
        let Some(running) = self.running.as_mut() else {
            block.fill(0.0);
            return;
        };
        let mut done = 0;
        while done < block.len() {
            let span = (CHUNK - self.into_chunk).min(block.len() - done);
            running.run(span);
            block[done..done + span].copy_from_slice(running.heard(span));
            done += span;
            self.into_chunk = (self.into_chunk + span) % CHUNK;
        }
    }
}
