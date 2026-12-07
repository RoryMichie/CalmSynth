//! An engine that burns: a car's, a motorcycle's, a lorry's, a mower's, an aeroplane's. What
//! is heard of one is mostly its exhaust (Farnell's Designing Sound, 2010, has the engine so,
//! and Baldan and others' Sound Design Toolkit likewise), and what the exhaust is, is simple.
//!
//! * **Each cylinder fires once in two turns,** a four-stroke's cycle, and as its exhaust
//!   valve opens the gas in it, still at several atmospheres, lets go into the pipe all at
//!   once: the blowdown. The flow is up in a fraction of a millisecond and falls away over a
//!   few, and what a flow gives the air is its rate of change, so each firing is a blast in
//!   small: up at once, down below nothing, and slowly back. So many cylinders at so many
//!   turns a second fire at
//!
//!   ```text
//!   f = cylinders * turns / 2
//!   ```
//!
//!   which is the engine's note: 30 Hz for a four at 900 turns a minute, 200 Hz at 6000.
//! * **No two cylinders are alike,** in how well they fill or how far their gas has to go, so
//!   the pattern of a whole cycle repeats, and under the note there is half the turns a second
//!   and its multiples: the lumpiness that tells an engine from a buzzer. Nor is one firing
//!   like the last, least of all at idle. And not every engine fires evenly round its cycle: a
//!   V-twin's two come close together and then wait, a cross-plane V8's banks are fed
//!   unevenly, and that is its burble.
//! * **The pipe rings.** It is closed at the valve and open at its end, so it rings at the odd
//!   quarter waves of its length in gas far hotter than air, sound going some 500 m/s in it,
//!
//!   ```text
//!   f = (2 m - 1) * 500 / (4 * length)
//!   ```
//!
//!   83 Hz and its odd multiples for a metre and a half. A silencer takes the top off and
//!   stops the ringing; a straight pipe leaves both.
//! * **The rest of it** is heard under that: the valve gear, the injectors, the intake, the
//!   fan, a clatter and a hiss that swell with each firing.
//!
//! It is in the air already and goes to no body, as a blast does. Its speed is the caller's to
//! move, and so is its throttle, which is how hard each firing is and how sharp.
//!
//! Each firing is a kick to two one-poles, the quick one the valve's opening and the slow one
//! the cylinder's emptying, and what is given is the quick less the slow, which is the flow's
//! rate of change. The pipe is eight band passes, plain numbers, so that an engine is copied
//! and begun again as every other part is.

use super::Chance;

/// The most cylinders, and how many of the pipe's modes ring.
pub const MOST_CYLINDERS: u32 = 16;
const PIPE: usize = 8;

/// How fast sound goes in exhaust gas, in metres a second.
const GAS: f64 = 500.0;

/// How many samples the pipe and the silencer are tuned again every, counted from the start.
const EVERY: u32 = 16;

/// How an engine runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Running {
    /// Turns a second.
    pub turns: f64,
    pub cylinders: u32,
    /// How hard it is driven, 0 to 1: each firing harder and sharper.
    pub throttle: f64,
    /// How long its pipe is, in metres.
    pub pipe: f64,
    /// How much its silencer takes, 0 a straight pipe to 1.
    pub muffling: f64,
    /// How unlike its cylinders are, and one firing the next, 0 to 1.
    pub uneven: f64,
    /// How unevenly it fires round its cycle, 0 to 1.
    pub offbeat: f64,
    /// How much of its valve gear and intake is heard, 0 to 1.
    pub mechanical: f64,
    /// How much louder it is as it turns faster, 0 not at all to 1 as it is; and the turns a
    /// second at which it is as loud as its level.
    pub growth: f64,
    pub reference: f64,
}

impl Default for Running {
    fn default() -> Self {
        Self {
            turns: 0.0,
            cylinders: 4,
            throttle: 0.3,
            pipe: 1.5,
            muffling: 0.5,
            uneven: 0.3,
            offbeat: 0.2,
            mechanical: 0.3,
            growth: 0.3,
            reference: 15.0,
        }
    }
}

