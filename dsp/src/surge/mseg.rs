//! Surge XT's MSEG, the drawn shape its LFO plays as its MSEG shape, ported from Surge's
//! MSEGModulationHelper.cpp (`valueAt`, `timeToSegment`, `rebuildCache`, and the editing helpers
//! the module uses) and the `MSEGStorage` of SurgeStorage.h. It is its own data structure, as
//! Surge has it, and not CalmSynth's MSEG (dsp/src/mseg.rs), whose curves and timing differ.
//!
//! An MSEG is a run of segments, each with a duration in the LFO's phase (1 is one cycle of the
//! LFO's rate), a starting level `v0` from -1 to 1, a type, and a control point: a value `cpv`
//! from -1 to 1 and, for the types that use it, a time `cpduration` from 0 to 1 along the
//! segment. A segment ends at the next one's start, `nv1`; the last ends at its own `nv1` where
//! the endpoint is free, or at the first segment's start where it is locked. In envelope edit mode
//! the durations add up to whatever they do; in LFO edit mode the whole is one cycle.
//!
//! ```text
//! up = whole phase + fraction                      (cycles since the attack)
//! oneshot (envelope mode) past the end      -> the last segment's end level
//! gated loop, released                      -> on from the loop's end, from where it was
//! otherwise, the segment at up              -> by its type, in loops between the loop points
//! ```
//!
//! Each type is Surge's, curve for curve: linear (bent by the control value as an exponential
//! (e^(ax) - 1) / (e^a - 1) through the control at halfway, and by the deform as the LFO's bend3);
//! the S-curve (two such halves mirrored); the quadratic Bezier (its on-curve control point turned
//! into the Bezier's, the deform a power of the parameter); bump (a Gaussian about halfway,
//! narrowed by the deform); sine, sawtooth, triangle, and square (a number of cycles set
//! exponentially by the control value, from 0 to 100 extra, the square's width the deform);
//! stairs and smooth stairs (2 to 102 treads); hold; brownian (a bridge from start to end with
//! random steps, the control value its roughness and, below 0, its quantising); and the ratchets of
//! 1 to 8 strikes, each an exponential charge from the line through the control point. Every result
//! is held to -1 to 1.
//!
//! Where it differs from Surge:
//!
//! * The brownian segment's random steps come from a xorshift stream of the LFO's own
//!   ([`Random`]) where Surge draws from `std::minstd_rand` seeded by the system; so a brownian
//!   wanders as Surge's does without being the same wander.
//! * A loop whose start is the last point (Surge's `loop_start == n_activeSegments`) starts from
//!   the MSEG's end; Surge reads its cache one past the last segment there, whatever it held.
//! * Single-precision functions are libm's; where Surge mixes `float` and `double` the same
//!   precisions are used here, so values agree to float rounding.
//!
//! Tested below: each type's curve at known places against Surge's formulas, the loop points,
//! oneshot and gated release, the LFO edit mode's single cycle, and the editing helpers.

use super::common::Random;

/// The most segments an MSEG has, Surge's `max_msegs`.
pub const MOST_SEGMENTS: usize = 256;

/// Surge's sentinel for a loop point not set, meaning the whole MSEG.
pub const LOOP_POINT_UNSET: i32 = -13214;

/// A segment's type, with Surge's numbers (they are streamed in its patches).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentType {
    Linear = 1,
    QuadBezier = 2,
    SCurve = 3,
    Sine = 4,
    Stairs = 5,
    Brownian = 6,
    Square = 7,
    Triangle = 8,
    Hold = 9,
    Sawtooth = 10,
    /// Surge's old Spike, retired; it plays as nothing, the segment's start held.
    None = 11,
    Bump = 12,
    SmoothStairs = 13,
    Ratchet1 = 14,
    Ratchet2 = 15,
    Ratchet3 = 16,
    Ratchet4 = 17,
    Ratchet5 = 18,
    Ratchet6 = 19,
    Ratchet7 = 20,
    Ratchet8 = 21,
}

impl SegmentType {
    /// Every type a player may choose, in the order of Surge's menu of them.
    pub const CHOOSABLE: [Self; 20] = [
        Self::Hold,
        Self::Linear,
        Self::SCurve,
        Self::QuadBezier,
        Self::Bump,
        Self::Stairs,
        Self::SmoothStairs,
        Self::Brownian,
        Self::Sine,
        Self::Triangle,
        Self::Sawtooth,
        Self::Square,
        Self::Ratchet1,
        Self::Ratchet2,
        Self::Ratchet3,
        Self::Ratchet4,
        Self::Ratchet5,
        Self::Ratchet6,
        Self::Ratchet7,
        Self::Ratchet8,
    ];

    /// The type of Surge's number, or none for a number it does not have.
    pub fn from_surge(number: i32) -> Option<Self> {
        Self::CHOOSABLE.iter().copied().chain([Self::None]).find(|kind| *kind as i32 == number)
    }

    /// Whether it uses the control point's time as well as its value.
    pub fn uses_control_time(self) -> bool {
        matches!(self, Self::QuadBezier | Self::Brownian) || self.ratchets().is_some()
    }

    /// Whether it uses the control point's value.
    pub fn uses_control_value(self) -> bool {
        !matches!(self, Self::Hold | Self::None)
    }

    /// How many strikes, for a ratchet.
    pub fn ratchets(self) -> Option<i32> {
        let n = self as i32 - Self::Ratchet1 as i32 + 1;
        (1..=8).contains(&n).then_some(n)
    }
}

/// One segment, Surge's `MSEGStorage::segment` without what only its editor uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    /// In cycles of the LFO.
    pub duration: f32,
    pub v0: f32,
    /// Where it ends: the next segment's start, set by [`Mseg::rebuild_cache`]; the last
    /// segment's own where the endpoint is free.
    pub nv1: f32,
    /// The control point's time along the segment, 0 to 1, and its value, -1 to 1.
    pub cpduration: f32,
    pub cpv: f32,
    pub kind: SegmentType,
    pub use_deform: bool,
    pub invert_deform: bool,
    pub retrigger_feg: bool,
    pub retrigger_aeg: bool,
}

