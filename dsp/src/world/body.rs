//! A body's own workings: its shape and reach, its modes struck and turned, and what it gives out.

use super::*;

impl Template {
    /// The template with every number a number and within reason.
    pub(super) fn sound(self) -> Self {
        let f =
            |x: f64, otherwise: f64, low: f64, high: f64| if x.is_finite() { x.clamp(low, high) } else { otherwise };
        let g =
            |x: f32, otherwise: f32, low: f32, high: f32| if x.is_finite() { x.clamp(low, high) } else { otherwise };
        Self {
            modes: self.modes.clamp(1, MOST_MODES),
            size: f(self.size, 0.4, 1e-3, 20.0),
            thickness: f(self.thickness, 0.02, 1e-4, 2.0),
            pitch: f(self.pitch, 0.0, -96.0, 96.0),
            level: g(self.level, 1.0, 0.0, 1e4),
            knock: g(self.knock, 1.0, 0.0, 1e4),
            decay: f(self.decay, 0.0, 0.0, 1000.0),
            top_decay: f(self.top_decay, 0.0, 0.0, 1000.0),
            strength: f(self.strength, 0.0, 0.0, 1e6),
            glide: g(self.glide, 0.0, -48.0, 48.0),
            wobble: g(self.wobble, 0.0, -48.0, 48.0),
            wobble_rate: g(self.wobble_rate, 6.0, 0.0, 200.0),
            wobble_quickening: g(self.wobble_quickening, 0.0, 0.0, 48.0),
            drive: g(self.drive, 0.0, 0.0, 1e4),
            mouth_elevation: g(self.mouth_elevation, 90.0, -90.0, 90.0),
            mouth_direction: g(self.mouth_direction, 0.0, -360.0, 360.0),
            rim_gap: f(self.rim_gap, 0.0, 0.0, 0.5),
            within: self.within.min(OBJECTS - 1),
            count: g(self.count, 5.0, 0.0, MOST_INSIDE as f32),
            grains: g(self.grains, 0.0, 0.0, MOST_GRAINS),
            solidity: g(self.solidity, 1.0, 0.0, 1.0),
            end: g(self.end, 0.0, 0.0, 0.9),
            roundness: g(self.roundness, 1.0, 0.0, 1.0),
            bend: g(self.bend, 0.0, -48.0, 48.0),
            rattle: g(self.rattle, 0.0, 0.0, 1.0),
            coupling: g(self.coupling, 0.0, 0.0, 100.0),
            spin: g(self.spin, 0.0, 0.0, 30.0),
            mode_levels: self.mode_levels.map(|x| g(x, 1.0, -100.0, 100.0)),
            mode_pitches: self.mode_pitches.map(|x| g(x, 0.0, -96.0, 96.0)),
            place: self.place.map(|x| f(x, 1.0, -100.0, 100.0)),
            spacing: f(self.spacing, 0.0, -1.0, 1.0),
            ..self
        }
    }
}

