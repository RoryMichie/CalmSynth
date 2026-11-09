//! What is inside an object (docs/object-based-kit.md, section 3.8): beads made where they fit,
//! scattered, and made anew as their object changes.

use super::*;

impl World {
    /// Object `k`'s bodies inside the placed body of the object it is inside, as many as its count:
    /// made where they fit, scattered, at rest, and taken away where there are too many or the
    /// object they are in is gone. Those inside a free body, thrown or struck with, are made with
    /// it ([`World::fill_free`]) and go with it.
    pub(super) fn fill_inside(&mut self, k: usize) {
        let template = self.templates[k];
        let inside = template.role == Role::Inside && template.within != k;
        let container = inside
            .then(|| {
                self.bodies.iter().position(|b| {
                    b.live && !b.gone && (b.kind == Kind::Placed || b.loose) && b.object == template.within
                })
            })
            .flatten();
        let wanted = if container.is_some() { template.count.round() as usize } else { 0 };
        let fits = container.map_or(f64::INFINITY, |c| self.fits(c, wanted));
        let mut have = 0;
        for j in 0..self.bodies.len() {
            let body = &self.bodies[j];
            let Some(within) = body.within else { continue };
            if !body.live || body.object != k {
                continue;
            }
            // Those in a free body are its own, unless this object is no longer inside anything.
            if self.bodies[within].kind == Kind::Free
                && !self.bodies[within].loose
                && self.bodies[within].live
                && inside
            {
                continue;
            }
            have += 1;
            // Too big for what it is in now, or made small to fit what has since grown: made anew.
            let made_small = matches!(body.held_to, Some((Smaller::ToFit, _)));
            let resize = body.radius > fits * 1.01 || made_small && body.radius < fits * 0.99;
            if have > wanted || body.within != container || resize {
                self.bodies[j].live = false;
                have -= 1;
            }
        }
        if let Some(container) = container {
            self.make_inside(k, container, wanted.saturating_sub(have), fits);
        }
    }

    /// Object `k`'s bodies inside body `c`, made anew as the object now is.
    pub(super) fn remake_inside(&mut self, k: usize, c: usize) {
        let mut count = 0;
        for body in self.bodies.iter_mut().filter(|b| b.live && b.object == k && b.within == Some(c)) {
            body.live = false;
            count += 1;
        }
        let template = self.templates[k];
        if template.role != Role::Inside || !self.bodies[c].live {
            return;
        }
        let count = if self.bodies[c].kind == Kind::Placed || self.bodies[c].loose {
            template.count.round() as usize
        } else {
            count.max(1)
        };
        let fits = self.fits(c, count);
        self.make_inside(k, c, count, fits);
    }

    /// The bodies of every object inside the object free body `c` is made of, made with it.
    pub(super) fn fill_free(&mut self, c: usize) {
        let object = self.bodies[c].object;
        for k in 0..OBJECTS {
            let template = self.templates[k];
            if template.role == Role::Inside && template.within == object && k != object {
                let wanted = template.count.round() as usize;
                let fits = self.fits(c, wanted);
                self.make_inside(k, c, wanted, fits);
            }
        }
    }

    /// How big, in radius, `count` bodies may be to fit inside body `c`: no more than half what
    /// is within, n r^3 <= R^3 / 2, as spheres poured in fill at most 0.64 of it. Any bigger are
    /// held so, and the player told (Rory: beads that cannot fit, and cannot break, overloaded
    /// the processor).
    pub(super) fn fits(&self, c: usize, count: usize) -> f64 {
        let room = (self.bodies[c].radius - self.bodies[c].thickness).max(1e-4);
        (room * (0.5 / count.max(1) as f64).cbrt()).min(0.9 * room)
    }

    /// Makes `count` bodies of object `k` inside body `c`, each no bigger in radius than `fits`,
    /// scattered evenly through it and moving with it.
    pub(super) fn make_inside(&mut self, k: usize, c: usize, count: usize, fits: f64) {
        let within = self.bodies[c].object;
        let inner = self.bodies[c].radius - self.bodies[c].thickness;
        for _ in 0..count {
            let Some(slot) = self.free_slot(false) else { return };
            self.make_object(slot, k, 0, Kind::Free, 440.0);
            if self.bodies[slot].radius > fits {
                let largest = self.largest();
                let heaviest = self.heaviest;
                let body = &mut self.bodies[slot];
                body.most_size = body.size * fits / body.radius;
                body.shape_up(&self.shapes[k], largest, heaviest);
                self.held[k] = body.held_to.map(|(why, size)| (why, size, within));
            }
            let mut random = self.next_random();
            let radius = self.bodies[slot].radius;
            let (centre, room, moving) = {
                let outer = &self.bodies[c];
                (outer.place, (outer.radius - outer.thickness - radius).max(0.0), outer.speed)
            };
            // Somewhere within, evenly through its volume and clear of its wall, and clear of what
            // is in there already where one of 16 tries is, or else where it is clearest: made in
            // one another they would be thrown apart.
            let mut place = centre;
            let mut clearest = f64::MIN;
            for _ in 0..16 {
                let way = unit([draw(&mut random), draw(&mut random), draw(&mut random)], [0.0, 0.0, -1.0]);
                let tried = add(centre, scale(way, room * 0.9 * ((draw(&mut random) + 1.0) / 2.0).cbrt()));
                let clearance = self
                    .bodies
                    .iter()
                    .enumerate()
                    .filter(|&(j, other)| j != slot && other.live && other.within == Some(c))
                    .map(|(_, other)| length(sub(other.place, tried)) - other.radius - radius)
                    .fold(f64::MAX, f64::min);
                if clearance > clearest {
                    clearest = clearance;
                    place = tried;
                }
                if clearance >= 0.0 {
                    break;
                }
            }
            let body = &mut self.bodies[slot];
            body.place = place;
            body.speed = moving;
            body.within = Some(c);
            body.made_in = inner;
        }
    }
}