impl Default for Segment {
    /// Surge's blank segment (`blankAllSegments`).
    fn default() -> Self {
        Self {
            duration: 0.0,
            v0: 0.0,
            nv1: 0.0,
            cpduration: 0.5,
            cpv: 0.0,
            kind: SegmentType::Linear,
            use_deform: true,
            invert_deform: false,
            retrigger_feg: false,
            retrigger_aeg: false,
        }
    }
}

impl Segment {
    /// A linear segment of `duration` from `v0`, its control at `cpv`.
    pub fn linear(duration: f32, v0: f32, cpv: f32, cpduration: f32) -> Self {
        Self { duration, v0, cpv, cpduration, ..Self::default() }
    }
}

/// Whether the last segment ends where the first starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndpointMode {
    Locked = 1,
    Free = 2,
}

/// Envelope: durations as they are; LFO: one cycle in all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditMode {
    Envelope = 0,
    Lfo = 1,
}

/// How it plays through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopMode {
    /// Through once, then the last level.
    OneShot = 1,
    /// Round the loop points for good.
    Loop = 2,
    /// Round the loop points while the key is held; once released, on from the loop's end.
    GatedLoop = 3,
}

/// An MSEG: its segments and modes, and what Surge caches of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Mseg {
    pub segments: Vec<Segment>,
    pub endpoint: EndpointMode,
    pub edit: EditMode,
    pub loop_mode: LoopMode,
    /// The loop's start, a point from 0 (the first segment's start) to the count (the end),
    /// and its end, a segment from -1 (the first point) to the count less one, its end point;
    /// either may be [`LOOP_POINT_UNSET`], the whole MSEG.
    pub loop_start: i32,
    pub loop_end: i32,
    pub total_duration: f32,
    segment_start: Vec<f32>,
    segment_end: Vec<f32>,
    duration_to_loop_end: f32,
    duration_loop_start_to_loop_end: f32,
    /// How long it was, and where it ended, when last in envelope mode: Surge's
    /// `envelopeModeDuration` and `envelopeModeNV1`, which a return from LFO mode restores.
    envelope_duration: f32,
    envelope_nv1: f32,
}

/// What an MSEG remembers as it plays, Surge's `EvaluatorState`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EvaluatorState {
    last_eval: i32,
    last_output: f32,
    mseg_state: [f32; 3],
    pub released: bool,
    pub retrigger_feg: bool,
    pub retrigger_aeg: bool,
    has_triggered: bool,
    releasing: bool,
    release_start_phase: f64,
    time_along_segment: f64,
    release_start_value: f32,
    random: Random,
}

impl EvaluatorState {
    pub fn new(seed: u64) -> Self {
        Self {
            last_eval: -1,
            last_output: 0.0,
            mseg_state: [0.0; 3],
            released: false,
            retrigger_feg: false,
            retrigger_aeg: false,
            has_triggered: false,
            releasing: false,
            release_start_phase: 0.0,
            time_along_segment: 0.0,
            release_start_value: 0.0,
            random: Random::new(seed),
        }
    }

    /// As new, as Surge makes it afresh at each attack, its random stream going on.
    pub fn reset(&mut self) {
        *self = Self { random: self.random, ..Self::new(0) };
    }

    #[inline]
    fn uniform(&mut self) -> f32 {
        self.random.unit() * 2.0 - 1.0
    }
}

impl Mseg {
    /// An MSEG of these segments, its cache built.
    pub fn new(segments: Vec<Segment>, edit: EditMode, loop_mode: LoopMode, endpoint: EndpointMode) -> Self {
        let n = segments.len().clamp(1, MOST_SEGMENTS);
        let mut segments = segments;
        segments.resize(n, Segment::default());
        let mut mseg = Self {
            segments,
            endpoint,
            edit,
            loop_mode,
            loop_start: LOOP_POINT_UNSET,
            loop_end: LOOP_POINT_UNSET,
            total_duration: 0.0,
            segment_start: vec![0.0; n],
            segment_end: vec![0.0; n],
            duration_to_loop_end: 0.0,
            duration_loop_start_to_loop_end: 0.0,
            envelope_duration: -1.0,
            envelope_nv1: -2.0,
        };
        mseg.rebuild_cache();
        mseg
    }

    /// The same, looping between these points.
    pub fn looping(mut self, loop_start: i32, loop_end: i32) -> Self {
        self.loop_start = loop_start;
        self.loop_end = loop_end;
        self.rebuild_cache();
        self
    }

    /// Surge's MSEG for a voice LFO (`createInitVoiceMSEG`): up from 0 to 1, down to a half, a
    /// held half as its gated loop, and down to 0 once released, each a cycle long.
    pub fn init_voice() -> Self {
        let mut segments = [
            Segment::linear(1.0, 0.0, 0.8, 0.5),
            Segment::linear(1.0, 1.0, 0.8, 0.5),
            Segment::linear(1.0, 0.5, 0.5, 0.8),
            Segment::linear(1.0, 0.5, 0.5, 0.8),
        ];
        segments[3].nv1 = 0.0;
        Self::new(segments.to_vec(), EditMode::Envelope, LoopMode::GatedLoop, EndpointMode::Free).looping(2, 2)
    }

    /// Surge's MSEG for a scene LFO (`createInitSceneMSEG`): a triangle, one cycle of four
    /// quarters, the falling ones with their deform inverted.
    pub fn init_scene() -> Self {
        let mut segments: Vec<Segment> =
            [0.0, 1.0, 0.0, -1.0].iter().map(|&v0| Segment::linear(0.25, v0, 0.0, 0.5)).collect();
        segments[1].invert_deform = true;
        segments[3].invert_deform = true;
        // The endpoint is as Surge's storage begins, free, its end level 0.
        Self::new(segments, EditMode::Lfo, LoopMode::Loop, EndpointMode::Free).looping(0, 3)
    }

    /// How many segments.
    pub fn count(&self) -> usize {
        self.segments.len()
    }

    /// Where segment `k` starts, in cycles.
    pub fn segment_start(&self, k: usize) -> f32 {
        self.segment_start[k]
    }

