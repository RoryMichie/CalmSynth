//! Retuning: every body's modes and the air's paths found again every [`RETUNED_EVERY`] samples.

use super::*;

impl World {
    /// Retunes every body's modes and finds the air's paths again.
    pub(super) fn retune(&mut self) {
        let listener = self.air.listener_place();
        let largest = self.largest();
        let heaviest = self.heaviest;
        for k in 0..self.bodies.len() {
            if !self.bodies[k].live {
                continue;
            }
            // A placed or keyed body is as its object is now; one free, as it was made.
            if matches!(self.bodies[k].kind, Kind::Placed | Kind::Key) {
                let template = self.templates[self.bodies[k].object];
                let body = &mut self.bodies[k];
                // Changed, it is tuned again before it is struck: what a blow puts into each
                // mode is found at the retuning.
                if body.template != template {
                    body.still = false;
                }
                body.template = template;
                let mut place = template.place;
                if body.kind == Kind::Key {
                    place[0] += (f64::from(body.key) - 60.0) * template.spacing;
                }
                // Moved by its inputs, it goes there over the next retuning at the speed that takes,
                // so that what it meets feels it move, as an egg shaker's beads feel its shell;
                // made, or moved half a metre at once, it is put there.
                let way = sub(place, body.place);
                // Within a micrometre it is there: stepped toward by what rounding leaves, it never
                // stopped, and woke what was inside it every retuning. Held by a hand, it is
                // where the hand has it (grip.rs).
                if !body.gripped {
                    if body.made == self.now
                        || length(way) > 0.5
                        || length(way) < 1e-6
                        || !way.iter().all(|x| x.is_finite())
                    {
                        body.place = place;
                        body.stepping = [0.0; 3];
                        body.speed = [0.0; 3];
                    } else {
                        // No faster than a hand moves it: a modulation that steps, as a new note's
                        // envelope begins again from nothing, threw an egg shaker 3 cm in a third of a
                        // millisecond and its beads at each other at 8 m/s.
                        let most = HAND_FASTEST / self.rate * f64::from(RETUNED_EVERY);
                        let way = if length(way) > most { scale(way, most / length(way)) } else { way };
                        body.stepping = scale(way, 1.0 / f64::from(RETUNED_EVERY));
                        body.speed = scale(body.stepping, self.rate);
                    }
                }
                body.shape_up(pick(&self.shapes, body.shape), largest, heaviest);
            }
            // A loose body is as its object is now, as a placed one is; where it is is its own, but
            // asleep at home it follows its object's place, its beads with it.
            if self.bodies[k].loose {
                let template = self.templates[self.bodies[k].object];
                let was = self.bodies[k].template.place;
                let home = !self.bodies[k].gripped && length(sub(self.bodies[k].place, was)) < 1e-6;
                let body = &mut self.bodies[k];
                if body.template != template {
                    body.still = false;
                    body.template = template;
                    body.shape_up(pick(&self.shapes, body.shape), largest, heaviest);
                }
                if home && body.asleep && length(sub(template.place, was)) > 1e-9 {
                    self.send_home(k);
                }
            }
            // What is inside something is as its object is now too, where it is and as it moves:
            // made once and kept, its size and material and all did not follow (Rory). But what
            // changes its size, or the room within what it is in, makes them all anew, scattered
            // and at rest: grown where they lay they would lie in one another and in the wall,
            // and be thrown apart at once (Rory). Their modes' pitches move them without.
            if let Some(c) = self.bodies[k].within
                && self.bodies[k].kind == Kind::Free
                && self.bodies[k].live
            {
                let object = self.bodies[k].object;
                let template = self.templates[object];
                let was = self.bodies[k].template;
                let inner = self.bodies[c].radius - self.bodies[c].thickness;
                let shaped = |t: &Template| {
                    (t.shape, t.size, t.thickness, t.tuned, if t.tuned { t.pitch } else { 0.0 }, t.modes)
                };
                if shaped(&was) != shaped(&template) || (inner - self.bodies[k].made_in).abs() > 1e-6 {
                    self.remake_inside(object, c);
                } else if was != template {
                    let body = &mut self.bodies[k];
                    body.template = template;
                    body.still = false;
                    body.shape_up(pick(&self.shapes, body.shape), largest, heaviest);
                }
            }
            // Its grains as their object now is, though it is still: found only for what moves, an
            // egg at rest before its grains were set never had them.
            if k >= SURFACES {
                self.find_grains(k, self.rate);
            }
            if self.bodies[k].still {
                let body = &self.bodies[k];
                self.air.place(k, body.place, body.live, &self.room);
                continue;
            }
            let level_table = self.levels.get(self.bodies[k].shape).and_then(|t| t.clone());
            let shaped = pick(&self.shapes, self.bodies[k].shape);
            let body = &mut self.bodies[k];
            for m in 0..MOST_MODES {
                body.struck_shape[m] = if m < body.modes { shaped.at(m, body.strike_at) } else { 0.0 };
            }
            body.toward = unit(sub(listener, body.place), [0.0, 1.0, 0.0]);
            body.tune(self.rate, level_table.as_deref());
            body.loudness = body.measure();
            if body.loudness < SILENT * 1e-3 && !body.touching && body.spin_left <= 0.0 {
                body.re = [0.0; MOST_MODES];
                body.im = [0.0; MOST_MODES];
                // Still from here, where nothing moves it or is put into it: its last tuning is
                // kept for when it is struck, and what it gave out has died away.
                let resting = body.kind != Kind::Free || body.asleep || body.held == Held::Away;
                let fed = matches!(body.template.sound, Sound::FromWhere | Sound::Through);
                if resting
                    && !fed
                    && body.grains.quiet()
                    && body.knock == 0.0
                    && body.heard_speed.abs() < 1e-12
                    && body.heard_knock.abs() < 1e-12
                {
                    body.still = true;
                    body.heard_speed = 0.0;
                    body.heard_knock = 0.0;
                    body.envelope = 0.0;
                }
            }
            self.air.place(k, body.place, body.live, &self.room);
        }
        for k in 0..self.bodies.len() {
            if !self.bodies[k].live {
                self.air.place(k, [0.0; 3], false, &self.room);
            }
        }
        self.air.retune();
    }
}

