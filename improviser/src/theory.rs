//! What the improviser knows of harmony: pitch classes, the chord qualities it plays and the
//! tensions each takes, keys as scales, the cost of moving a root, how well a chord sits in a key,
//! and the low interval limits.

pub const NAMES: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];

pub fn pc(note: u8) -> u8 {
    note % 12
}

pub fn note_name(note: u8) -> String {
    format!("{}{}", NAMES[pc(note) as usize], note as i32 / 12 - 1)
}

/// A chord quality: its four chord tones from the root (root, third, fifth, seventh or sixth, in
/// that order, the sus4's fourth standing for its third), the tensions it takes in the order it
/// prefers them (gentle first, altered after), how rare it is, and whether it is a dominant, which
/// wants to resolve.
pub struct Quality {
    pub name: &'static str,
    pub tones: [u8; 4],
    pub tensions: &'static [u8],
    pub rarity: f64,
    pub dominant: bool,
}

pub const QUALITIES: [Quality; 11] = [
    Quality { name: "maj7", tones: [0, 4, 7, 11], tensions: &[2, 9, 6], rarity: 0.0, dominant: false },
    Quality { name: "6", tones: [0, 4, 7, 9], tensions: &[2], rarity: 0.3, dominant: false },
    Quality { name: "m7", tones: [0, 3, 7, 10], tensions: &[2, 5], rarity: 0.0, dominant: false },
    Quality { name: "m6", tones: [0, 3, 7, 9], tensions: &[2], rarity: 0.6, dominant: false },
    Quality { name: "7", tones: [0, 4, 7, 10], tensions: &[2, 9, 1, 3, 6, 8], rarity: 0.0, dominant: true },
    Quality { name: "7sus4", tones: [0, 5, 7, 10], tensions: &[2, 9], rarity: 0.8, dominant: true },
    Quality { name: "m7b5", tones: [0, 3, 6, 10], tensions: &[5, 2], rarity: 0.3, dominant: false },
    Quality { name: "dim7", tones: [0, 3, 6, 9], tensions: &[2, 5, 8, 11], rarity: 1.0, dominant: false },
    Quality { name: "mMaj7", tones: [0, 3, 7, 11], tensions: &[2, 9], rarity: 1.0, dominant: false },
    Quality { name: "maj7#5", tones: [0, 4, 8, 11], tensions: &[2, 6], rarity: 1.2, dominant: false },
    Quality { name: "7#5", tones: [0, 4, 8, 10], tensions: &[3, 1], rarity: 0.8, dominant: true },
];

pub const MAJ7: usize = 0;
pub const SIX: usize = 1;
pub const M7: usize = 2;
pub const M6: usize = 3;
pub const M7B5: usize = 6;
pub const MMAJ7: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    pub root: u8,
    pub quality: usize,
}

impl Chord {
    pub fn q(&self) -> &'static Quality {
        &QUALITIES[self.quality]
    }

    pub fn tone(&self, i: usize) -> u8 {
        (self.root + self.q().tones[i]) % 12
    }

    pub fn tone_mask(&self) -> u16 {
        self.q().tones.iter().fold(0, |m, t| m | 1 << ((self.root + t) % 12))
    }

    /// Every pitch class it takes: its tones and its tensions.
    pub fn accept_mask(&self) -> u16 {
        self.q().tensions.iter().fold(self.tone_mask(), |m, t| m | 1 << ((self.root + t) % 12))
    }

    pub fn accepts(&self, pc: u8) -> bool {
        self.accept_mask() & 1 << (pc % 12) != 0
    }

    pub fn is_tone(&self, pc: u8) -> bool {
        self.tone_mask() & 1 << (pc % 12) != 0
    }

    pub fn name(&self) -> String {
        format!("{}{}", NAMES[self.root as usize], self.q().name)
    }

    pub fn all() -> impl Iterator<Item = Chord> {
        (0..12u8).flat_map(|root| (0..QUALITIES.len()).map(move |quality| Chord { root, quality }))
    }

    pub fn index(&self) -> usize {
        self.root as usize * QUALITIES.len() + self.quality
    }
}

pub const CHORD_COUNT: usize = 12 * QUALITIES.len();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub tonic: u8,
    pub minor: bool,
}

const MAJOR_SCALE: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
/// Natural and harmonic minor together: the sixth and both sevenths.
const MINOR_SCALE: [u8; 8] = [0, 2, 3, 5, 7, 8, 10, 11];

impl Key {
    pub fn scale_mask(&self) -> u16 {
        let steps: &[u8] = if self.minor { &MINOR_SCALE } else { &MAJOR_SCALE };
        steps.iter().fold(0, |m, s| m | 1 << ((self.tonic + s) % 12))
    }

    pub fn contains(&self, pc: u8) -> bool {
        self.scale_mask() & 1 << (pc % 12) != 0
    }

    pub fn name(&self) -> String {
        format!("{} {}", NAMES[self.tonic as usize], if self.minor { "minor" } else { "major" })
    }

    /// Its tonic chords, either of which arriving on settles the key.
    pub fn is_tonic(&self, chord: Chord) -> bool {
        chord.root == self.tonic
            && if self.minor { matches!(chord.quality, M7 | M6 | MMAJ7) } else { matches!(chord.quality, MAJ7 | SIX) }
    }

