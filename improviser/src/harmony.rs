//! Harmony: which chord comes next, and how it is voiced.
//!
//! Every chord (12 roots by 11 qualities) is given a cost, and one drawn with chance falling off as
//! exp(-cost / temperature), the temperature rising with adventure: low, the cheapest moves nearly
//! always (ii-V-I, iii-vi); high, the long shots come up.
//!
//! The cost is the sum of:
//! * the root's motion and the pull of function (theory::motion_cost);
//! * how far the chord sits outside the key, lightened as boredom grows;
//! * having been played lately;
//! * its voicing's motion from the last, and the top voice's: held, or slipping a semitone, is
//!   cheaper than standing still on a new chord, which is how a G on top carries C to E7#9;
//! * each goal's pull: the cost of the cheapest way from the chord to one that meets the goal
//!   (found backwards from the goal's chords, Dijkstra over the chord motions), weighed more as the
//!   goal's deadline nears and overwhelming past it.
//!
//! A goal is the player's notes wanting harmonizing, or a key wanting reaching: the player's, heard
//! from what they play, or one boredom picks, near round the circle of fifths or, with adventure,
//! far. A key is reached by arriving on its tonic chord; on the way, the key misfit is counted
//! against the new key more as the deadline nears.

use std::collections::VecDeque;

use crate::rng::Rng;
use crate::theory::{CHORD_COUNT, Chord, Key, M6, M7, MAJ7, SIX, key_misfit, motion_cost};
use crate::voicing::{Ranges, Voicing, voice};

#[derive(Clone, Debug)]
pub enum Want {
    /// Pitch classes, as a mask, the player has played and the harmony should take, as many as
    /// any one chord can.
    Tones(u16),
    Key(Key),
    /// A chord to arrive on: a cadence.
    Chord(Chord),
}

#[derive(Clone, Debug)]
pub struct Goal {
    pub want: Want,
    pub made: f64,
    pub due: f64,
    /// Which chords meet it, and the cheapest way to one from each.
    to_go: Vec<f64>,
}

impl Goal {
    pub fn new(want: Want, made: f64, due: f64) -> Self {
        let mut g = Self { want, made, due, to_go: Vec::new() };
        g.to_go = distances(|c| g.met_by(c));
        g
    }

    pub fn progress(&self, now: f64) -> f64 {
        ((now - self.made) / (self.due - self.made).max(1e-3)).max(0.0)
    }

    pub fn met_by(&self, chord: Chord) -> bool {
        match self.want {
            Want::Tones(mask) => misses(chord, mask) <= fewest_misses(mask),
            Want::Key(key) => key.is_tonic(chord),
            Want::Chord(c) => c == chord,
        }
    }
}

fn misses(chord: Chord, mask: u16) -> u32 {
    (mask & !chord.accept_mask()).count_ones()
}

fn fewest_misses(mask: u16) -> u32 {
    Chord::all().map(|c| misses(c, mask)).min().unwrap_or(0)
}

/// The cheapest cost from every chord to one that meets the goal, by the chord motions.
fn distances(met: impl Fn(Chord) -> bool) -> Vec<f64> {
    let chords: Vec<Chord> = Chord::all().collect();
    let mut dist = vec![f64::INFINITY; CHORD_COUNT];
    let mut settled = [false; CHORD_COUNT];
    for c in &chords {
        if met(*c) {
            dist[c.index()] = 0.0;
        }
    }
    for _ in 0..CHORD_COUNT {
        let Some(u) = (0..CHORD_COUNT).filter(|&i| !settled[i]).min_by(|&a, &b| dist[a].total_cmp(&dist[b])) else {
            break;
        };
        if dist[u].is_infinite() {
            break;
        }
        settled[u] = true;
        for v in &chords {
            let i = v.index();
            if !settled[i] {
                let d = dist[u] + motion_cost(*v, chords[u]).max(0.05);
                if d < dist[i] {
                    dist[i] = d;
                }
            }
        }
    }
    dist
}

pub struct Harmony {
    pub key: Key,
    pub chord: Chord,
    pub voicing: Voicing,
    history: VecDeque<Chord>,
    pub boredom: f64,
    pub goals: Vec<Goal>,
}

/// What the harmony takes from the settings in choosing.
pub struct Leaning {
    pub cadences: bool,
    pub adventure: f64,
    pub restlessness: f64,
    pub chord_seconds: f64,
}

impl Harmony {
    pub fn new(key: Key, r: Ranges) -> Self {
        let chord = Chord { root: key.tonic, quality: if key.minor { crate::theory::M7 } else { crate::theory::MAJ7 } };
        let start = Voicing::starting(r);
        let voicing = voice(chord, &chord.q().tensions[..1], chord.root, &start, r).map(|v| v.0).unwrap_or(start);
        Self { key, chord, voicing, history: VecDeque::from([chord]), boredom: 0.0, goals: Vec::new() }
    }