    /// Surge's `rebuildCache`: each segment's end linked to the next one's start, the starts
    /// and ends added up, the control points held in range, and the loop's spans.
    pub fn rebuild_cache(&mut self) {
        let n = self.segments.len();
        for seg in &mut self.segments {
            if !seg.v0.is_finite() {
                seg.v0 = 0.0;
            }
            if !seg.cpv.is_finite() {
                seg.cpv = 0.0;
            }
            if !seg.duration.is_finite() {
                seg.duration = 0.1;
            }
            if !seg.cpduration.is_finite() {
                seg.cpduration = 0.6;
            }
            if !seg.nv1.is_finite() {
                seg.nv1 = 0.0;
            }
        }
        if self.loop_start != LOOP_POINT_UNSET && (self.loop_start > n as i32 || self.loop_start < 0) {
            self.loop_start = LOOP_POINT_UNSET;
        }
        if self.loop_end != LOOP_POINT_UNSET && (self.loop_end > n as i32 - 1 || self.loop_end < -1) {
            self.loop_end = LOOP_POINT_UNSET;
        }
        let mut total = 0.0f32;
        for i in 0..n {
            self.segment_start[i] = total;
            total += self.segments[i].duration;
            self.segment_end[i] = total;
            if i + 1 >= n {
                if self.endpoint == EndpointMode::Locked {
                    self.segments[i].nv1 = self.segments[0].v0;
                }
            } else {
                self.segments[i].nv1 = self.segments[i + 1].v0;
            }
        }
        self.total_duration = total;
        if self.edit == EditMode::Envelope {
            self.envelope_duration = total;
            self.envelope_nv1 = self.segments[n - 1].nv1;
        }
        if self.edit == EditMode::Lfo && total != 1.0 {
            self.total_duration = 1.0;
            self.segment_end[n - 1] = 1.0;
        }
        for seg in &mut self.segments {
            seg.cpduration = seg.cpduration.clamp(0.0, 1.0);
            seg.cpv = seg.cpv.clamp(-1.0, 1.0);
        }
        self.duration_to_loop_end = match self.loop_end {
            LOOP_POINT_UNSET => self.total_duration,
            -1 => 0.0,
            e => self.segment_end[e as usize],
        };
        let le = match self.loop_end {
            LOOP_POINT_UNSET => n as i32 - 1,
            e => e,
        };
        let ls = if self.loop_start == LOOP_POINT_UNSET { 0 } else { self.loop_start };
        let loop_end_time = if le < 0 { 0.0 } else { self.segment_end[le as usize] };
        self.duration_loop_start_to_loop_end = loop_end_time - self.loop_start_time(ls);
    }

    /// Where loop start point `ls` is, in cycles: the MSEG's end for the point after the last.
    fn loop_start_time(&self, ls: i32) -> f32 {
        if ls as usize >= self.segments.len() { self.total_duration } else { self.segment_start[ls as usize] }
    }

    /// Surge's `timeToSegment`: the segment at `t` cycles and how far along it, looping between
    /// the loop points unless `ignore_loops`, when the whole MSEG goes round.
    pub fn time_to_segment(&self, mut t: f64, ignore_loops: bool) -> (i32, f32) {
        let n = self.segments.len();
        if ignore_loops {
            if t >= f64::from(self.total_duration) {
                let nup = t / f64::from(self.total_duration);
                t -= f64::from((nup as i32) as f32 * self.total_duration);
                if t < 0.0 {
                    t += f64::from(self.total_duration);
                }
            }
            for i in 0..n {
                if t >= f64::from(self.segment_start[i]) && t < f64::from(self.segment_end[i]) {
                    return (i as i32, (t - f64::from(self.segment_start[i])) as f32);
                }
            }
            return (-1, 0.0);
        }
        if t <= f64::from(self.duration_to_loop_end) {
            for i in 0..n {
                if t >= f64::from(self.segment_start[i]) && t <= f64::from(self.segment_end[i]) {
                    return (i as i32, (t - f64::from(self.segment_start[i])) as f32);
                }
            }
        } else if self.loop_start != LOOP_POINT_UNSET
            && self.loop_end != LOOP_POINT_UNSET
            && self.loop_start > self.loop_end
        {
            if self.loop_end < 0 {
                return (0, 0.0);
            }
            let idx = self.loop_end;
            return (idx, self.segments[idx as usize].duration);
        } else {
            if self.duration_loop_start_to_loop_end <= 0.0 {
                return (0, 0.0);
            }
            let ls = if self.loop_start == LOOP_POINT_UNSET { 0 } else { self.loop_start };
            let mut nt = t - f64::from(self.duration_to_loop_end);
            let nup = nt / f64::from(self.duration_loop_start_to_loop_end);
            nt -= f64::from((nup as i32) as f32 * self.duration_loop_start_to_loop_end);
            if nt < 0.0 {
                nt += f64::from(self.duration_loop_start_to_loop_end);
            }
            nt += f64::from(self.loop_start_time(ls));
            for i in 0..n {
                if nt >= f64::from(self.segment_start[i]) && nt <= f64::from(self.segment_end[i]) {
                    return (i as i32, (nt - f64::from(self.segment_start[i])) as f32);
                }
            }
        }
        (0, 0.0)
    }