impl Body {
    pub(super) fn empty() -> Self {
        Self {
            live: false,
            kind: Kind::Free,
            shape: 0,
            object: 0,
            key: 0,
            held: Held::No,
            material: Material::Oak.properties(),
            form: Shape::Bar,
            modes: 1,
            size: 0.1,
            thickness: 0.01,
            lowest: 440.0,
            follow: 1.0,
            struck: 440.0,
            voice: None,
            mass: 1.0,
            radius: 0.01,
            half: None,
            area: 0.01,
            volume: 0.0,
            place: [0.0; 3],
            speed: [0.0; 3],
            asleep: false,
            settling: 0.0,
            template: Template::default(),
            damage: Damage::NONE,
            re: [0.0; MOST_MODES],
            im: [0.0; MOST_MODES],
            c: [0.0; MOST_MODES],
            s: [0.0; MOST_MODES],
            sub_c: [0.0; MOST_MODES],
            sub_s: [0.0; MOST_MODES],
            ringing: MOST_MODES,
            fine: false,
            w: [0.0; MOST_MODES],
            push: [0.0; MOST_MODES],
            radiate: [0.0; MOST_MODES],
            heard_speed: 0.0,
            heard_knock: 0.0,
            compact: 0.5,
            spread: [0.0; MOST_MODES],
            glided: [0.0; MOST_MODES],
            swing: 0.0,
            caught_at: [u64::MAX; MOST_MODES],
            caught: 0,
            wobble: 0.0,
            wobble_phase: 0.0,
            trading: [true; MOST_MODES],
            ticks: 0,
            spin_total: 0.0,
            spin_left: 0.0,
            spin_phase: 0.0,
            spun: false,
            loudness: 0.0,
            loud: 1.0,
            peak: 0.0,
            aimed: None,
            loose: false,
            grains: Grains::NONE,
            recent: 0.0,
            hushed: false,
            gripped: false,
            made: 0,
            turning: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            cavity: Cavity::OPEN,
            lifting: LIFTING,
            hand: 0.0,
            within: None,
            stepping: [0.0; 3],
            most_size: f64::INFINITY,
            held_to: None,
            made_in: 0.0,
            gone: false,
            turn_inertia: 0.0,
            knock: 0.0,
            knocked: 0.0,
            unheard: [0.0; 3],
            toward: [0.0, 1.0, 0.0],
            touching: false,
            resting: false,
            support: 0.0,
            age: 0,
            ratios: [1.0; MOST_MODES],
            strike_at: 0.5,
            strike_fresh: false,
            was: [0.0; 3],
            struck_shape: [0.0; MOST_MODES],
            drive_push: 0.0,
            drive_over: 0.0,
            drive_most: 0.0,
            envelope: 0.0,
            still: false,
            outside: false,
            press: [0.0, 0.0, -1.0],
            family: 0,
        }
    }

    /// Its size, mass, and lowest mode from its template, a key's struck note, and its shape;
    /// free, it is at most `largest` across and `heaviest` kilograms.
    pub(super) fn shape_up(&mut self, shaped: &Shaped, largest: f64, heaviest: f64) {
        let t = self.template;
        let props = t.properties();
        self.material = props;
        self.form = t.shape;
        self.modes = shaped.count().min(t.modes.max(1));
        // A ball's wall is its solidity's share of its radius, so that it is as hollow at any size.
        let fill = f64::from(t.solidity).clamp(crate::shape::THINNEST_SKIN, 1.0);
        let wall = |size: f64| if t.shape == Shape::Ball { fill * size / 2.0 } else { t.thickness };
        let tuned_to = match self.kind {
            Kind::Placed => 440.0,
            _ => self.struck,
        };
        let pitch = crate::pitch::exp2(t.pitch / 12.0);
        if t.tuned {
            self.lowest = tuned_to * pitch;
            self.size = if t.shape == Shape::Ball {
                // Its lowest mode goes as one over its size, its wall going with it.
                t.shape.lowest(1.0, wall(1.0), &props) / (self.lowest / shaped.ratio(0).max(1e-9))
            } else {
                t.shape.size_for(self.lowest / shaped.ratio(0).max(1e-9), t.thickness, &props)
            };
        } else {
            self.size = t.size;
            self.lowest = t.shape.lowest(t.size, wall(t.size), &props) * pitch;
        }
        // A free body is held to fit its room and to `heaviest`, HEAVIEST to begin with: a steel ball tuned to middle C is
        // ten metres across and 4000 tonnes, pressed on by every wall at once, and even one held
        // to the room bent the floor a metre down and lay humming in it. Held, it keeps the pitch
        // it was tuned to, and one sized by hand rings as the size it is held to.
        self.held_to = None;
        if self.kind == Kind::Free {
            let mass = |size: f64| t.shape.mass(size, wall(size), &props);
            let mut held = self.size;
            if held > largest {
                held = largest;
                self.held_to = Some((Smaller::ToRoom, held));
            }
            if mass(held) > heaviest {
                // The mass goes as a power of the size: the cube for a ball, the square for a
                // shell or a plate, the size itself for a bar.
                let power = (mass(2.0 * held) / mass(held)).log2().max(1.0);
                held *= (heaviest / mass(held)).powf(1.0 / power);
                self.held_to = Some((Smaller::ToHeaviest, held));
            }
            if held > self.most_size {
                held = self.most_size;
                self.held_to = Some((Smaller::ToFit, held));
            }
            if held < self.size {
                self.size = held;
                if !t.tuned {
                    self.lowest = t.shape.lowest(held, wall(held), &props) * pitch;
                }
            }
        }
        self.thickness = wall(self.size);
        let end = if t.shape == Shape::Tube { f64::from(t.end).clamp(0.0, 0.9) } else { 0.0 };
        self.mass = t.shape.mass(self.size, self.thickness, &props) / (1.0 - end);
        self.radius = t.shape.radius(self.size, self.thickness);
        self.turn_inertia = turn_inertia(t.shape, self.mass, self.size);
        // What does not move lies in the room as a slab; what is free is a sphere, or a box.
        self.half = if matches!(self.kind, Kind::Placed | Kind::Key) {
            t.shape.half_slab(self.size, self.thickness)
        } else {
            t.shape.half_box(self.size)
        };
        self.area = t.shape.area(self.size, self.thickness);
        self.volume = t.shape.volume(self.size, self.thickness);
        // A closed shell's modes as its wall is thick; a hollow ball's go from those, thin, to a
        // solid ball's, filled in, as its pitch does.
        let solid = if t.shape == Shape::Ball { fill * fill } else { 1.0 };
        let thin = if t.shape == Shape::Ball { fill } else { self.thickness / (self.size / 2.0).max(1e-9) };
        let v = props.poisson;
        for m in 0..MOST_MODES {
            let shell = crate::shape::sphere_mode(m + 2, thin, v) / crate::shape::sphere_mode(2, thin, v);
            self.ratios[m] = match t.shape {
                Shape::Ball => shell + (shaped.ratio(m) - shell) * solid,
                Shape::Shell => shell,
                _ => shaped.ratio(m),
            };
        }
    }

