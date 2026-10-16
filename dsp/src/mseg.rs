//! The curves of an MSEG's segments, and what a point where two segments meet is corrected by.
//!
//! A segment goes from one level to the next, and its curve says how: a share of the way, 0 at
//! the segment's start and 1 at its end, for every share of its time. The names are REAPER's
//! for the shapes of an envelope's points, where it has them.

/// How many steps a formula's table has: it is the formula at `TABLE + 1` places, evenly from
/// the start of the segment to its end, and read by a straight line between two of them.
pub const TABLE: usize = 1024;

/// The fewest and most treads a staircase has.
pub const FEWEST_STEPS: u32 = 2;
pub const MOST_STEPS: u32 = 64;

/// How a segment goes from its level to the next point's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve<'a> {
    /// The level held until the next point, and a jump there.
    Square,
    /// A straight line.
    Linear,
    /// Most of the way at once, then easing in: 1 - (1 - t)^3.
    FastStart,
    /// Little at first, then all at once: t^3.
    FastEnd,
    /// Eased at both ends, with no corner where it meets its neighbours: t^2 (3 - 2t).
    SlowStartEnd,
    /// Bent, by how far of the way it has gone at half its time, from 0 to 1: a half is a
    /// straight line, less starts slowly and more starts fast. It is the envelope's curve,
    /// (e^(kt) - 1) / (e^k - 1) with k = 2 ln((1 - h) / h), at t = 1/2 exactly h, but that its
    /// halfway is always the share of the way gone, whichever way the segment goes, where an
    /// envelope's falling stage takes it as the level left.
    Curved(Bend),
    /// A staircase of so many treads, each as long as the others, the first at the segment's
    /// own level and a last jump to the next point's.
    Steps(u32),
    /// A formula of t, made into a table of [`TABLE`] + 1 values when it was typed.
    Formula(&'a [f32]),
}

/// A curve where it meets its neighbours: the share of the way it starts and ends at, and its
/// slope at each, in shares of the way for each share of its time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ends {
    pub first: f64,
    pub last: f64,
    pub slope_first: f64,
    pub slope_last: f64,
}

/// How a curved segment is bent, worked out from its halfway once and kept, as it takes a
/// logarithm and an exponential that a sample should not pay for: k, e^k - 1, and one over
/// that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    k: f64,
    span: f64,
    inverse: f64,
}

impl Bend {
    /// No bend: a straight line, as a halfway of a half is.
    pub const STRAIGHT: Self = Self {
        k: 0.0,
        span: 1.0,
        inverse: 1.0,
    };

    /// The bend of a segment whose share halfway through is `halfway`, held within 0.001 of
    /// either end; a half, or what is not a number, is a straight line.
    pub fn new(halfway: f64) -> Self {
        let h = if halfway.is_nan() {
            0.5
        } else {
            halfway.clamp(0.001, 0.999)
        };
        let k = 2.0 * libm::log((1.0 - h) / h);
        if k.abs() < 1e-6 {
            Self::STRAIGHT
        } else {
            let span = libm::expm1(k);
            Self {
                k,
                span,
                inverse: 1.0 / span,
            }
        }
    }

    /// Whether it is no bend at all.
    fn straight(&self) -> bool {
        self.k == 0.0
    }
}

/// e^x - 1, quickly and the same on every machine, to within 2e-9 of itself: near nothing by
/// its own series, where taking 1 from e^x would lose what matters, and elsewhere by the
/// pitch's [`exp2`](crate::pitch::exp2). A curved segment asks for it every sample (benchmarked
/// by render/benches/mseg.rs).
#[inline]
fn expm1(x: f64) -> f64 {
    if x.abs() < 0.5 {
        // The series to the 12th power, whose next term is below 2e-13 of x here.
        let mut sum = 1.0 / 479_001_600.0;
        for inverse in [
            1.0 / 39_916_800.0,
            1.0 / 3_628_800.0,
            1.0 / 362_880.0,
            1.0 / 40_320.0,
            1.0 / 5_040.0,
            1.0 / 720.0,
            1.0 / 120.0,
            1.0 / 24.0,
            1.0 / 6.0,
            0.5,
            1.0,
        ] {
            sum = sum * x + inverse;
        }
        sum * x
    } else {
        crate::pitch::exp2(x * std::f64::consts::LOG2_E) - 1.0
    }
}