    pub fn key_goal(&self) -> Option<Key> {
        self.goals.iter().find_map(|g| if let Want::Key(k) = g.want { Some(k) } else { None })
    }

    /// The player's latest notes, wanting harmonizing by `due`, or by the deadline of the notes
    /// before them if those are still waiting. Nothing, if the chord already takes them.
    pub fn ask_for_tones(&mut self, mask: u16, now: f64, due: f64) {
        let open = self.goals.iter().find(|g| matches!(g.want, Want::Tones(_))).map(|g| (g.made, g.due));
        self.goals.retain(|g| !matches!(g.want, Want::Tones(_)));
        if misses(self.chord, mask) > fewest_misses(mask) {
            let (made, due) = open.unwrap_or((now, due));
            self.goals.push(Goal::new(Want::Tones(mask), made, due));
        }
    }

    pub fn ask_for_key(&mut self, key: Key, now: f64, due: f64) {
        self.goals.retain(|g| !matches!(g.want, Want::Key(_)));
        if key != self.key {
            self.goals.push(Goal::new(Want::Key(key), now, due));
        }
    }

    /// Chooses the next chord and voicing, to come a little later, and says what led there, for
    /// the log; `commit` makes it the chord.
    pub fn choose(&mut self, now: f64, lean: &Leaning, r: Ranges, rng: &mut Rng) -> (Chord, Voicing, String) {
        let mut said = String::new();
        // Boredom may set off for a new key of its own.
        if self.key_goal().is_none() && rng.chance(0.5 * self.boredom * self.boredom) {
            let keys: Vec<Key> = Key::all().filter(|k| *k != self.key).collect();
            let weights: Vec<f64> = keys
                .iter()
                .map(|k| {
                    let d = self.key.distance(k) as f64;
                    let mediant =
                        !k.minor && !self.key.minor && matches!((k.tonic + 12 - self.key.tonic) % 12, 3 | 4 | 8 | 9);
                    (-d / (0.5 + 3.0 * lean.adventure)).exp() * if mediant { 1.0 + 3.0 * lean.adventure } else { 1.0 }
                })
                .collect();
            let target = keys[rng.weighted(&weights)];
            let due = now + rng.range(2.0, 4.0) * lean.chord_seconds;
            said += &format!(" [bored: heading for {}]", target.name());
            self.goals.push(Goal::new(Want::Key(target), now, due));
        }

        let temperature = 0.35 + 1.1 * lean.adventure;
        let key_weight = 2.2 * (1.0 - 0.5 * lean.adventure) * (1.0 - 0.6 * self.boredom.min(1.0));
        let mut options: Vec<(Chord, Voicing, f64)> = Vec::with_capacity(CHORD_COUNT);
        for chord in Chord::all() {
            let mut cost = motion_cost(self.chord, chord);
            let mut misfit = key_misfit(chord, self.key);
            if let Some(g) = self.goals.iter().find(|g| matches!(g.want, Want::Key(_))) {
                let Want::Key(target) = g.want else { unreachable!() };
                let u = g.progress(now).min(1.0);
                misfit = (1.0 - u) * misfit + u * key_misfit(chord, target);
            }
            cost += key_weight * misfit;
            // Lately played costs more, but coming home to the tonic less so.
            let recency = if chord.root == self.key.tonic { 0.6 } else { 1.6 };
            for (age, past) in self.history.iter().rev().enumerate() {
                if *past == chord {
                    cost += recency * 0.75f64.powi(age as i32);
                }
            }
            for g in &self.goals {
                let p = g.progress(now);
                let weight = if p >= 1.0 { 20.0 } else { 1.5 + 8.0 * p * p };
                cost += weight * g.to_go[chord.index()];
            }
            if !cost.is_finite() {
                continue;
            }
            // The best of a few sets of tensions, by voice leading.
            let t = chord.q().tensions;
            let mut sets: Vec<Vec<u8>> = vec![vec![], t[..1].to_vec()];
            if t.len() >= 2 {
                sets.push(t[..2].to_vec());
            }
            if t.len() >= 3 {
                let a = 1 + rng.below(t.len() - 1);
                let b = 1 + rng.below(t.len() - 1);
                let mut s = vec![t[a]];
                if b != a {
                    s.push(t[b]);
                }
                sets.push(s);
            }
            let mut best: Option<(Voicing, f64)> = None;
            for (i, set) in sets.iter().enumerate() {
                let Some((v, motion)) = voice(chord, set, chord.root, &self.voicing, r) else { continue };
                let top = (v.top() as i32 - self.voicing.top() as i32).abs();
                let pivot = match top {
                    0 => -0.5,
                    1 => -0.8,
                    2 => -0.3,
                    3 | 4 => 0.0,
                    d => 0.15 * (d - 4) as f64,
                };
                let plainness = 0.25 * (2usize.saturating_sub(set.len())) as f64;
                let altered = if i == 3 { 0.6 * (1.0 - lean.adventure) } else { 0.0 };
                // Tensions outside the key colour it further; a dominant's alterations are its own.
                let outside = v.upper.iter().filter(|&&n| !chord.is_tone(n % 12) && !self.key.contains(n % 12)).count();
                let colour = outside as f64 * key_weight * if chord.q().dominant { 0.1 } else { 0.3 };
                let c = 0.18 * motion + pivot + plainness + altered + colour;
                if best.as_ref().is_none_or(|b| c < b.1) {
                    best = Some((v, c));
                }
            }
            if let Some((v, c)) = best {
                options.push((chord, v, cost + c));
            }
        }
        let lowest = options.iter().map(|o| o.2).fold(f64::INFINITY, f64::min);
        let weights: Vec<f64> = options.iter().map(|o| (-(o.2 - lowest) / temperature).exp()).collect();
        let (chord, mut voicing, _) = options.swap_remove(rng.weighted(&weights));

        // Now and then an inversion: the third or fifth in the bass, if it voices.
        if rng.chance(0.08 + 0.12 * lean.adventure) {
            let bass = chord.tone(1 + rng.below(2));
            let tensions: Vec<u8> = chord
                .q()
                .tensions
                .iter()
                .copied()
                .filter(|t| voicing.upper.contains(&((chord.root + t) % 12)))
                .collect();
            if let Some((v, _)) = voice(chord, &tensions, bass, &self.voicing, r) {
                voicing = v;
            }
        }

        (chord, voicing, said)
    }