    /// For a ball, how far its modes push back on what meets it: not at all solid, its squash
    /// Hertz's law's already, and as a shell's as its wall thins.
    /// A tube's, by the share of its blows its solid end takes.
    pub(super) fn hollow(&self) -> f64 {
        if self.form == Shape::Tube {
            return 1.0 - f64::from(self.template.end).clamp(0.0, 0.9);
        }
        if self.form != Shape::Ball {
            return 1.0;
        }
        1.0 - (self.thickness / (self.size / 2.0).max(1e-9)).clamp(0.0, 1.0)
    }

    /// A surface rung as `tuning` says: its lowest mode at A 440 or its own plate's, moved by
    /// the pitch; its decay; and its level.
    pub(super) fn tuned_as(&mut self, tuning: Tuning) {
        let own = if tuning.tuned { 440.0 } else { Shape::Plate.lowest(self.size, self.thickness, &self.material) };
        self.lowest = own * crate::pitch::exp2(tuning.pitch / 12.0);
        self.template.decay = tuning.decay;
        self.template.level = tuning.level;
        self.still = false;
    }

    /// The mass a blow on it meets: its own, or none to be moved for what does not move.
    pub(super) fn inertia(&self) -> f64 {
        match (self.kind, self.held) {
            (Kind::Free, Held::Toward(_) | Held::Pressing | Held::Easing(_)) => self.mass + self.hand,
            (Kind::Free, _) => self.mass,
            _ => f64::INFINITY,
        }
    }

    /// Where it reaches furthest toward the unit `direction`, from its centre of mass: a
    /// sphere's or a box's surface straight along it; a bowl's dome, or where its mouth faces
    /// that way, the nearest point of its rim. The rim's centre is half its radius ahead of
    /// the centre of mass, along its axis.
    pub(super) fn arm(&self, direction: [f64; 3]) -> [f64; 3] {
        if self.form != Shape::Bowl {
            return scale(direction, self.reach(direction));
        }
        let (rim, a) = self.rim();
        let along = dot(direction, self.axis);
        if along <= 0.0 {
            return add(rim, scale(direction, a));
        }
        let across = sub(direction, scale(self.axis, along));
        let out = length(across);
        // Nearly level, a rim meets along much of its length, and where it meets is nearer its
        // middle: there the push turns it the less, so a bowl landing flat lands flat.
        let lever = (out / LEVEL_RIM).min(1.0);
        let lever = lever * lever * (3.0 - 2.0 * lever);
        let way = unit(across, perpendicular(self.axis));
        add(add(rim, scale(way, a * lever)), scale(direction, a * out * (1.0 - lever)))
    }