/// An engine.
#[derive(Clone, Copy, Debug)]
pub struct Engine {
    rate: f64,
    pub(super) chance: Chance,
    running: Running,
    /// How far through its cycle of two turns it is, from 0 to 1, and how many of its
    /// cylinders have fired in it.
    phase: f64,
    fired: u32,
    /// The valve's opening and the cylinder's emptying, and their coefficients.
    quick: f64,
    slow: f64,
    quick_by: f64,
    slow_by: f64,
    /// The pipe: each mode's two states, its g and its damping, and what is heard of it.
    pipe: [[f64; 2]; PIPE],
    tuned: [(f64, f64, f64); PIPE],
    /// The silencer: two one-poles and their coefficient.
    silenced: [f64; 2],
    silencer: f64,
    /// The rest: how far it has swelled with the last firing, and its noise's two one-poles.
    swell: f64,
    swell_falls: f64,
    hiss: [f64; 2],
    /// How hard a firing is at this speed, by its growth.
    hard: f64,
    count: u32,
}

/// A draw of cylinder `k`'s own, from -1 up to 1, the same every time; `which` tells its
/// draws apart.
fn own(k: u32, which: u64) -> f64 {
    let mut z = (u64::from(k) + 131 * which + 19).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 52) as f64 - 1.0
}

impl Engine {
    pub fn new(rate: f64, seed: u64) -> Self {
        let mut engine = Self {
            rate,
            chance: Chance::new(seed),
            running: Running::default(),
            phase: 0.0,
            fired: 0,
            quick: 0.0,
            slow: 0.0,
            quick_by: 1.0,
            slow_by: 1.0,
            pipe: [[0.0; 2]; PIPE],
            tuned: [(0.0, 1.0, 0.0); PIPE],
            silenced: [0.0; 2],
            silencer: 1.0,
            swell: 0.0,
            swell_falls: 0.0,
            hiss: [0.0; 2],
            hard: 0.0,
            count: 0,
        };
        engine.set(&Running::default());
        engine
    }

    /// How it runs, from now.
    pub fn set(&mut self, running: &Running) {
        let finite = |x: f64, low: f64, high: f64, otherwise: f64| {
            if x.is_finite() { x.clamp(low, high) } else { otherwise }
        };
        let cylinders = running.cylinders.clamp(1, MOST_CYLINDERS);
        self.running = Running {
            // No faster than its firings can be told apart: eight samples to each.
            turns: finite(running.turns, 0.0, self.rate / (4.0 * f64::from(cylinders)), 0.0),
            cylinders,
            throttle: finite(running.throttle, 0.0, 1.0, 0.3),
            pipe: finite(running.pipe, 0.05, 20.0, 1.5),
            muffling: finite(running.muffling, 0.0, 1.0, 0.5),
            uneven: finite(running.uneven, 0.0, 1.0, 0.0),
            offbeat: finite(running.offbeat, 0.0, 1.0, 0.0),
            mechanical: finite(running.mechanical, 0.0, 1.0, 0.0),
            growth: finite(running.growth, 0.0, 1.0, 0.3),
            reference: finite(running.reference, 0.1, 1000.0, 15.0),
        };
    }

    /// When in its cycle, from 0 to 1, cylinder `k` of `cylinders` fires: evenly round it, or
    /// by how `offbeat` it is as much as a third of the way to the next one late or early.
    fn fires_at(k: u32, cylinders: u32, offbeat: f64) -> f64 {
        let shift = 0.35 * offbeat * own(k, 1);
        (f64::from(k) + if k == 0 { shift.abs() } else { shift }) / f64::from(cylinders)
    }