    /// Surge's `valueAt`: the MSEG's level at `ip + fup` cycles, the LFO's deform `df`.
    pub fn value_at(&self, ip: i32, fup: f32, df: f32, es: &mut EvaluatorState, force_one_shot: bool) -> f32 {
        let n = self.segments.len();
        es.has_triggered = false;
        es.retrigger_feg = false;
        es.retrigger_aeg = false;
        let up = f64::from(ip) + f64::from(fup);
        if up >= f64::from(self.total_duration)
            && (self.loop_mode == LoopMode::OneShot || force_one_shot)
            && self.edit != EditMode::Lfo
        {
            return self.segments[n - 1].nv1;
        }
        let mut df = if df.is_finite() { df.clamp(-1.0, 1.0) } else { 0.0 };
        if !es.releasing && es.released {
            es.release_start_phase = up;
            es.release_start_value = es.last_output;
            es.releasing = true;
        }
        let idx: usize;
        let time_along: f32;
        if !es.releasing || self.loop_mode != LoopMode::GatedLoop {
            let ignore = force_one_shot || self.loop_mode == LoopMode::OneShot || self.edit == EditMode::Lfo;
            let (i, along) = self.time_to_segment(up, ignore);
            if i < 0 || i as usize >= n {
                return 0.0;
            }
            idx = i as usize;
            time_along = along;
        } else {
            if self.loop_end == LOOP_POINT_UNSET || self.loop_end >= n as i32 - 1 || self.loop_end < 0 {
                return es.release_start_value;
            }
            if es.release_start_phase == up {
                idx = (self.loop_end + 1) as usize;
                time_along = 0.0;
            } else {
                let adjusted = up - es.release_start_phase + f64::from(self.segment_end[self.loop_end as usize]);
                let found = (0..n).find(|&ai| {
                    f64::from(self.segment_start[ai]) <= adjusted && f64::from(self.segment_end[ai]) > adjusted
                });
                let Some(found) = found else {
                    return self.segments[n - 1].nv1;
                };
                idx = found;
                time_along = (adjusted - f64::from(self.segment_start[idx])) as f32;
            }
        }
        if f64::from(time_along) < es.time_along_segment {
            es.has_triggered = true;
        }
        let r = self.segments[idx];
        let mut seg_init = false;
        if idx as i32 != es.last_eval || es.has_triggered {
            seg_init = true;
            es.last_eval = idx as i32;
            es.retrigger_feg = r.retrigger_feg;
            es.retrigger_aeg = r.retrigger_aeg;
            es.has_triggered = false;
        }
        if !r.use_deform {
            df = 0.0;
        }
        if r.invert_deform {
            df = -df;
        }
        if r.duration <= 0.0 {
            return (r.v0 + r.nv1) * 0.5;
        }
        let mut lv0 = r.v0;
        let lv1 = r.nv1;
        let mut lcpv = r.cpv;
        if es.releasing
            && self.loop_mode == LoopMode::GatedLoop
            && self.loop_end != LOOP_POINT_UNSET
            && idx as i32 == if self.loop_end == -1 { 0 } else { self.loop_end + 1 }
        {
            lv0 = es.release_start_value;
            let cpratio = if r.nv1 != r.v0 { (r.cpv - r.v0) / (r.nv1 - r.v0) } else { 0.5 };
            lcpv = cpratio * (r.nv1 - lv0) + lv0;
        }
        if matches!(r.kind, SegmentType::Linear | SegmentType::SCurve) && lv0 == lv1 {
            es.time_along_segment = f64::from(time_along);
            es.last_output = lv0;
            return lv0;
        }
        let res = segment_value(&r, lv0, lv1, lcpv, time_along, df, es, seg_init);
        es.time_along_segment = f64::from(time_along);
        let res = res.clamp(-1.0, 1.0);
        es.last_output = res;
        res
    }

    /// The level halfway along segment `k`, its deform 0: where splitting it puts the new point.
    pub fn halfway_level(&self, k: usize) -> f32 {
        let r = self.segments[k];
        if r.duration <= 0.0 {
            return (r.v0 + r.nv1) * 0.5;
        }
        let mut es = EvaluatorState::new(k as u64);
        segment_value(&r, r.v0, r.nv1, r.cpv, 0.5 * r.duration, 0.0, &mut es, true).clamp(-1.0, 1.0)
    }

    /// Surge's `splitSegment` at the middle of segment `k`: two of the same type, each half as
    /// long, meeting at the level the curve has there.
    pub fn split(&mut self, k: usize) {
        if k >= self.segments.len() || self.segments.len() >= MOST_SEGMENTS {
            return;
        }
        let nv = self.halfway_level(k);
        let q = self.segments[k];
        self.insert_at(k + 1);
        self.segments[k].nv1 = nv;
        self.segments[k].duration = q.duration * 0.5;
        self.segments[k + 1] = Segment { v0: nv, nv1: q.nv1, duration: q.duration * 0.5, ..q };
        self.rebuild_cache();
    }

    /// Surge's `insertAtIndex`: a linear segment a quarter long at 0 made at `k`, the loop points
    /// after it moved along.
    fn insert_at(&mut self, k: usize) {
        let next = if k + 1 >= self.segments.len() { 0 } else { k };
        let cpv = self.segments.get(next).map_or(0.0, |s| s.v0) * 0.5;
        let n = self.segments.len() as i32;
        self.segments.insert(k, Segment { duration: 0.25, cpv, cpduration: 0.125, ..Segment::default() });
        self.segment_start.push(0.0);
        self.segment_end.push(0.0);
        if self.loop_start != LOOP_POINT_UNSET && self.loop_start >= k as i32 && self.loop_start != n {
            self.loop_start += 1;
        }
        if self.loop_end != LOOP_POINT_UNSET && self.loop_end >= 0 && self.loop_end >= k as i32 - 1 {
            self.loop_end += 1;
        }
    }

    /// Segment `k` taken out, as Surge's `unsplitSegment` joins a segment to the one before:
    /// the one before takes its duration and its end, so everything after keeps its time. The
    /// first, having none before it, is deleted as Surge's `deleteSegment` does, the rest moving
    /// up, the LFO edit mode's last segment growing to keep the cycle whole.
    pub fn remove(&mut self, k: usize) {
        let n = self.segments.len();
        if n <= 1 || k >= n {
            return;
        }
        if k > 0 {
            let removed = self.segments[k];
            self.segments[k - 1].duration += removed.duration;
            self.segments[k - 1].nv1 = removed.nv1;
        }
        self.segments.remove(k);
        self.segment_start.pop();
        self.segment_end.pop();
        if k == 0 && self.edit == EditMode::Lfo {
            let last = self.segments.len() - 1;
            let before: f32 = self.segments[..last].iter().map(|s| s.duration).sum();
            self.segments[last].duration = 1.0 - before;
        }
        if self.loop_start != LOOP_POINT_UNSET && self.loop_start > k as i32 && self.loop_start > 0 {
            self.loop_start -= 1;
        }
        if self.loop_end != LOOP_POINT_UNSET && self.loop_end >= 0 && self.loop_end >= k as i32 {
            self.loop_end -= 1;
        }
        self.rebuild_cache();
    }

