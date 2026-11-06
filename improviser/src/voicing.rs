//! Voicings: a chord laid out on the keys for two hands, the left a bass and a shell of two (the
//! third and seventh, the chord's identity), the right an upper structure of four, its tensions,
//! fifth, and doublings, with the top voice the line the ear follows.
//!
//! Each part is placed by the smallest motion from the voicing before (Tymoczko's minimal voice
//! leading for a fixed number of voices): the new pitch classes, sorted, are tried at each rotation
//! against the old voices, sorted, each taken to the octave nearest its old voice, and the rotation
//! moving least in all that stays in range, within the hand's reach, and clear of the low interval
//! limits is kept.

use crate::theory::{Chord, clear_enough};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Voicing {
    pub bass: u8,
    pub shell: [u8; 2],
    pub upper: [u8; 4],
}

#[derive(Clone, Copy, Debug)]
pub struct Ranges {
    pub left: (u8, u8),
    pub right: (u8, u8),
}

/// How far a hand stretches: a tenth for the left's shell over its bass is left free (the bass
/// is struck apart in stride), a twelfth for the right's four.
const SHELL_REACH: i32 = 12;
const UPPER_REACH: i32 = 14;
/// How far above the left's lowest key the bass may sit.
const BASS_SPAN: i32 = 17;

impl Voicing {
    pub fn top(&self) -> u8 {
        self.upper[3]
    }

    pub fn left(&self) -> [u8; 3] {
        [self.bass, self.shell[0], self.shell[1]]
    }

    pub fn notes(&self) -> Vec<u8> {
        let mut v = vec![self.bass, self.shell[0], self.shell[1]];
        v.extend_from_slice(&self.upper);
        v
    }

    /// A place to start from: the bass low, the shell under the right's range, the upper part
    /// about its middle.
    pub fn starting(r: Ranges) -> Self {
        let c = (r.right.0 as i32 + r.right.1 as i32) / 2;
        let l = r.left.1 as i32;
        Self {
            bass: r.left.0 + 8,
            shell: [(l - 9) as u8, (l - 4) as u8],
            upper: [(c - 5) as u8, (c - 2) as u8, (c + 2) as u8, (c + 5) as u8],
        }
    }
}

fn nearest(pc: u8, anchor: i32) -> i32 {
    let mut d = (pc as i32 - anchor).rem_euclid(12);
    if d > 6 {
        d -= 12;
    }
    anchor + d
}

/// The pitch classes of a part placed nearest its old voices, and how far they moved.
fn place(pcs: &[u8], prev: &[u8], below: i32, high: i32, reach: i32, low: i32) -> Option<(Vec<u8>, f64)> {
    let n = pcs.len();
    let mut sorted = pcs.to_vec();
    sorted.sort_unstable();
    let mut old = prev.to_vec();
    old.sort_unstable();
    let mut best: Option<(Vec<u8>, f64)> = None;
    for shift in [0, -12, 12] {
        for k in 0..n {
            let placed: Vec<i32> = (0..n).map(|i| nearest(sorted[(i + k) % n], old[i] as i32 + shift)).collect();
            let motion: f64 = (0..n).map(|i| (placed[i] - old[i] as i32).abs() as f64).sum();
            let mut s = placed.clone();
            s.sort_unstable();
            if s[0] <= below || s[0] < low || s[n - 1] > high || s[n - 1] - s[0] > reach {
                continue;
            }
            let clear = std::iter::once(below).chain(s.iter().copied()).collect::<Vec<i32>>();
            if clear.windows(2).any(|w| !clear_enough(w[0] as u8, w[1] as u8)) {
                continue;
            }
            if best.as_ref().is_none_or(|(_, m)| motion < *m) {
                best = Some((s.iter().map(|&p| p as u8).collect(), motion));
            }
        }
    }
    best
}