    /// The pressure at a metre of the air in a bowl this sample: a Helmholtz resonator, its neck
    /// the slit between its rim and what its mouth faces, the slit's area 2 pi a times its mean
    /// width, no more than the mouth's, and its length the rim's thickness and both ends'
    /// corrections, 1.7 times the radius of a hole as large:
    ///     w = c sqrt(A / (V L)),  V = 2/3 pi a^3, twice that for two bowls mouth to mouth
    ///     1 / Q = 1 / (2 pi sqrt(V (L / A)^3)) + 2 delta / gap,  delta = sqrt(2 nu / w)
    /// what it gives out through its mouth and what rubs in the slit's boundary layers. As the
    /// slit closes it sounds lower and dies sooner, and sealed it is dead (Rory: a bowl spinning
    /// down upside down sounds lower as it settles). It is driven by the air the bowl sweeps out
    /// coming down, pi a^2 times the gap's closing, and gives out as a monopole by the flow's
    /// change, rho / (4 pi) times it: a mouth slapped down on a floor whumps and rings, a coconut's
    /// clop.
    pub(super) fn cavity_sound(&mut self, dt: f64) -> f64 {
        let a = (self.size / 2.0).max(1e-3);
        let gap = if self.cavity.gap.is_finite() { self.cavity.gap.clamp(0.0, a) } else { a };
        // The gap as the air follows it, through two one-poles at GAP_HEARD: the rims' places
        // tremble at their contact's kilohertz, which their modes and knock give out already,
        // and heard by the air's squeezing, its second change, each tremble was a click, as
        // shells a few millimetres thick (Rory).
        let pole = (-std::f64::consts::TAU * GAP_HEARD * dt).exp();
        if !self.cavity.begun {
            self.cavity.smooth = [gap; 2];
        }
        self.cavity.smooth[0] = gap + pole * (self.cavity.smooth[0] - gap);
        self.cavity.smooth[1] = self.cavity.smooth[0] + pole * (self.cavity.smooth[1] - self.cavity.smooth[0]);
        let gap = self.cavity.smooth[1];
        let volume = 2.0 / 3.0 * std::f64::consts::PI * a * a * a * (1.0 + self.cavity.joined.clamp(0.0, 1.0));
        let mouth = std::f64::consts::PI * a * a;
        // The air leaks out through the slit and through the rim's roughness both: pressed shut,
        // a rough rim still lets it out, so it closes, and its air sounds no lower than so open.
        let leak = gap + self.template.rim_gap;
        let opening = (2.0 * std::f64::consts::PI * a * leak.max(1e-6)).min(mouth);
        let neck = self.thickness + 1.7 * (opening / std::f64::consts::PI).sqrt();
        let w = (343.0 * (opening / (volume * neck)).sqrt()).min(0.5 / dt);
        let radiating = 1.0 / (std::f64::consts::TAU * (volume * (neck / opening).powi(3)).sqrt());
        let layer = (2.0 * AIR_VISCOSITY / w.max(1.0)).sqrt();
        let damp = w * (radiating + 2.0 * layer / leak.max(1e-7));
        let swept = -mouth * gap;
        if !self.cavity.begun {
            self.cavity = Cavity {
                out: swept,
                flow: 0.0,
                begun: true,
                squeezed: 0.0,
                squeezing: 0.0,
                starting: 2,
                ..self.cavity
            };
        }
        let was = self.cavity.flow;
        // Damped as it is worked, so that a slit closing to nothing slows the flow to a crawl and
        // never stops it within a sample.
        let flow = (was + w * w * (swept - self.cavity.out) * dt) / (1.0 + damp * dt);
        let flow = if flow.is_finite() { flow.clamp(-10.0, 10.0) } else { 0.0 };
        self.cavity.flow = flow;
        self.cavity.out += flow * dt;
        // What is squeezed in pushes back: the air's pressure over the mouth, rho c^2 times the
        // share of its volume pressed in, pushes the bowl off what its mouth faces, an air cushion
        // that a bowl slapped down mouth first lands on, as the air hisses out under its rim.
        if self.kind == Kind::Free && !self.asleep && gap < a {
            let pressed = AIR_DENSITY * 343.0 * 343.0 * (swept - self.cavity.out) / volume;
            // On all that moves with it, a striker's hand too.
            let push = pressed * mouth * dt / self.inertia().max(1e-9);
            if push.is_finite() {
                self.speed = sub(self.speed, scale(self.axis, push.clamp(-10.0, 10.0)));
            }
        }
        // What the air outside hears is the air within squeezed or stretched: the bowl's coming
        // down sweeps air out at its rim as the flow out through the slit takes it in, the two
        // all but one where it is slow, so that halves drawn apart are near silent, a whoosh,
        // and only what the slit cannot keep up with, ringing, is heard. Heard by the flow alone,
        // a coconut's halves pulled apart knocked louder than they met (Rory).
        let squeezed = swept - self.cavity.out;
        let rate = (squeezed - self.cavity.squeezed) / dt;
        let pressure = AIR_DENSITY / (4.0 * std::f64::consts::PI) * (rate - self.cavity.squeezing) / dt;
        self.cavity.squeezed = squeezed;
        self.cavity.squeezing = rate;
        let _ = was;
        // Beginning, its first two samples find how fast it is squeezed, which a bowl struck
        // already moving is, and give nothing: taken for still, the first gave 61 Pa.
        if self.cavity.starting > 0 {
            self.cavity.starting -= 1;
            return 0.0;
        }
        pressure * f64::from(self.template.level * self.loud)
    }

