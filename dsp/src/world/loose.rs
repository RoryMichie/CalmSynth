//! Loose objects (docs/object-based-kit.md, section 3.9): one body of an object at its place,
//! free, hanging there as on a shelf no one can see until something strikes it; then flying,
//! bouncing, and rolling as anything thrown does, and going home as its returns setting says, its
//! beads with it (Rory: struck objects that bounce or roll away rather than staying where they
//! are). Its damage is its object's, as a placed one's is, kept until repaired.

use super::*;

impl World {
    /// Object `k`'s loose body, made at its place, asleep, where there is none and it is loose,
    /// and taken away where it is no longer.
    pub(super) fn set_loose(&mut self, k: usize) {
        let template = self.templates[k];
        let loose = self.bodies.iter().position(|b| b.live && b.loose && b.object == k);
        match (template.role, loose) {
            (Role::Loose, None) => {
                let Some(slot) = self.free_slot(false) else { return };
                self.make_object(slot, k, 0, Kind::Free, 440.0);
                let damage = self.damage[k * 128];
                let body = &mut self.bodies[slot];
                body.loose = true;
                body.damage = damage;
                body.asleep = true;
                body.place = template.place;
            }
            (Role::Loose, Some(_)) | (_, None) => {}
            (_, Some(slot)) => self.bodies[slot].live = false,
        }
    }

    /// Whether loose body `j` is at home, where its object's place is.
    pub(super) fn at_home(&self, j: usize) -> bool {
        length(sub(self.templates[self.bodies[j].object].place, self.bodies[j].place)) < 1e-6
    }

    /// Puts loose body `j` back at its object's place, asleep, what is inside it with it.
    pub(super) fn send_home(&mut self, j: usize) {
        let home = self.templates[self.bodies[j].object].place;
        let way = sub(home, self.bodies[j].place);
        if !way.iter().all(|x| x.is_finite()) {
            return;
        }
        self.end_contacts_of(j);
        for i in 0..self.bodies.len() {
            if self.bodies[i].live && (i == j || self.bodies[i].within == Some(j)) {
                let body = &mut self.bodies[i];
                body.place = add(body.place, way);
            }
        }
        let body = &mut self.bodies[j];
        body.speed = [0.0; 3];
        body.turning = [0.0; 3];
        body.asleep = true;
        body.settling = 0.0;
        body.outside = false;
    }

    /// Every loose body away from home that goes home at the next note.
    pub(super) fn home_for_a_note(&mut self) {
        for j in SURFACES..self.bodies.len() {
            let body = &self.bodies[j];
            if body.live
                && body.loose
                && !body.gripped
                && self.templates[body.object].returns == Returns::NextNote
                && !self.at_home(j)
            {
                self.send_home(j);
            }
        }
    }
}