impl Curve<'_> {
    /// The share of the way at `t`, a share of the segment's time from 0 to 1.
    pub fn at(&self, t: f64) -> f64 {
        match *self {
            Self::Square => 0.0,
            Self::Linear => t,
            Self::FastStart => {
                let left = 1.0 - t;
                1.0 - left * left * left
            }
            Self::FastEnd => t * t * t,
            Self::SlowStartEnd => t * t * (3.0 - 2.0 * t),
            Self::Curved(bend) => {
                if bend.straight() {
                    t
                } else {
                    expm1(bend.k * t) * bend.inverse
                }
            }
            Self::Steps(steps) => {
                let steps = f64::from(steps.clamp(FEWEST_STEPS, MOST_STEPS));
                libm::floor(t * steps).min(steps - 1.0) / steps
            }
            Self::Formula(table) => {
                let Some(last) = table.len().checked_sub(1).filter(|&last| last > 0) else {
                    return t;
                };
                let place = t.clamp(0.0, 1.0) * last as f64;
                let below = (place as usize).min(last - 1);
                let (a, b) = (f64::from(table[below]), f64::from(table[below + 1]));
                a + (b - a) * (place - below as f64)
            }
        }
    }

    /// Where the curve starts and ends, and how steeply.
    pub fn ends(&self) -> Ends {
        let ends = |first, last, slope_first, slope_last| Ends {
            first,
            last,
            slope_first,
            slope_last,
        };
        match *self {
            Self::Square => ends(0.0, 0.0, 0.0, 0.0),
            Self::Linear => ends(0.0, 1.0, 1.0, 1.0),
            Self::FastStart => ends(0.0, 1.0, 3.0, 0.0),
            Self::FastEnd => ends(0.0, 1.0, 0.0, 3.0),
            Self::SlowStartEnd => ends(0.0, 1.0, 0.0, 0.0),
            Self::Curved(bend) => {
                if bend.straight() {
                    ends(0.0, 1.0, 1.0, 1.0)
                } else {
                    // e^k is the span and 1.
                    ends(0.0, 1.0, bend.k / bend.span, bend.k * (bend.span + 1.0) / bend.span)
                }
            }
            Self::Steps(steps) => {
                let steps = f64::from(steps.clamp(FEWEST_STEPS, MOST_STEPS));
                ends(0.0, (steps - 1.0) / steps, 0.0, 0.0)
            }
            Self::Formula(table) => {
                let Some(last) = table.len().checked_sub(1).filter(|&last| last > 0) else {
                    return ends(0.0, 1.0, 1.0, 1.0);
                };
                let value = |n: usize| f64::from(table[n]);
                ends(
                    value(0),
                    value(last),
                    (value(1) - value(0)) * last as f64,
                    (value(last) - value(last - 1)) * last as f64,
                )
            }
        }
    }
}