    /// The same segments, `count` of them: new ones linear, a quarter long, from the last end
    /// level; in LFO edit mode the durations are scaled back to one cycle.
    pub fn resized(&self, count: usize) -> Self {
        let count = count.clamp(1, MOST_SEGMENTS);
        let mut segments = self.segments.clone();
        let last_end = segments.last().map_or(0.0, |s| s.nv1);
        while segments.len() < count {
            segments.push(Segment { duration: 0.25, v0: last_end, nv1: last_end, ..Segment::default() });
        }
        segments.truncate(count);
        if self.edit == EditMode::Lfo {
            let total: f32 = segments.iter().map(|s| s.duration).sum();
            if total > 0.0 {
                segments.iter_mut().for_each(|s| s.duration /= total);
            }
        }
        let mut resized = Self::new(segments, self.edit, self.loop_mode, self.endpoint);
        let n = count as i32;
        resized.loop_start =
            if self.loop_start == LOOP_POINT_UNSET { LOOP_POINT_UNSET } else { self.loop_start.min(n) };
        resized.loop_end = match self.loop_end {
            LOOP_POINT_UNSET => LOOP_POINT_UNSET,
            // A loop that ended at the end keeps doing so.
            e if e == self.segments.len() as i32 - 1 => n - 1,
            e => e.min(n - 1),
        };
        resized.rebuild_cache();
        resized
    }

    /// Surge's `modifyEditMode`: to LFO mode the durations are scaled to one cycle; back to
    /// envelope mode, to the length it had when it was last in envelope mode, and its end level
    /// as it was.
    pub fn with_edit_mode(&self, edit: EditMode) -> Self {
        let mut changed = self.clone();
        if edit == self.edit {
            return changed;
        }
        let mut target = 1.0f32;
        if self.edit == EditMode::Lfo && edit == EditMode::Envelope {
            if self.envelope_duration > 0.0 {
                target = self.envelope_duration;
            }
            if self.envelope_nv1 >= -1.0 {
                let last = changed.segments.len() - 1;
                changed.segments[last].nv1 = self.envelope_nv1;
            }
        }
        let ratio = if self.total_duration > 0.0 { target / self.total_duration } else { 1.0 };
        changed.segments.iter_mut().for_each(|s| s.duration *= ratio);
        changed.edit = edit;
        changed.rebuild_cache();
        changed
    }
}

/// One segment's curve at `time_along`, from `lv0` to `lv1`, the control value `lcpv` (moved for
/// a gated release); the switch of Surge's `valueAt`.
#[allow(clippy::too_many_arguments)]
fn segment_value(
    r: &Segment,
    lv0: f32,
    lv1: f32,
    lcpv: f32,
    time_along: f32,
    df: f32,
    es: &mut EvaluatorState,
    seg_init: bool,
) -> f32 {
    use std::f64::consts::PI;
    match r.kind {
        SegmentType::Hold | SegmentType::None => lv0,
        SegmentType::Linear | SegmentType::SCurve => {
            let frac = time_along / r.duration;
            eval_lin_and_scurve(frac, lv0, lv1, r.cpv, r.kind == SegmentType::SCurve, df)
        }
        SegmentType::QuadBezier => eval_bezier(time_along, r.duration, lv0, lv1, r.cpduration, lcpv, df),
        SegmentType::Bump => {
            let t = time_along / r.duration;
            let d = f64::from(-df) * 0.5 + 0.5;
            let deform = 20.0 + d * d * d * 500.0;
            let c = r.cpv;
            let g = libm::exp(-deform * f64::from(t - 0.5) * f64::from(t - 0.5));
            let l = (lv1 - lv0) * t + lv0;
            let q = c - (lv0 + lv1) * 0.5;
            (f64::from(l) + f64::from(q) * g) as f32
        }
        SegmentType::Sine | SegmentType::Sawtooth | SegmentType::Triangle | SegmentType::Square => {
            let pct = (r.cpv + 1.0) * 0.5;
            let scaled = (libm::expf(5.0 * pct) - 1.0) / (libm::expf(5.0) - 1.0);
            let steps = (scaled * 100.0) as i32;
            let frac = time_along / r.duration;
            let mut kernel = match r.kind {
                SegmentType::Sine => {
                    let mul = ((1 + 2 * steps) as f64 * PI) as f32;
                    libm::cosf(mul * frac)
                }
                SegmentType::Sawtooth => {
                    let phase = f64::from(steps + 1) * f64::from(frac);
                    (1.0 - 2.0 * (phase - f64::from(phase as i32))) as f32
                }
                SegmentType::Triangle => {
                    let phase = (0.5 + f64::from(steps)) * f64::from(frac);
                    let dphase = phase - f64::from(phase as i32);
                    (if dphase < 0.5 { 1.0 - 4.0 * dphase } else { 4.0 * (dphase - 0.5) - 1.0 }) as f32
                }
                _ => {
                    let tphase = (steps + 1) as f32 * frac;
                    let phase = tphase - (tphase as i32) as f32;
                    let pw = (df + 1.0) / 2.0;
                    if phase < pw { 1.0 } else { -1.0 }
                }
            };
            let a = -0.5 * df.clamp(-3.0, 3.0);
            kernel = kernel - a * kernel * kernel + a;
            kernel = kernel - a * kernel * kernel + a;
            (lv0 - lv1) * ((kernel + 1.0) * 0.5) + lv1
        }
        SegmentType::Stairs => {
            let pct = (f64::from(r.cpv) + 1.0) * 0.5;
            let scaled = (libm::exp(5.0 * pct) - 1.0) / (libm::exp(5.0) - 1.0);
            let steps = (scaled * 100.0) as i32 + 2;
            let mut frac =
                ((f64::from(steps) * f64::from(time_along) / f64::from(r.duration)) as i32) as f32 / (steps - 1) as f32;
            if df < 0.0 {
                frac = libm::pow(f64::from(frac), 1.0 + f64::from(df) * 0.7) as f32;
            }
            if df > 0.0 {
                frac = libm::pow(f64::from(frac), 1.0 + f64::from(df) * 3.0) as f32;
            }
            frac * lv1 + (1.0 - frac) * lv0
        }
        SegmentType::SmoothStairs => {
            let pct = (f64::from(r.cpv) + 1.0) * 0.5;
            let scaled = (libm::exp(5.0 * pct) - 1.0) / (libm::exp(5.0) - 1.0);
            let steps = f64::from((scaled * 100.0) as i32 + 2);
            let frac = f64::from(time_along / r.duration);
            let c = if df < 0.0 { 1.0 + f64::from(df) * 0.7 } else { 1.0 + f64::from(df) * 3.0 };
            let z = libm::pow(frac, c);
            let q = libm::floor(z * steps) / steps;
            let rr = (z - q) * steps;
            let b = rr * 2.0 - 1.0;
            let res = (b * b * b + 1.0) / (2.0 * steps) + q;
            (res * f64::from(lv1 - lv0) + f64::from(lv0)) as f32
        }
        SegmentType::Brownian => {
            const VAL: usize = 0;
            const LAST_TIME: usize = 1;
            const OUT: usize = 2;
            if seg_init {
                es.mseg_state[VAL] = lv0;
                es.mseg_state[OUT] = lv0;
                es.mseg_state[LAST_TIME] = 0.0;
            }
            let target = time_along / r.duration;
            if target >= 1.0 {
                lv1
            } else if target <= 0.0 {
                lv0
            } else if target <= es.mseg_state[LAST_TIME] {
                es.mseg_state[OUT]
            } else {
                // At least 0.0001 a step: never more than 10,000 steps a segment.
                let mut guard = 0;
                while es.mseg_state[LAST_TIME] < target && es.mseg_state[LAST_TIME] < 1.0 && guard < 20_000 {
                    guard += 1;
                    let ncd = r.cpduration;
                    let sdt = 0.2 * (1.0 - ncd) * (1.0 - ncd);
                    let dt = sdt.max(0.0001).min(1.0 - es.mseg_state[LAST_TIME]);
                    let lincoef = (lv1 - es.mseg_state[VAL]) / (1.0 - es.mseg_state[LAST_TIME]);
                    let randcoef = 0.1 * lcpv;
                    let uniform = es.uniform();
                    let linstp = es.mseg_state[VAL] + lincoef * dt;
                    let mut randup = randcoef;
                    let mut randdn = randcoef;
                    if linstp + randup > 1.0 {
                        randup = 1.0 - linstp;
                    } else if linstp - randdn < -1.0 {
                        randdn = linstp + 1.0;
                    }
                    let randadj = if uniform > 0.0 { randup * uniform } else { randdn * uniform };
                    es.mseg_state[VAL] += (lincoef * dt + randadj).clamp(-1.0, 1.0);
                    es.mseg_state[LAST_TIME] += dt;
                }
                es.mseg_state[OUT] = if lcpv < 0.0 {
                    let a = libm::floorf(-lcpv * 24.0) as i32 + 1;
                    libm::floorf(es.mseg_state[VAL] * a as f32) / a as f32
                } else {
                    es.mseg_state[VAL]
                };
                es.mseg_state[OUT] = es.mseg_state[OUT].clamp(-1.0, 1.0);
                es.mseg_state[OUT]
            }
        }
        _ => {
            let ratchets = r.kind.ratchets().unwrap_or(1);
            let frac = time_along / r.duration;
            let total = frac * ratchets as f32;
            let index = libm::floorf(total);
            let start_frac = index / ratchets as f32;
            let mut local = total - index;
            let cpx = r.cpduration.clamp(0.0001, 0.9999);
            let start_env = if start_frac < cpx {
                lv0 + (lcpv - lv0) * (start_frac / cpx)
            } else {
                lcpv + (lv1 - lcpv) * ((start_frac - cpx) / (1.0 - cpx))
            };
            // Surge's own: a fraction set to a level at the very end.
            if frac >= 1.0 {
                local = lv1;
            }
            let mut k = 3.0f32;
            if df < 0.0 {
                k += df.abs() * 9.0;
            } else if df > 0.0 {
                k -= df * 2.999;
            }
            let curve = (1.0 - libm::expf(-k * local)) / (1.0 - libm::expf(-k));
            start_env + (lv1 - start_env) * curve
        }
    }
}