    /// What a twist, in newton metre seconds, does to its turning: divided by its moment of
    /// inertia, which for a bowl is 5/12 m a^2 about a diameter through its centre of mass and
    /// 2/3 m a^2 about its axis.
    pub(super) fn turned_by(&self, twist: [f64; 3]) -> [f64; 3] {
        let across = self.turn_inertia.max(1e-12);
        if self.form != Shape::Bowl {
            return scale(twist, 1.0 / across);
        }
        let along = across * BOWL_AXIAL;
        let on_axis = dot(twist, self.axis);
        add(scale(twist, 1.0 / across), scale(self.axis, on_axis * (1.0 / along - 1.0 / across)))
    }

    /// Its angular momentum, its turning times its moment of inertia about each way.
    pub(super) fn momentum(&self) -> [f64; 3] {
        let across = self.turn_inertia;
        if self.form != Shape::Bowl {
            return scale(self.turning, across);
        }
        let on_axis = dot(self.turning, self.axis);
        add(scale(self.turning, across), scale(self.axis, on_axis * across * (BOWL_AXIAL - 1.0)))
    }

    /// A bowl's rim's centre from its centre of mass, and its radius.
    pub(super) fn rim(&self) -> ([f64; 3], f64) {
        let a = self.size / 2.0;
        (scale(self.axis, a / 2.0), a)
    }

    /// How far it reaches toward the unit `direction`: for a bowl its rim's or dome's furthest,
    /// for anything else the sphere it collides as.
    pub(super) fn extent(&self, direction: [f64; 3]) -> f64 {
        if self.form == Shape::Bowl { dot(self.arm(direction), direction) } else { self.radius }
    }

    /// The radius of its surface where it reaches toward `direction`, for Hertz's law: a bowl's
    /// rim is as sharp as it is thick, its dome as round as itself.
    pub(super) fn curve(&self, direction: [f64; 3]) -> f64 {
        if self.form != Shape::Bowl {
            return self.radius;
        }
        if dot(direction, self.axis) > 0.0 { self.thickness.max(1e-4) } else { self.size / 2.0 }
    }

    /// How much a bowl's modes are rung where it is met toward `direction`: a shell's mode of
    /// n waves round the rim goes as sin(theta)^n from the dome's pole, so a bowl set down on its
    /// bottom hardly rings and one met on its rim rings fully.
    pub(super) fn rung_toward(&self, direction: [f64; 3], m: usize) -> f32 {
        if self.form != Shape::Bowl {
            return 1.0;
        }
        let (rim, _) = self.rim();
        let out = unit(sub(self.arm(direction), rim), direction);
        let pole = (-dot(out, self.axis)).clamp(0.0, 1.0);
        let sine = (1.0 - pole * pole).sqrt();
        sine.powi(m as i32 + 2) as f32
    }