/// The pitch classes for a voicing of the chord: the bass, the shell (third and seventh, or the
/// root for whichever of them is in the bass), and four for the upper part, the tensions first,
/// then the fifth, third, seventh, and root, the bass's pitch class kept out where it can be.
pub fn pitch_classes(chord: Chord, tensions: &[u8], bass: u8) -> (u8, [u8; 2], [u8; 4]) {
    let third = chord.tone(1);
    let seventh = chord.tone(3);
    let shell =
        [if bass == third { chord.tone(0) } else { third }, if bass == seventh { chord.tone(0) } else { seventh }];
    let mut wanted: Vec<u8> = tensions.iter().map(|t| (chord.root + t) % 12).collect();
    wanted.extend([chord.tone(2), third, seventh, chord.tone(0)]);
    let mut upper = Vec::with_capacity(4);
    for pass in 0..2 {
        for &p in &wanted {
            if upper.len() < 4 && !upper.contains(&p) && (pass == 1 || p != bass) {
                upper.push(p);
            }
        }
    }
    (bass, shell, [upper[0], upper[1], upper[2], upper[3]])
}

/// The chord voiced with these tensions over this bass, nearest the voicing before, and the motion
/// it took; or none, if it cannot be voiced within the hands.
pub fn voice(chord: Chord, tensions: &[u8], bass_pc: u8, prev: &Voicing, r: Ranges) -> Option<(Voicing, f64)> {
    let (bass_pc, shell_pcs, upper_pcs) = pitch_classes(chord, tensions, bass_pc);
    let low = r.left.0 as i32;
    let mut best: Option<(Voicing, f64)> = None;
    let near = nearest(bass_pc, prev.bass as i32);
    for bass in [near, near - 12, near + 12] {
        if bass < low || bass > low + BASS_SPAN {
            continue;
        }
        let Some((shell, shell_motion)) = place(&shell_pcs, &prev.shell, bass, r.left.1 as i32, SHELL_REACH, 0) else {
            continue;
        };
        let Some((upper, upper_motion)) =
            place(&upper_pcs, &prev.upper, shell[1] as i32, r.right.1 as i32, UPPER_REACH, r.right.0 as i32)
        else {
            continue;
        };
        let v =
            Voicing { bass: bass as u8, shell: [shell[0], shell[1]], upper: [upper[0], upper[1], upper[2], upper[3]] };
        if v.notes().windows(2).any(|w| !clear_enough(w[0], w[1])) {
            continue;
        }
        let motion = 0.3 * (bass - prev.bass as i32).abs() as f64 + shell_motion + upper_motion;
        if best.as_ref().is_none_or(|b| motion < b.1) {
            best = Some((v, motion));
        }
    }
    let (v, motion) = best?;
    let upper = v.upper;
    // Drifting off towards an edge of the right's range costs a little, so the voicing wanders
    // and comes back rather than climbing for ever.
    let centre = (r.right.0 as f64 + r.right.1 as f64) / 2.0;
    let mean = upper.iter().map(|&p| p as f64).sum::<f64>() / 4.0;
    let drift = ((mean - centre).abs() - 5.0).max(0.0) * 0.4;
    Some((v, motion + drift))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theory::{Chord, M7, MAJ7};

    const RANGES: Ranges = Ranges { left: (28, 62), right: (55, 86) };

    #[test]
    fn a_ii_v_i_moves_by_small_steps() {
        let mut v = Voicing::starting(RANGES);
        let mut total = 0.0;
        for chord in [Chord { root: 2, quality: M7 }, Chord { root: 7, quality: 4 }, Chord { root: 0, quality: MAJ7 }] {
            let (next, motion) = voice(chord, &[2], chord.root, &v, RANGES).expect("voiced");
            total += motion;
            for n in next.notes() {
                assert!(chord.accepts(n % 12), "{} has {}", chord.name(), n);
            }
            v = next;
        }
        assert!(total < 40.0, "moved {total}");
    }

    #[test]
    fn every_chord_can_be_voiced_somewhere() {
        let v = Voicing::starting(RANGES);
        for chord in Chord::all() {
            assert!(voice(chord, &[], chord.root, &v, RANGES).is_some(), "{}", chord.name());
        }
    }
}