/// Surge's `evalLinAndSCurve`.
fn eval_lin_and_scurve(mut frac: f32, v0: f32, v1: f32, cpv: f32, is_scurve: bool, df: f32) -> f32 {
    let mut mirrored = false;
    if is_scurve {
        if df.abs() > 1e-4 {
            let adf = df * 10.0;
            frac = (libm::expf(adf * frac) - 1.0) / (libm::expf(adf) - 1.0);
        }
        if frac > 0.5 {
            frac = 1.0 - (frac - 0.5) * 2.0;
            mirrored = true;
        } else {
            frac *= 2.0;
        }
    }
    let mut v = 0.5 * cpv + 0.5;
    let mut amul = 1.0f32;
    if v < 0.5 {
        amul = -1.0;
        v = 1.0 - v;
    }
    let disc = 1.0 - 4.0 * v * (1.0 - v);
    let mut a = 0.0f32;
    if v.abs() > 1e-3 {
        let q = ((1.0 - libm::sqrtf(disc)) / (2.0 * v)).clamp(0.00001, 1_000_000.0);
        a = amul * 2.0 * libm::logf(q);
    }
    let mut cpline = frac;
    if a.abs() > 1e-3 {
        cpline = (libm::expf(a * frac) - 1.0) / (libm::expf(a) - 1.0);
    }
    if !is_scurve {
        let dfa = -0.5 * df.clamp(-3.0, 3.0);
        let mut x = 2.0 * cpline - 1.0;
        x = x - dfa * x * x + dfa;
        x = x - dfa * x * x + dfa;
        cpline = 0.5 * (x + 1.0);
    } else if !mirrored {
        cpline *= 0.5;
    } else {
        cpline = 1.0 - 0.5 * cpline;
    }
    cpline * (v1 - v0) + v0
}