    /// How far it reaches from its centre toward `direction`: a sphere's radius, or a box's.
    pub(super) fn reach(&self, direction: [f64; 3]) -> f64 {
        if self.form == Shape::Bowl {
            return self.extent(direction);
        }
        match self.half {
            Some(half) => {
                // Out along the direction to the box's surface.
                let mut t = f64::INFINITY;
                for axis in 0..3 {
                    if direction[axis].abs() > 1e-9 {
                        t = t.min(half[axis] / direction[axis].abs());
                    }
                }
                if t.is_finite() { t } else { half[2] }
            }
            None => self.radius,
        }
    }

    pub(super) fn mode_hertz(&self, m: usize) -> f64 {
        f64::from(self.w[m.min(MOST_MODES - 1)]) / std::f64::consts::TAU
    }

    /// What its surface has moved, where the contact's shapes are `phi`. A solid ball's modes are
    /// rung and heard, but do not push back: its squash is Hertz's law's already.
    pub(super) fn surface_moved(&self, phi: &[f32; MOST_MODES]) -> f64 {
        let hollow = self.hollow();
        if hollow <= 0.0 {
            return 0.0;
        }
        let mut sum = 0.0f32;
        for m in 0..self.ringing {
            sum += phi[m] * self.re[m];
        }
        f64::from(sum) * hollow
    }

    /// An impulse of `impulse` newton seconds, given out where the modes move `phi`.
    pub(super) fn struck_by(&mut self, phi: &[f32; MOST_MODES], impulse: f32) {
        self.still = false;
        for m in 0..self.ringing {
            self.im[m] += phi[m] * impulse * self.push[m];
        }
    }

    /// Struck by what a blow of `impulse` lasting `tau` seconds holds beyond one lasting
    /// `softened`, all at once: each mode by the difference of a half sine's spectrum at its
    /// frequency, 1 / sqrt(1 + (w tau / pi)^4), between the two. Where nothing else rings it,
    /// `softened` is [`UNRUNG`], a blow so long it holds nothing: given as 0, a blow of no
    /// length, which holds all, it took the whole away, and grains and a hand's knocks rang
    /// nothing.
    pub(super) fn struck_by_blow(&mut self, phi: &[f32; MOST_MODES], impulse: f32, tau: f64, softened: f64) {
        if impulse == 0.0 || !impulse.is_finite() {
            return;
        }
        let held = |w: f64, tau: f64| 1.0 / (1.0 + (w * tau / std::f64::consts::PI).powi(4)).sqrt();
        self.still = false;
        for m in 0..self.ringing {
            let w = f64::from(self.w[m]);
            let more = (held(w, tau) - held(w, softened)).max(0.0);
            self.im[m] += phi[m] * impulse * self.push[m] * more as f32;
        }
    }

    /// One sample's push of its drive: a hardening spring where it is struck,
    ///     x = sum over modes of phi_k q_k,  u = (x / reach)^2
    ///     F = -push * (x / reach) * u / (1 + u / most)
    /// given back to every mode by its phi_k, as a contact's push is. The cube mixes the modes,
    /// sums and differences of all they hold, so a hard blow fills in upward and rounds toward a
    /// square, as a thin shell's stretching does (brassiness), and it fades with the movement.
    /// It is a spring, giving back what it takes.
    pub(super) fn driven(&mut self, dt: f64) {
        if self.drive_push <= 0.0 || self.still {
            return;
        }
        let mut x = 0.0f64;
        for m in 0..self.modes {
            x += f64::from(self.struck_shape[m] * self.re[m]);
        }
        let reaches = x * self.drive_over;
        let u = reaches * reaches;
        let force = -self.drive_push * reaches * u / (1.0 + u / self.drive_most);
        if force.is_finite() && force != 0.0 {
            // A mode holds -q' / w as its imaginary part, so an impulse given it is pushed toward
            // -q: the spring's restoring force is given as its opposite.
            let shape = self.struck_shape;
            self.struck_by(&shape, (-force * dt) as f32);
        }
    }

