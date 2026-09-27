//! Running plans, on the audio side.

use crate::module::CHUNK;
use crate::plan::Plan;

/// Runs the plan it was last given. Nothing here allocates or frees.
///
/// Time is cut into chunks of [`CHUNK`] samples counted from the start of the stream, whatever
/// the sizes of the host's blocks, and a span never crosses from one chunk into the next.
#[derive(Default)]
pub struct Engine {
    plan: Option<Box<Plan>>,
    /// How far into the present chunk the stream is.
    into_chunk: usize,
}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the plan, moving into the new one the state it carries over from the old, and
    /// hands the old one back to be dropped on the editing side. What the old plan still holds is
    /// the state of what the edit removed.
    pub fn install(&mut self, mut plan: Box<Plan>) -> Option<Box<Plan>> {
        if let Some(old) = self.plan.as_mut() {
            for slot in &mut plan.slots {
                if let Some(from) = slot.carried_from {
                    slot.module = old.slots[from].module.take();
                }
            }
            for ring in &mut plan.rings {
                if let Some(from) = ring.carried_from {
                    ring.ring = old.rings[from].ring.take();
                }
            }
        }
        self.plan.replace(plan)
    }

    /// How many samples late the output is.
    pub fn latency(&self) -> usize {
        self.plan.as_ref().map_or(0, |plan| plan.latency())
    }

    /// Fills one block of the host's, of any length.
    pub fn process(&mut self, block: &mut [f32]) {
        let Some(plan) = self.plan.as_mut() else {
            block.fill(0.0);
            return;
        };
        let mut done = 0;
        while done < block.len() {
            let span = (CHUNK - self.into_chunk).min(block.len() - done);
            plan.run(span);
            block[done..done + span].copy_from_slice(plan.heard(span));
            done += span;
            self.into_chunk = (self.into_chunk + span) % CHUNK;
        }
    }
}