    /// The relative major's tonic, for distances round the circle of fifths.
    pub fn major_tonic(&self) -> u8 {
        if self.minor { (self.tonic + 3) % 12 } else { self.tonic }
    }

    /// Steps round the circle of fifths between two keys' relative majors, 0 to 6, and 1 between
    /// a key and its relative.
    pub fn distance(&self, other: &Key) -> u32 {
        let a = (self.major_tonic() as u32 * 7) % 12;
        let b = (other.major_tonic() as u32 * 7) % 12;
        let d = (a + 12 - b) % 12;
        let d = d.min(12 - d);
        if d == 0 && self.minor != other.minor { 1 } else { d }
    }

    pub fn all() -> impl Iterator<Item = Key> {
        (0..12u8).flat_map(|tonic| [Key { tonic, minor: false }, Key { tonic, minor: true }])
    }
}

/// The cost of going from one chord to the next by its root's motion alone, with the pulls of
/// function: a dominant falling a fifth or a semitone, a ii into its V, a dominant to its tritone
/// substitute.
pub fn motion_cost(from: Chord, to: Chord) -> f64 {
    const BY_INTERVAL: [f64; 12] = [3.0, 2.0, 1.2, 1.3, 1.4, 0.0, 2.4, 1.4, 1.3, 1.3, 1.1, 0.9];
    let interval = ((to.root + 12 - from.root) % 12) as usize;
    let mut cost = BY_INTERVAL[interval];
    if from == to {
        cost += 5.0;
    }
    let from_dominant = from.q().dominant;
    if from_dominant && interval == 5 {
        cost -= 0.8;
    }
    if from_dominant && interval == 11 {
        cost -= 0.6;
    }
    if from_dominant && to.q().dominant && interval == 6 {
        cost -= 1.0;
    }
    if matches!(from.quality, M7 | M7B5) && to.q().dominant && interval == 5 {
        cost -= 0.6;
    }
    cost + to.q().rarity
}

/// How many of the chord's tones fall outside the key, lightened for a dominant whose resolution
/// is in the key, a secondary dominant or a tritone substitute.
pub fn key_misfit(chord: Chord, key: Key) -> f64 {
    let outside = (0..4).filter(|&i| !key.contains(chord.tone(i))).count() as f64;
    // The plain dominant is the one that resolves; sus and augmented ones less so.
    let lightened = if chord.quality == 4 { 1.0 } else { 0.6 };
    if chord.q().dominant && key.contains((chord.root + 5) % 12) {
        outside * (1.0 - 0.65 * lightened)
    } else if chord.q().dominant && key.contains((chord.root + 11) % 12) {
        outside * (1.0 - 0.45 * lightened)
    } else {
        outside
    }
}

/// The lowest the lower note of each interval within an octave may sit before it turns to mud,
/// as arrangers keep them: a minor second's lower note at E3 or above, a fifth's at Bb1.
const LOW_INTERVAL_LIMITS: [u8; 12] = [0, 52, 51, 48, 46, 45, 46, 34, 43, 41, 41, 41];

pub fn clear_enough(low: u8, high: u8) -> bool {
    match high.checked_sub(low) {
        None | Some(0) => false,
        Some(i) if i >= 12 => true,
        Some(i) => low >= LOW_INTERVAL_LIMITS[i as usize],
    }
}

/// Krumhansl and Kessler's key profiles: how well each pitch class, counted from the tonic, is
/// heard to belong to a major or minor key.
const KK_MAJOR: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
const KK_MINOR: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];

/// The correlation of a pitch class histogram with a key's profile, -1 to 1.
pub fn key_correlation(histogram: &[f64; 12], key: Key) -> f64 {
    let profile = if key.minor { &KK_MINOR } else { &KK_MAJOR };
    let p: Vec<f64> = (0..12).map(|i| profile[(i + 12 - key.tonic as usize) % 12]).collect();
    let mean_h = histogram.iter().sum::<f64>() / 12.0;
    let mean_p = p.iter().sum::<f64>() / 12.0;
    let (mut num, mut dh, mut dp) = (0.0, 0.0, 0.0);
    for i in 0..12 {
        let a = histogram[i] - mean_h;
        let b = p[i] - mean_p;
        num += a * b;
        dh += a * a;
        dp += b * b;
    }
    if dh <= 0.0 { 0.0 } else { num / (dh * dp).sqrt() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_c_major_scale_is_heard_as_c_major() {
        let mut h = [0.0; 12];
        for s in MAJOR_SCALE {
            h[s as usize] = 1.0;
        }
        h[0] = 2.0;
        let best = Key::all().max_by(|a, b| key_correlation(&h, *a).total_cmp(&key_correlation(&h, *b))).unwrap();
        assert_eq!(best, Key { tonic: 0, minor: false });
    }

    #[test]
    fn keys_are_measured_round_the_circle_of_fifths() {
        let c = Key { tonic: 0, minor: false };
        assert_eq!(c.distance(&Key { tonic: 7, minor: false }), 1);
        assert_eq!(c.distance(&Key { tonic: 6, minor: false }), 6);
        assert_eq!(c.distance(&Key { tonic: 9, minor: true }), 1);
        assert_eq!(c.distance(&Key { tonic: 1, minor: false }), 5);
    }

    #[test]
    fn low_thirds_are_mud() {
        assert!(!clear_enough(40, 44));
        assert!(clear_enough(48, 52));
        assert!(clear_enough(34, 41));
        assert!(clear_enough(30, 42));
    }
}