    fn retune(&mut self) {
        let r = self.running;
        // How long from one firing to the next, in seconds.
        let between = 2.0 / (r.turns.max(0.5) * f64::from(r.cylinders));
        // The valve opens in a quarter of a millisecond flat out and a millisecond and a
        // quarter at no throttle; the cylinder empties in a quarter of the time to the next
        // firing, though no sooner than twice the opening and no later than 8 ms.
        let opens = 0.00025 + 0.001 * (1.0 - r.throttle);
        let empties = (0.25 * between).clamp(2.0 * opens, 0.008);
        self.quick_by = 1.0 - (-1.0 / (opens * self.rate)).exp();
        self.slow_by = 1.0 - (-1.0 / (empties * self.rate)).exp();
        // The pipe's odd quarter waves, each ringing less the higher it is and the more the
        // silencer takes.
        let q = 3.0 + 9.0 * (1.0 - r.muffling);
        for (m, tuned) in self.tuned.iter_mut().enumerate() {
            let hertz = (2 * m + 1) as f64 * GAS / (4.0 * r.pipe);
            *tuned = if hertz < 0.4 * self.rate {
                let sign = if m % 2 == 0 { 1.0 } else { -1.0 };
                let heard = sign / (1.0 + m as f64).sqrt();
                ((std::f64::consts::PI * hertz / self.rate).tan(), (1.0 + 0.15 * m as f64) / q, heard)
            } else {
                (0.0, 1.0, 0.0)
            };
        }
        // The silencer: from 6 kHz with none to 240 Hz.
        let top = 6000.0 * libm::pow(0.04, r.muffling);
        self.silencer = 1.0 - (-std::f64::consts::TAU * top / self.rate).exp();
        // The rest swells with each firing and falls back in half the time to the next, or in
        // a fiftieth of a second once it has stopped.
        let falls_in = if r.turns > 0.0 { 0.5 * between } else { 0.02 };
        self.swell_falls = (-1.0 / (falls_in * self.rate).max(1.0)).exp();
        // Firings come oftener as it turns faster and each is shorter, which between them
        // leave it a little quieter for the same firing: that is undone where it is to be as
        // loud at every speed, and outdone as it is.
        let law = 0.1 + 1.2 * r.growth;
        self.hard = if r.turns > 0.0 { libm::pow(r.turns / r.reference, law) } else { 0.0 };
    }

