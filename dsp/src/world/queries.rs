//! What the world says of itself: its happenings, the kit's outputs, damage, and the room editor's
//! readings.

use super::*;

impl World {
    pub(super) fn next_random(&mut self) -> u64 {
        draw(&mut self.random);
        self.random
    }

    /// What a body is called by, for telling of it: 1 to [`OBJECTS`] an object, 101 to 106 a piece
    /// of one, 201 a ball striker and 202 a stick, 301 to 306 a surface of the room, the floor,
    /// the ceiling, and the north, east, south, and west walls.
    pub fn code(&self, k: usize) -> u32 {
        let body = &self.bodies[k];
        match (body.kind, body.shape) {
            (Kind::Surface, _) => 301 + k as u32,
            (_, PIECE) => 101 + body.object as u32,
            (_, BALL) => 201,
            (_, STICK) => 202,
            (_, shape) => 1 + shape.min(OBJECTS - 1) as u32,
        }
    }

    pub(super) fn happened(&mut self, happening: Happening) {
        // An object's own body, struck or struck with, or failing; the pieces it broke into.
        let object = |code: u32| (1..=OBJECTS as u32).contains(&code).then(|| code as usize - 1);
        match happening.kind {
            HappeningKind::Hit => {
                for code in [happening.one, happening.other] {
                    if let Some(k) = object(code) {
                        self.events[k] |= EVENT_HIT;
                        self.hit_speeds[k] = happening.speed;
                    }
                    if (301..301 + SURFACES as u32).contains(&code) {
                        let face = code as usize - 301;
                        self.surface_hits[face] = true;
                        self.surface_speeds[face] = happening.speed;
                    }
                }
            }
            _ => {
                if let Some(k) = object(happening.one) {
                    self.events[k] |= EVENT_BROKE | if happening.other > 0 { EVENT_SHARDS } else { 0 };
                }
            }
        }
        let at = self.told % HAPPENINGS;
        self.happenings[at] = Some(happening);
        self.told += 1;
    }

    /// The happenings since they were last taken, oldest first, at most the last
    /// [`HAPPENINGS`] of them.
    pub fn take(&mut self, mut each: impl FnMut(Happening)) {
        let first = self.told.saturating_sub(HAPPENINGS);
        for n in first..self.told {
            if let Some(happening) = self.happenings[n % HAPPENINGS].take() {
                each(happening);
            }
        }
    }

    /// What happened to each object in the last sample, by the `EVENT_` bits.
    pub fn events(&self) -> [u8; OBJECTS] {
        self.events
    }

    /// Whether surface `face` was hit in the last sample, and the speed of its last hit.
    pub fn surface_hit(&self, face: usize) -> (bool, f32) {
        (self.surface_hits[face], self.surface_speeds[face])
    }

    /// The speed of object `k`'s last hit, in metres a second.
    /// Why, and to what size in metres, object `k`'s latest body was made smaller than it says,
    /// and for one made to fit, the object it fits in.
    pub fn held(&self, k: usize) -> Option<(Smaller, f64, usize)> {
        self.held[k.min(OBJECTS - 1)]
    }

    pub fn hit_speed(&self, k: usize) -> f32 {
        self.hit_speeds[k]
    }

    /// How far object `k` is broken, 0 whole to 1 all gone, at its worst: its placed body's, a
    /// key's, or a free body's of it about the room; with how many of its keys are damaged and
    /// the worst of them. Each is 1 - (1 - the modes gone) (1 - 1 / its deadness)
    /// (1 - its mean detuning / 2 semitones), any of them alone breaking it as much.
    pub fn damage_of(&self, k: usize) -> (f32, u32, Option<u8>) {
        let modes = self.templates[k].modes.clamp(1, MOST_MODES);
        let extent = |damage: &Damage| {
            let gone = (damage.broken & ((1u64 << modes) - 1) as u32).count_ones() as f32 / modes as f32;
            let dead = 1.0 - 1.0 / damage.deadness.max(1.0);
            let detuned = damage.detune[..modes].iter().map(|d| d.abs()).sum::<f32>() / modes as f32;
            let extent = 1.0 - (1.0 - gone) * (1.0 - dead) * (1.0 - (detuned / 2.0).min(1.0));
            if extent.is_finite() { extent.clamp(0.0, 1.0) } else { 0.0 }
        };
        let (mut worst, mut keys, mut worst_key) = (0.0f32, 0, None);
        match self.templates[k].role {
            Role::Placed | Role::Loose => worst = extent(&self.damage[k * 128]),
            Role::Keys => {
                for key in 0..128u8 {
                    let at = extent(&self.damage[k * 128 + usize::from(key)]);
                    if at > 1e-3 {
                        keys += 1;
                        if at > worst {
                            worst = at;
                            worst_key = Some(key);
                        }
                    }
                }
            }
            _ => {}
        }
        for body in self.bodies.iter().filter(|b| b.live && b.kind == Kind::Free && b.shape == k && b.object == k) {
            worst = worst.max(extent(&body.damage));
        }
        (worst, keys, worst_key)
    }

    /// How many pieces are about the room, and how many free bodies are moving.
    pub fn tally(&self) -> (u32, u32) {
        let mut pieces = 0;
        let mut moving = 0;
        for body in self.bodies.iter().filter(|b| b.live && b.kind == Kind::Free) {
            pieces += u32::from(body.shape == PIECE);
            moving += u32::from(!body.asleep && body.held != Held::Away);
        }
        (pieces, moving)
    }

    /// The sound put into each object for the next sample, at full scale 1.
    pub fn set_inputs(&mut self, inputs: [f32; OBJECTS]) {
        self.inputs = inputs.map(|x| if x.is_finite() { x.clamp(-16.0, 16.0) } else { 0.0 });
    }

    /// Whether the next sample retunes, which is where the kit hands it its inputs.
    pub fn due(&self) -> bool {
        self.now.is_multiple_of(u64::from(RETUNED_EVERY))
    }

    /// How many bodies are live, for tests.
    pub fn live(&self) -> usize {
        self.bodies.iter().filter(|b| b.live).count()
    }

    /// The live free bodies' places, for tests.
    pub fn free_places(&self) -> impl Iterator<Item = [f64; 3]> + '_ {
        self.bodies.iter().filter(|b| b.live && b.kind == Kind::Free).map(|b| b.place)
    }

    /// The lowest mode, in hertz, of the placed body of object `k`, or of its key's body, as it
    /// is tuned now, with its damage, for tests.
    pub fn sounding_lowest(&self, k: usize, key: Option<u8>) -> Option<f64> {
        let body = self.bodies.iter().find(|b| {
            b.live
                && b.object == k
                && match key {
                    None => b.kind == Kind::Placed,
                    Some(key) => b.kind == Kind::Key && b.key == key,
                }
        })?;
        Some(body.mode_hertz(0))
    }

    /// How many modes the placed body of object `k` has lost, for tests.
    pub fn broken(&self, k: usize) -> u32 {
        self.damage[k * 128].broken.count_ones()
    }

    /// What the placed body of object `k` has been put out of tune by in its lowest mode, in
    /// semitones, for tests.
    pub fn detuned(&self, k: usize) -> f32 {
        self.damage[k * 128].detune[0]
    }
}