/// Surge's `evalBezier`.
fn eval_bezier(time_along: f32, duration: f32, v0: f32, v1: f32, cpdur: f32, cpv: f32, df: f32) -> f32 {
    let mut cpt = cpdur * duration;
    if (cpt - duration * 0.5).abs() < 1e-5 {
        cpt += 1e-4;
    }
    let tp = duration * 0.5;
    let vp = (v1 - v0) * 0.5 + v0;
    let px1 = tp + 2.0 * (cpt - tp);
    let py1 = vp + 2.0 * (cpv - vp);
    let a = duration - 2.0 * px1;
    let b = 2.0 * px1;
    let c = -time_along;
    let disc = b * b - 4.0 * a * c;
    if a == 0.0 || disc < 0.0 {
        return (time_along / duration) * v1 + (1.0 - time_along / duration) * v0;
    }
    let mut bt = (-b + libm::sqrtf(disc)) / (2.0 * a);
    if df < 0.0 {
        bt = libm::pow(f64::from(bt), 1.0 + f64::from(df) * 0.7) as f32;
    }
    if df > 0.0 {
        bt = libm::pow(f64::from(bt), 1.0 + f64::from(df) * 3.0) as f32;
    }
    (1.0 - bt) * (1.0 - bt) * v0 + 2.0 * (1.0 - bt) * bt * py1 + bt * bt * v1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(kind: SegmentType, v0: f32, v1: f32, cpv: f32) -> Mseg {
        let mut seg = Segment { kind, cpv, ..Segment::linear(1.0, v0, cpv, 0.5) };
        seg.nv1 = v1;
        Mseg::new(vec![seg], EditMode::Lfo, LoopMode::Loop, EndpointMode::Free)
    }

    fn at(mseg: &Mseg, t: f32, df: f32) -> f32 {
        let mut es = EvaluatorState::new(1);
        mseg.value_at(0, t, df, &mut es, false)
    }

    #[test]
    fn a_straight_line_goes_from_start_to_end() {
        let m = one(SegmentType::Linear, -1.0, 1.0, 0.0);
        for t in [0.0, 0.25, 0.5, 0.75] {
            assert!((at(&m, t, 0.0) - (2.0 * t - 1.0)).abs() < 1e-6, "{t}");
        }
    }

    #[test]
    fn a_linear_segments_control_value_bends_it_through_halfway() {
        // The control value is where the curve is at halfway, on -1 to 1 of the way.
        let m = one(SegmentType::Linear, 0.0, 1.0, 0.6);
        assert!((at(&m, 0.5, 0.0) - 0.8).abs() < 1e-4, "{}", at(&m, 0.5, 0.0));
        let m = one(SegmentType::Linear, 0.0, 1.0, -0.6);
        assert!((at(&m, 0.5, 0.0) - 0.2).abs() < 1e-4, "{}", at(&m, 0.5, 0.0));
    }

    #[test]
    fn a_linear_segments_deform_is_the_lfos_bend() {
        // bend3 twice on the line's -1 to 1: at the midpoint x = 0 goes to a, then a - a^3 + a.
        let m = one(SegmentType::Linear, 0.0, 1.0, 0.0);
        let df = 0.5f32;
        let a = -0.5 * df;
        let mut x = 0.0f32;
        x = x - a * x * x + a;
        x = x - a * x * x + a;
        assert!((at(&m, 0.5, df) - 0.5 * (x + 1.0)).abs() < 1e-6);
    }

    #[test]
    fn an_s_curve_is_two_mirrored_halves() {
        let m = one(SegmentType::SCurve, 0.0, 1.0, 0.0);
        assert!((at(&m, 0.25, 0.0) - 0.25).abs() < 1e-5);
        assert!((at(&m, 0.5, 0.0) - 0.5).abs() < 1e-5);
        let m = one(SegmentType::SCurve, 0.0, 1.0, 0.8);
        let low = at(&m, 0.2, 0.0);
        let high = at(&m, 0.8, 0.0);
        assert!((low + high - 1.0).abs() < 1e-5, "{low} {high}");
    }

    #[test]
    fn a_bezier_passes_through_its_control_point() {
        let mut m = one(SegmentType::QuadBezier, 0.0, 1.0, 0.9);
        m.segments[0].cpduration = 0.3;
        m.rebuild_cache();
        // The stored point is on the curve, at its own time.
        assert!((at(&m, 0.3, 0.0) - 0.9).abs() < 2e-3, "{}", at(&m, 0.3, 0.0));
    }

    #[test]
    fn a_bump_peaks_at_its_control_value() {
        let m = one(SegmentType::Bump, 0.0, 0.0, 0.7);
        assert!((at(&m, 0.5, 0.0) - 0.7).abs() < 1e-6);
        // At 0.25 the Gaussian of width 20 + 62.5 has fallen to e^(-82.5/16).
        let g = (-82.5f64 / 16.0).exp() as f32;
        assert!((at(&m, 0.25, 0.0) - 0.7 * g).abs() < 1e-5);
    }

    #[test]
    fn waves_start_at_the_start_and_cycle_by_the_control_value() {
        // A control value of -1 is no extra cycles: a sine's half cosine from start to end.
        let m = one(SegmentType::Sine, 1.0, -1.0, -1.0);
        assert!((at(&m, 0.0, 0.0) - 1.0).abs() < 1e-6);
        assert!(at(&m, 0.5, 0.0).abs() < 1e-6);
        let saw = one(SegmentType::Sawtooth, 1.0, -1.0, -1.0);
        assert!((at(&saw, 0.25, 0.0) - 0.5).abs() < 1e-6);
        let tri = one(SegmentType::Triangle, 1.0, -1.0, -1.0);
        assert!((at(&tri, 0.5, 0.0) - 0.0).abs() < 1e-6);
        let square = one(SegmentType::Square, 1.0, -1.0, -1.0);
        assert_eq!(at(&square, 0.4, 0.0), 1.0);
        assert_eq!(at(&square, 0.6, 0.0), -1.0);
        // The deform is the square's width: at 0.6 the first 80 % are high.
        assert_eq!(at(&square, 0.7, 0.6), 1.0);
        // A control value of 0 is (e^2.5 - 1) / (e^5 - 1) of 100, 7 extra cycles: the saw's
        // eighth of a cycle is at 0.0625.
        let saw = one(SegmentType::Sawtooth, 1.0, -1.0, 0.0);
        assert!((at(&saw, 0.0625 / 2.0, 0.0) - 0.5).abs() < 1e-5);
    }

    #[test]
    fn stairs_climb_in_treads() {
        // A control value of -1 is 2 treads: the start for the first half, the end for the second.
        let m = one(SegmentType::Stairs, 0.0, 1.0, -1.0);
        assert_eq!(at(&m, 0.3, 0.0), 0.0);
        assert_eq!(at(&m, 0.7, 0.0), 1.0);
        let smooth = one(SegmentType::SmoothStairs, 0.0, 1.0, -1.0);
        // Halfway between treads the cubic is at its middle: a quarter, then three quarters.
        assert!((at(&smooth, 0.25, 0.0) - 0.25).abs() < 1e-6);
        assert!((at(&smooth, 0.5, 0.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_hold_holds_its_start() {
        let m = one(SegmentType::Hold, 0.3, -1.0, 0.0);
        assert_eq!(at(&m, 0.9, 0.0), 0.3);
    }

    #[test]
    fn brownian_wanders_from_start_to_end_within_range() {
        let mut m = one(SegmentType::Brownian, -0.5, 0.5, 1.0);
        m.segments[0].cpduration = 0.9;
        m.rebuild_cache();
        let mut es = EvaluatorState::new(5);
        let mut last = 0.0;
        for k in 0..100 {
            let v = m.value_at(0, k as f32 / 100.0, 0.0, &mut es, false);
            assert!((-1.0..=1.0).contains(&v));
            last = v;
        }
        assert!(last.is_finite());
        // With no roughness it is the straight line.
        let calm = one(SegmentType::Brownian, -0.5, 0.5, 0.0);
        let mut es = EvaluatorState::new(5);
        for k in 1..10 {
            let t = k as f32 / 10.0;
            let v = calm.value_at(0, t, 0.0, &mut es, false);
            assert!((v - (-0.5 + t)).abs() < 0.05, "{t} {v}");
        }
    }

    #[test]
    fn a_ratchet_strikes_from_the_line_through_its_control_point() {
        let mut m = one(SegmentType::Ratchet2, 0.0, 1.0, 1.0);
        m.segments[0].cpduration = 0.0001;
        m.rebuild_cache();
        // Each strike begins on the line from the control point to the end, and charges towards
        // the end by (1 - e^(-3 x)) / (1 - e^-3).
        let curve = |x: f32| (1.0 - (-3.0 * x).exp()) / (1.0 - (-3.0f32).exp());
        assert!((at(&m, 0.0, 0.0) - 0.0).abs() < 1e-3);
        assert!((at(&m, 0.25, 0.0) - curve(0.5)).abs() < 1e-3);
        assert!((at(&m, 0.5, 0.0) - 1.0).abs() < 1e-3);
    }

    fn three() -> Mseg {
        let segments = vec![
            Segment::linear(1.0, 0.0, 0.0, 0.5),
            Segment::linear(1.0, 1.0, 0.0, 0.5),
            Segment { nv1: -1.0, ..Segment::linear(1.0, 0.5, 0.0, 0.5) },
        ];
        Mseg::new(segments, EditMode::Envelope, LoopMode::Loop, EndpointMode::Free)
    }

    #[test]
    fn a_loop_goes_round_its_loop_points() {
        let m = three().looping(1, 1);
        let mut es = EvaluatorState::new(1);
        // The first two cycles as drawn, then segment 1 over and over.
        assert!((m.value_at(0, 0.5, 0.0, &mut es, false) - 0.5).abs() < 1e-6);
        assert!((m.value_at(1, 0.5, 0.0, &mut es, false) - 0.75).abs() < 1e-6);
        assert!((m.value_at(2, 0.5, 0.0, &mut es, false) - 0.75).abs() < 1e-6);
        assert!((m.value_at(7, 0.25, 0.0, &mut es, false) - 0.875).abs() < 1e-6);
    }

    #[test]
    fn a_oneshot_ends_on_its_last_level() {
        let mut m = three();
        m.loop_mode = LoopMode::OneShot;
        let mut es = EvaluatorState::new(1);
        assert_eq!(m.value_at(3, 0.5, 0.0, &mut es, false), -1.0);
        assert!((m.value_at(2, 0.5, 0.0, &mut es, false) - -0.25).abs() < 1e-6);
    }

    #[test]
    fn a_gated_loop_goes_on_from_where_it_was_when_released() {
        let mut m = three().looping(1, 1);
        m.loop_mode = LoopMode::GatedLoop;
        let mut es = EvaluatorState::new(1);
        let held = m.value_at(5, 0.5, 0.0, &mut es, false);
        assert!((held - 0.75).abs() < 1e-6);
        es.released = true;
        // At the release it is at the start of segment 2, from where it was.
        assert!((m.value_at(5, 0.5, 0.0, &mut es, false) - 0.75).abs() < 1e-6);
        // Half a cycle on, halfway from 0.75 to -1.
        assert!((m.value_at(6, 0.0, 0.0, &mut es, false) - -0.125).abs() < 1e-6);
        // Past the end, the end.
        assert_eq!(m.value_at(7, 0.0, 0.0, &mut es, false), -1.0);
    }

    #[test]
    fn lfo_edit_mode_is_one_cycle_round_and_round() {
        let m = Mseg::init_scene();
        assert_eq!(m.total_duration, 1.0);
        let mut es = EvaluatorState::new(1);
        assert!((m.value_at(3, 0.125, 0.0, &mut es, false) - 0.5).abs() < 1e-6);
        assert!((m.value_at(9, 0.25, 0.0, &mut es, false) - 1.0).abs() < 1e-6);
        assert!((m.value_at(9, 0.875, 0.0, &mut es, false) - -0.5).abs() < 1e-6);
    }

    #[test]
    fn a_segment_reports_its_retriggers_once_as_it_begins() {
        let mut m = three();
        m.segments[1].retrigger_aeg = true;
        m.rebuild_cache();
        let mut es = EvaluatorState::new(1);
        m.value_at(0, 0.9, 0.0, &mut es, false);
        assert!(!es.retrigger_aeg);
        m.value_at(1, 0.1, 0.0, &mut es, false);
        assert!(es.retrigger_aeg);
        m.value_at(1, 0.2, 0.0, &mut es, false);
        assert!(!es.retrigger_aeg);
    }

    #[test]
    fn splitting_and_removing_keep_the_time() {
        let mut m = three().looping(0, 2);
        m.split(1);
        assert_eq!(m.count(), 4);
        assert_eq!(m.total_duration, 3.0);
        assert!((m.segments[2].v0 - 0.75).abs() < 1e-6);
        assert_eq!(m.loop_end, 3);
        m.remove(2);
        assert_eq!(m.count(), 3);
        assert_eq!(m.total_duration, 3.0);
        assert_eq!(m.segments[1].nv1, 0.5);
        assert_eq!(m.loop_end, 2);
    }
}
