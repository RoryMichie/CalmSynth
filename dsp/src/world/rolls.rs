//! Hands that roll (docs/object-based-kit.md, section 4.5): a launcher whose hand rolls strikes
//! again and again while its key is held, at its rate, each stroke a strike whose hand lifts:
//! a marimba's tremolo, a snare's roll, castanets. As two sticks do, its strokes fall by turns a
//! little either side of the strike point, and as hands do, a little apart in time and force,
//! so a roll is not a machine's.

use super::*;

/// How many hands may roll at once.
pub const MOST_ROLLS: usize = 8;

/// How far a roll's strokes fall apart in time, as a share of a stroke, and in force, as a
/// share of the speed; and how far either side of the strike point its two sticks fall.
const ROLL_TIMING: f64 = 0.04;
const ROLL_FORCE: f64 = 0.08;
const ROLL_SIDES: f32 = 0.04;

/// A hand rolling on what it strikes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Rolling {
    live: bool,
    /// The strike each stroke makes, its hand lifting.
    launch: Launch,
    /// The sample of the next stroke, and how many it has made.
    next: f64,
    strokes: u32,
}

impl Rolling {
    pub(super) const NONE: Self = Self {
        live: false,
        launch: Launch {
            what: Launched::Throw { object: 0, from: [0.0; 3], short_of: None },
            direction: [0.0, 0.0, 1.0],
            speed: 0.0,
            distance: 0.0,
            key: 0,
            frequency: 440.0,
            voice: 0,
            note: 0,
            spin: [0.0; 3],
            lifting: 0.0,
            grip: Grip {
                motion: Motion::ThereAndBack,
                stroke: 0.0,
                rate: 0.0,
                play: 0.0,
                velocity: 0.0,
                pressure: 0.0,
            },
            striker_silent: false,
        },
        next: 0.0,
        strokes: 0,
    };
}

impl World {
    /// Begins a roll for a strike whose hand rolls: its first stroke now, the rest at its rate
    /// while its key is held.
    pub(super) fn begin_roll(&mut self, launch: Launch) {
        let mut stroke = launch;
        if let Launched::Strike { hand, .. } = &mut stroke.what {
            *hand = Hand::Lifts;
        }
        let rate = if launch.grip.rate.is_finite() { launch.grip.rate.clamp(0.0, 200.0) } else { 0.0 };
        let note = (launch.voice, launch.note);
        let slot = self
            .rolls
            .iter()
            .position(|r| r.live && (r.launch.voice, r.launch.note) == note)
            .or_else(|| self.rolls.iter().position(|r| !r.live));
        if let (Some(slot), true) = (slot, rate > 0.0) {
            self.rolls[slot] =
                Rolling { live: true, launch: stroke, next: self.now as f64 + self.rate / rate, strokes: 1 };
        }
        self.launch(stroke);
    }

    /// Each roll ends whose key is no longer held, `notes` as [`World::follow`] has them.
    pub(super) fn follow_rolls(&mut self, notes: &[(usize, u64, f64, bool)]) {
        for roll in self.rolls.iter_mut().filter(|r| r.live) {
            let (voice, note) = (roll.launch.voice, roll.launch.note);
            if !notes.iter().any(|&(v, n, _, gate)| v == voice && n == note && gate) {
                roll.live = false;
            }
        }
    }

    /// Strikes each roll's stroke that falls due this sample.
    pub(super) fn work_rolls(&mut self) {
        for r in 0..MOST_ROLLS {
            if !self.rolls[r].live || self.rolls[r].next > self.now as f64 {
                continue;
            }
            let (late, harder) = (self.next_random(), self.next_random());
            let roll = &mut self.rolls[r];
            let rate = roll.launch.grip.rate.max(1e-3);
            roll.next += self.rate / rate * (1.0 + ROLL_TIMING * draw_unit(late));
            roll.strokes += 1;
            let mut stroke = roll.launch;
            stroke.speed *= 1.0 + ROLL_FORCE * draw_unit(harder);
            let side = if roll.strokes.is_multiple_of(2) { ROLL_SIDES } else { -ROLL_SIDES };
            if let Launched::Strike { point, .. } = &mut stroke.what {
                *point = (*point + side).clamp(0.0, 1.0);
            }
            self.launch(stroke);
        }
    }
}

/// A draw from -1 to 1 out of a world's next random number.
fn draw_unit(random: u64) -> f64 {
    let mut state = random | 1;
    draw(&mut state)
}