/// What a point adds to the sample `apart` samples from it, before it or after, less than one
/// sample away: the wave jumps by `jump` there, and its slope, a sample, rises by `corner`. A
/// jump is corrected by polyBLEP and a corner by its integral, polyBLAMP, as the VA
/// oscillator's are, each over the one sample either side.
#[inline]
pub fn correction(apart: f64, after: bool, jump: f64, corner: f64) -> f64 {
    let near = 1.0 - apart;
    let step = 0.5 * jump * near * near;
    let bend = corner * near * near * near / 6.0;
    if after { bend - step } else { bend + step }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every() -> [Curve<'static>; 9] {
        [
            Curve::Square,
            Curve::Linear,
            Curve::FastStart,
            Curve::FastEnd,
            Curve::SlowStartEnd,
            Curve::Curved(Bend::new(0.2)),
            Curve::Curved(Bend::new(0.5)),
            Curve::Curved(Bend::new(0.9)),
            Curve::Steps(4),
        ]
    }

    #[test]
    fn every_curve_starts_and_ends_where_its_ends_say() {
        for curve in every() {
            let ends = curve.ends();
            assert!((curve.at(0.0) - ends.first).abs() < 1e-12, "{curve:?}");
            assert!((curve.at(1.0 - 1e-9) - ends.last).abs() < 1e-6, "{curve:?}");
        }
    }

    #[test]
    fn every_curves_slopes_are_its_slopes() {
        let h = 1e-6;
        for curve in every() {
            let ends = curve.ends();
            let first = (curve.at(h) - curve.at(0.0)) / h;
            let last = (curve.at(1.0 - h) - curve.at(1.0 - 2.0 * h)) / h;
            assert!((first - ends.slope_first).abs() < 1e-3, "{curve:?}: {first}");
            assert!((last - ends.slope_last).abs() < 1e-3, "{curve:?}: {last}");
        }
    }

    #[test]
    fn the_quick_exponential_is_the_exponential() {
        for n in -14_000..=14_000 {
            let x = f64::from(n) * 0.001;
            let (quick, exact) = (expm1(x), libm::expm1(x));
            assert!((quick - exact).abs() <= 2e-9 * exact.abs(), "{x}: {quick} is not {exact}");
        }
    }

    #[test]
    fn a_curved_segment_is_at_its_halfway_halfway_through() {
        for halfway in [0.1, 0.25, 0.5, 0.75, 0.9] {
            let at = Curve::Curved(Bend::new(halfway)).at(0.5);
            assert!((at - halfway).abs() < 1e-9, "{halfway}: {at}");
        }
    }

    #[test]
    fn the_shapes_are_as_they_are_named() {
        assert_eq!(Curve::Square.at(0.99), 0.0);
        assert_eq!(Curve::Linear.at(0.25), 0.25);
        // Fast start is most of the way early; fast end is its mirror; slow start/end is slow at
        // both and halfway in the middle.
        assert!(Curve::FastStart.at(0.25) > 0.5);
        assert!(Curve::FastEnd.at(0.75) < 0.5);
        assert!((Curve::FastStart.at(0.3) - (1.0 - Curve::FastEnd.at(0.7))).abs() < 1e-12);
        assert!(Curve::SlowStartEnd.at(0.1) < 0.05 && Curve::SlowStartEnd.at(0.9) > 0.95);
        assert_eq!(Curve::SlowStartEnd.at(0.5), 0.5);
    }

    #[test]
    fn a_staircase_has_its_treads() {
        let stairs = Curve::Steps(4);
        for (t, share) in [(0.0, 0.0), (0.24, 0.0), (0.26, 0.25), (0.5, 0.5), (0.99, 0.75)] {
            assert_eq!(stairs.at(t), share, "{t}");
        }
    }

    #[test]
    fn a_formulas_table_is_read_by_straight_lines() {
        let table = [0.0f32, 1.0, 0.0];
        let curve = Curve::Formula(&table);
        assert_eq!(curve.at(0.25), 0.5);
        assert_eq!(curve.at(0.5), 1.0);
        assert_eq!(curve.at(1.0), 0.0);
        let ends = curve.ends();
        assert_eq!((ends.first, ends.last, ends.slope_first, ends.slope_last), (0.0, 0.0, 2.0, -2.0));
    }

    #[test]
    fn a_jump_is_met_halfway_from_both_sides() {
        // A jump of 2 upward: just before it the sample is raised by half the jump, and just
        // after it lowered by as much, so that both sides meet in the middle.
        assert_eq!(correction(0.0, false, 2.0, 0.0), 1.0);
        assert_eq!(correction(0.0, true, 2.0, 0.0), -1.0);
        assert_eq!(correction(1.0, true, 2.0, 0.0), 0.0);
        // A corner is the same from both sides.
        assert_eq!(correction(0.25, false, 0.0, 6.0), correction(0.25, true, 0.0, 6.0));
    }
}
