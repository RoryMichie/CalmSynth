//! What the wavetable oscillator's unison and the sampler's share: how the copies are placed
//! between the channels.

/// How a unison's copies are placed between the channels (Rory, 5 October 2026).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpreadMode {
    /// Vital's: every copy on its own side, and the spread narrowing the two sides together.
    Sides,
    /// Serum's: the copies spaced evenly from one side to the other, the most detuned outermost,
    /// and the spread narrowing each pair by its own place.
    Spaced,
}

/// The spread modes in the order of [`crate::settings::options::SPREAD_MODES`].
pub const SPREAD_MODES_IN_ORDER: [SpreadMode; 2] = [SpreadMode::Sides, SpreadMode::Spaced];

impl SpreadMode {
    /// Whether `copies` are spaced, rather than set on the sides. Up to three copies the two
    /// modes place them alike: two are one on each side, and three one on each side and one in
    /// the middle; so they are worked as Vital's, which costs less.
    pub fn spaces(self, copies: usize) -> bool {
        self == SpreadMode::Spaced && copies > 3
    }
}

/// How far out each pair of `copies` is placed, spaced, as a share of the spread: pair p of an
/// even number at (2p + 1) / (copies - 1), of an odd at 2p / (copies - 1), so that the copies
/// are evenly apart, as the detune's t is before its curve. The middle copy of an odd number,
/// a pair of lanes alike in all but the stereo of the pitch and phase, keeps that stereo as far
/// as the spread does, as Vital's does: it is at 1.
pub fn places(copies: usize) -> [f32; 8] {
    let bump = if copies % 2 == 0 { 1 } else { 0 };
    std::array::from_fn(|pair| {
        if bump == 0 && pair == 0 {
            1.0
        } else {
            (2 * pair + bump) as f32 / (copies.max(2) - 1) as f32
        }
    })
}