    /// What it gives this sample.
    #[inline]
    pub fn next(&mut self) -> f32 {
        let noise = self.chance.either();
        if self.count % EVERY == 0 {
            self.retune();
        }
        self.count = self.count.wrapping_add(1);
        let r = self.running;
        let mut kick = 0.0;
        if r.turns > 0.0 {
            self.phase += r.turns / (2.0 * self.rate);
            let wrapped = self.phase >= 1.0;
            // Every cylinder whose time has come, and at the cycle's end any that were late.
            while self.fired < r.cylinders
                && (wrapped || self.phase >= Self::fires_at(self.fired, r.cylinders, r.offbeat))
            {
                let k = self.fired;
                self.fired += 1;
                let its_own = 1.0 + 0.35 * r.uneven * own(k, 2);
                let this_time = 1.0 + 0.5 * r.uneven * self.chance.either();
                let firing = (0.25 + 0.75 * r.throttle) * its_own * this_time.max(0.0) * self.hard;
                kick += firing;
                self.swell += firing;
            }
            if wrapped {
                self.phase -= 1.0;
                self.fired = 0;
            }
        } else if self.quick.abs() < 1e-12 && self.slow.abs() < 1e-12 && self.swell < 1e-9 {
            let still = self.pipe.iter().all(|mode| mode[0].abs() < 1e-12 && mode[1].abs() < 1e-12);
            if still && self.silenced[1].abs() < 1e-12 && self.hiss[1].abs() < 1e-12 {
                (self.quick, self.slow, self.swell) = (0.0, 0.0, 0.0);
                (self.pipe, self.silenced, self.hiss) = ([[0.0; 2]; PIPE], [0.0; 2], [0.0; 2]);
                return 0.0;
            }
        }
        // The flow's rate of change: up at once by the kick, down through nothing, and back.
        self.quick += kick - self.quick_by * self.quick;
        self.slow += self.slow_by * (self.quick - self.slow);
        let burst = self.quick - self.slow;
        // The pipe, each mode a band pass as high as what goes in at its pitch.
        let mut rung = 0.0;
        for (mode, &(g, k, heard)) in self.pipe.iter_mut().zip(&self.tuned) {
            if heard == 0.0 {
                continue;
            }
            let high = (burst - (g + k) * mode[0] - mode[1]) / (1.0 + g * (g + k));
            let band = g * high + mode[0];
            let low = g * band + mode[1];
            *mode = [g * high + band, g * band + low];
            rung += heard * band * k;
        }
        // Mostly what the pipe makes of it: a firing is heard through its pipe.
        let exhaust = 0.25 * burst + 3.0 * rung;
        self.silenced[0] += self.silencer * (exhaust - self.silenced[0]);
        self.silenced[1] += self.silencer * (self.silenced[0] - self.silenced[1]);
        // The rest: noise from some 800 Hz to 5 kHz, louder as each cylinder fires.
        self.swell *= self.swell_falls;
        let running = if r.turns > 0.0 { 0.3 * self.hard } else { 0.0 };
        let clatter = noise * r.mechanical * 0.12 * (running + self.swell);
        self.hiss[0] += 0.48 * (clatter - self.hiss[0]);
        self.hiss[1] += 0.1 * (self.hiss[0] - self.hiss[1]);
        (self.silenced[1] + self.hiss[0] - self.hiss[1]) as f32
    }

