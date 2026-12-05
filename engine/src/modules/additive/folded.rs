//! A list taken into half its slots, for the spectral echo and dispersion, which keep half and give
//! a list in two halves: so one after another hears the partials of both (docs/engine/partials.md,
//! section 10.9).
//!
//! A slot hears the list's slot of the same number, as it is, except that where that one is not
//! heard (quieter than [`SILENT`]) a partial heard in the list's second half may have it. It keeps
//! it while it is heard, as what is kept of a partial, and its phase, are kept by slot: its own
//! slot of the half where that is free, and otherwise the lowest that is. One whose slot's own
//! partial is heard again moves on. A slot is taken only where nothing was heard in it the frame
//! before, so that a partial does not carry on from another's. What finds no slot is not heard.

use crate::partials::{List, Partial};

/// The quietest a partial takes or keeps a slot at.
pub(super) const SILENT: f32 = 1e-6;

const NONE: u32 = u32::MAX;

pub(super) struct Folded {
    /// This frame's partials, a slot each.
    list: Box<[Partial]>,
    /// For each slot, the place in the second half it hears, and for each place there, the slot
    /// that hears it; [`NONE`] for neither.
    claimed: Box<[u32]>,
    place: Box<[u32]>,
    /// Whether each slot heard anything last frame.
    was: Box<[bool]>,
}

impl Folded {
    /// Of lists of `capacity` slots, into half as many.
    pub(super) fn new(capacity: usize) -> Self {
        let half = capacity / 2;
        Self {
            list: vec![Partial::default(); half].into_boxed_slice(),
            claimed: vec![NONE; half].into_boxed_slice(),
            place: vec![NONE; capacity - half].into_boxed_slice(),
            was: vec![false; half].into_boxed_slice(),
        }
    }

    /// Bytes [`Folded::new`] allocates.
    pub(super) fn memory(capacity: usize) -> usize {
        let half = capacity / 2;
        half * (std::mem::size_of::<Partial>() + std::mem::size_of::<u32>() + std::mem::size_of::<bool>())
            + (capacity - half) * std::mem::size_of::<u32>()
    }

    pub(super) fn clear(&mut self) {
        self.claimed.fill(NONE);
        self.place.fill(NONE);
        self.was.fill(false);
    }

    /// Takes a frame's list, or nothing of it where it is not `heard`, and says how many slots
    /// there are up to the last that may hold anything.
    pub(super) fn take(&mut self, list: &List, heard: bool) -> usize {
        let half = self.list.len();
        if half == 0 {
            return 0;
        }
        let len = if heard { list.len } else { 0 };
        let at = |i: usize| if i < len { list.get(i) } else { Partial::default() };
        let loud = |p: Partial| p.amplitude.abs() >= SILENT;
        // Those that have gone, or whose slot's own is heard again, let their slots go.
        for (j, place) in self.place.iter_mut().enumerate() {
            let slot = *place as usize;
            if *place != NONE && (!loud(at(half + j)) || loud(at(slot))) {
                self.claimed[slot] = NONE;
                *place = NONE;
            }
        }
        // Those heard without one take one. A slot not free for one is not free for any after
        // it, so the search for the lowest only goes on.
        let mut lowest = 0;
        for j in 0..self.place.len().min(len.saturating_sub(half)) {
            if self.place[j] != NONE || !loud(at(half + j)) {
                continue;
            }
            let free = |slot: usize| self.claimed[slot] == NONE && !self.was[slot] && !loud(at(slot));
            let own = j % half;
            let slot = if free(own) {
                own
            } else {
                while lowest < half && !free(lowest) {
                    lowest += 1;
                }
                if lowest == half {
                    continue;
                }
                lowest
            };
            self.claimed[slot] = j as u32;
            self.place[j] = slot as u32;
        }
        let mut top = len.min(half);
        for slot in 0..half {
            let p = match self.claimed[slot] {
                NONE => at(slot),
                j => {
                    top = top.max(slot + 1);
                    at(half + j as usize)
                }
            };
            self.list[slot] = p;
            self.was[slot] = loud(p);
        }
        top
    }

    /// A slot's partial, as last taken.
    pub(super) fn get(&self, slot: usize) -> Partial {
        self.list[slot]
    }
}