    /// Makes the chord chosen the chord: its goals met are let go, its key arrived in.
    pub fn commit(&mut self, chord: Chord, voicing: Voicing, now: f64, lean: &Leaning, rng: &mut Rng) -> String {
        let mut said = String::new();
        self.chord = chord;
        self.voicing = voicing;
        self.history.push_back(chord);
        if self.history.len() > 8 {
            self.history.pop_front();
        }
        self.boredom = (self.boredom + lean.restlessness * 0.06).min(1.5);
        let key = self.key;
        let mut arrived = None;
        self.goals.retain(|g| {
            if g.met_by(chord) {
                if let Want::Key(k) = g.want {
                    arrived = Some(k);
                }
                false
            } else {
                // A goal long past its deadline is let go, rather than holding the music hostage.
                g.progress(now) < 3.0
            }
        });
        if let Some(k) = arrived {
            self.key = k;
            self.boredom = 0.0;
            said += &format!(" [arrived in {}]", k.name());
        } else if key_misfit(chord, key) == 0.0 && chord.root == key.tonic {
            self.boredom *= 0.7;
        }
        // With nothing else to aim for, a cadence: a home chord of the key, a few chords on, so that
        // the harmony has somewhere to go and leans into it.
        if lean.cadences && self.goals.is_empty() && rng.chance(0.45) {
            let k = self.key;
            let degree = |steps: u8, quality: usize| Chord { root: (k.tonic + steps) % 12, quality };
            let homes: [(Chord, f64); 5] = if k.minor {
                [
                    (degree(0, M7), 0.35),
                    (degree(0, M6), 0.15),
                    (degree(5, M7), 0.2),
                    (degree(8, MAJ7), 0.15),
                    (degree(3, MAJ7), 0.15),
                ]
            } else {
                [
                    (degree(0, MAJ7), 0.3),
                    (degree(0, SIX), 0.15),
                    (degree(5, MAJ7), 0.15),
                    (degree(9, M7), 0.25),
                    (degree(2, M7), 0.15),
                ]
            };
            let weights: Vec<f64> =
                homes.iter().map(|(c, w)| if c.root == self.chord.root { 0.0 } else { *w }).collect();
            let target = homes[rng.weighted(&weights)].0;
            let due = now + rng.range(2.0, 4.0) * lean.chord_seconds;
            said += &format!(" [aiming for {}]", target.name());
            self.goals.push(Goal::new(Want::Chord(target), now, due));
        }
        said
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dominant_is_one_cheap_step_from_its_tonic() {
        let c = Key { tonic: 0, minor: false };
        let g = Goal::new(Want::Key(c), 0.0, 1.0);
        let g7 = Chord { root: 7, quality: 4 };
        let fsharp = Chord { root: 6, quality: 0 };
        assert!(g.to_go[g7.index()] < 0.5);
        assert!(g.to_go[fsharp.index()] > g.to_go[g7.index()]);
    }
}