    /// One sample's turn of every mode.
    pub(super) fn turn(&mut self) {
        for m in 0..self.ringing {
            let (re, im) = (self.re[m], self.im[m]);
            self.re[m] = self.c[m] * re - self.s[m] * im;
            self.im[m] = self.s[m] * re + self.c[m] * im;
        }
    }

    /// A [`SUBSTEPS`]th of one.
    pub(super) fn turn_sub(&mut self) {
        for m in 0..self.ringing {
            let (re, im) = (self.re[m], self.im[m]);
            self.re[m] = self.sub_c[m] * re - self.sub_s[m] * im;
            self.im[m] = self.sub_s[m] * re + self.sub_c[m] * im;
        }
    }

    /// Catches the modes whose time has come.
    pub(super) fn catch_due(&mut self, now: u64) {
        for m in 0..self.modes {
            if self.caught_at[m] <= now {
                self.caught_at[m] = u64::MAX;
                self.caught |= 1 << m;
            }
        }
    }

    /// The pressure it gives out this sample, at a metre.
    pub(super) fn pressure(&mut self, rate: f64, input: f32) -> f64 {
        if self.template.sound == Sound::FromWhere {
            return f64::from(input * IN_PASCALS * self.template.level);
        }
        let own = self.own_pressure(rate);
        if self.template.sound != Sound::ByHits {
            return own;
        }
        // As loud as its modes ring, opening in a millisecond and closing in fifty.
        let size = own.abs() as f32;
        let speed =
            if size > self.envelope { 1.0 - (-1.0 / (0.001 * rate)).exp() } else { 1.0 - (-1.0 / (0.05 * rate)).exp() };
        self.envelope += (size - self.envelope) * speed as f32;
        f64::from(input * self.envelope)
    }

    /// The pressure its modes and its knock give out this sample, at a metre.
    pub(super) fn own_pressure(&mut self, rate: f64) -> f64 {
        let mut speed = 0.0f32;
        for m in 0..self.modes {
            speed -= self.radiate[m] * self.w[m] * self.im[m];
        }
        // Small beside its wavelength, a body is heard by its acceleration; large, by its speed,
        // as a piston is: the speed through a one-pole at the frequency where ka = 1, and then
        // its change, which is the one and then the other.
        let compact = self.compact as f32;
        let held = self.heard_speed + compact * (speed - self.heard_speed);
        let sum = (held - self.heard_speed) * rate as f32;
        self.heard_speed = held;
        let knock = self.heard_knock + self.compact * (self.knock - self.heard_knock);
        let jerk = (knock - self.heard_knock) * rate;
        self.heard_knock = knock;
        self.knocked = self.knock;
        let knock = AIR_DENSITY * 3.0 * self.volume / (8.0 * std::f64::consts::PI * 343.0) * jerk;
        let knock = if knock.is_finite() { knock.clamp(-1e5, 1e5) } else { 0.0 };
        (f64::from(sum) + knock * f64::from(self.template.level * self.template.knock)) * f64::from(self.loud)
    }

    /// The square of what it gives out, roughly, from its modes' sizes.
    pub(super) fn measure(&self) -> f32 {
        let mut sum = 0.0f32;
        for m in 0..self.modes {
            let size = self.re[m] * self.re[m] + self.im[m] * self.im[m];
            let loud = self.radiate[m] * self.w[m] * self.w[m];
            sum += loud * loud * size;
        }
        let sum = sum * self.loud * self.loud;
        if sum.is_finite() { sum } else { 0.0 }
    }

    /// Where the next contact with it strikes it, for a launcher's target.
    pub(super) fn strike_point_set(&mut self, point: f32) {
        self.strike_at = if point.is_finite() { point.clamp(0.0, 1.0) } else { 0.5 };
        self.strike_fresh = true;
    }

    pub(super) fn strike_fresh_take(&mut self) -> Option<f32> {
        let fresh = std::mem::take(&mut self.strike_fresh);
        fresh.then_some(self.strike_at)
    }

    /// Where it is struck when it strikes: a striker by its own point, anything else anywhere.
    pub(super) fn strike_point(&self) -> f32 {
        self.strike_at
    }
}