impl Body {
    /// Its modes tuned as it stands: frequencies, decays, pushes, and what each gives out.
    pub(super) fn tune(&mut self, rate: f64, levels: Option<&[f32]>) {
        let t = self.template;
        let props = self.material;
        // How far it moves, by its energy: what a mode holds glided is as far as it would move
        // at its own pitch, so that gliding it never feeds its glide.
        let mut size = 0.0f32;
        for m in 0..self.modes {
            let own = crate::pitch::exp2(f64::from(self.glided[m]) / 12.0) as f32;
            size += (self.re[m] * self.re[m] + self.im[m] * self.im[m]) * own * own;
        }
        // How far it moves beside how far its shape must move to stiffen: a plate or a shell
        // stretches as it bends, beside its thickness, and a bar or a tine bends, beside its length.
        let reach = self.form.glide_reach(self.size, self.thickness).max(1e-5) as f32;
        // The glide follows the swing's envelope, not where it is in a cycle: rising at once and
        // falling over four of its lowest periods. Within a cycle a drive's spring holds some of
        // what the modes hold, twice a period, and a glide following that would stiffen the body
        // at twice its pitch, which pumps a swing as a child on one does: a drive and a glide
        // together grew a plucked tine 23 dB in half a second.
        // And it is found by all it holds, its drive's spring too, so that it does not ripple
        // as the spring takes and gives within a cycle: the spring's energy as so much more swing
        // of the lowest mode, 2 V / (modal mass w0^2).
        if self.drive_push > 0.0 {
            let mut x = 0.0f64;
            for m in 0..self.modes {
                x += f64::from(self.struck_shape[m] * self.re[m]);
            }
            let u = (x * self.drive_over).powi(2);
            let most = self.drive_most;
            let held = self.drive_push / self.drive_over * most / 2.0 * (u - most * (1.0 + u / most).ln());
            let w0 = std::f64::consts::TAU * self.lowest * self.follow;
            let modal_mass = (self.mass / 4.0).max(1e-9);
            let more = 2.0 * held / (modal_mass * w0 * w0);
            if more.is_finite() && more > 0.0 {
                size += more as f32;
            }
        }
        let falls = (4.0 / (self.lowest * self.follow).max(1.0)).max(0.005);
        let held = (-f64::from(RETUNED_EVERY) / (rate * falls)).exp() as f32;
        self.swing = if size >= self.swing { size } else { size + held * (self.swing - size) };
        let over = self.swing / (reach * reach);
        let bend = t.bend;
        let trap = (bend.abs() / 24.0).min(0.9);
        // The wobble: it settles as the body's lowest mode does, and spins up as it spins down.
        let lowest_decay = props.decay_at(self.lowest * self.follow).max(0.05);
        let settle = (-6.91 * f64::from(RETUNED_EVERY) / (rate * (0.5 * lowest_decay).max(0.2))).exp() as f32;
        self.wobble *= settle;
        // A wobble quickening is a softening spring: slower the further it swings, it speeds up to
        // its rate as it settles.
        let wobble_rate = if self.spin_left > 0.0 {
            spin_rate(self.spin_total, self.spin_left) as f32
        } else if t.wobble_quickening > 0.0 {
            t.wobble_rate / (1.0 + self.wobble.abs() / t.wobble_quickening)
        } else {
            t.wobble_rate
        };
        self.wobble_phase = (self.wobble_phase + wobble_rate * RETUNED_EVERY as f32 / rate as f32).fract();
        let wobbling = self.wobble * libm::sinf(std::f32::consts::TAU * self.wobble_phase);
        let decay_at = |hertz: f64, deadness: f32| -> f64 {
            let own = props.decay_at(hertz);
            let decay = match (t.decay > 0.0, t.top_decay > 0.0) {
                (false, false) => own,
                (true, false) => {
                    // The lowest mode's decay set, the rest falling as the material's do.
                    own * t.decay / props.decay_at(self.lowest * self.follow)
                }
                _ => {
                    let lowest = self.lowest * self.follow;
                    let low = if t.decay > 0.0 { t.decay } else { props.decay_at(lowest) };
                    let top = if t.top_decay > 0.0 { t.top_decay } else { props.decay_at(4000.0) };
                    1.0 / crate::modal::Loss::new(low, top, lowest, 4000.0_f64.max(2.0 * lowest)).at(hertz)
                }
            };
            // What lies at rest on something is damped by what it lies on, and a surface of the
            // room by the building that holds it, or a wall would boom for seconds.
            let resting = if self.kind == Kind::Surface && t.decay <= 0.0 {
                10.0
            } else if self.asleep && self.spin_left <= 0.0 {
                8.0
            } else {
                1.0
            };
            let hushed = if self.hushed { 20.0 } else { 1.0 };
            decay / f64::from(deadness.max(1.0)) / resting / self.grains.damping(self.mass) / hushed
        };
        let modal_mass = (self.mass / 4.0).max(1e-9);
        // ka = 1 where the wavelength is 2 pi times the size it gives out across.
        let half = self.form.compact(self.size, self.thickness).max(1e-3);
        self.compact = 1.0 - (-343.0 / half / rate).exp();
        let area = (self.area / 4.0) as f32;
        let level = t.level;
        // An even object's reference blow, worked out as it would sound: an impulse J where it is
        // struck starts each mode at phi * J * push, and each is heard at first by its speed's
        // change through the one-pole of ka = 1, w / sqrt(1 + (w / corner)^2) of it; the modes
        // start together, so they peak as their sum. A free body's blow lasts Hertz's time,
        //     tau = 2.87 (mu^2 / (R E*^2 v))^(1/5),
        // against its own material by its own mass, and a mode at w is pushed by
        // 1 / sqrt(1 + (w tau / pi)^4) of it, as a half sine's spectrum falls: tuned, its blow is
        // as much longer as its periods are, so that this is alike at every key and sets only how
        // loud, a soft ball's long blow ringing it far less. Anything else is struck by the
        // kit's own striker, a 3 cm rubber ball of EVEN_STRIKER, whose blow is as long at every
        // key, and so rings a high key's modes less.
        let corner = 343.0 / half;
        let free = self.kind == Kind::Free;
        let striker = if free { props } else { Material::Rubber.properties() };
        let (mu, curve, met) = if free {
            (self.mass, self.radius.max(1e-4), props.against(&props))
        } else {
            (EVEN_STRIKER, 0.015, props.against(&striker))
        };
        let tau = 2.87 * (mu * mu / (curve * met * met * EVEN_SPEED)).powf(0.2);
        // Shorter where the softer hardens (Properties::hardening): pressed to its depth, it is
        // stiffer by (depth / its own)^h, and Hertz's time goes as the stiffness^(-2/5).
        let (hardening, own) =
            if props.hardening.0 >= striker.hardening.0 { props.hardening } else { striker.hardening };
        let tau = if hardening > 0.0 {
            let k = 4.0 / 3.0 * met * curve.sqrt();
            let depth = (5.0 * mu * EVEN_SPEED * EVEN_SPEED / (4.0 * k)).powf(0.4);
            tau * (depth / own).powf(-0.4 * hardening).clamp(0.1, 10.0)
        } else {
            tau
        };
        let mut peak = 0.0f64;
        for m in 0..MOST_MODES {
            if m >= self.modes {
                self.c[m] = 0.0;
                self.s[m] = 0.0;
                self.sub_c[m] = 0.0;
                self.sub_s[m] = 0.0;
                self.push[m] = 0.0;
                self.radiate[m] = 0.0;
                self.re[m] = 0.0;
                self.im[m] = 0.0;
                continue;
            }
            let own = if m < OWN_MODES { (t.mode_pitches[m], t.mode_levels[m]) } else { (0.0, 1.0) };
            // Every mode goes the same way, each a little apart, and no further than an octave,
            // reached smoothly: a body bent so far breaks before it rises further.
            let glide = t.glide * over * (1.0 + 0.2 * self.spread[m]);
            let glide = GLIDE_MOST * (glide / GLIDE_MOST).tanh();
            // A mode glided keeps what it holds, its movement smaller as its pitch is higher, as
            // a stiffening spring's does: so a glide gives nothing, nor a drive's trading feed it.
            if glide != self.glided[m] {
                let kept = crate::pitch::exp2(f64::from(self.glided[m] - glide) / 12.0) as f32;
                self.re[m] *= kept;
                self.im[m] *= kept;
                self.glided[m] = glide;
            }
            let semitones = own.0 + self.damage.detune[m] + glide + wobbling + bend;
            let ratio = self.ratio_of(m);
            let hertz = self.lowest * self.follow * ratio * crate::pitch::exp2(f64::from(semitones) / 12.0);
            let cycles = hertz / rate;
            let broken = self.damage.broken & (1 << m) != 0;
            if !(cycles.is_finite() && cycles > 0.0 && cycles < crate::modal::MOST_CYCLES) || broken {
                self.c[m] = 0.0;
                self.s[m] = 0.0;
                self.sub_c[m] = 0.0;
                self.sub_s[m] = 0.0;
                self.push[m] = 0.0;
                self.radiate[m] = 0.0;
                self.w[m] = (std::f64::consts::TAU * hertz.min(rate)) as f32;
                self.re[m] = 0.0;
                self.im[m] = 0.0;
                continue;
            }
            let decay = if self.caught & (1 << m) != 0 { 0.03 } else { decay_at(hertz, self.damage.deadness) };
            let decay = decay.clamp(0.002, 1000.0);
            let kept = (-6.907_755_278_982_137 / (decay * rate)).exp();
            let turn = std::f64::consts::TAU * cycles;
            self.c[m] = (kept * turn.cos()) as f32;
            self.s[m] = (kept * turn.sin()) as f32;
            let sub_kept = kept.powf(1.0 / SUBSTEPS as f64);
            let sub_turn = turn / SUBSTEPS as f64;
            self.sub_c[m] = (sub_kept * sub_turn.cos()) as f32;
            self.sub_s[m] = (sub_kept * sub_turn.sin()) as f32;
            let w = std::f64::consts::TAU * hertz;
            self.w[m] = w as f32;
            self.push[m] = (1.0 / (modal_mass * w)) as f32;
            let formula = levels.and_then(|table| table.get(m)).copied().unwrap_or(1.0);
            let formula = if formula.is_finite() { formula } else { 0.0 };
            let trapped = if m > 0 { (1.0 - trap).powi(m as i32) } else { 1.0 };
            let heard = crate::modal::below_half_the_rate(cycles);
            let shaped = (AIR_DENSITY / (4.0 * std::f64::consts::PI)) as f32 * area * formula * own.1 * trapped * heard;
            self.radiate[m] = shaped * level;
            let heard_by = w / (1.0 + (w / corner).powi(2)).sqrt();
            let blown = 1.0 / (1.0 + (w * tau / std::f64::consts::PI).powi(4)).sqrt();
            peak += f64::from(shaped * self.struck_shape[m].abs()) * w * f64::from(self.push[m]) * heard_by * blown;
        }
        self.ringing =
            (0..self.modes.min(MOST_MODES)).rposition(|m| self.c[m] != 0.0 || self.s[m] != 0.0).map_or(0, |m| m + 1);
        // The drive's spring: so many times the lowest mode's own at a movement of its reach,
        // stiffening no further than DRIVE_MOST reaches squared, nor past where a sample could
        // follow it, (most / reach) * push * sum of phi^2 / modal mass < 0.2 / dt^2.
        if t.drive > 0.0 {
            let w0 = std::f64::consts::TAU * self.lowest * self.follow;
            let push = f64::from(t.drive) * modal_mass * w0 * w0 * f64::from(reach);
            let shaped: f64 = (0..self.modes).map(|m| f64::from(self.struck_shape[m]).powi(2)).sum();
            let dt = 1.0 / rate;
            self.drive_push = if push.is_finite() { push } else { 0.0 };
            self.drive_over = 1.0 / f64::from(reach);
            let steady = 0.2 * modal_mass * f64::from(reach) / (shaped.max(1e-6) * dt * dt * push.max(1e-30));
            self.drive_most = steady.min(DRIVE_MOST).max(1e-6);
        } else {
            self.drive_push = 0.0;
        }
        self.loud = if t.even {
            let bounce = 1.0 + (props.restitution * t.bounce).clamp(0.0, 1.0);
            let impulse = bounce * if free { self.mass } else { EVEN_STRIKER } * EVEN_SPEED;
            // A free body stopping as a whole knocks too: its speed's step through the one-pole.
            let knock = if free {
                AIR_DENSITY * 3.0 * self.volume / (8.0 * std::f64::consts::PI * 343.0)
                    * bounce
                    * EVEN_SPEED
                    * self.compact
                    * rate
                    * f64::from(t.knock)
            } else {
                0.0
            };
            let peak = peak * impulse + knock;
            if peak > 0.0 && peak.is_finite() { (EVEN_PEAK / peak).clamp(1e-4, 1e4) as f32 } else { 1.0 }
        } else {
            1.0
        };
        // Modes coupled in pairs trade what they hold, a little each retuning: the pair's
        // energy, its amplitudes w |z| as E cos theta and E sin theta, each mode keeping its own
        // phase, theta going at the coupling's rate from one end, 0 or a quarter turn, to the
        // other and back, so that one fades as the other swells. Turned as complex states, each
        // turning at its own frequency, each retuning's trade met the other at a phase spun on
        // by their difference, hundreds of hertz, and the trades all but cancelled: a plate
        // coupled at 10 Hz rang as one at none (Andrew Gillespie).
        if t.coupling > 0.0 {
            // A whole trade, there and back, at the coupling's rate: theta goes half a turn.
            let step = std::f32::consts::PI * t.coupling * RETUNED_EVERY as f32 / rate as f32;
            let quarter = std::f32::consts::FRAC_PI_2;
            let mut m = 0;
            while m + 1 < self.modes {
                let (a, b) = (m, m + 1);
                let size = |k: usize| libm::hypotf(self.re[k], self.im[k]);
                let (size_a, size_b) = (size(a), size(b));
                let (wa, wb) = (self.w[a].abs(), self.w[b].abs());
                if wa > 0.0 && wb > 0.0 && (size_a > 0.0 || size_b > 0.0) {
                    let (ea, eb) = (wa * size_a, wb * size_b);
                    let whole = libm::hypotf(ea, eb);
                    let mut theta = libm::atan2f(eb, ea) + if self.trading[a] { step } else { -step };
                    if theta > quarter {
                        theta = 2.0 * quarter - theta;
                        self.trading[a] = false;
                    } else if theta < 0.0 {
                        theta = -theta;
                        self.trading[a] = true;
                    }
                    // A mode silent till now takes its partner's phase.
                    let along = |k: usize, size: f32, other: usize, other_size: f32| {
                        if size > 0.0 {
                            (self.re[k] / size, self.im[k] / size)
                        } else {
                            (self.re[other] / other_size, self.im[other] / other_size)
                        }
                    };
                    let (ua, ub) = (along(a, size_a, b, size_b), along(b, size_b, a, size_a));
                    let (ra, rb) = (whole * libm::cosf(theta) / wa, whole * libm::sinf(theta) / wb);
                    (self.re[a], self.im[a]) = (ua.0 * ra, ua.1 * ra);
                    (self.re[b], self.im[b]) = (ub.0 * rb, ub.1 * rb);
                }
                m += 2;
            }
        }
        for m in 0..self.modes {
            if !(self.re[m].is_finite() && self.im[m].is_finite()) {
                self.re[m] = 0.0;
                self.im[m] = 0.0;
            }
        }
        if !self.wobble.is_finite() {
            self.wobble = 0.0;
        }
    }

    /// Mode `m`'s frequency over the lowest's, as the body's shape has it.
    pub(super) fn ratio_of(&self, m: usize) -> f64 {
        self.ratios[m.min(MOST_MODES - 1)]
    }
}