    /// What makes it as loud as `even` running as it is set at its reference speed, as the
    /// root of its mean square: found by running a copy of it for a second. Not for the audio
    /// thread.
    pub fn evens(&self, even: f64) -> f32 {
        let mut measured = Engine::new(self.rate, 0);
        measured.chance = self.chance;
        measured.set(&Running { turns: self.running.reference, ..self.running });
        let samples = self.rate as usize;
        for _ in 0..samples / 2 {
            measured.next();
        }
        let power: f64 = (0..samples).map(|_| f64::from(measured.next()).powi(2)).sum();
        let loud = (power / samples as f64).sqrt();
        if loud > 0.0 && loud.is_finite() { (even / loud) as f32 } else { 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn run(running: &Running, samples: usize) -> Vec<f32> {
        let mut engine = Engine::new(RATE, 3);
        engine.set(running);
        (0..samples).map(|_| engine.next()).collect()
    }

    fn rms(piece: &[f32]) -> f64 {
        (piece.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / piece.len() as f64).sqrt()
    }

    /// The level of `hertz` in `piece`, by one bin under a Hann window.
    fn level(piece: &[f32], hertz: f64) -> f64 {
        let (mut re, mut im, mut weight) = (0.0, 0.0, 0.0);
        let n = piece.len() as f64;
        for (k, &sample) in piece.iter().enumerate() {
            let window = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n).cos();
            let w = std::f64::consts::TAU * hertz * k as f64 / RATE;
            re += window * f64::from(sample) * w.cos();
            im += window * f64::from(sample) * w.sin();
            weight += window;
        }
        2.0 * (re * re + im * im).sqrt() / weight
    }

    fn even_four() -> Running {
        Running { turns: 30.0, uneven: 0.0, offbeat: 0.0, mechanical: 0.0, ..Running::default() }
    }

    #[test]
    fn its_note_is_its_cylinders_times_half_its_turns() {
        // Four cylinders at 30 turns a second: 60 Hz, and nothing at 30 or 15 where they are
        // all alike.
        let out = run(&even_four(), 96_000);
        let steady = &out[48_000..];
        assert!(level(steady, 60.0) > 20.0 * level(steady, 30.0), "{} {}", level(steady, 60.0), level(steady, 30.0));
        assert!(level(steady, 60.0) > 20.0 * level(steady, 45.0));
        // Six at the same speed: 90 Hz.
        let six = run(&Running { cylinders: 6, ..even_four() }, 96_000);
        assert!(level(&six[48_000..], 90.0) > 20.0 * level(&six[48_000..], 60.0));
    }

    #[test]
    fn unlike_cylinders_and_uneven_firing_are_heard_at_half_the_turns() {
        let even = run(&even_four(), 96_000);
        let lumpy = run(&Running { uneven: 1.0, ..even_four() }, 96_000);
        let offbeat = run(&Running { offbeat: 1.0, ..even_four() }, 96_000);
        let under = |piece: &[f32]| level(&piece[48_000..], 15.0) + level(&piece[48_000..], 30.0);
        assert!(under(&lumpy) > 10.0 * under(&even), "{} beside {}", under(&lumpy), under(&even));
        assert!(under(&offbeat) > 10.0 * under(&even), "{} beside {}", under(&offbeat), under(&even));
    }

    #[test]
    fn its_pipe_rings_at_its_odd_quarter_waves_and_a_silencer_takes_the_top() {
        // Two metres and a half: 50 Hz, 150 Hz, 250 Hz. One cylinder at 5 turns a second
        // fires every 0.4 s, and each firing is heard to ring.
        let single = Running { turns: 5.0, cylinders: 1, pipe: 2.5, muffling: 0.0, ..even_four() };
        let out = run(&single, 192_000);
        let ring = &out[48_000..];
        assert!(level(ring, 150.0) > 2.5 * level(ring, 100.0), "{} {}", level(ring, 150.0), level(ring, 100.0));
        assert!(level(ring, 150.0) > 2.5 * level(ring, 200.0));
        let top = |muffling: f64| {
            let out = run(&Running { muffling, ..even_four() }, 96_000);
            level(&out[48_000..], 3000.0) / level(&out[48_000..], 60.0)
        };
        assert!(top(0.0) > 20.0 * top(1.0), "{} beside {}", top(0.0), top(1.0));
    }

    #[test]
    fn it_is_as_loud_at_every_speed_or_louder_as_it_is_told() {
        let at = |turns: f64, growth: f64| {
            let running = Running { turns, growth, reference: 20.0, ..Running::default() };
            rms(&run(&running, 144_000)[48_000..])
        };
        let db = 20.0 * (at(80.0, 0.0) / at(20.0, 0.0)).log10();
        assert!(db.abs() < 4.0, "{db} dB between 20 and 80 turns a second");
        assert!(at(80.0, 1.0) > 3.0 * at(20.0, 1.0));
        // And made even, it is: at its reference speed.
        let mut engine = Engine::new(RATE, 3);
        engine.set(&Running { turns: 50.0, reference: 50.0, ..Running::default() });
        let evens = engine.evens(0.063);
        let out: Vec<f32> = (0..144_000).map(|_| engine.next() * evens).collect();
        let db = 20.0 * (rms(&out[48_000..]) / 0.063).log10();
        assert!(db.abs() < 1.5, "{db} dB from even");
    }

    #[test]
    fn stopped_it_is_silent_and_it_is_the_same_every_time() {
        assert!(run(&Running::default(), 4800).iter().all(|x| *x == 0.0));
        let running = Running { turns: 40.0, mechanical: 1.0, ..Running::default() };
        assert_eq!(run(&running, 4800), run(&running, 4800));
        // Let run down, it rings out and is silent.
        let mut engine = Engine::new(RATE, 3);
        engine.set(&running);
        for _ in 0..48_000 {
            engine.next();
        }
        engine.set(&Running { turns: 0.0, ..running });
        let after: Vec<f32> = (0..96_000).map(|_| engine.next()).collect();
        assert!(after[48_000..].iter().all(|x| *x == 0.0));
    }
}
